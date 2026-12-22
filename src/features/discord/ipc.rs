//! Discord's local IPC: a unix socket or named pipe carrying `opcode, length, json` frames.

use std::io;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

pub const HANDSHAKE: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;

/// Nothing Discord answers comes near this.
const MAX_FRAME: usize = 1 << 20;

/// Both header words are little endian.
pub fn encode(opcode: u32, payload: &Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    frame
}

/// Takes the first whole frame out of `buffer`; `None` until one has arrived.
pub fn decode(buffer: &mut Vec<u8>) -> io::Result<Option<(u32, Value)>> {
    let Some(header) = buffer.first_chunk::<8>() else {
        return Ok(None);
    };
    let [a, b, c, d, e, f, g, h] = *header;
    let opcode = u32::from_le_bytes([a, b, c, d]);
    let length = u32::from_le_bytes([e, f, g, h]) as usize;
    if length > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too long"));
    }
    if buffer.len() < 8 + length {
        return Ok(None);
    }
    let body = serde_json::from_slice(&buffer[8..8 + length])?;
    buffer.drain(..8 + length);
    Ok(Some((opcode, body)))
}

pub async fn write(
    stream: &mut (impl AsyncWrite + Unpin),
    opcode: u32,
    payload: &Value,
) -> io::Result<()> {
    stream.write_all(&encode(opcode, payload)).await?;
    stream.flush().await
}

/// The next frame. Safe to cancel: what was read stays in `buffer`.
pub async fn read(
    stream: &mut (impl AsyncRead + Unpin),
    buffer: &mut Vec<u8>,
) -> io::Result<(u32, Value)> {
    loop {
        if let Some(frame) = decode(buffer)? {
            return Ok(frame);
        }
        if stream.read_buf(buffer).await? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
}

#[cfg(unix)]
pub type Stream = tokio::net::UnixStream;
#[cfg(windows)]
pub type Stream = tokio::net::windows::named_pipe::NamedPipeClient;

/// The first of Discord's ten sockets that answers.
#[cfg(unix)]
pub async fn connect() -> io::Result<Stream> {
    let roots = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(std::path::PathBuf::from)
        .chain([std::path::PathBuf::from("/tmp")]);
    for root in roots {
        // Flatpak and Snap keep the socket in their own directory
        for inside in ["", "app/com.discordapp.Discord", "snap.discord"] {
            for index in 0..10 {
                let path = root.join(inside).join(format!("discord-ipc-{index}"));
                if let Ok(stream) = Stream::connect(path).await {
                    return Ok(stream);
                }
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(windows)]
pub async fn connect() -> io::Result<Stream> {
    use tokio::net::windows::named_pipe::ClientOptions;
    for index in 0..10 {
        if let Ok(stream) = ClientOptions::new().open(format!(r"\\?\pipe\discord-ipc-{index}")) {
            return Ok(stream);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_round_trip_and_wait_for_the_rest() {
        let bytes = encode(HANDSHAKE, &json!({"v": 1}));
        assert_eq!(&bytes[..8], &[0, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(&bytes[8..], br#"{"v":1}"#);

        let mut buffer = bytes[..11].to_vec();
        assert!(decode(&mut buffer).unwrap().is_none());
        buffer.extend_from_slice(&bytes[11..]);
        buffer.extend(encode(PING, &json!({})));
        assert_eq!(
            decode(&mut buffer).unwrap(),
            Some((HANDSHAKE, json!({"v": 1})))
        );
        assert_eq!(decode(&mut buffer).unwrap(), Some((PING, json!({}))));
        assert!(buffer.is_empty());
    }

    #[test]
    fn refuses_an_absurd_length() {
        let mut buffer = vec![1, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f];
        assert!(decode(&mut buffer).is_err());
    }
}
