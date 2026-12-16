// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Fault-injecting asynchronous stream wrapper (§11.1).
//!
//! Provides `FaultyStream<S>` to simulate:
//! - Sudden connection drops / cable pulls (`UnexpectedEof` / `ConnectionReset`) after N bytes.
//! - Single-bit corruption at a given stream byte offset (for AEAD and BLAKE3 CV rejection tests).
//! - Artificial latency and chunk size throttling for slow-link simulations.

use std::future::Future;
use std::io::{self, ErrorKind};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Configuration for simulated stream faults.
#[derive(Debug, Clone, Default)]
pub struct FaultConfig {
    /// Drops the connection with `ConnectionReset` after N total bytes transferred (read + write).
    pub drop_after_bytes: Option<u64>,
    /// Drops the connection after N bytes read.
    pub drop_after_read_bytes: Option<u64>,
    /// Drops the connection after N bytes written.
    pub drop_after_write_bytes: Option<u64>,
    /// Corrupts 1 bit at the specified byte offset (read or write stream).
    pub corrupt_at_byte: Option<u64>,
    /// Corrupts 1 bit at the specified read stream byte offset.
    pub corrupt_at_read_byte: Option<u64>,
    /// Corrupts 1 bit at the specified write stream byte offset.
    pub corrupt_at_write_byte: Option<u64>,
    /// Artificial latency injected before read/write operations complete.
    pub latency: Option<Duration>,
    /// Maximum chunk size allowed per read or write operation.
    pub max_chunk_size: Option<usize>,
}

/// Asynchronous stream wrapper that injects controlled network faults (§11.1).
pub struct FaultyStream<S> {
    inner: S,
    config: FaultConfig,
    total_read_bytes: u64,
    total_written_bytes: u64,
    read_corrupted: bool,
    write_corrupted: bool,
    read_sleep: Option<Pin<Box<tokio::time::Sleep>>>,
    write_sleep: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl<S> FaultyStream<S> {
    /// Wraps `inner` stream with default (no-op) fault configuration.
    pub fn new(inner: S) -> Self {
        Self::with_config(inner, FaultConfig::default())
    }

    /// Wraps `inner` stream with the provided `config`.
    pub fn with_config(inner: S, config: FaultConfig) -> Self {
        Self {
            inner,
            config,
            total_read_bytes: 0,
            total_written_bytes: 0,
            read_corrupted: false,
            write_corrupted: false,
            read_sleep: None,
            write_sleep: None,
        }
    }

    /// Configures dropping after N total bytes (read or written).
    pub fn drop_after_bytes(mut self, n: u64) -> Self {
        self.config.drop_after_bytes = Some(n);
        self
    }

    /// Configures dropping after N read bytes.
    pub fn drop_after_read_bytes(mut self, n: u64) -> Self {
        self.config.drop_after_read_bytes = Some(n);
        self
    }

    /// Configures dropping after N written bytes.
    pub fn drop_after_write_bytes(mut self, n: u64) -> Self {
        self.config.drop_after_write_bytes = Some(n);
        self
    }

    /// Configures 1-bit corruption at the given stream offset.
    pub fn corrupt_at_byte(mut self, offset: u64) -> Self {
        self.config.corrupt_at_byte = Some(offset);
        self
    }

    /// Configures artificial latency per read/write.
    pub fn with_latency(mut self, latency: Duration) -> Self {
        self.config.latency = Some(latency);
        self
    }

    /// Configures maximum chunk size per read/write.
    pub fn with_max_chunk_size(mut self, max_size: usize) -> Self {
        self.config.max_chunk_size = Some(max_size);
        self
    }

    /// Returns the total number of bytes read through this stream.
    pub fn total_read_bytes(&self) -> u64 {
        self.total_read_bytes
    }

    /// Returns the total number of bytes written through this stream.
    pub fn total_written_bytes(&self) -> u64 {
        self.total_written_bytes
    }

    /// Returns a reference to the inner stream.
    pub fn inner(&self) -> &S {
        &self.inner
    }

    /// Returns a mutable reference to the inner stream.
    pub fn inner_mut(&mut self) -> &mut S {
        &mut self.inner
    }

    /// Consumes this wrapper and returns the inner stream.
    pub fn into_inner(self) -> S {
        self.inner
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for FaultyStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        // 1. Check drop limits before reading
        if let Some(drop_limit) = self.config.drop_after_read_bytes {
            if self.total_read_bytes >= drop_limit {
                return Poll::Ready(Err(io::Error::new(
                    ErrorKind::ConnectionReset,
                    "FaultyStream: drop_after_read_bytes reached",
                )));
            }
        }
        if let Some(drop_limit) = self.config.drop_after_bytes {
            if (self.total_read_bytes + self.total_written_bytes) >= drop_limit {
                return Poll::Ready(Err(io::Error::new(
                    ErrorKind::ConnectionReset,
                    "FaultyStream: drop_after_bytes reached",
                )));
            }
        }

        // 2. Artificial latency
        if let Some(lat) = self.config.latency {
            let sleep = self
                .read_sleep
                .get_or_insert_with(|| Box::pin(tokio::time::sleep(lat)));
            if sleep.as_mut().poll(cx).is_pending() {
                return Poll::Pending;
            }
            self.read_sleep = None;
        }

        // 3. Perform read (respecting max_chunk_size if specified)
        let start_filled = buf.filled().len();
        if let Some(max_chunk) = self.config.max_chunk_size {
            let rem = buf.remaining().min(max_chunk);
            if rem < buf.remaining() {
                let mut tmp = vec![0u8; rem];
                let mut tmp_buf = ReadBuf::new(&mut tmp);
                match Pin::new(&mut self.inner).poll_read(cx, &mut tmp_buf) {
                    Poll::Ready(Ok(())) => {
                        let n = tmp_buf.filled().len();
                        buf.put_slice(&tmp_buf.filled()[..n]);
                    }
                    other => return other,
                }
            } else {
                match Pin::new(&mut self.inner).poll_read(cx, buf) {
                    Poll::Ready(Ok(())) => {}
                    other => return other,
                }
            }
        } else {
            match Pin::new(&mut self.inner).poll_read(cx, buf) {
                Poll::Ready(Ok(())) => {}
                other => return other,
            }
        }

        let bytes_read = buf.filled().len() - start_filled;
        if bytes_read > 0 {
            // 4. Inject 1-bit corruption if specified offset matches
            let target = self
                .config
                .corrupt_at_read_byte
                .or(self.config.corrupt_at_byte);
            if !self.read_corrupted {
                if let Some(target_offset) = target {
                    if target_offset >= self.total_read_bytes
                        && target_offset < self.total_read_bytes + bytes_read as u64
                    {
                        let offset_in_new = (target_offset - self.total_read_bytes) as usize;
                        let slice = buf.filled_mut();
                        slice[start_filled + offset_in_new] ^= 0x01;
                        self.read_corrupted = true;
                    }
                }
            }

            self.total_read_bytes += bytes_read as u64;
        }

        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for FaultyStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        // 1. Check drop limits before writing
        if let Some(drop_limit) = self.config.drop_after_write_bytes {
            if self.total_written_bytes >= drop_limit {
                return Poll::Ready(Err(io::Error::new(
                    ErrorKind::ConnectionReset,
                    "FaultyStream: drop_after_write_bytes reached",
                )));
            }
        }
        if let Some(drop_limit) = self.config.drop_after_bytes {
            if (self.total_read_bytes + self.total_written_bytes) >= drop_limit {
                return Poll::Ready(Err(io::Error::new(
                    ErrorKind::ConnectionReset,
                    "FaultyStream: drop_after_bytes reached",
                )));
            }
        }

        // 2. Artificial latency
        if let Some(lat) = self.config.latency {
            let sleep = self
                .write_sleep
                .get_or_insert_with(|| Box::pin(tokio::time::sleep(lat)));
            if sleep.as_mut().poll(cx).is_pending() {
                return Poll::Pending;
            }
            self.write_sleep = None;
        }

        // 3. Slice to write
        let slice = if let Some(max_chunk) = self.config.max_chunk_size {
            &buf[..buf.len().min(max_chunk)]
        } else {
            buf
        };

        // 4. Inject 1-bit corruption if specified offset matches
        let target = self
            .config
            .corrupt_at_write_byte
            .or(self.config.corrupt_at_byte);
        let (poll_res, bytes_written) = if !self.write_corrupted
            && target.is_some_and(|t| {
                t >= self.total_written_bytes && t < self.total_written_bytes + slice.len() as u64
            }) {
            let target_offset = target.unwrap();
            let offset_in_slice = (target_offset - self.total_written_bytes) as usize;
            let mut mutated = slice.to_vec();
            mutated[offset_in_slice] ^= 0x01;
            let res = Pin::new(&mut self.inner).poll_write(cx, &mutated);
            if let Poll::Ready(Ok(n)) = res {
                if n > offset_in_slice {
                    self.write_corrupted = true;
                }
                (Poll::Ready(Ok(n)), n)
            } else {
                (res, 0)
            }
        } else {
            let res = Pin::new(&mut self.inner).poll_write(cx, slice);
            let n = if let Poll::Ready(Ok(written)) = res {
                written
            } else {
                0
            };
            (res, n)
        };

        if bytes_written > 0 {
            self.total_written_bytes += bytes_written as u64;
        }
        poll_res
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

impl<S: pb_net::race::Link> pb_net::race::Link for FaultyStream<S> {
    fn meta(&self) -> &pb_net::race::LinkMeta {
        self.inner.meta()
    }
}

/// A lightweight TCP proxy that wraps incoming client connections with `FaultyStream` (§11.1).
pub struct FaultyProxy {
    local_addr: std::net::SocketAddr,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

impl FaultyProxy {
    /// Starts a faulty TCP proxy listening on an ephemeral port and forwarding to `target`.
    pub async fn start(target: std::net::SocketAddr, config: FaultConfig) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let local_addr = listener.local_addr()?;
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok((client, _)) => {
                                let cfg = config.clone();
                                tokio::spawn(async move {
                                    if let Ok(mut upstream) = tokio::net::TcpStream::connect(target).await {
                                        let mut faulty_client = FaultyStream::with_config(client, cfg);
                                        let _ = tokio::io::copy_bidirectional(&mut faulty_client, &mut upstream).await;
                                    }
                                });
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            shutdown_tx: Some(shutdown_tx),
        })
    }

    /// Returns the local address the proxy is listening on.
    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }
}

impl Drop for FaultyProxy {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn test_faulty_stream_drop_after_bytes() {
        let (client, mut server) = tokio::io::duplex(1024);
        let mut faulty = FaultyStream::new(client).drop_after_bytes(10);

        tokio::spawn(async move {
            let mut buf = vec![0u8; 100];
            let _ = server.read(&mut buf).await;
        });

        // Write 8 bytes (should succeed)
        faulty.write_all(b"12345678").await.unwrap();

        // Write 4 more bytes (total 12 > 10, should succeed or trigger drop)
        let _ = faulty.write_all(b"9012").await;

        // Subsequent write must return ConnectionReset
        let res = faulty.write_all(b"extra").await;
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), ErrorKind::ConnectionReset);
    }

    #[tokio::test]
    async fn test_faulty_stream_corrupt_at_byte() {
        let (client, server) = tokio::io::duplex(1024);
        let mut faulty_reader = FaultyStream::new(server).corrupt_at_byte(4);
        let mut writer = client;

        tokio::spawn(async move {
            writer.write_all(b"Hello World!").await.unwrap();
        });

        let mut buf = vec![0u8; 12];
        faulty_reader.read_exact(&mut buf).await.unwrap();

        // 'o' is 0x6f (01101111). Mutated by ^ 0x01 becomes 0x6e ('n')
        assert_eq!(&buf[..4], b"Hell");
        assert_ne!(buf[4], b'o');
        assert_eq!(buf[4], b'o' ^ 0x01);
        assert_eq!(&buf[5..], b" World!");
    }
}
