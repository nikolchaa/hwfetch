//! Questions for the terminal itself, answered on its input.

#[cfg(unix)]
use std::time::{Duration, Instant};

/// Sends `queries` with a device attributes request after them and returns
/// everything the terminal answers. Every terminal answers that request, so
/// the wait ends there rather than at `timeout` when the others go unanswered.
#[cfg(unix)]
pub fn ask(queries: &[u8], timeout: Duration) -> Vec<u8> {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    if unsafe { libc::isatty(libc::STDOUT_FILENO) } == 0 {
        return Vec::new();
    }
    let Ok(mut tty) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
    else {
        return Vec::new();
    };
    let fd = tty.as_raw_fd();
    let mut saved: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut saved) } != 0 {
        return Vec::new();
    }
    let mut raw = saved;
    raw.c_lflag &= !(libc::ICANON | libc::ECHO);
    raw.c_cc[libc::VMIN] = 0;
    raw.c_cc[libc::VTIME] = 0;
    unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) };

    let deadline = Instant::now() + timeout;
    let mut reply = Vec::new();
    if tty
        .write_all(queries)
        .and_then(|_| tty.write_all(b"\x1b[c"))
        .is_ok()
    {
        while attributes(&reply).is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            let mut poll = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            if left.is_zero() || unsafe { libc::poll(&mut poll, 1, left.as_millis() as i32) } <= 0 {
                break;
            }
            let mut buf = [0u8; 256];
            let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            reply.extend_from_slice(&buf[..n as usize]);
        }
    }
    unsafe { libc::tcsetattr(fd, libc::TCSANOW, &saved) };
    reply
}

/// The numbers in the device attributes reply, `ESC [ ? 62 ; 4 ; 22 c`.
#[cfg(any(unix, test))]
pub fn attributes(reply: &[u8]) -> Option<Vec<u32>> {
    let start = reply.windows(3).position(|w| w == b"\x1b[?")? + 3;
    let end = start + reply[start..].iter().position(|&b| b == b'c')?;
    Some(
        std::str::from_utf8(&reply[start..end])
            .ok()?
            .split(';')
            .filter_map(|n| n.parse().ok())
            .collect(),
    )
}

/// Whether the terminal says it draws sixels: 4 among its attributes.
#[cfg(unix)]
pub fn sixel() -> bool {
    attributes(&ask(b"", Duration::from_millis(150))).is_some_and(|a| a.contains(&4))
}

#[cfg(not(unix))]
pub fn sixel() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_attributes() {
        assert_eq!(
            attributes(b"\x1b]11;rgb:0/0/0\x07\x1b[?62;4;22c"),
            Some(vec![62, 4, 22])
        );
        assert_eq!(attributes(b"\x1b[?65;1;9c"), Some(vec![65, 1, 9]));
        assert_eq!(attributes(b"\x1b[?62;4"), None);
    }
}
