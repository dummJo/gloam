// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Receives the messages of the game. Only this computer can connect, and web pages are turned away.

use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use crate::Error;

/// Port used unless another one is given.
pub const PORT: u16 = 3737;

const LARGEST_HEAD: u64 = 16 * 1024;
const LARGEST_BODY: u64 = 8 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(2);

/// Listens on this computer only.
#[derive(Debug)]
pub struct Listener(TcpListener);

impl Listener {
    /// Take the port; zero picks a free one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`] when it is taken.
    pub fn bind(port: u16) -> Result<Self, Error> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map(Self)
            .map_err(|e| Error::Port {
                port,
                reason: e.to_string(),
            })
    }

    /// Address in use.
    ///
    /// # Errors
    ///
    /// Returns the error of the system.
    pub fn address(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }

    /// Hand every message to `take`, for as long as the program runs.
    pub fn run(self, mut take: impl FnMut(&[u8])) {
        for stream in self.0.incoming() {
            // A connection that breaks off is the sender's problem; the next message carries the whole state again.
            let _ = stream.and_then(|s| answer(&s, &mut take));
        }
    }
}

fn answer(stream: &TcpStream, take: &mut impl FnMut(&[u8])) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut reader = BufReader::new(stream);
    let status = match head(&mut reader)? {
        Ok(head) => {
            if head.waits {
                (&*stream).write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            }
            let mut body = Vec::new();
            reader.take(head.length).read_to_end(&mut body)?;
            if body.len() as u64 == head.length {
                take(&body);
                "200 OK"
            } else {
                "400 Bad Request"
            }
        }
        Err(status) => status,
    };
    write!(
        &*stream,
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

struct Head {
    length: u64,
    waits: bool,
}

/// Read the request head. The inner error is the answer to a request gloam does not take.
fn head(reader: &mut BufReader<&TcpStream>) -> io::Result<Result<Head, &'static str>> {
    let mut lines = reader.take(LARGEST_HEAD);
    let mut line = String::new();
    lines.read_line(&mut line)?;
    if !line.starts_with("POST ") {
        return Ok(Err("405 Method Not Allowed"));
    }
    let (mut length, mut waits) = (None, false);
    loop {
        line.clear();
        if lines.read_line(&mut line)? == 0 {
            return Ok(Err("400 Bad Request"));
        }
        let text = line.trim_end();
        if text.is_empty() {
            break;
        }
        let Some((name, value)) = text.split_once(':') else {
            return Ok(Err("400 Bad Request"));
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().ok(),
            "expect" => waits = true,
            // Browsers send this with every POST; the game has no reason to.
            "origin" => return Ok(Err("403 Forbidden")),
            _ => {}
        }
    }
    Ok(match length {
        Some(length) if length <= LARGEST_BODY => Ok(Head { length, waits }),
        Some(_) => Err("413 Content Too Large"),
        None => Err("411 Length Required"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn send(to: SocketAddr, text: &str) -> String {
        let mut stream = TcpStream::connect(to).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        let mut reply = String::new();
        // A refused request may be cut off after the status line.
        let _ = stream.read_to_string(&mut reply);
        reply.lines().next().unwrap_or_default().to_owned()
    }

    #[test]
    fn only_complete_posts_from_programs_are_taken() {
        let listener = Listener::bind(0).unwrap();
        let to = listener.address().unwrap();
        assert!(to.ip().is_loopback());
        let (sender, taken) = mpsc::channel();
        std::thread::spawn(move || listener.run(|b| sender.send(b.to_vec()).unwrap()));

        let post = "POST / HTTP/1.1\r\nHost: x\r\n";
        assert!(send(to, &format!("{post}Content-Length: 4\r\n\r\nbody")).contains("200"));
        assert_eq!(taken.recv().unwrap(), b"body");
        let waits = format!("{post}Expect: 100-continue\r\nContent-Length: 2\r\n\r\nok");
        assert!(send(to, &waits).contains("100"));
        assert_eq!(taken.recv().unwrap(), b"ok");

        assert!(send(to, "GET / HTTP/1.1\r\n\r\n").contains("405"));
        assert!(send(to, &format!("{post}\r\n")).contains("411"));
        assert!(send(to, &format!("{post}Content-Length: 99999999\r\n\r\n")).contains("413"));
        let page = format!("{post}Origin: http://evil.example\r\nContent-Length: 4\r\n\r\nbody");
        assert!(send(to, &page).contains("403"));
        assert!(taken.try_recv().is_err());
    }
}
