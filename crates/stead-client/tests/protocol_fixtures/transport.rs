//! An in-memory transport: each connection the client dials is a pair of channels, whose
//! server end goes to the script runner.

use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde_json::Value;
use stead_client::Connection;

/// The client's side of a connection, read as a byte stream. An empty chunk is end of
/// file, which is how either end closes it.
struct ChannelReader {
    chunks: Receiver<Vec<u8>>,
    chunk: Vec<u8>,
    at: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at == self.chunk.len() {
            match self.chunks.recv() {
                Ok(chunk) if !chunk.is_empty() => {
                    self.chunk = chunk;
                    self.at = 0;
                }
                _ => return Ok(0),
            }
        }
        let read = buf.len().min(self.chunk.len() - self.at);
        buf[..read].copy_from_slice(&self.chunk[self.at..self.at + read]);
        self.at += read;
        Ok(read)
    }
}

struct ChannelWriter(Sender<Vec<u8>>);

impl Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.0
            .send(buf.to_vec())
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The server's end of one connection, as the script runner sees it.
pub struct ServerEnd {
    to_client: Sender<Vec<u8>>,
    from_client: Receiver<Vec<u8>>,
    buf: Vec<u8>,
}

/// What the client did on a connection, as far as the runner waited.
pub enum Received {
    Frame(Value),
    Nothing,
    Closed,
}

impl ServerEnd {
    /// Sends one JSON control frame, exactly as the script spells it.
    pub fn send(&self, frame: &Value) {
        let payload = serde_json::to_vec(frame).unwrap();
        let len = u32::try_from(payload.len() + 1).unwrap();
        let mut bytes = len.to_be_bytes().to_vec();
        bytes.push(0);
        bytes.extend_from_slice(&payload);
        // The client may already have closed its end; the script then fails on its next
        // expected frame.
        let _ = self.to_client.send(bytes);
    }

    /// The next control frame the client sent, as raw JSON, waiting up to `timeout`.
    pub fn receive(&mut self, timeout: Duration) -> Result<Received, String> {
        loop {
            if let Some(frame) = self.take_frame()? {
                return Ok(Received::Frame(frame));
            }
            match self.from_client.recv_timeout(timeout) {
                Ok(chunk) => self.buf.extend_from_slice(&chunk),
                Err(RecvTimeoutError::Timeout) => return Ok(Received::Nothing),
                Err(RecvTimeoutError::Disconnected) => return Ok(Received::Closed),
            }
        }
    }

    fn take_frame(&mut self) -> Result<Option<Value>, String> {
        let Some((prefix, rest)) = self.buf.split_first_chunk::<4>() else {
            return Ok(None);
        };
        let len = u32::from_be_bytes(*prefix) as usize;
        let Some(frame) = rest.get(..len) else {
            return Ok(None);
        };
        let (&kind, payload) = frame
            .split_first()
            .ok_or("the client sent an empty frame")?;
        if kind != 0 {
            return Err(format!("the client sent a frame of kind {kind}"));
        }
        let value = serde_json::from_slice(payload)
            .map_err(|err| format!("the client sent a frame that isn't JSON: {err}"))?;
        self.buf.drain(..4 + len);
        Ok(Some(value))
    }

    /// Closes the connection: the client reads end of file.
    pub fn close(self) {
        let _ = self.to_client.send(Vec::new());
    }
}

/// A dialer for the client, and where the server end of each connection it dials arrives.
pub fn dialer() -> (
    impl FnMut() -> io::Result<Connection> + Send + 'static,
    Receiver<ServerEnd>,
) {
    let (accepted, connections) = mpsc::channel();
    let dial = move || {
        let (to_client, client_reads) = mpsc::channel();
        let (client_writes, from_client) = mpsc::channel();
        let closer = to_client.clone();
        let server_end = ServerEnd {
            to_client,
            from_client,
            buf: Vec::new(),
        };
        accepted
            .send(server_end)
            .map_err(|_| io::Error::from(io::ErrorKind::ConnectionRefused))?;
        let reader = ChannelReader {
            chunks: client_reads,
            chunk: Vec::new(),
            at: 0,
        };
        Ok(Connection::new(
            reader,
            ChannelWriter(client_writes),
            move || {
                let _ = closer.send(Vec::new());
            },
        ))
    };
    (dial, connections)
}
