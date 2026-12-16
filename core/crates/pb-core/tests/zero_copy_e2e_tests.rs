// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use pb_core::events::SessionState;
use pb_core::{CollisionPolicy, DurabilityMode, EngineConfig, EngineEvent, PeerboltEngine};
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_storage::SourceInput;
use tempfile::tempdir;
use tokio::time::timeout;

#[tokio::test]
async fn test_e2e_mixed_path_rawfd_and_memory_sources_in_single_session() {
    let sender_dest = tempdir().unwrap();
    let src_dir = tempdir().unwrap();
    let dst_dir = tempdir().unwrap();

    // 1. Regular disk path source (pack lane)
    let disk_path = src_dir.path().join("disk_file.txt");
    let disk_bytes = b"from-disk-path-zero-copy".to_vec();
    std::fs::write(&disk_path, &disk_bytes).unwrap();

    // 2. Small in-memory source (pack lane — e.g. Quick Text / small screenshot)
    let mem_small_bytes: Vec<u8> = (0..(128 * 1024)).map(|i| (i % 251) as u8).collect();
    let mem_small_arc: Arc<[u8]> = Arc::from(mem_small_bytes.as_slice());

    // 3. Large in-memory source (2 MiB segmented lane — e.g. large clipboard PNG)
    let mem_large_bytes: Vec<u8> = (0..(2 * 1024 * 1024))
        .map(|i| ((i * 13) % 256) as u8)
        .collect();
    let mem_large_arc: Arc<[u8]> = Arc::from(mem_large_bytes.as_slice());

    // 4. Unix RawFd sources (both pack lane and segmented lane, simulating Android content:// FDs)
    #[cfg(unix)]
    let (fd_small_bytes, fd_small_input, fd_large_bytes, fd_large_input) = {
        let small_p = src_dir.path().join("detached_small.txt");
        let small_b = b"zero-copy-detached-fd-pack-lane".to_vec();
        std::fs::write(&small_p, &small_b).unwrap();
        let small_f = Arc::new(std::fs::File::open(&small_p).unwrap());

        let large_p = src_dir.path().join("detached_large.bin");
        let large_b: Vec<u8> = (0..(2 * 1024 * 1024))
            .map(|i| ((i * 7) % 256) as u8)
            .collect();
        std::fs::write(&large_p, &large_b).unwrap();
        let large_f = Arc::new(std::fs::File::open(&large_p).unwrap());

        (
            small_b,
            SourceInput::RawFd {
                file: small_f,
                name: "../opaque/whatsapp_note.txt".into(),
                size_hint: 31,
                mtime_ns: 0,
            },
            large_b,
            SourceInput::RawFd {
                file: large_f,
                name: "whatsapp_video.bin".into(),
                size_hint: 2 * 1024 * 1024,
                mtime_ns: 0,
            },
        )
    };

    let receiver_cfg = EngineConfig {
        display_name: "ZeroCopy Receiver".into(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_dir.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::Overwrite,
        num_data_connections: 2,
        durability: DurabilityMode::Safe,
    };
    let receiver = PeerboltEngine::start(receiver_cfg).await.unwrap();

    let sender_cfg = EngineConfig {
        display_name: "ZeroCopy Sender".into(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: sender_dest.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::Overwrite,
        num_data_connections: 2,
        durability: DurabilityMode::Safe,
    };
    let sender = PeerboltEngine::start(sender_cfg).await.unwrap();

    let mut rx_events = receiver.subscribe_events();
    let mut tx_events = sender.subscribe_events();

    let receiver_handle = receiver.clone();
    let rx_task = tokio::spawn(async move {
        let mut completed = false;
        while let Ok(ev) = timeout(Duration::from_secs(15), rx_events.recv()).await {
            match ev {
                Ok(EngineEvent::SasReady { session, .. }) => {
                    let _ = receiver_handle.confirm_sas(session, true);
                }
                Ok(EngineEvent::IncomingOffer { session, .. }) => {
                    let _ = receiver_handle.respond_to_offer(
                        session,
                        true,
                        None,
                        CollisionPolicy::Overwrite,
                    );
                }
                Ok(EngineEvent::SessionCompleted { .. }) => {
                    completed = true;
                    break;
                }
                Ok(EngineEvent::SessionStateChanged {
                    state: SessionState::Failed,
                    detail,
                    ..
                }) => {
                    panic!("Receiver failed: {detail:?}");
                }
                _ => {}
            }
        }
        assert!(
            completed,
            "Receiver did not complete mixed zero-copy session"
        );
    });

    let sender_handle = sender.clone();
    let tx_task = tokio::spawn(async move {
        let mut completed = false;
        while let Ok(ev) = timeout(Duration::from_secs(15), tx_events.recv()).await {
            match ev {
                Ok(EngineEvent::SasReady { session, .. }) => {
                    let _ = sender_handle.confirm_sas(session, true);
                }
                Ok(EngineEvent::SessionCompleted { .. }) => {
                    completed = true;
                    break;
                }
                Ok(EngineEvent::SessionStateChanged {
                    state: SessionState::Failed,
                    detail,
                    ..
                }) => {
                    panic!("Sender failed: {detail:?}");
                }
                _ => {}
            }
        }
        assert!(completed, "Sender did not complete mixed zero-copy session");
    });

    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut inputs = vec![
        SourceInput::Path(disk_path),
        SourceInput::Memory {
            name: "clipboard_shot.png".into(),
            data: mem_small_arc,
            mtime_ns: 0,
        },
        SourceInput::Memory {
            name: "large_clipboard.png".into(),
            data: mem_large_arc,
            mtime_ns: 0,
        },
    ];
    #[cfg(unix)]
    {
        inputs.push(fd_small_input);
        inputs.push(fd_large_input);
    }

    let candidates = vec![CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), receiver.local_port()),
        link_class: LinkClass::WiredEthernet1G,
        est_bps: 125_000_000,
    }];

    sender.send_inputs(candidates, inputs, None).await.unwrap();

    rx_task.await.unwrap();
    tx_task.await.unwrap();

    // Verify exact byte-for-byte parity on receiver disk
    assert_eq!(
        std::fs::read(dst_dir.path().join("disk_file.txt")).unwrap(),
        disk_bytes
    );
    assert_eq!(
        std::fs::read(dst_dir.path().join("clipboard_shot.png")).unwrap(),
        mem_small_bytes
    );
    assert_eq!(
        std::fs::read(dst_dir.path().join("large_clipboard.png")).unwrap(),
        mem_large_bytes
    );
    #[cfg(unix)]
    {
        assert_eq!(
            std::fs::read(dst_dir.path().join("whatsapp_note.txt")).unwrap(),
            fd_small_bytes
        );
        assert_eq!(
            std::fs::read(dst_dir.path().join("whatsapp_video.bin")).unwrap(),
            fd_large_bytes
        );
    }

    sender.shutdown_and_wait().await;
    receiver.shutdown_and_wait().await;
}
