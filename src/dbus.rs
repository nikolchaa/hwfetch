//! Just enough of the D-Bus wire protocol to read one string property from
//! the session bus. GNOME only publishes its full version there.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub fn string_property(dest: &str, path: &str, iface: &str, prop: &str) -> Option<String> {
    let mut stream = UnixStream::connect(session_bus()?).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_millis(50)))
        .ok()?;

    let uid = unsafe { libc::getuid() }.to_string();
    let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
    let mut out = format!("\0AUTH EXTERNAL {hex}\r\nBEGIN\r\n").into_bytes();

    let bus = "org.freedesktop.DBus";
    out.extend(call(1, "/org/freedesktop/DBus", bus, "Hello", bus, "", &[]));
    let mut body = Vec::new();
    put_str(&mut body, iface);
    put_str(&mut body, prop);
    out.extend(call(
        2,
        path,
        "org.freedesktop.DBus.Properties",
        "Get",
        dest,
        "ss",
        &body,
    ));
    stream.write_all(&out).ok()?;

    let mut buf = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        // Skip the "OK <guid>\r\n" line that answers the AUTH.
        let Some(start) = buf.windows(2).position(|w| w == b"\r\n").map(|i| i + 2) else {
            continue;
        };
        let mut at = start;
        while let Some((msg_type, reply_to, body, len)) = message(&buf[at..]) {
            if reply_to == Some(2) {
                return (msg_type == 2).then(|| variant_string(body)).flatten();
            }
            at += len;
        }
    }
}

fn session_bus() -> Option<String> {
    if let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
        for part in addr.split(';') {
            if let Some(rest) = part.strip_prefix("unix:") {
                for kv in rest.split(',') {
                    if let Some(p) = kv.strip_prefix("path=") {
                        return Some(p.to_string());
                    }
                }
            }
        }
    }
    let dir = std::env::var("XDG_RUNTIME_DIR").ok()?;
    Some(format!("{dir}/bus"))
}

fn pad(buf: &mut Vec<u8>, align: usize) {
    while !buf.len().is_multiple_of(align) {
        buf.push(0);
    }
}

fn put_str(buf: &mut Vec<u8>, s: &str) {
    pad(buf, 4);
    buf.extend((s.len() as u32).to_le_bytes());
    buf.extend(s.as_bytes());
    buf.push(0);
}

fn call(
    serial: u32,
    path: &str,
    iface: &str,
    member: &str,
    dest: &str,
    sig: &str,
    body: &[u8],
) -> Vec<u8> {
    let mut fields = Vec::new();
    let mut field = |code: u8, kind: u8, value: &str| {
        pad(&mut fields, 8);
        fields.extend([code, 1, kind, 0]);
        if kind == b'g' {
            fields.push(value.len() as u8);
            fields.extend(value.as_bytes());
            fields.push(0);
        } else {
            put_str(&mut fields, value);
        }
    };
    field(1, b'o', path);
    field(2, b's', iface);
    field(3, b's', member);
    field(6, b's', dest);
    if !sig.is_empty() {
        field(8, b'g', sig);
    }

    let mut msg = vec![b'l', 1, 0, 1];
    msg.extend((body.len() as u32).to_le_bytes());
    msg.extend(serial.to_le_bytes());
    msg.extend((fields.len() as u32).to_le_bytes());
    msg.extend(fields);
    pad(&mut msg, 8);
    msg.extend(body);
    msg
}

fn u32_at(buf: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(at..at + 4)?.try_into().ok()?))
}

/// Type, reply serial, body and total length of the first complete message.
fn message(buf: &[u8]) -> Option<(u8, Option<u32>, &[u8], usize)> {
    if buf.first() != Some(&b'l') {
        return None;
    }
    let body_len = u32_at(buf, 4)? as usize;
    let fields_len = u32_at(buf, 12)? as usize;
    let header_end = (16 + fields_len).div_ceil(8) * 8;
    let total = header_end + body_len;
    if buf.len() < total {
        return None;
    }

    let mut reply_to = None;
    let mut at = 16;
    while at < 16 + fields_len {
        at = at.div_ceil(8) * 8;
        let code = *buf.get(at)?;
        let sig_len = *buf.get(at + 1)? as usize;
        let kind = *buf.get(at + 2)?;
        at += 3 + sig_len;
        match kind {
            b'u' => {
                at = at.div_ceil(4) * 4;
                if code == 5 {
                    reply_to = u32_at(buf, at);
                }
                at += 4;
            }
            b's' | b'o' => {
                at = at.div_ceil(4) * 4;
                at += 4 + u32_at(buf, at)? as usize + 1;
            }
            b'g' => at += 1 + *buf.get(at)? as usize + 1,
            _ => return None,
        }
    }
    Some((buf[1], reply_to, &buf[header_end..total], total))
}

/// A body holding one variant that holds a string.
fn variant_string(body: &[u8]) -> Option<String> {
    let sig_len = *body.first()? as usize;
    if body.get(1..1 + sig_len)? != b"s" {
        return None;
    }
    let at = (1 + sig_len + 1).div_ceil(4) * 4;
    let len = u32_at(body, at)? as usize;
    String::from_utf8(body.get(at + 4..at + 4 + len)?.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_a_call() {
        let msg = call(7, "/a", "b.c", "D", "e.f", "", &[]);
        let (kind, reply_to, body, len) = message(&msg).unwrap();
        assert_eq!((kind, reply_to, body.len(), len), (1, None, 0, msg.len()));
    }

    #[test]
    fn reads_a_variant_string() {
        let body = [1, b's', 0, 0, 4, 0, 0, 0, b'5', b'1', b'.', b'1', 0];
        assert_eq!(variant_string(&body).as_deref(), Some("51.1"));
    }
}
