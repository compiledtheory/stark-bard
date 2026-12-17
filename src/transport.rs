use crate::note::Note;
use crate::protocol::{self, ProtocolError};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const DEFAULT_ESP_PORT: u16 = 7878;
pub const REPLY_ACK: u8 = 0x06;
pub const REPLY_NACK: u8 = 0x15;
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(5);
pub const LIVE_HEARTBEAT_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub enum TransportError {
    Protocol(ProtocolError),
    InvalidAddress(String),
    Io(io::Error),
    Rejected,
    UnexpectedReply(u8),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(err) => write!(f, "protocol error: {err}"),
            Self::InvalidAddress(addr) => write!(f, "invalid ESP32 address '{addr}'"),
            Self::Io(err) => write!(f, "network I/O error: {err}"),
            Self::Rejected => write!(f, "ESP32 rejected frame (NACK)"),
            Self::UnexpectedReply(byte) => {
                write!(f, "unexpected reply byte from ESP32: 0x{byte:02x}")
            }
        }
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Protocol(err) => Some(err),
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<ProtocolError> for TransportError {
    fn from(err: ProtocolError) -> Self {
        Self::Protocol(err)
    }
}

impl From<io::Error> for TransportError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EspClient {
    addr: SocketAddr,
    connect_timeout: Duration,
    io_timeout: Duration,
}

impl EspClient {
    pub fn new(addr: SocketAddr) -> Self {
        Self {
            addr,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            io_timeout: DEFAULT_IO_TIMEOUT,
        }
    }

    pub fn from_addr_str(addr: &str) -> Result<Self, TransportError> {
        let socket_addr = resolve_socket_addr(addr)?;
        Ok(Self::new(socket_addr))
    }

    pub fn with_timeouts(mut self, connect_timeout: Duration, io_timeout: Duration) -> Self {
        self.connect_timeout = connect_timeout;
        self.io_timeout = io_timeout;
        self
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn send_song(&self, notes: &[Note], flags: u8) -> Result<(), TransportError> {
        let frame = protocol::encode(notes, flags)?;
        let mut stream = self.connect()?;
        write_frame(&mut stream, &frame)?;
        read_ack(&mut stream)
    }

    pub fn connect_live(&self) -> Result<LiveSession, TransportError> {
        let mut stream = self.connect()?;
        stream.set_nodelay(true)?;
        let header = protocol::encode_live_header();
        write_frame(&mut stream, &header)?;
        read_ack(&mut stream)?;
        Ok(LiveSession {
            stream,
            last_mask: 0x00,
        })
    }

    fn connect(&self) -> Result<TcpStream, TransportError> {
        let stream = TcpStream::connect_timeout(&self.addr, self.connect_timeout)?;
        stream.set_read_timeout(Some(self.io_timeout))?;
        stream.set_write_timeout(Some(self.io_timeout))?;
        Ok(stream)
    }
}

fn resolve_socket_addr(addr: &str) -> Result<SocketAddr, TransportError> {
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return Err(TransportError::InvalidAddress(addr.to_string()));
    }

    let with_port = if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("{trimmed}:{DEFAULT_ESP_PORT}")
    };

    with_port
        .to_socket_addrs()
        .map_err(|_| TransportError::InvalidAddress(addr.to_string()))?
        .next()
        .ok_or_else(|| TransportError::InvalidAddress(addr.to_string()))
}

fn write_frame(stream: &mut TcpStream, frame: &[u8]) -> Result<(), TransportError> {
    stream.write_all(frame)?;
    stream.flush()?;
    Ok(())
}

fn read_ack(stream: &mut TcpStream) -> Result<(), TransportError> {
    let mut reply = [0u8; 1];
    stream.read_exact(&mut reply)?;
    match reply[0] {
        REPLY_ACK => Ok(()),
        REPLY_NACK => Err(TransportError::Rejected),
        other => Err(TransportError::UnexpectedReply(other)),
    }
}

pub struct LiveSession {
    stream: TcpStream,
    last_mask: u8,
}

impl LiveSession {
    pub fn send_mask(&mut self, mask: u8) -> Result<(), TransportError> {
        self.stream.write_all(&[mask])?;
        self.stream.flush()?;
        self.last_mask = mask;
        Ok(())
    }

    pub fn send_heartbeat(&mut self) -> Result<(), TransportError> {
        self.send_mask(self.last_mask)
    }

    pub fn last_mask(&self) -> u8 {
        self.last_mask
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        let _ = self.stream.write_all(&[0x00]);
        let _ = self.stream.flush();
    }
}
