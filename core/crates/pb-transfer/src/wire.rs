// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! L2 Record & L3 Frame encrypted transport stream.
//!
//! Defined in `docs/ARCHITECTURE.md`.

use bytes::{Buf, Bytes, BytesMut};
use pb_crypto::noise::RecordSession;
use pb_proto::limits::{
    AEAD_TAG_LEN, FRAME_HEADER_LEN, MAX_FRAME_PAYLOAD, MAX_RECORD_CIPHERTEXT, MAX_RECORD_PLAINTEXT,
};
use pb_proto::{FrameHeader, FrameType, WireErrorCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::TransferError;

/// Encrypted stream wrapper handling L2 Noise record encryption and L3 framing.
pub struct FramedRecordStream<S> {
    stream: S,
    session: RecordSession,
    plaintext_buf: BytesMut,
    rx_wire_buf: BytesMut,
    pt_scratch: Vec<u8>,
    tx_buf: Vec<u8>,
}

impl<S> FramedRecordStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    /// Wraps an underlying `AsyncRead + AsyncWrite` stream and an authenticated `RecordSession`.
    pub fn new(stream: S, session: RecordSession) -> Self {
        Self {
            stream,
            session,
            plaintext_buf: BytesMut::with_capacity(512 * 1024 + FRAME_HEADER_LEN),
            rx_wire_buf: BytesMut::with_capacity(256 * 1024),
            pt_scratch: Vec::with_capacity(MAX_RECORD_PLAINTEXT),
            tx_buf: Vec::with_capacity(512 * 1024 + 16 * (2 + AEAD_TAG_LEN)),
        }
    }

    /// Access the underlying `RecordSession`.
    #[must_use]
    pub fn session(&self) -> &RecordSession {
        &self.session
    }

    /// Access the underlying `RecordSession` mutably.
    pub fn session_mut(&mut self) -> &mut RecordSession {
        &mut self.session
    }

    /// Access the inner stream reference.
    #[must_use]
    pub fn get_ref(&self) -> &S {
        &self.stream
    }

    /// Access the inner stream mutable reference.
    pub fn get_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    /// Consumes this wrapper and returns the stream and record session.
    pub fn into_inner(self) -> (S, RecordSession) {
        (self.stream, self.session)
    }

    /// Sends a single L3 frame, slicing into L2 records of at most `MAX_RECORD_PLAINTEXT` (65,519 bytes).
    ///
    /// # Errors
    /// Returns `TransferError::Protocol` if payload length does not match header length,
    /// `TransferError::Wire(WireErrorCode::Protocol)` if header len exceeds `MAX_FRAME_PAYLOAD`,
    /// or `TransferError::Crypto` / `TransferError::Io` on transport failure.
    pub async fn send_frame(
        &mut self,
        header: &FrameHeader,
        payload: &[u8],
    ) -> Result<(), TransferError> {
        if payload.len() as u32 != header.len {
            return Err(TransferError::Protocol(format!(
                "Payload len mismatch: declared {}, actual {}",
                header.len,
                payload.len()
            )));
        }

        if header.len > MAX_FRAME_PAYLOAD {
            return Err(TransferError::Wire(WireErrorCode::Protocol));
        }

        let hdr_bytes = header.encode();
        let total_pt_len = FRAME_HEADER_LEN + payload.len();

        let num_records = total_pt_len.div_ceil(MAX_RECORD_PLAINTEXT);
        self.tx_buf.clear();
        self.tx_buf
            .reserve(total_pt_len + num_records * (2 + AEAD_TAG_LEN));

        let mut offset = 0;

        while offset < total_pt_len {
            let chunk_len = std::cmp::min(MAX_RECORD_PLAINTEXT, total_pt_len - offset);

            // Only record 0 spans header + initial payload and needs pt_scratch;
            // subsequent records seal directly from `&payload[..]` with zero extra copy (#22).
            if offset < FRAME_HEADER_LEN {
                self.pt_scratch.clear();
                let hdr_avail = FRAME_HEADER_LEN - offset;
                let hdr_take = std::cmp::min(chunk_len, hdr_avail);
                self.pt_scratch
                    .extend_from_slice(&hdr_bytes[offset..offset + hdr_take]);

                if chunk_take_remaining(chunk_len, hdr_take) > 0 {
                    let pay_take = chunk_len - hdr_take;
                    self.pt_scratch.extend_from_slice(&payload[..pay_take]);
                }
                self.session
                    .seal_record(&self.pt_scratch, &mut self.tx_buf)?;
            } else {
                let pay_offset = offset - FRAME_HEADER_LEN;
                self.session.seal_record(
                    &payload[pay_offset..pay_offset + chunk_len],
                    &mut self.tx_buf,
                )?;
            }

            offset += chunk_len;
        }

        self.stream.write_all(&self.tx_buf).await?;
        self.stream.flush().await?;
        Ok(())
    }

    /// Encodes a value as CBOR and sends it as an L3 frame.
    pub async fn send_cbor<T: Serialize>(
        &mut self,
        ty: FrameType,
        unit_id: u32,
        offset: u64,
        val: &T,
    ) -> Result<(), TransferError> {
        let cbor_bytes = pb_proto::encode_cbor(val)?;
        let header = FrameHeader {
            ty,
            flags: pb_proto::FrameFlags::empty(),
            unit_id,
            offset,
            len: cbor_bytes.len() as u32,
        };
        self.send_frame(&header, &cbor_bytes).await
    }

    /// Receives a single L3 frame, skipping forward-compatible extension frames (`0xE0..=0xEF`).
    ///
    /// Returns `Ok(None)` cleanly on EOF before any frame header bytes arrive.
    /// Rejects malformed headers or reserved non-zero fields with `WireErrorCode::Protocol`, and unexpected EOF mid-frame with `TransferError::Io(UnexpectedEof)`.
    pub async fn recv_frame(&mut self) -> Result<Option<(FrameHeader, Bytes)>, TransferError> {
        loop {
            match self.recv_frame_raw().await? {
                Some((header, _)) if header.ty.is_extension() => {
                    // §6.3 / N7: Forward-compatible ignorable extension frames (0xE0..=0xEF)
                    // are transparently discarded by normal transfer loops.
                    continue;
                }
                other => return Ok(other),
            }
        }
    }

    /// Receives a single L3 frame, returning extension frames (`0xE0..=0xEF`) verbatim (#41c / B10).
    pub async fn recv_frame_raw(&mut self) -> Result<Option<(FrameHeader, Bytes)>, TransferError> {
        loop {
            // Check if we have at least the 20-byte FrameHeader
            if self.plaintext_buf.len() >= FRAME_HEADER_LEN {
                let hdr_slice: [u8; FRAME_HEADER_LEN] =
                    self.plaintext_buf[..FRAME_HEADER_LEN].try_into().unwrap();

                let header = match FrameHeader::decode(&hdr_slice) {
                    Ok(h) => h,
                    Err(_) => {
                        return Err(TransferError::Wire(WireErrorCode::Protocol));
                    }
                };

                if header.len > MAX_FRAME_PAYLOAD {
                    return Err(TransferError::Wire(WireErrorCode::Protocol));
                }

                let total_frame_len = FRAME_HEADER_LEN + header.len as usize;
                if self.plaintext_buf.len() >= total_frame_len {
                    // We have the entire frame assembled
                    self.plaintext_buf.advance(FRAME_HEADER_LEN);
                    let payload = self.plaintext_buf.split_to(header.len as usize).freeze();
                    return Ok(Some((header, payload)));
                }
            }

            // Drain all complete L2 Noise records already buffered in rx_wire_buf before issuing
            // another read syscall, cutting per-record syscall overhead dramatically (#22).
            let mut decrypted_any = false;
            while self.rx_wire_buf.len() >= 2 {
                let ct_len =
                    u16::from_be_bytes([self.rx_wire_buf[0], self.rx_wire_buf[1]]) as usize;
                if !(AEAD_TAG_LEN..=MAX_RECORD_CIPHERTEXT).contains(&ct_len) {
                    return Err(TransferError::Wire(WireErrorCode::Protocol));
                }
                if self.rx_wire_buf.len() < 2 + ct_len {
                    break;
                }
                self.pt_scratch.clear();
                self.session
                    .open_record(&self.rx_wire_buf[2..2 + ct_len], &mut self.pt_scratch)?;
                self.rx_wire_buf.advance(2 + ct_len);
                self.plaintext_buf.extend_from_slice(&self.pt_scratch);
                decrypted_any = true;
            }
            if decrypted_any {
                continue;
            }

            if self.rx_wire_buf.capacity() - self.rx_wire_buf.len() < MAX_RECORD_CIPHERTEXT + 2 {
                self.rx_wire_buf.reserve(256 * 1024);
            }
            let n = self
                .stream
                .read_buf(&mut self.rx_wire_buf)
                .await
                .map_err(TransferError::Io)?;
            if n == 0 {
                if self.plaintext_buf.is_empty() && self.rx_wire_buf.is_empty() {
                    return Ok(None);
                }
                return Err(TransferError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "Unexpected EOF mid-frame",
                )));
            }
        }
    }

    /// Receives an L3 frame and decodes its payload from CBOR.
    pub async fn recv_cbor<T: DeserializeOwned>(
        &mut self,
    ) -> Result<Option<(FrameHeader, T)>, TransferError> {
        match self.recv_frame().await? {
            Some((header, payload)) => {
                let val = pb_proto::decode_cbor(&payload)?;
                Ok(Some((header, val)))
            }
            None => Ok(None),
        }
    }
}

#[inline]
fn chunk_take_remaining(chunk_len: usize, hdr_take: usize) -> usize {
    chunk_len.saturating_sub(hdr_take)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pb_crypto::identity::IdentityKeyPair;
    use pb_crypto::noise::{
        control_prologue, ControlDialerHandshake, ControlListenerHandshake, HandshakeMsg2Payload,
        HandshakeMsg3Payload,
    };
    use pb_crypto::sas::sas_commit;
    use pb_proto::hello::CipherSuite;
    use pb_proto::FrameFlags;
    use tokio::io::duplex;

    async fn create_test_session_pair() -> (RecordSession, RecordSession) {
        let dialer_id = IdentityKeyPair::generate().unwrap();
        let listener_id = IdentityKeyPair::generate().unwrap();

        let hello_d = [1u8; 64];
        let hello_l = [2u8; 64];
        let prologue = control_prologue(&hello_d, &hello_l);

        let nonce_i = [10u8; 16];
        let dialer_commit = sas_commit(dialer_id.public_key(), &nonce_i);

        let mut dialer = ControlDialerHandshake::new(
            dialer_id.secret_key(),
            CipherSuite::ChaCha20Poly1305,
            &prologue,
        )
        .unwrap();

        let mut listener = ControlListenerHandshake::new(
            listener_id.secret_key(),
            CipherSuite::ChaCha20Poly1305,
            &prologue,
            dialer_commit,
        )
        .unwrap();

        let mut msg1_buf = [0u8; 2048];
        let len1 = dialer.write_msg1(&mut msg1_buf).unwrap();
        listener.read_msg1(&msg1_buf[..len1]).unwrap();

        let msg2_payload = HandshakeMsg2Payload {
            nonce_r: [20u8; 16],
            session_id: [30u8; 16],
            app_ver: "1.0.0".into(),
            device_class: "desktop".into(),
            os: None,
            os_version: None,
            display_name: None,
        };

        let mut msg2_buf = [0u8; 2048];
        let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf).unwrap();
        let _ = dialer.read_msg2(&msg2_buf[..len2]).unwrap();

        let msg3_payload = HandshakeMsg3Payload {
            nonce_i,
            pair_nonce: None,
            app_ver: "1.0.0".into(),
            device_class: "desktop".into(),
            display_name: "test".into(),
            os: None,
            os_version: None,
        };

        let mut msg3_buf = [0u8; 2048];
        let (len3, dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf).unwrap();
        let listener_outcome = listener.read_msg3(&msg3_buf[..len3]).unwrap();

        (
            dialer_outcome.record_session,
            listener_outcome.record_session,
        )
    }

    #[tokio::test]
    async fn test_framed_stream_small_frame_roundtrip() {
        let (rec_d, rec_l) = create_test_session_pair().await;
        let (s1, s2) = duplex(1024 * 1024);

        let mut client = FramedRecordStream::new(s1, rec_d);
        let mut server = FramedRecordStream::new(s2, rec_l);

        let header = FrameHeader {
            ty: FrameType::Offer,
            flags: FrameFlags::empty(),
            unit_id: 1,
            offset: 42,
            len: 12,
        };
        let payload = b"hello secure";

        client.send_frame(&header, payload).await.unwrap();

        let (recv_header, recv_payload) = server.recv_frame().await.unwrap().unwrap();
        assert_eq!(recv_header, header);
        assert_eq!(&recv_payload[..], payload);
    }

    #[tokio::test]
    async fn test_framed_stream_ignores_extension_frames() {
        let (rec_d, rec_l) = create_test_session_pair().await;
        let (s1, s2) = duplex(1024 * 1024);

        let mut client = FramedRecordStream::new(s1, rec_d);
        let mut server = FramedRecordStream::new(s2, rec_l);

        let ext_header = FrameHeader {
            ty: FrameType::Extension(0xE5),
            flags: FrameFlags::empty(),
            unit_id: 7,
            offset: 99,
            len: 5,
        };
        client.send_frame(&ext_header, b"v2ext").await.unwrap();

        let real_header = FrameHeader {
            ty: FrameType::Offer,
            flags: FrameFlags::empty(),
            unit_id: 1,
            offset: 0,
            len: 4,
        };
        client.send_frame(&real_header, b"real").await.unwrap();

        let (recv_header, recv_payload) = server.recv_frame().await.unwrap().unwrap();
        assert_eq!(recv_header, real_header);
        assert_eq!(&recv_payload[..], b"real");
    }

    #[tokio::test]
    async fn test_framed_stream_multi_record_frame_roundtrip() {
        let (rec_d, rec_l) = create_test_session_pair().await;
        let (s1, s2) = duplex(1024 * 1024);

        let mut client = FramedRecordStream::new(s1, rec_d);
        let mut server = FramedRecordStream::new(s2, rec_l);

        // Frame larger than 65,519 bytes: 150 KiB
        let payload = vec![0xABu8; 150 * 1024];
        let header = FrameHeader {
            ty: FrameType::FileChunk,
            flags: FrameFlags::empty(),
            unit_id: 99,
            offset: 0,
            len: payload.len() as u32,
        };

        let client_task = tokio::spawn(async move {
            client.send_frame(&header, &payload).await.unwrap();
        });

        let (recv_header, recv_payload) = server.recv_frame().await.unwrap().unwrap();
        client_task.await.unwrap();

        assert_eq!(recv_header, header);
        assert_eq!(recv_payload.len(), 150 * 1024);
        assert_eq!(&recv_payload[..], &vec![0xABu8; 150 * 1024][..]);
    }

    #[tokio::test]
    async fn test_clean_eof() {
        let (rec_d, rec_l) = create_test_session_pair().await;
        let (s1, s2) = duplex(1024);

        let client = FramedRecordStream::new(s1, rec_d);
        let mut server = FramedRecordStream::new(s2, rec_l);

        drop(client);
        let res = server.recv_frame().await.unwrap();
        assert!(res.is_none());
    }
}
