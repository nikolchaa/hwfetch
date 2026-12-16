//! A small D-Bus client: one connection to a bus, method calls, and a reader
//! for every type a reply can carry. Nothing waits longer than 50 ms.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Bool(bool),
    Int(i64),
    Uint(u64),
    Double(f64),
    Array(Vec<Value>),
    Dict(Vec<(Value, Value)>),
    Struct(Vec<Value>),
}

impl Value {
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Dict(entries) => entries
                .iter()
                .find(|(k, _)| k.str() == Some(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
}

pub struct Bus {
    stream: UnixStream,
    serial: u32,
    buf: Vec<u8>,
}

pub enum Kind {
    Session,
    System,
}

impl Bus {
    pub fn connect(kind: Kind) -> Option<Bus> {
        let path = match kind {
            Kind::Session => session_address()?,
            Kind::System => std::env::var("DBUS_SYSTEM_BUS_ADDRESS")
                .ok()
                .and_then(|a| unix_path(&a))
                .unwrap_or_else(|| "/run/dbus/system_bus_socket".into()),
        };
        let stream = UnixStream::connect(path).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .ok()?;
        stream
            .set_write_timeout(Some(Duration::from_millis(50)))
            .ok()?;
        let uid = unsafe { libc::getuid() }.to_string();
        let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        let mut bus = Bus {
            stream,
            serial: 0,
            buf: Vec::new(),
        };
        let mut out = format!("\0AUTH EXTERNAL {hex}\r\nBEGIN\r\n").into_bytes();
        let dbus = "org.freedesktop.DBus";
        out.extend(bus.message("/org/freedesktop/DBus", dbus, "Hello", dbus, "", &[]));
        bus.stream.write_all(&out).ok()?;
        let (ok, ..) = bus.reply(1)?;
        ok.then_some(bus)
    }

    fn message(
        &mut self,
        path: &str,
        iface: &str,
        member: &str,
        dest: &str,
        sig: &str,
        body: &[u8],
    ) -> Vec<u8> {
        self.serial += 1;
        encode_call(self.serial, path, iface, member, dest, sig, body)
    }

    /// Calls a method with string arguments and returns the reply's values.
    pub fn call(
        &mut self,
        dest: &str,
        path: &str,
        iface: &str,
        member: &str,
        args: &[&str],
    ) -> Option<Vec<Value>> {
        let mut body = Vec::new();
        for a in args {
            put_str(&mut body, a);
        }
        let sig = "s".repeat(args.len());
        let msg = self.message(path, iface, member, dest, &sig, &body);
        self.stream.write_all(&msg).ok()?;
        let (ok, sig, body) = self.reply(self.serial)?;
        if !ok {
            return None;
        }
        let mut r = Reader { data: &body, at: 0 };
        let mut values = Vec::new();
        let mut sig = sig.as_bytes();
        while !sig.is_empty() {
            let (one, rest) = split_type(sig)?;
            values.push(r.value(one)?);
            sig = rest;
        }
        Some(values)
    }

    pub fn property(&mut self, dest: &str, path: &str, iface: &str, name: &str) -> Option<Value> {
        self.call(
            dest,
            path,
            "org.freedesktop.DBus.Properties",
            "Get",
            &[iface, name],
        )?
        .pop()
    }

    /// Waits for the reply to `serial`: whether it succeeded, its signature and body.
    fn reply(&mut self, serial: u32) -> Option<(bool, String, Vec<u8>)> {
        let mut chunk = [0; 8192];
        loop {
            // The answer to AUTH is one "OK <guid>" line ahead of the messages.
            if self.buf.starts_with(b"OK") {
                if let Some(end) = self.buf.windows(2).position(|w| w == b"\r\n") {
                    self.buf.drain(..end + 2);
                }
            }
            while let Some(msg) = parse_message(&self.buf) {
                let len = msg.len;
                let found = (msg.reply_to == Some(serial))
                    .then(|| (msg.kind == 2, msg.sig.clone(), msg.body.to_vec()));
                self.buf.drain(..len);
                if found.is_some() {
                    return found;
                }
            }
            let n = self.stream.read(&mut chunk).ok()?;
            if n == 0 {
                return None;
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }
}

fn unix_path(addr: &str) -> Option<String> {
    addr.split(';').find_map(|part| {
        part.strip_prefix("unix:")?
            .split(',')
            .find_map(|kv| kv.strip_prefix("path=").map(str::to_string))
    })
}

fn session_address() -> Option<String> {
    std::env::var("DBUS_SESSION_BUS_ADDRESS")
        .ok()
        .and_then(|a| unix_path(&a))
        .or_else(|| Some(format!("{}/bus", std::env::var("XDG_RUNTIME_DIR").ok()?)))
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

fn encode_call(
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

struct Message<'a> {
    kind: u8,
    reply_to: Option<u32>,
    sig: String,
    body: &'a [u8],
    len: usize,
}

fn parse_message(buf: &[u8]) -> Option<Message<'_>> {
    if buf.first() != Some(&b'l') {
        return None;
    }
    let body_len = u32_at(buf, 4)? as usize;
    let fields_len = u32_at(buf, 12)? as usize;
    let header_end = (16 + fields_len).div_ceil(8) * 8;
    let len = header_end + body_len;
    if buf.len() < len {
        return None;
    }
    let mut r = Reader {
        data: buf.get(..16 + fields_len)?,
        at: 16,
    };
    let (mut reply_to, mut sig) = (None, String::new());
    while r.at < 16 + fields_len {
        r.align(8);
        let code = r.byte()?;
        let field_sig = r.signature()?;
        match (code, r.value(field_sig.as_bytes())?) {
            (5, Value::Uint(n)) => reply_to = Some(n as u32),
            (8, Value::Str(s)) => sig = s,
            _ => {}
        }
    }
    Some(Message {
        kind: buf[1],
        reply_to,
        sig,
        body: &buf[header_end..len],
        len,
    })
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The first complete type in a signature and what follows it.
fn split_type(sig: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = match sig.first()? {
        b'a' => 1 + split_type(&sig[1..])?.0.len(),
        open @ (b'(' | b'{') => {
            let close = if *open == b'(' { b')' } else { b'}' };
            let mut at = 1;
            while *sig.get(at)? != close {
                at += split_type(&sig[at..])?.0.len();
            }
            at + 1
        }
        _ => 1,
    };
    Some(sig.split_at(end))
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn align(&mut self, n: usize) {
        self.at = self.at.div_ceil(n) * n;
    }

    fn byte(&mut self) -> Option<u8> {
        let b = *self.data.get(self.at)?;
        self.at += 1;
        Some(b)
    }

    fn fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.align(N);
        let b = self.data.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(b)
    }

    fn signature(&mut self) -> Option<String> {
        let len = self.byte()? as usize;
        let s = std::str::from_utf8(self.data.get(self.at..self.at + len)?).ok()?;
        self.at += len + 1;
        Some(s.to_string())
    }

    fn value(&mut self, sig: &[u8]) -> Option<Value> {
        Some(match sig.first()? {
            b'y' => Value::Uint(self.byte()? as u64),
            b'b' => Value::Bool(u32::from_le_bytes(self.fixed()?) != 0),
            b'n' => Value::Int(i16::from_le_bytes(self.fixed()?) as i64),
            b'q' => Value::Uint(u16::from_le_bytes(self.fixed()?) as u64),
            b'i' => Value::Int(i32::from_le_bytes(self.fixed()?) as i64),
            b'u' | b'h' => Value::Uint(u32::from_le_bytes(self.fixed()?) as u64),
            b'x' => Value::Int(i64::from_le_bytes(self.fixed()?)),
            b't' => Value::Uint(u64::from_le_bytes(self.fixed()?)),
            b'd' => Value::Double(f64::from_le_bytes(self.fixed()?)),
            b's' | b'o' => {
                let len = u32::from_le_bytes(self.fixed()?) as usize;
                let s = std::str::from_utf8(self.data.get(self.at..self.at + len)?).ok()?;
                self.at += len + 1;
                Value::Str(s.to_string())
            }
            b'g' => Value::Str(self.signature()?),
            b'v' => {
                let inner = self.signature()?;
                self.value(inner.as_bytes())?
            }
            b'a' => {
                let len = u32::from_le_bytes(self.fixed()?) as usize;
                let elem = &sig[1..];
                self.align(match elem.first()? {
                    b'x' | b't' | b'd' | b'(' | b'{' => 8,
                    b'n' | b'q' => 2,
                    b'y' | b'g' | b'v' => 1,
                    _ => 4,
                });
                let end = self.at + len;
                let dict = elem.first() == Some(&b'{');
                let (mut items, mut pairs) = (Vec::new(), Vec::new());
                while self.at < end {
                    match self.value(elem)? {
                        Value::Struct(mut kv) if dict && kv.len() == 2 => {
                            let val = kv.pop()?;
                            pairs.push((kv.pop()?, val));
                        }
                        v => items.push(v),
                    }
                }
                self.at = end;
                if dict {
                    Value::Dict(pairs)
                } else {
                    Value::Array(items)
                }
            }
            b'(' | b'{' => {
                self.align(8);
                let mut inner = &sig[1..sig.len() - 1];
                let mut fields = Vec::new();
                while !inner.is_empty() {
                    let (one, rest) = split_type(inner)?;
                    fields.push(self.value(one)?);
                    inner = rest;
                }
                Value::Struct(fields)
            }
            _ => return None,
        })
    }
}

/// One string property from the session bus.
pub fn string_property(dest: &str, path: &str, iface: &str, prop: &str) -> Option<String> {
    let mut bus = Bus::connect(Kind::Session)?;
    bus.property(dest, path, iface, prop)?
        .str()
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_a_call() {
        let msg = encode_call(7, "/a", "b.c", "D", "e.f", "", &[]);
        let parsed = parse_message(&msg).unwrap();
        assert_eq!(
            (parsed.kind, parsed.reply_to, parsed.len),
            (1, None, msg.len())
        );
    }

    #[test]
    fn splits_types() {
        assert_eq!(split_type(b"a{sv}s").unwrap(), (&b"a{sv}"[..], &b"s"[..]));
        assert_eq!(split_type(b"(si)u").unwrap(), (&b"(si)"[..], &b"u"[..]));
    }

    #[test]
    fn reads_a_dict_of_variants() {
        let mut entry = Vec::new();
        put_str(&mut entry, "title");
        entry.extend([1, b's', 0]);
        put_str(&mut entry, "Song");
        let mut body = (entry.len() as u32).to_le_bytes().to_vec();
        pad(&mut body, 8);
        body.extend(entry);
        let mut r = Reader { data: &body, at: 0 };
        let v = r.value(b"a{sv}").unwrap();
        assert_eq!(v.get("title").and_then(Value::str), Some("Song"));
    }
}
