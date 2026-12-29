// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-OS strictly isolated PeerBolt benchmark suite (B1-B7) + JSON report & comparison.

use std::collections::BTreeMap;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pb_core::{
    CollisionPolicy, DurabilityMode, EngineConfig, EngineEvent, PeerboltEngine, SessionState,
};
use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::noise::{
    control_prologue, ControlDialerHandshake, ControlListenerHandshake, CryptoResolver,
    HandshakeMsg2Payload, HandshakeMsg3Payload, RecordSession,
};
use pb_crypto::sas::sas_commit;
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_proto::hello::CipherSuite;
use pb_proto::messages::FsCaps;
use pb_storage::source::SourceInput;
use pb_storage::{
    FileMetadataLite, FileSink, Journal, LocalDirStorageProvider, SafeRelativePath, SourceReader,
    SourceScanner, StorageError, StorageProvider,
};
use pb_testkit::corpus::{generate_large_file, generate_small_file_tree, verify_directories_match};
use pb_transfer::wire::FramedRecordStream;
use pb_transfer::TransferTelemetry;
use pb_transfer::{run_receiver_session, run_sender_session, ReceiverConfig, SenderConfig};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

pub struct BenchPrepareOpts {
    pub dir: PathBuf,
    pub profile: String,
    pub large_mb: Option<u64>,
    pub small_count: Option<usize>,
    pub resume_mb: Option<u64>,
    pub force: bool,
}

pub struct BenchRunOpts {
    pub dir: PathBuf,
    pub profile: String,
    pub stages: Option<String>,
    pub connections: usize,
    pub durability: String,
    pub evict_cache: bool,
    pub drop_caches: bool,
    pub cooldown_secs: Option<u64>,
    pub json_out: Option<PathBuf>,
    pub label: Option<String>,
}

struct CorpusSpec {
    profile: String,
    large_mib: u64,
    small_count: usize,
    mix_small: usize,
    mix_med_count: usize,
    mix_large_mib: u64,
    zstd_mib: u64,
    resume_mib: u64,
}

impl CorpusSpec {
    fn from_profile(
        profile: &str,
        large_mb: Option<u64>,
        small_count: Option<usize>,
        resume_mb: Option<u64>,
    ) -> Self {
        let is_full = profile.eq_ignore_ascii_case("full");
        Self {
            profile: if is_full {
                "full".into()
            } else {
                "quick".into()
            },
            large_mib: large_mb.unwrap_or(if is_full { 2048 } else { 128 }),
            small_count: small_count.unwrap_or(if is_full { 5_000 } else { 500 }),
            mix_small: if is_full { 1_500 } else { 100 },
            mix_med_count: if is_full { 16 } else { 4 },
            mix_large_mib: if is_full { 256 } else { 16 },
            zstd_mib: if is_full { 256 } else { 16 },
            resume_mib: resume_mb.unwrap_or(if is_full { 512 } else { 64 }),
        }
    }
}

pub fn resolve_bench_dir(dir: Option<PathBuf>) -> PathBuf {
    if let Some(d) = dir {
        return d;
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("peerbolt-bench");
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return PathBuf::from(profile).join(".cache").join("peerbolt-bench");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache").join("peerbolt-bench");
    }
    std::env::temp_dir().join("peerbolt-bench")
}

#[cfg(target_os = "linux")]
fn evict_file_cache(path: &Path) {
    use std::os::unix::io::AsRawFd;
    if let Ok(file) = std::fs::File::open(path) {
        // SAFETY: Valid open file descriptor; offset=0, len=0 advises the kernel
        // to evict clean page-cache pages for the entire file.
        unsafe {
            let _ = libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
        }
    }
}

#[cfg(target_os = "macos")]
fn evict_file_cache(path: &Path) {
    use std::os::unix::io::AsRawFd;
    if let Ok(file) = std::fs::File::open(path) {
        // SAFETY: Valid open file descriptor; F_NOCACHE hints macOS UBC not to retain pages.
        unsafe {
            let _ = libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1);
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn evict_file_cache(_path: &Path) {}

fn evict_tree_cache(path: &Path) {
    if path.is_file() {
        evict_file_cache(path);
        return;
    }
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                evict_tree_cache(&p);
            } else if p.is_file() {
                evict_file_cache(&p);
            }
        }
    }
}

fn sync_file_and_evict(path: &Path) -> std::io::Result<()> {
    if let Ok(f) = std::fs::OpenOptions::new().read(true).open(path) {
        let _ = f.sync_all();
    }
    evict_file_cache(path);
    Ok(())
}

fn os_sync_buffers() {
    #[cfg(unix)]
    {
        // SAFETY: libc::sync() takes no pointers and flushes dirty kernel buffers to disk.
        unsafe {
            libc::sync();
        }
    }
}

/// Strict inter-stage isolation barrier:
/// 1. Flush dirty OS buffers (`sync` on Unix)
/// 2. Evict source corpus pages where supported (`POSIX_FADV_DONTNEED` / `F_NOCACHE`)
/// 3. Optional Linux `/proc/sys/vm/drop_caches = 3` (with sudo)
/// 4. Sleep `cooldown_secs` so NVMe pSLC/DRAM caches and filesystem journals finish draining.
async fn isolation_barrier(
    evict_cache: bool,
    drop_caches: bool,
    cooldown_secs: u64,
    source_path: Option<&Path>,
    note: &str,
) {
    if evict_cache || drop_caches {
        if let Some(src) = source_path {
            evict_tree_cache(src);
        }
        os_sync_buffers();
        #[cfg(target_os = "linux")]
        if drop_caches {
            if let Err(e) = std::fs::write("/proc/sys/vm/drop_caches", b"3\n") {
                eprintln!(
                    "  [warn] --drop-caches could not write /proc/sys/vm/drop_caches ({e}); run with sudo for full OS cache drop"
                );
            }
        }
    } else {
        os_sync_buffers();
    }

    if cooldown_secs > 0 {
        if !note.is_empty() {
            println!("  [isolate] {note} (settling {cooldown_secs}s)...");
        }
        tokio::time::sleep(Duration::from_secs(cooldown_secs)).await;
    } else if evict_cache || drop_caches {
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

fn stage_enabled(stages: Option<&str>, tag: &str) -> bool {
    match stages {
        None => true,
        Some(raw) => raw.split(',').any(|s| s.trim().eq_ignore_ascii_case(tag)),
    }
}

fn generate_varied_json_block(target_len: usize, seed: u64) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(target_len + 160);
    let mut seq: u64 = 0;
    let mut rng = seed ^ 0x9e37_79b9_7f4a_7c15;
    while text.len() + 140 < target_len {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let transport = match rng & 3 {
            0 => "wifi_5_6ghz",
            1 => "wired_1g",
            2 => "wifi_2_4ghz",
            _ => "hotspot",
        };
        let os = match (rng >> 2) & 3 {
            0 => "linux",
            1 => "android",
            2 => "windows",
            _ => "macos",
        };
        let bytes_val = 4096 + ((rng >> 16) % 10_000_000);
        let rtt_us = 250 + ((rng >> 40) % 15_000);
        let _ = writeln!(
            text,
            "{{\"seq\":{seq},\"id\":\"{rng:016x}\",\"os\":\"{os}\",\"transport\":\"{transport}\",\"bytes\":{bytes_val},\"rtt_us\":{rtt_us},\"ok\":true}}"
        );
        seq += 1;
    }
    text.into_bytes()
}

fn generate_zstd_file(path: &Path, size_bytes: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let block = generate_varied_json_block(1024 * 1024, 0xBEEF_1234);
    let mut written = 0u64;
    while written < size_bytes {
        let take = std::cmp::min(block.len() as u64, size_bytes - written) as usize;
        f.write_all(&block[..take])?;
        written += take as u64;
    }
    f.flush()?;
    f.into_inner()?.sync_all()?;
    evict_file_cache(path);
    Ok(())
}

fn rate_mb_s(bytes: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.0 {
        0.0
    } else {
        (bytes as f64 / 1_000_000.0) / elapsed_secs
    }
}

fn rate_mib_s(bytes: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.0 {
        0.0
    } else {
        (bytes as f64 / 1_048_576.0) / elapsed_secs
    }
}

fn fmt_rate_pair(bytes: u64, elapsed_secs: f64) -> String {
    format!(
        "{:.2} MB/s ({:.2} MiB/s)",
        rate_mb_s(bytes, elapsed_secs),
        rate_mib_s(bytes, elapsed_secs)
    )
}

fn corpus_dir_for(base: &Path, profile: &str) -> PathBuf {
    let tag = if profile.eq_ignore_ascii_case("full") {
        "full"
    } else {
        "quick"
    };
    base.join("corpus").join(tag)
}

fn count_files_and_bytes(root: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(meta) = entry.metadata() {
                    files += 1;
                    bytes += meta.len();
                }
            }
        }
    }
    (files, bytes)
}

// ---------------------------------------------------------------------------
// Zero-disk NullStorageProvider + CountingStream for B1 RAM ceiling & B6b/B7
// ---------------------------------------------------------------------------

struct NullFileSink {
    path: PathBuf,
}

impl FileSink for NullFileSink {
    fn write_at(&self, _offset: u64, _buf: &[u8]) -> Result<(), StorageError> {
        Ok(())
    }

    fn read_at(&self, _offset: u64, _buf: &mut [u8]) -> Result<usize, StorageError> {
        Ok(0)
    }

    fn sync_data(&self) -> Result<(), StorageError> {
        Ok(())
    }

    fn finalize(
        self: Box<Self>,
        _mtime_ns: Option<i64>,
        _untrusted_quarantine: bool,
    ) -> Result<PathBuf, StorageError> {
        Ok(self.path)
    }

    fn abort(self: Box<Self>, _keep_partial: bool) -> Result<(), StorageError> {
        Ok(())
    }
}

struct NullStorageProvider;

impl StorageProvider for NullStorageProvider {
    fn fs_caps(&self) -> FsCaps {
        FsCaps {
            max_file_size: u64::MAX,
            case_sensitive: true,
            normalization_insensitive: false,
        }
    }

    fn free_space(&self) -> Result<u64, StorageError> {
        Ok(1024 * 1024 * 1024 * 1024)
    }

    fn total_space(&self) -> Result<u64, StorageError> {
        Ok(2 * 1024 * 1024 * 1024 * 1024)
    }

    fn create_dir_all(&self, _rel: &Path) -> Result<(), StorageError> {
        Ok(())
    }

    fn reject_symlink_components(&self, _rel: &Path) -> Result<(), StorageError> {
        Ok(())
    }

    fn path_exists(&self, _rel: &Path) -> bool {
        false
    }

    fn file_metadata(&self, _rel: &Path) -> std::io::Result<FileMetadataLite> {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "null sink",
        ))
    }

    fn open_existing_file(&self, _rel: &Path) -> std::io::Result<std::fs::File> {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "null sink",
        ))
    }

    fn create_sink(
        &self,
        safe_rel_path: &SafeRelativePath,
        _size: u64,
        _resume: bool,
        _durability: DurabilityMode,
    ) -> Result<Box<dyn FileSink>, StorageError> {
        Ok(Box::new(NullFileSink {
            path: safe_rel_path.as_path().to_path_buf(),
        }))
    }
}

struct CountingStream<S> {
    inner: S,
    tx_bytes: Arc<AtomicU64>,
    rx_bytes: Arc<AtomicU64>,
}

impl<S: AsyncRead + Unpin> AsyncRead for CountingStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let res = Pin::new(&mut self.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &res {
            let delta = buf.filled().len().saturating_sub(before) as u64;
            if delta > 0 {
                self.rx_bytes.fetch_add(delta, Ordering::Relaxed);
            }
        }
        res
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for CountingStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let res = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = &res {
            if *n > 0 {
                self.tx_bytes.fetch_add(*n as u64, Ordering::Relaxed);
            }
        }
        res
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

fn create_noise_record_pair(
    suite: CipherSuite,
    resolver_fn: impl Fn() -> Box<dyn CryptoResolver + Send>,
) -> Result<(RecordSession, RecordSession), Box<dyn std::error::Error>> {
    let dialer_id = IdentityKeyPair::generate()?;
    let listener_id = IdentityKeyPair::generate()?;
    let hello_d = [1u8; 64];
    let hello_l = [2u8; 64];
    let prologue = control_prologue(&hello_d, &hello_l);
    let nonce_i = [10u8; 16];
    let dialer_commit = sas_commit(dialer_id.public_key(), &nonce_i);

    let mut dialer = ControlDialerHandshake::new_with_resolver(
        dialer_id.secret_key(),
        suite,
        &prologue,
        resolver_fn(),
    )?;
    let mut listener = ControlListenerHandshake::new_with_resolver(
        listener_id.secret_key(),
        suite,
        &prologue,
        dialer_commit,
        resolver_fn(),
    )?;

    let mut msg1_buf = [0u8; 2048];
    let len1 = dialer.write_msg1(&mut msg1_buf)?;
    listener.read_msg1(&msg1_buf[..len1])?;

    let msg2_payload = HandshakeMsg2Payload {
        nonce_r: [0xbb; 16],
        session_id: [0xcc; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };
    let mut msg2_buf = [0u8; 2048];
    let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf)?;
    let _ = dialer.read_msg2(&msg2_buf[..len2])?;

    let msg3_payload = HandshakeMsg3Payload {
        nonce_i,
        pair_nonce: None,
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        display_name: "BenchCLI".into(),
        os: None,
        os_version: None,
    };
    let mut msg3_buf = [0u8; 2048];
    let (len3, dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf)?;
    let listener_outcome = listener.read_msg3(&msg3_buf[..len3])?;

    Ok((
        dialer_outcome.record_session,
        listener_outcome.record_session,
    ))
}

async fn open_encrypted_tcp_pair(
    suite: CipherSuite,
) -> Result<
    (
        FramedRecordStream<CountingStream<TcpStream>>,
        FramedRecordStream<CountingStream<TcpStream>>,
        Arc<AtomicU64>,
    ),
    Box<dyn std::error::Error>,
> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (client_res, accept_res) = tokio::join!(TcpStream::connect(addr), listener.accept());
    let client = client_res?;
    let (server, _) = accept_res?;
    let _ = client.set_nodelay(true);
    let _ = server.set_nodelay(true);

    let (send_sess, recv_sess) =
        create_noise_record_pair(suite, pb_crypto::noise::default_noise_resolver)?;
    let tx_bytes = Arc::new(AtomicU64::new(0));
    let send_stream = FramedRecordStream::new(
        CountingStream {
            inner: client,
            tx_bytes: Arc::clone(&tx_bytes),
            rx_bytes: Arc::new(AtomicU64::new(0)),
        },
        send_sess,
    );
    let recv_stream = FramedRecordStream::new(
        CountingStream {
            inner: server,
            tx_bytes: Arc::new(AtomicU64::new(0)),
            rx_bytes: Arc::new(AtomicU64::new(0)),
        },
        recv_sess,
    );
    Ok((send_stream, recv_stream, tx_bytes))
}

// ---------------------------------------------------------------------------
// Engine-driven local transfer helper (captures telemetry & bottleneck)
// ---------------------------------------------------------------------------

struct EngineBenchOutcome {
    elapsed_secs: f64,
    wire_bytes: Option<u64>,
    streams_peak: Option<u8>,
    bottleneck: Option<String>,
}

async fn run_local_transfer_bench(
    send_paths: Vec<PathBuf>,
    dst_dir: PathBuf,
    connections: usize,
    durability: DurabilityMode,
    est_bps: u64,
    scratch_base: &Path,
) -> Result<EngineBenchOutcome, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&dst_dir)?;
    std::fs::create_dir_all(scratch_base)?;
    let sender_scratch = tempfile::tempdir_in(scratch_base)?;

    let num_conns = if connections == 0 {
        0
    } else {
        connections.clamp(1, 16)
    };

    let engine_b = PeerboltEngine::start(EngineConfig {
        display_name: "Bench Receiver".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_dir,
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: num_conns,
        durability,
    })
    .await?;

    let engine_a = PeerboltEngine::start(EngineConfig {
        display_name: "Bench Sender".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: sender_scratch.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: num_conns,
        durability,
    })
    .await?;

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            engine_b.local_port(),
        ),
        link_class: LinkClass::WiredEthernet1G,
        est_bps,
    };

    let start_time = Instant::now();
    let session_a = engine_a
        .send_files(vec![candidate], send_paths, None)
        .await?;

    let mut done_a = false;
    let mut done_b = false;
    let mut session_b = None;

    loop {
        tokio::select! {
            ev = events_a.recv() => {
                match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        let _ = engine_a.confirm_sas(session, true);
                    }
                    Ok(EngineEvent::SessionCompleted { session, .. }) if session == session_a => {
                        done_a = true;
                        if done_b { break; }
                    }
                    Ok(EngineEvent::SessionStateChanged {
                        session,
                        state: state @ (SessionState::Failed | SessionState::Cancelled),
                        detail,
                    }) if session == session_a => {
                        engine_a.shutdown_and_wait().await;
                        engine_b.shutdown_and_wait().await;
                        return Err(format!(
                            "Bench sender session {session} ended in {state:?}: {detail:?}"
                        )
                        .into());
                    }
                    Ok(EngineEvent::Error { session: Some(s), code, .. }) if s == session_a => {
                        engine_a.shutdown_and_wait().await;
                        engine_b.shutdown_and_wait().await;
                        return Err(format!("Bench sender error on session {s}: {code:?}").into());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        engine_a.shutdown_and_wait().await;
                        engine_b.shutdown_and_wait().await;
                        return Err("Bench sender event stream closed unexpectedly".into());
                    }
                    _ => {}
                }
            }
            ev = events_b.recv() => {
                match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        session_b = Some(session);
                        let _ = engine_b.confirm_sas(session, true);
                    }
                    Ok(EngineEvent::IncomingOffer { session, .. }) => {
                        let _ = engine_b.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
                    }
                    Ok(EngineEvent::SessionCompleted { session, .. }) if Some(session) == session_b => {
                        done_b = true;
                        if done_a { break; }
                    }
                    Ok(EngineEvent::SessionStateChanged {
                        session,
                        state: state @ (SessionState::Failed | SessionState::Cancelled),
                        detail,
                    }) if Some(session) == session_b => {
                        engine_a.shutdown_and_wait().await;
                        engine_b.shutdown_and_wait().await;
                        return Err(format!(
                            "Bench receiver session {session} ended in {state:?}: {detail:?}"
                        )
                        .into());
                    }
                    Ok(EngineEvent::Error { session: Some(s), code, .. }) if Some(s) == session_b => {
                        engine_a.shutdown_and_wait().await;
                        engine_b.shutdown_and_wait().await;
                        return Err(format!("Bench receiver error on session {s}: {code:?}").into());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        engine_a.shutdown_and_wait().await;
                        engine_b.shutdown_and_wait().await;
                        return Err("Bench receiver event stream closed unexpectedly".into());
                    }
                    _ => {}
                }
            }
        }
    }

    let elapsed_secs = start_time.elapsed().as_secs_f64();
    let meta = session_b.and_then(|sb| engine_b.session_telemetry_meta(sb));
    let wire_bytes = meta.as_ref().and_then(|m| m.wire_bytes);
    let streams_peak = meta.as_ref().and_then(|m| m.streams_peak);
    let bottleneck = meta
        .as_ref()
        .and_then(|m| m.stage_attribution.as_ref().map(|a| a.bottleneck.clone()));

    engine_a.shutdown_and_wait().await;
    engine_b.shutdown_and_wait().await;
    Ok(EngineBenchOutcome {
        elapsed_secs,
        wire_bytes,
        streams_peak,
        bottleneck,
    })
}

// ---------------------------------------------------------------------------
// B1: RAM / Memory-Only TCP Engine Ceiling (Zero Disk I/O, All OSes)
// ---------------------------------------------------------------------------

async fn run_b1_ram_pipeline_once(
    payload: Arc<[u8]>,
    streams: usize,
    scratch_base: &Path,
) -> Result<f64, Box<dyn std::error::Error>> {
    let input = SourceInput::Memory {
        name: "ram_ceiling.bin".to_string(),
        data: payload,
        mtime_ns: 1_700_000_000_000_000_000,
    };
    let scan_result = SourceScanner::scan_inputs(&[input])?;
    let source_reader = Arc::new(SourceReader::new(&scan_result));
    let journal_tmp = tempfile::tempdir_in(scratch_base)?;
    let journal = Arc::new(Mutex::new(Journal::open_or_create(
        &journal_tmp.path().join("b1.journal"),
    )?));

    let (c_send, c_recv, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
    let mut d_sends = Vec::with_capacity(streams);
    let mut d_recvs = Vec::with_capacity(streams);
    for _ in 0..streams.max(1) {
        let (ds, dr, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
        d_sends.push(ds);
        d_recvs.push(dr);
    }

    let sender_peer_id = [0xB1u8; 16];
    let provider = Arc::new(NullStorageProvider);
    let dst_virtual = journal_tmp.path().to_path_buf();

    let t0 = Instant::now();
    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        d_recvs,
        provider,
        journal,
        dst_virtual,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 0,
            durability: DurabilityMode::Fast,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        d_sends,
        scan_result,
        source_reader,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig {
            enable_compression: false,
            link_speed_bps: 10_000_000_000,
            ..SenderConfig::default()
        },
    ));
    let (s_res, r_res) = tokio::join!(send_task, recv_task);
    s_res??;
    r_res??;
    Ok(t0.elapsed().as_secs_f64())
}

async fn run_b1_link_speed_test(
    duration_secs: u64,
    scratch_base: &Path,
) -> Result<(u64, f64), Box<dyn std::error::Error>> {
    let dir_a = tempfile::tempdir_in(scratch_base)?;
    let dir_b = tempfile::tempdir_in(scratch_base)?;
    let eng_a = PeerboltEngine::start(EngineConfig {
        display_name: "B1 Dialer".into(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dir_a.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 1,
        durability: DurabilityMode::Fast,
    })
    .await?;
    let eng_b = PeerboltEngine::start(EngineConfig {
        display_name: "B1 Responder".into(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dir_b.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 1,
        durability: DurabilityMode::Fast,
    })
    .await?;

    let cand = vec![CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::from(([127, 0, 0, 1], eng_b.local_port())),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 10_000_000_000,
    }];

    let t0 = Instant::now();
    let res = eng_a
        .test_link_speed(cand, Duration::from_secs(duration_secs))
        .await?;
    let elapsed = t0.elapsed().as_secs_f64();
    eng_a.shutdown_and_wait().await;
    eng_b.shutdown_and_wait().await;
    Ok((res.bytes_transferred, elapsed))
}

// ---------------------------------------------------------------------------
// B2: CPU, BLAKE3 (1T + Multi-Core), Noise AEAD (AES + ChaCha), Zstd Micro
// ---------------------------------------------------------------------------

struct MicroBenchMetrics {
    blake3_1t_gb_s: f64,
    blake3_mt_gb_s: f64,
    noise_default_gb_s: f64,
    noise_ring_aes_gb_s: f64,
    noise_ring_chacha_gb_s: f64,
    zstd_comp_mb_s: f64,
    zstd_decomp_mb_s: f64,
    zstd_ratio: f64,
}

fn measure_noise_resolver_speed(
    suite: CipherSuite,
    resolver_fn: impl Fn() -> Box<dyn CryptoResolver + Send>,
    buf: &[u8],
) -> Result<f64, Box<dyn std::error::Error>> {
    let (mut dialer_session, mut listener_session) = create_noise_record_pair(suite, resolver_fn)?;

    let chunk_size = 64_000;
    let chunks: Vec<&[u8]> = buf.chunks(chunk_size).collect();
    // Untimed warmup (4 chunks) to ramp CPU turbo frequency
    for chunk in chunks.iter().take(4) {
        let mut ct = Vec::new();
        dialer_session.seal_record(chunk, &mut ct)?;
        let mut pt = Vec::new();
        listener_session.open_record(&ct[2..], &mut pt)?;
    }

    let crypto_iterations = 2;
    let start_crypto = Instant::now();
    for _ in 0..crypto_iterations {
        let mut cipher_records = Vec::with_capacity(chunks.len());
        for chunk in &chunks {
            let mut ct = Vec::new();
            dialer_session.seal_record(chunk, &mut ct)?;
            cipher_records.push(ct);
        }
        for ct in &cipher_records {
            let mut pt = Vec::new();
            listener_session.open_record(&ct[2..], &mut pt)?;
        }
    }
    let elapsed = start_crypto.elapsed().as_secs_f64();
    Ok((crypto_iterations as f64 * buf.len() as f64) / elapsed / 1e9)
}

fn bench_micro() -> Result<MicroBenchMetrics, Box<dyn std::error::Error>> {
    let buf_size = 32 * 1024 * 1024; // 32 MiB
    let buf = Arc::new(vec![0x3Au8; buf_size]);
    let segment_size = 8 * 1024 * 1024; // 8 MiB
    let iterations = 4;

    // Warmup BLAKE3
    let _ = pb_crypto::hash::segment_cv(0, &buf[..segment_size]);

    // Single-threaded BLAKE3 subtree hashing
    let start_blake = Instant::now();
    for _ in 0..iterations {
        let mut cvs = Vec::with_capacity(8);
        for (i, chunk) in buf.chunks(segment_size).enumerate() {
            cvs.push(pb_crypto::hash::segment_cv(i as u64, chunk));
        }
        let _root = pb_crypto::hash::fold_root(&cvs)?;
    }
    let blake3_1t_gb_s =
        (iterations as f64 * buf_size as f64) / start_blake.elapsed().as_secs_f64() / 1e9;

    // Multi-core parallel BLAKE3 hashing across logical threads
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 16))
        .unwrap_or(4);
    let mt_iters_per_thread = 2usize;
    let start_mt = Instant::now();
    let mut handles = Vec::with_capacity(threads);
    for t in 0..threads {
        let shared_buf = Arc::clone(&buf);
        handles.push(std::thread::spawn(move || {
            for iter in 0..mt_iters_per_thread {
                for (i, chunk) in shared_buf.chunks(segment_size).enumerate() {
                    let _ = pb_crypto::hash::segment_cv(((t * 16) + (iter * 4) + i) as u64, chunk);
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let blake3_mt_gb_s =
        (threads * mt_iters_per_thread * buf_size) as f64 / start_mt.elapsed().as_secs_f64() / 1e9;

    let noise_default_gb_s = measure_noise_resolver_speed(
        CipherSuite::Aes256Gcm,
        pb_crypto::noise::pure_default_noise_resolver,
        &buf,
    )?;
    let noise_ring_aes_gb_s = measure_noise_resolver_speed(
        CipherSuite::Aes256Gcm,
        pb_crypto::noise::default_noise_resolver,
        &buf,
    )?;
    let noise_ring_chacha_gb_s = measure_noise_resolver_speed(
        CipherSuite::ChaCha20Poly1305,
        pb_crypto::noise::default_noise_resolver,
        &buf,
    )?;

    // Adaptive Zstd compression + decompression
    let text_buf = generate_varied_json_block(buf_size, 0xCAFE_BABE);
    let mut comp = pb_transfer::compress::ReusableZstdCompressor::new(3)?;
    let mut compressed_chunks: Vec<(Vec<u8>, usize)> = Vec::new();
    let start_zstd = Instant::now();
    let mut total_out = 0usize;
    for chunk in text_buf.chunks(512 * 1024) {
        let (out, used) = comp.maybe_compress_unit(chunk, false, 100_000_000, 3);
        total_out += out.len();
        if used {
            compressed_chunks.push((out, chunk.len()));
        }
    }
    let zstd_comp_mb_s =
        (text_buf.len() as f64 / 1_000_000.0) / start_zstd.elapsed().as_secs_f64().max(1e-6);
    let zstd_ratio = total_out as f64 / text_buf.len() as f64;

    let start_decomp = Instant::now();
    let mut total_decomp = 0usize;
    for (cchunk, orig_len) in &compressed_chunks {
        let dec = pb_transfer::compress::decompress_bounded(cchunk, *orig_len)?;
        total_decomp += dec.len();
    }
    let zstd_decomp_mb_s =
        (total_decomp as f64 / 1_000_000.0) / start_decomp.elapsed().as_secs_f64().max(1e-6);

    Ok(MicroBenchMetrics {
        blake3_1t_gb_s,
        blake3_mt_gb_s,
        noise_default_gb_s,
        noise_ring_aes_gb_s,
        noise_ring_chacha_gb_s,
        zstd_comp_mb_s,
        zstd_decomp_mb_s,
        zstd_ratio,
    })
}

// ---------------------------------------------------------------------------
// B6b (Zstd-Active Forced E2E) & B7 (50% Preallocated Resume Handoff)
// ---------------------------------------------------------------------------

async fn run_b6_zstd_active_e2e(
    src_file: &Path,
    dst_dir: &Path,
    streams: usize,
    durability: DurabilityMode,
    scratch_base: &Path,
) -> Result<(f64, u64), Box<dyn std::error::Error>> {
    let scan_result = SourceScanner::scan(&[src_file.to_path_buf()])?;
    let source_reader = Arc::new(SourceReader::new(&scan_result));
    let provider = Arc::new(LocalDirStorageProvider::open(dst_dir)?);
    let journal_tmp = tempfile::tempdir_in(scratch_base)?;
    let journal = Arc::new(Mutex::new(Journal::open_or_create(
        &journal_tmp.path().join("b6_zstd.journal"),
    )?));

    let (c_send, c_recv, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
    let stream_count = streams.clamp(1, 8);
    let mut d_sends = Vec::with_capacity(stream_count);
    let mut d_recvs = Vec::with_capacity(stream_count);
    let mut wire_counters = Vec::with_capacity(stream_count);
    for _ in 0..stream_count {
        let (ds, dr, cnt) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
        d_sends.push(ds);
        d_recvs.push(dr);
        wire_counters.push(cnt);
    }

    let sender_peer_id = [0xB6u8; 16];
    let t0 = Instant::now();
    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        d_recvs,
        provider,
        journal,
        dst_dir.to_path_buf(),
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 0,
            durability,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));
    // Without a 10 Hz tick loop, current_goodput_bytes_per_sec() stays 0 so
    // SenderConfig::link_speed_bps = 100 MB/s (<300 MB/s) deterministically engages Zstd.
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        d_sends,
        scan_result,
        source_reader,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig {
            enable_compression: true,
            compression_level: 3,
            link_speed_bps: 100_000_000,
            ..SenderConfig::default()
        },
    ));
    let (s_res, r_res) = tokio::join!(send_task, recv_task);
    s_res??;
    r_res??;
    let elapsed = t0.elapsed().as_secs_f64();
    let wire_bytes: u64 = wire_counters
        .iter()
        .map(|c| c.load(Ordering::Relaxed))
        .sum();
    Ok((elapsed, wire_bytes))
}

struct ResumeBenchOutcome {
    total_bytes: u64,
    resumed_bytes: u64,
    remaining_bytes: u64,
    elapsed_secs: f64,
}

async fn run_b7_resume_handoff(
    src_file: &Path,
    streams: usize,
    evict_cache: bool,
    drop_caches: bool,
    cooldown_secs: u64,
    scratch_base: &Path,
) -> Result<ResumeBenchOutcome, Box<dyn std::error::Error>> {
    let total_bytes = std::fs::metadata(src_file)?.len();
    let total_segs = total_bytes.div_ceil(8 * 1024 * 1024).max(2);
    let half_segs = (total_segs / 2).max(1);
    let stream_count = streams.clamp(1, 8);
    let sender_peer_id = [0xB7u8; 16];

    let dst_tmp = tempfile::tempdir_in(scratch_base)?;
    let journal_tmp = tempfile::tempdir_in(scratch_base)?;
    let journal_path = journal_tmp.path().join("b7_resume.journal");

    // Phase 1 (untimed): transfer first ~50% in Safe mode and abort cleanly leaving preallocated .pbpart
    {
        let scan = SourceScanner::scan(&[src_file.to_path_buf()])?;
        let reader = Arc::new(SourceReader::new(&scan));
        let provider = Arc::new(LocalDirStorageProvider::open(dst_tmp.path())?);
        let journal = Arc::new(Mutex::new(Journal::open_or_create(&journal_path)?));
        let (c_send, c_recv, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
        let (ds, dr, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;

        let recv_task = tokio::spawn(run_receiver_session(
            c_recv,
            vec![dr],
            provider,
            journal,
            dst_tmp.path().to_path_buf(),
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            ReceiverConfig {
                untrusted_quarantine: false,
                collision_policy: CollisionPolicy::AutoRename,
                reserve_bytes: 0,
                durability: DurabilityMode::Safe,
                abort_after_committed_segments: Some(half_segs.try_into().unwrap()),
                offer_gate: None,
            },
        ));
        let send_task = tokio::spawn(run_sender_session(
            c_send,
            vec![ds],
            scan,
            reader,
            sender_peer_id,
            Arc::new(TransferTelemetry::new()),
            SenderConfig {
                enable_compression: false,
                link_speed_bps: 10_000_000_000,
                ..SenderConfig::default()
            },
        ));
        let _ = tokio::join!(send_task, recv_task);
    }

    // Isolate Phase 2: evict both source & partial .pbpart caches and cool down NVMe
    if evict_cache {
        evict_tree_cache(dst_tmp.path());
    }
    isolation_barrier(
        evict_cache,
        drop_caches,
        cooldown_secs,
        Some(src_file),
        "B7 pre-resume cache flush & NVMe settle",
    )
    .await;

    // Phase 2 (timed): resume remaining ~50% to completion in Safe mode
    let scan2 = SourceScanner::scan(&[src_file.to_path_buf()])?;
    let reader2 = Arc::new(SourceReader::new(&scan2));
    let provider2 = Arc::new(LocalDirStorageProvider::open(dst_tmp.path())?);
    let journal2 = Arc::new(Mutex::new(Journal::open_or_create(&journal_path)?));

    let (c_send, c_recv, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
    let mut d_sends = Vec::with_capacity(stream_count);
    let mut d_recvs = Vec::with_capacity(stream_count);
    for _ in 0..stream_count {
        let (ds, dr, _) = open_encrypted_tcp_pair(CipherSuite::Aes256Gcm).await?;
        d_sends.push(ds);
        d_recvs.push(dr);
    }

    let t0 = Instant::now();
    let recv_task = tokio::spawn(run_receiver_session(
        c_recv,
        d_recvs,
        provider2,
        journal2,
        dst_tmp.path().to_path_buf(),
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        ReceiverConfig {
            untrusted_quarantine: false,
            collision_policy: CollisionPolicy::AutoRename,
            reserve_bytes: 0,
            durability: DurabilityMode::Safe,
            abort_after_committed_segments: None,
            offer_gate: None,
        },
    ));
    let send_task = tokio::spawn(run_sender_session(
        c_send,
        d_sends,
        scan2,
        reader2,
        sender_peer_id,
        Arc::new(TransferTelemetry::new()),
        SenderConfig {
            enable_compression: false,
            link_speed_bps: 10_000_000_000,
            ..SenderConfig::default()
        },
    ));
    let (s_res, r_res) = tokio::join!(send_task, recv_task);
    s_res??;
    let r_out = r_res??;
    let elapsed_secs = t0.elapsed().as_secs_f64();

    let final_file = dst_tmp.path().join("resume_bench.dat");
    assert_eq!(std::fs::metadata(&final_file)?.len(), total_bytes);
    if evict_cache {
        evict_file_cache(&final_file);
    }
    drop(dst_tmp);
    drop(journal_tmp);

    let resumed_bytes = r_out.resumed_bytes;
    let remaining_bytes = total_bytes.saturating_sub(resumed_bytes);
    Ok(ResumeBenchOutcome {
        total_bytes,
        resumed_bytes,
        remaining_bytes,
        elapsed_secs,
    })
}

// ---------------------------------------------------------------------------
// CLI Subcommand Handlers: prepare / run / compare / clean / legacy
// ---------------------------------------------------------------------------

pub fn cmd_bench_prepare(opts: BenchPrepareOpts) -> Result<(), Box<dyn std::error::Error>> {
    let spec = CorpusSpec::from_profile(
        &opts.profile,
        opts.large_mb,
        opts.small_count,
        opts.resume_mb,
    );
    let corpus_root = corpus_dir_for(&opts.dir, &spec.profile);
    std::fs::create_dir_all(&corpus_root)?;

    println!("============================================================");
    println!(
        "  PeerBolt Benchmark Corpus Prepare (profile: {})",
        spec.profile.to_uppercase()
    );
    println!("  Corpus Dir: {}", corpus_root.display());
    println!("============================================================");

    // B3 large file
    let b3_path = corpus_root.join("b3_large").join("large_bench.dat");
    let expected_b3 = spec.large_mib * 1024 * 1024;
    let b3_ok = !opts.force
        && std::fs::metadata(&b3_path)
            .map(|m| m.len() == expected_b3)
            .unwrap_or(false);
    if b3_ok {
        println!(
            "  [SKIP] B3 large file already exists ({} MiB / {:.2} GB)",
            spec.large_mib,
            expected_b3 as f64 / 1e9
        );
    } else {
        print!(
            "  [GEN ] Creating B3 large file ({} MiB / {:.2} GB)... ",
            spec.large_mib,
            expected_b3 as f64 / 1e9
        );
        std::io::stdout().flush()?;
        let t0 = Instant::now();
        generate_large_file(&b3_path, expected_b3, 0x12345678)?;
        sync_file_and_evict(&b3_path)?;
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B4 small-file tree
    let b4_dir = corpus_root.join("b4_small");
    let (existing_b4_files, _) = count_files_and_bytes(&b4_dir);
    if !opts.force && existing_b4_files == spec.small_count {
        println!(
            "  [SKIP] B4 small-file tree already exists ({} files)",
            spec.small_count
        );
    } else {
        print!(
            "  [GEN ] Creating B4 small-file tree ({} files)... ",
            spec.small_count
        );
        std::io::stdout().flush()?;
        if b4_dir.exists() {
            std::fs::remove_dir_all(&b4_dir)?;
        }
        let t0 = Instant::now();
        generate_small_file_tree(&b4_dir, spec.small_count, 5, 16_384)?;
        evict_tree_cache(&b4_dir);
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B5 mixed dual-lane corpus
    let b5_dir = corpus_root.join("b5_mixed");
    let expected_b5_files = spec.mix_small + spec.mix_med_count + 1;
    let (existing_b5_files, _) = count_files_and_bytes(&b5_dir);
    if !opts.force && existing_b5_files == expected_b5_files {
        println!(
            "  [SKIP] B5 mixed corpus already exists ({} files)",
            expected_b5_files
        );
    } else {
        print!(
            "  [GEN ] Creating B5 mixed corpus ({} small + {}x4 MiB + 1x{} MiB)... ",
            spec.mix_small, spec.mix_med_count, spec.mix_large_mib
        );
        std::io::stdout().flush()?;
        if b5_dir.exists() {
            std::fs::remove_dir_all(&b5_dir)?;
        }
        let t0 = Instant::now();
        generate_small_file_tree(&b5_dir.join("small"), spec.mix_small, 4, 8_192)?;
        let med_dir = b5_dir.join("medium");
        std::fs::create_dir_all(&med_dir)?;
        for i in 0..spec.mix_med_count {
            let p = med_dir.join(format!("med_{i:03}.bin"));
            generate_large_file(&p, 4 * 1024 * 1024, 0x5500 + i as u64)?;
            sync_file_and_evict(&p)?;
        }
        let large_mix = b5_dir.join("large_video.bin");
        generate_large_file(&large_mix, spec.mix_large_mib * 1024 * 1024, 0x9999)?;
        sync_file_and_evict(&large_mix)?;
        evict_tree_cache(&b5_dir);
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B6 Zstd varied JSON file
    let b6_path = corpus_root.join("b6_zstd").join("telemetry_dump.json");
    let expected_b6 = spec.zstd_mib * 1024 * 1024;
    let b6_ok = !opts.force
        && std::fs::metadata(&b6_path)
            .map(|m| m.len() == expected_b6)
            .unwrap_or(false);
    if b6_ok {
        println!(
            "  [SKIP] B6 Zstd JSON file already exists ({} MiB)",
            spec.zstd_mib
        );
    } else {
        print!(
            "  [GEN ] Creating B6 Zstd JSON file ({} MiB)... ",
            spec.zstd_mib
        );
        std::io::stdout().flush()?;
        let t0 = Instant::now();
        generate_zstd_file(&b6_path, expected_b6)?;
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B7 Resume handoff file
    let b7_path = corpus_root.join("b7_resume").join("resume_bench.dat");
    let expected_b7 = spec.resume_mib * 1024 * 1024;
    let b7_ok = !opts.force
        && std::fs::metadata(&b7_path)
            .map(|m| m.len() == expected_b7)
            .unwrap_or(false);
    if b7_ok {
        println!(
            "  [SKIP] B7 resume file already exists ({} MiB)",
            spec.resume_mib
        );
    } else {
        print!(
            "  [GEN ] Creating B7 resume file ({} MiB)... ",
            spec.resume_mib
        );
        std::io::stdout().flush()?;
        let t0 = Instant::now();
        generate_large_file(&b7_path, expected_b7, 0x7777_1234)?;
        sync_file_and_evict(&b7_path)?;
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    os_sync_buffers();
    let manifest = serde_json::json!({
        "schema_version": 2,
        "profile": spec.profile,
        "large_mib": spec.large_mib,
        "small_count": spec.small_count,
        "mix_small": spec.mix_small,
        "mix_med_count": spec.mix_med_count,
        "mix_large_mib": spec.mix_large_mib,
        "zstd_mib": spec.zstd_mib,
        "resume_mib": spec.resume_mib,
    });
    std::fs::write(
        corpus_root.join("corpus_manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;

    println!();
    println!("Corpus ready on disk (source pages flushed and evicted where supported).");
    println!("Then run:");
    println!(
        "  peerbolt bench run --profile {} --dir {} --json bench-{}-{}.json",
        spec.profile,
        opts.dir.display(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    Ok(())
}

pub fn cmd_bench_clean(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
        println!("Removed benchmark directory: {}", dir.display());
    } else {
        println!(
            "Nothing to clean (directory does not exist): {}",
            dir.display()
        );
    }
    Ok(())
}

fn parse_durability_modes(raw: &str) -> Result<Vec<DurabilityMode>, Box<dyn std::error::Error>> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "safe" => Ok(vec![DurabilityMode::Safe]),
        "fast" => Ok(vec![DurabilityMode::Fast]),
        "both" => Ok(vec![DurabilityMode::Fast, DurabilityMode::Safe]),
        other => Err(format!(
            "Invalid --durability value '{other}' (expected safe, fast, or both)"
        )
        .into()),
    }
}

fn mode_key(mode: DurabilityMode) -> &'static str {
    match mode {
        DurabilityMode::Fast => "fast",
        DurabilityMode::Safe => "safe",
        DurabilityMode::Paranoid => "paranoid",
    }
}

pub async fn cmd_bench_run(opts: BenchRunOpts) -> Result<(), Box<dyn std::error::Error>> {
    let is_full = opts.profile.eq_ignore_ascii_case("full");
    let cooldown_secs = opts.cooldown_secs.unwrap_or(if is_full { 5 } else { 2 });
    let corpus_root = corpus_dir_for(&opts.dir, &opts.profile);
    let stages = opts.stages.as_deref();

    let needs_disk_corpus = ["b3", "b4", "b5", "b6", "b7"]
        .iter()
        .any(|s| stage_enabled(stages, s));
    if needs_disk_corpus && !corpus_root.join("corpus_manifest.json").exists() {
        return Err(format!(
            "Benchmark corpus not found at {}. Run `peerbolt bench prepare --profile {} --dir {}` first.",
            corpus_root.display(),
            opts.profile,
            opts.dir.display()
        )
        .into());
    }

    let modes = parse_durability_modes(&opts.durability)?;
    let run_scratch = opts.dir.join("run_tmp");
    if run_scratch.exists() {
        let _ = std::fs::remove_dir_all(&run_scratch);
    }
    std::fs::create_dir_all(&run_scratch)?;

    let cpu_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let label = opts
        .label
        .clone()
        .unwrap_or_else(|| format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH));
    let conn_label = if opts.connections == 0 {
        "peak (4) + adaptive (0)".to_string()
    } else {
        format!("fixed ({})", opts.connections.clamp(1, 16))
    };
    let evict_desc = if !opts.evict_cache {
        "disabled"
    } else if cfg!(target_os = "linux") {
        "POSIX_FADV_DONTNEED + sync()"
    } else if cfg!(target_os = "macos") {
        "F_NOCACHE + sync()"
    } else {
        "FlushFileBuffers + settle"
    };

    println!("============================================================");
    println!("  PeerBolt Isolated Cross-OS Benchmark Suite ({})", label);
    println!(
        "  OS: {}/{} | CPU Threads: {} | Profile: {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cpu_threads,
        opts.profile.to_uppercase()
    );
    println!(
        "  Durability: {} | Streams: {} | Cooldown: {}s | Isolation: {}",
        opts.durability, conn_label, cooldown_secs, evict_desc
    );
    if needs_disk_corpus {
        println!("  Corpus Dir: {}", corpus_root.display());
    }
    println!("============================================================");

    let mut metrics = serde_json::Map::new();

    // ------------------------------------------------------------------
    // B1: RAM / Memory-Only TCP Engine Ceiling (zero disk I/O)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b1") {
        let ram_mib: usize = if is_full { 512 } else { 128 };
        let warmup_mib: usize = if is_full { 64 } else { 32 };
        let link_secs: u64 = if is_full { 3 } else { 1 };
        println!();
        println!("[B1] RAM / Memory-Only Engine Ceiling (zero disk I/O, {ram_mib} MiB payload)...");

        let (link_bytes, link_elapsed) = run_b1_link_speed_test(link_secs, &run_scratch).await?;
        let link_mb_s = rate_mb_s(link_bytes, link_elapsed);
        println!(
            "  B1a Link Speed Test (1-stream raw Noise/TCP): {} ({:.2}s)",
            fmt_rate_pair(link_bytes, link_elapsed),
            link_elapsed
        );
        metrics.insert(
            "b1a_link_speed_mb_s".into(),
            serde_json::json!({
                "mb_s": (link_mb_s * 100.0).round() / 100.0,
                "elapsed_secs": (link_elapsed * 1000.0).round() / 1000.0,
                "bytes": link_bytes,
            }),
        );

        // Untimed warmup to ramp CPU frequency & TCP loopback buffers
        let warmup_buf: Arc<[u8]> = vec![0x5Au8; warmup_mib * 1024 * 1024].into();
        let _ = run_b1_ram_pipeline_once(warmup_buf, 4, &run_scratch).await?;

        let payload: Arc<[u8]> = vec![0xA5u8; ram_mib * 1024 * 1024].into();
        let payload_len = payload.len() as u64;
        let sweep: Vec<usize> = if opts.connections > 0 {
            vec![opts.connections.clamp(1, 16)]
        } else {
            vec![1, 2, 4, 8]
        };
        let mut peak_mb_s = 0.0f64;
        let mut peak_streams = 1usize;
        let mut sweep_map = serde_json::Map::new();
        for s in sweep {
            let elapsed = run_b1_ram_pipeline_once(Arc::clone(&payload), s, &run_scratch).await?;
            let mb_s = rate_mb_s(payload_len, elapsed);
            if mb_s > peak_mb_s {
                peak_mb_s = mb_s;
                peak_streams = s;
            }
            println!(
                "  B1b Full Pipeline RAM-to-RAM ({s} stream{}): {} ({:.2}s)",
                if s == 1 { "" } else { "s" },
                fmt_rate_pair(payload_len, elapsed),
                elapsed
            );
            sweep_map.insert(
                format!("c{s}"),
                serde_json::json!({
                    "mb_s": (mb_s * 100.0).round() / 100.0,
                    "mib_s": (rate_mib_s(payload_len, elapsed) * 100.0).round() / 100.0,
                    "elapsed_secs": (elapsed * 1000.0).round() / 1000.0,
                }),
            );
        }
        println!(
            "  B1b Peak RAM Ceiling: {:.2} MB/s (best at {peak_streams} stream{})",
            peak_mb_s,
            if peak_streams == 1 { "" } else { "s" }
        );
        metrics.insert(
            "b1b_ram_pipeline".into(),
            serde_json::json!({
                "peak_mb_s": (peak_mb_s * 100.0).round() / 100.0,
                "peak_streams": peak_streams,
                "payload_mib": ram_mib,
                "sweep": sweep_map,
            }),
        );
    }

    // ------------------------------------------------------------------
    // B2: Micro-benchmarks (CPU / BLAKE3 / Noise AEAD / Zstd)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b2") {
        println!();
        println!("[B2] Micro-benchmark (BLAKE3 + Noise AEAD + Adaptive Zstd)...");
        let m = bench_micro()?;
        println!(
            "  BLAKE3 Subtree Hashing Speed: {:.2} GB/s ({:.2} GiB/s) | Multi-Core ({cpu_threads}T): {:.2} GB/s",
            m.blake3_1t_gb_s,
            m.blake3_1t_gb_s * (1e9 / 1_073_741_824.0),
            m.blake3_mt_gb_s
        );
        println!(
            "  Noise RecordSession Crypto Speed (DefaultResolver vs RingResolver): {:.2} GB/s -> {:.2} GB/s (AES-256-GCM) | ChaCha20: {:.2} GB/s",
            m.noise_default_gb_s, m.noise_ring_aes_gb_s, m.noise_ring_chacha_gb_s
        );
        println!(
            "  Adaptive Zstd (32 MiB varied JSON logs): {:.2} MB/s compress | {:.2} MB/s decompress ({:.1}% wire size)",
            m.zstd_comp_mb_s,
            m.zstd_decomp_mb_s,
            m.zstd_ratio * 100.0
        );
        metrics.insert(
            "b2_micro".into(),
            serde_json::json!({
                "blake3_1t_gb_s": (m.blake3_1t_gb_s * 100.0).round() / 100.0,
                "blake3_mt_gb_s": (m.blake3_mt_gb_s * 100.0).round() / 100.0,
                "noise_default_gb_s": (m.noise_default_gb_s * 100.0).round() / 100.0,
                "noise_ring_aes_gb_s": (m.noise_ring_aes_gb_s * 100.0).round() / 100.0,
                "noise_ring_chacha_gb_s": (m.noise_ring_chacha_gb_s * 100.0).round() / 100.0,
                "zstd_comp_mb_s": (m.zstd_comp_mb_s * 100.0).round() / 100.0,
                "zstd_decomp_mb_s": (m.zstd_decomp_mb_s * 100.0).round() / 100.0,
                "zstd_wire_pct": (m.zstd_ratio * 1000.0).round() / 10.0,
            }),
        );
    }

    // ------------------------------------------------------------------
    // B3: Sustained Large-File Disk Transfer (strictly isolated passes)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b3") {
        let b3_path = corpus_root.join("b3_large").join("large_bench.dat");
        let large_bytes = std::fs::metadata(&b3_path)?.len();
        let disk_peak_conns = if opts.connections == 0 {
            4
        } else {
            opts.connections.clamp(1, 16)
        };
        println!();
        println!(
            "[B3] Large-File Transfer ({:.0} MiB / {:.2} GB, strictly isolated)...",
            large_bytes as f64 / 1_048_576.0,
            large_bytes as f64 / 1e9
        );

        let mut b3_map = serde_json::Map::new();
        for &mode in &modes {
            let label_mode = match mode {
                DurabilityMode::Fast => "Fast / OS-Buffered",
                DurabilityMode::Safe => "Safe 64MiB Group-Commit",
                DurabilityMode::Paranoid => "Paranoid",
            };
            isolation_barrier(
                opts.evict_cache,
                opts.drop_caches,
                cooldown_secs,
                Some(&b3_path),
                &format!("B3 {label_mode} (-c {disk_peak_conns}) pre-pass"),
            )
            .await;

            let dst = tempfile::tempdir_in(&run_scratch)?;
            let out = run_local_transfer_bench(
                vec![b3_path.clone()],
                dst.path().to_path_buf(),
                disk_peak_conns,
                mode,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv = dst.path().join("large_bench.dat");
            assert_eq!(std::fs::metadata(&recv)?.len(), large_bytes);
            if opts.evict_cache {
                evict_file_cache(&recv);
            }
            drop(dst);
            os_sync_buffers();

            let bneck = out.bottleneck.as_deref().unwrap_or("n/a");
            println!(
                "  End-to-End Large File Goodput ({label_mode}, -c {disk_peak_conns}): {} (elapsed: {:.2}s, bottleneck: {bneck})",
                fmt_rate_pair(large_bytes, out.elapsed_secs),
                out.elapsed_secs
            );
            b3_map.insert(
                format!("{}_c{disk_peak_conns}", mode_key(mode)),
                serde_json::json!({
                    "mb_s": (rate_mb_s(large_bytes, out.elapsed_secs) * 100.0).round() / 100.0,
                    "mib_s": (rate_mib_s(large_bytes, out.elapsed_secs) * 100.0).round() / 100.0,
                    "elapsed_secs": (out.elapsed_secs * 1000.0).round() / 1000.0,
                    "streams": disk_peak_conns,
                    "streams_peak": out.streams_peak,
                    "bottleneck": out.bottleneck,
                }),
            );
        }

        // When user asked for default dynamic scaling (-c 0) and Safe is enabled, also measure Adaptive (-c 0)
        if opts.connections == 0 && modes.contains(&DurabilityMode::Safe) {
            isolation_barrier(
                opts.evict_cache,
                opts.drop_caches,
                cooldown_secs,
                Some(&b3_path),
                "B3 Safe Adaptive (-c 0) pre-pass",
            )
            .await;

            let dst = tempfile::tempdir_in(&run_scratch)?;
            let out = run_local_transfer_bench(
                vec![b3_path.clone()],
                dst.path().to_path_buf(),
                0,
                DurabilityMode::Safe,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv = dst.path().join("large_bench.dat");
            assert_eq!(std::fs::metadata(&recv)?.len(), large_bytes);
            if opts.evict_cache {
                evict_file_cache(&recv);
            }
            drop(dst);
            os_sync_buffers();

            let bneck = out.bottleneck.as_deref().unwrap_or("n/a");
            let sp = out.streams_peak.unwrap_or(1);
            println!(
                "  End-to-End Large File Goodput (Safe Adaptive -c 0, peak {sp} streams): {} (elapsed: {:.2}s, bottleneck: {bneck})",
                fmt_rate_pair(large_bytes, out.elapsed_secs),
                out.elapsed_secs
            );
            b3_map.insert(
                "safe_adaptive".into(),
                serde_json::json!({
                    "mb_s": (rate_mb_s(large_bytes, out.elapsed_secs) * 100.0).round() / 100.0,
                    "mib_s": (rate_mib_s(large_bytes, out.elapsed_secs) * 100.0).round() / 100.0,
                    "elapsed_secs": (out.elapsed_secs * 1000.0).round() / 1000.0,
                    "streams_peak": out.streams_peak,
                    "bottleneck": out.bottleneck,
                }),
            );
        }
        metrics.insert("b3_large_file".into(), serde_json::Value::Object(b3_map));
    }

    // ------------------------------------------------------------------
    // B4: Small-File Pack Transfer (strictly isolated)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b4") {
        let b4_dir = corpus_root.join("b4_small");
        let (file_count, total_bytes) = count_files_and_bytes(&b4_dir);
        let b4_conns = if opts.connections == 0 {
            4
        } else {
            opts.connections.clamp(1, 16)
        };
        println!();
        println!(
            "[B4] Small-File Pack Transfer ({} files, {:.2} MB / {:.2} MiB)...",
            file_count,
            total_bytes as f64 / 1e6,
            total_bytes as f64 / 1_048_576.0
        );
        let mut b4_map = serde_json::Map::new();
        for &mode in &modes {
            let mode_label = match mode {
                DurabilityMode::Fast => "Fast",
                DurabilityMode::Safe => "Safe",
                DurabilityMode::Paranoid => "Paranoid",
            };
            isolation_barrier(
                opts.evict_cache,
                opts.drop_caches,
                cooldown_secs,
                Some(&b4_dir),
                &format!("B4 {mode_label} pre-pass"),
            )
            .await;

            let dst = tempfile::tempdir_in(&run_scratch)?;
            let out = run_local_transfer_bench(
                vec![b4_dir.clone()],
                dst.path().to_path_buf(),
                b4_conns,
                mode,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv_root = dst.path().join("b4_small");
            let stats = verify_directories_match(&b4_dir, &recv_root)?;
            if opts.evict_cache {
                evict_tree_cache(&recv_root);
            }
            drop(dst);
            os_sync_buffers();

            let files_sec = if out.elapsed_secs > 0.0 {
                stats.file_count as f64 / out.elapsed_secs
            } else {
                0.0
            };
            println!(
                "  End-to-End Small File Pack Goodput ({} files, {mode_label}): {}, {:.1} files/sec (elapsed: {:.2}s)",
                stats.file_count,
                fmt_rate_pair(stats.total_bytes, out.elapsed_secs),
                files_sec,
                out.elapsed_secs
            );
            b4_map.insert(
                mode_key(mode).into(),
                serde_json::json!({
                    "mb_s": (rate_mb_s(stats.total_bytes, out.elapsed_secs) * 100.0).round() / 100.0,
                    "files_per_sec": (files_sec * 10.0).round() / 10.0,
                    "file_count": stats.file_count,
                    "elapsed_secs": (out.elapsed_secs * 1000.0).round() / 1000.0,
                    "bottleneck": out.bottleneck,
                }),
            );
        }
        metrics.insert("b4_small_pack".into(), serde_json::Value::Object(b4_map));
    }

    // ------------------------------------------------------------------
    // B5: Mixed Dual-Lane Corpus (strictly isolated)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b5") {
        let b5_dir = corpus_root.join("b5_mixed");
        let (file_count, total_bytes) = count_files_and_bytes(&b5_dir);
        let b5_conns = if opts.connections == 0 {
            4
        } else {
            opts.connections.clamp(1, 16)
        };
        println!();
        println!(
            "[B5] Mixed Dual-Lane Corpus ({} files, {:.2} MB / {:.2} MiB)...",
            file_count,
            total_bytes as f64 / 1e6,
            total_bytes as f64 / 1_048_576.0
        );
        let mut b5_map = serde_json::Map::new();
        for &mode in &modes {
            let mode_label = match mode {
                DurabilityMode::Fast => "Fast",
                DurabilityMode::Safe => "Safe",
                DurabilityMode::Paranoid => "Paranoid",
            };
            isolation_barrier(
                opts.evict_cache,
                opts.drop_caches,
                cooldown_secs,
                Some(&b5_dir),
                &format!("B5 {mode_label} pre-pass"),
            )
            .await;

            let dst = tempfile::tempdir_in(&run_scratch)?;
            let out = run_local_transfer_bench(
                vec![b5_dir.clone()],
                dst.path().to_path_buf(),
                b5_conns,
                mode,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv_root = dst.path().join("b5_mixed");
            let stats = verify_directories_match(&b5_dir, &recv_root)?;
            if opts.evict_cache {
                evict_tree_cache(&recv_root);
            }
            drop(dst);
            os_sync_buffers();

            let files_sec = if out.elapsed_secs > 0.0 {
                stats.file_count as f64 / out.elapsed_secs
            } else {
                0.0
            };
            println!(
                "  Mixed Dual-Lane Goodput ({} files, {mode_label}): {}, {:.1} files/sec (elapsed: {:.2}s)",
                stats.file_count,
                fmt_rate_pair(stats.total_bytes, out.elapsed_secs),
                files_sec,
                out.elapsed_secs
            );
            b5_map.insert(
                mode_key(mode).into(),
                serde_json::json!({
                    "mb_s": (rate_mb_s(stats.total_bytes, out.elapsed_secs) * 100.0).round() / 100.0,
                    "files_per_sec": (files_sec * 10.0).round() / 10.0,
                    "file_count": stats.file_count,
                    "elapsed_secs": (out.elapsed_secs * 1000.0).round() / 1000.0,
                    "bottleneck": out.bottleneck,
                }),
            );
        }
        metrics.insert(
            "b5_mixed_dual_lane".into(),
            serde_json::Value::Object(b5_map),
        );
    }

    // ------------------------------------------------------------------
    // B6: Structured JSON E2E (B6a Auto-Bypass + B6b Zstd-Active Forced)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b6") {
        let b6_path = corpus_root.join("b6_zstd").join("telemetry_dump.json");
        let target_bytes = std::fs::metadata(&b6_path)?.len();
        let b6_conns = if opts.connections == 0 {
            4
        } else {
            opts.connections.clamp(1, 16)
        };
        let mode = *modes.last().unwrap_or(&DurabilityMode::Safe);
        println!();
        println!(
            "[B6] Structured JSON E2E Transfer ({:.0} MiB / {:.2} MB, {} mode)...",
            target_bytes as f64 / 1_048_576.0,
            target_bytes as f64 / 1e6,
            mode_key(mode)
        );

        // B6a: Engine auto-bypass on fast loopback
        isolation_barrier(
            opts.evict_cache,
            opts.drop_caches,
            cooldown_secs,
            Some(&b6_path),
            "B6a auto-bypass pre-pass",
        )
        .await;
        let dst_a = tempfile::tempdir_in(&run_scratch)?;
        let out_a = run_local_transfer_bench(
            vec![b6_path.clone()],
            dst_a.path().to_path_buf(),
            b6_conns,
            mode,
            10_000_000_000,
            &run_scratch,
        )
        .await?;
        let recv_a = dst_a.path().join("telemetry_dump.json");
        assert_eq!(std::fs::metadata(&recv_a)?.len(), target_bytes);
        if opts.evict_cache {
            evict_file_cache(&recv_a);
        }
        drop(dst_a);
        os_sync_buffers();
        let wire_a = out_a.wire_bytes.unwrap_or(target_bytes);
        let pct_a = (wire_a as f64 / target_bytes.max(1) as f64) * 100.0;
        println!(
            "  B6a Structured JSON (Auto-Bypass): {} | Wire: {:.2} MB ({:.1}%, elapsed: {:.2}s)",
            fmt_rate_pair(target_bytes, out_a.elapsed_secs),
            wire_a as f64 / 1e6,
            pct_a,
            out_a.elapsed_secs
        );

        // B6b: Zstd-active forced E2E (simulates Wi-Fi / 1 GbE <300 MB/s compression path)
        isolation_barrier(
            opts.evict_cache,
            opts.drop_caches,
            cooldown_secs,
            Some(&b6_path),
            "B6b Zstd-active pre-pass",
        )
        .await;
        let dst_b = tempfile::tempdir_in(&run_scratch)?;
        let (elapsed_b, wire_b) =
            run_b6_zstd_active_e2e(&b6_path, dst_b.path(), b6_conns, mode, &run_scratch).await?;
        let recv_b = dst_b.path().join("telemetry_dump.json");
        assert_eq!(std::fs::metadata(&recv_b)?.len(), target_bytes);
        if opts.evict_cache {
            evict_file_cache(&recv_b);
        }
        drop(dst_b);
        os_sync_buffers();
        let pct_b = (wire_b as f64 / target_bytes.max(1) as f64) * 100.0;
        println!(
            "  B6b Structured JSON (Zstd-Active E2E): {} | Wire: {:.2} MB ({:.1}%, elapsed: {:.2}s)",
            fmt_rate_pair(target_bytes, elapsed_b),
            wire_b as f64 / 1e6,
            pct_b,
            elapsed_b
        );

        metrics.insert(
            "b6_json_e2e".into(),
            serde_json::json!({
                "auto_bypass_mb_s": (rate_mb_s(target_bytes, out_a.elapsed_secs) * 100.0).round() / 100.0,
                "auto_bypass_wire_pct": (pct_a * 10.0).round() / 10.0,
                "zstd_active_mb_s": (rate_mb_s(target_bytes, elapsed_b) * 100.0).round() / 100.0,
                "zstd_active_wire_pct": (pct_b * 10.0).round() / 10.0,
                "zstd_active_elapsed_secs": (elapsed_b * 1000.0).round() / 1000.0,
            }),
        );
    }

    // ------------------------------------------------------------------
    // B7: Preallocated 50% Resume Handoff (Safe durability)
    // ------------------------------------------------------------------
    if stage_enabled(stages, "b7") {
        let b7_path = corpus_root.join("b7_resume").join("resume_bench.dat");
        if b7_path.exists() {
            let b7_conns = if opts.connections == 0 {
                4
            } else {
                opts.connections.clamp(1, 16)
            };
            println!();
            println!(
                "[B7] Preallocated 50% Resume Handoff (Safe mode, {:.0} MiB file, -c {b7_conns})...",
                std::fs::metadata(&b7_path)?.len() as f64 / 1_048_576.0
            );
            isolation_barrier(
                opts.evict_cache,
                opts.drop_caches,
                cooldown_secs,
                Some(&b7_path),
                "B7 pre-stage settle",
            )
            .await;

            let res = run_b7_resume_handoff(
                &b7_path,
                b7_conns,
                opts.evict_cache,
                opts.drop_caches,
                cooldown_secs,
                &run_scratch,
            )
            .await?;
            println!(
                "  Resume Effective Logical Goodput: {} | Remaining Wire Goodput: {} (resumed {:.0} MiB, elapsed: {:.2}s)",
                fmt_rate_pair(res.total_bytes, res.elapsed_secs),
                fmt_rate_pair(res.remaining_bytes, res.elapsed_secs),
                res.resumed_bytes as f64 / 1_048_576.0,
                res.elapsed_secs
            );
            metrics.insert(
                "b7_resume_handoff".into(),
                serde_json::json!({
                    "effective_mb_s": (rate_mb_s(res.total_bytes, res.elapsed_secs) * 100.0).round() / 100.0,
                    "remaining_wire_mb_s": (rate_mb_s(res.remaining_bytes, res.elapsed_secs) * 100.0).round() / 100.0,
                    "resumed_mib": (res.resumed_bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0,
                    "elapsed_secs": (res.elapsed_secs * 1000.0).round() / 1000.0,
                }),
            );
        } else {
            println!();
            println!(
                "[B7] Skipped (resume corpus file missing; re-run `peerbolt bench prepare --profile {}`)",
                opts.profile
            );
        }
    }

    let _ = std::fs::remove_dir_all(&run_scratch);

    if let Some(json_path) = opts.json_out {
        if let Some(parent) = json_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let report = serde_json::json!({
            "schema_version": 1,
            "label": label,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "cpu_threads": cpu_threads,
            "profile": opts.profile,
            "durability": opts.durability,
            "connections": opts.connections,
            "cooldown_secs": cooldown_secs,
            "evict_cache": opts.evict_cache,
            "drop_caches": opts.drop_caches,
            "timestamp_unix": ts,
            "metrics": metrics,
        });
        std::fs::write(&json_path, serde_json::to_string_pretty(&report)? + "\n")?;
        println!();
        println!("Saved JSON benchmark report: {}", json_path.display());
    }

    println!();
    println!("============================================================");
    println!("Benchmark completed successfully.");
    println!("============================================================");
    Ok(())
}

pub fn cmd_bench_compare(
    files: Vec<PathBuf>,
    markdown_out: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    if files.is_empty() {
        return Err("Provide at least one JSON report file to compare".into());
    }

    let mut reports: Vec<(String, serde_json::Value)> = Vec::with_capacity(files.len());
    for path in &files {
        let raw = std::fs::read_to_string(path)?;
        let val: serde_json::Value = serde_json::from_str(&raw)?;
        let label = val
            .get("label")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "unknown".into())
            });
        reports.push((label, val));
    }

    fn extract_str(v: &serde_json::Value, ptr: &str, suffix: &str) -> String {
        match v.pointer(ptr) {
            Some(serde_json::Value::Number(n)) => {
                if let Some(f) = n.as_f64() {
                    format!("{f:.2}{suffix}")
                } else {
                    format!("{n}{suffix}")
                }
            }
            Some(serde_json::Value::String(s)) => format!("{s}{suffix}"),
            _ => "—".to_string(),
        }
    }

    let b3_fast_key = reports
        .iter()
        .find_map(|(_, r)| {
            r.pointer("/metrics/b3_large_file")
                .and_then(|o| o.as_object())
                .and_then(|m| m.keys().find(|k| k.starts_with("fast_")).cloned())
        })
        .unwrap_or_else(|| "fast_c4".into());
    let b3_safe_key = reports
        .iter()
        .find_map(|(_, r)| {
            r.pointer("/metrics/b3_large_file")
                .and_then(|o| o.as_object())
                .and_then(|m| m.keys().find(|k| k.starts_with("safe_c")).cloned())
        })
        .unwrap_or_else(|| "safe_c4".into());

    let b3_fast_ptr = format!("/metrics/b3_large_file/{b3_fast_key}/mb_s");
    let b3_safe_ptr = format!("/metrics/b3_large_file/{b3_safe_key}/mb_s");

    let rows: Vec<(&str, String, &str)> = vec![
        ("OS / Arch", "/os".into(), ""),
        ("CPU Threads", "/cpu_threads".into(), ""),
        (
            "B1a Link Speed (RAM 1-stream)",
            "/metrics/b1a_link_speed_mb_s/mb_s".into(),
            " MB/s",
        ),
        (
            "B1b Full Pipeline RAM Ceiling",
            "/metrics/b1b_ram_pipeline/peak_mb_s".into(),
            " MB/s",
        ),
        (
            "B2 BLAKE3 (1-Thread)",
            "/metrics/b2_micro/blake3_1t_gb_s".into(),
            " GB/s",
        ),
        (
            "B2 BLAKE3 (Multi-Core)",
            "/metrics/b2_micro/blake3_mt_gb_s".into(),
            " GB/s",
        ),
        (
            "B2 Noise AES-256-GCM (Ring)",
            "/metrics/b2_micro/noise_ring_aes_gb_s".into(),
            " GB/s",
        ),
        (
            "B2 Noise ChaCha20 (Ring)",
            "/metrics/b2_micro/noise_ring_chacha_gb_s".into(),
            " GB/s",
        ),
        (
            "B2 Zstd Compress (L3)",
            "/metrics/b2_micro/zstd_comp_mb_s".into(),
            " MB/s",
        ),
        (
            "B2 Zstd Decompress",
            "/metrics/b2_micro/zstd_decomp_mb_s".into(),
            " MB/s",
        ),
        ("B3 Large Disk (Fast Peak)", b3_fast_ptr, " MB/s"),
        ("B3 Large Disk (Safe Peak)", b3_safe_ptr, " MB/s"),
        (
            "B3 Large Disk (Safe Adaptive)",
            "/metrics/b3_large_file/safe_adaptive/mb_s".into(),
            " MB/s",
        ),
        (
            "B4 Small Pack (Fast)",
            "/metrics/b4_small_pack/fast/files_per_sec".into(),
            " files/s",
        ),
        (
            "B4 Small Pack (Safe)",
            "/metrics/b4_small_pack/safe/files_per_sec".into(),
            " files/s",
        ),
        (
            "B5 Mixed Dual-Lane (Fast)",
            "/metrics/b5_mixed_dual_lane/fast/mb_s".into(),
            " MB/s",
        ),
        (
            "B5 Mixed Dual-Lane (Safe)",
            "/metrics/b5_mixed_dual_lane/safe/mb_s".into(),
            " MB/s",
        ),
        (
            "B6a JSON E2E (Auto-Bypass)",
            "/metrics/b6_json_e2e/auto_bypass_mb_s".into(),
            " MB/s",
        ),
        (
            "B6b JSON E2E (Zstd-Active)",
            "/metrics/b6_json_e2e/zstd_active_mb_s".into(),
            " MB/s",
        ),
        (
            "B6b JSON Wire Size",
            "/metrics/b6_json_e2e/zstd_active_wire_pct".into(),
            "%",
        ),
        (
            "B7 Resume 50% (Effective)",
            "/metrics/b7_resume_handoff/effective_mb_s".into(),
            " MB/s",
        ),
        (
            "B7 Resume 50% (Wire Tail)",
            "/metrics/b7_resume_handoff/remaining_wire_mb_s".into(),
            " MB/s",
        ),
    ];

    let mut md = String::new();
    md.push_str("| Benchmark Metric |");
    for (label, _) in &reports {
        md.push_str(&format!(" {label} |"));
    }
    md.push('\n');
    md.push_str("| :--- |");
    for _ in &reports {
        md.push_str(" ---: |");
    }
    md.push('\n');

    let mut seen_os_row: BTreeMap<String, String> = BTreeMap::new();
    for (label, rep) in &reports {
        let os = rep.get("os").and_then(|v| v.as_str()).unwrap_or("?");
        let arch = rep.get("arch").and_then(|v| v.as_str()).unwrap_or("?");
        seen_os_row.insert(label.clone(), format!("{os}/{arch}"));
    }

    for (name, ptr, suffix) in &rows {
        md.push_str(&format!("| **{name}** |"));
        for (label, rep) in &reports {
            let cell = if *name == "OS / Arch" {
                seen_os_row
                    .get(label)
                    .cloned()
                    .unwrap_or_else(|| "—".into())
            } else {
                extract_str(rep, ptr, suffix)
            };
            md.push_str(&format!(" {cell} |"));
        }
        md.push('\n');
    }

    print!("{md}");
    if let Some(out_path) = markdown_out {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(&out_path, md)?;
        println!("\nSaved Markdown comparison table: {}", out_path.display());
    }
    Ok(())
}

pub async fn cmd_bench_legacy(
    large_mb: u64,
    small_count: usize,
    connections: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    cmd_bench_prepare(BenchPrepareOpts {
        dir: temp.path().to_path_buf(),
        profile: "quick".to_string(),
        large_mb: Some(large_mb),
        small_count: Some(small_count),
        resume_mb: Some(16),
        force: true,
    })?;
    cmd_bench_run(BenchRunOpts {
        dir: temp.path().to_path_buf(),
        profile: "quick".to_string(),
        stages: Some("b2,b3,b4".to_string()),
        connections,
        durability: "both".to_string(),
        evict_cache: true,
        drop_caches: false,
        cooldown_secs: Some(0),
        json_out: None,
        label: None,
    })
    .await
}
