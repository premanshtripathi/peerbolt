//! Work-queue scheduler, reorder window enforcement, and adaptive parallelism controller.
//!
//! Defined in `docs/PLAN_V2.md` (§6.9, §6.10, §6.12, §7.3, §7.5, Appendix B.7).

use ss_proto::limits::SEGMENT_LEN;
use ss_proto::messages::{Entry, EntryDisposition, EntryKind, Lane, ManifestAckPayload, PackDesc};
use ss_proto::WireErrorCode;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};

use crate::error::TransferError;

/// Schedulable atomic work unit (§6.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkUnit {
    /// 8 MiB segment for files >= 1 MiB.
    Segment {
        /// Manifest entry identifier.
        file_id: u32,
        /// 0-indexed segment sequence number within the file.
        seg_index: u32,
        /// Byte offset in the source file.
        offset: u64,
        /// Exact byte length of this segment.
        len: u32,
        /// Whether this is the final segment of the file.
        is_last_segment: bool,
        /// Total segment count for this file.
        total_segments: u32,
    },
    /// Small-file pack unit (< 1 MiB concatenated member files).
    Pack {
        /// Identifier of the pack.
        pack_id: u32,
        /// Total aggregated byte length across all members.
        total_bytes: u64,
        /// Ordered list of member entry IDs.
        members: Vec<u32>,
    },
}

/// Unique lookup key identifying a work unit for tracking and retries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WorkUnitKey {
    /// Segment key (file_id, seg_index).
    Segment {
        /// File entry ID.
        file_id: u32,
        /// Segment index.
        seg_index: u32,
    },
    /// Pack key (pack_id).
    Pack {
        /// Pack ID.
        pack_id: u32,
    },
}

impl WorkUnit {
    /// Returns the unique key for this work unit.
    #[must_use]
    pub fn key(&self) -> WorkUnitKey {
        match self {
            Self::Segment {
                file_id, seg_index, ..
            } => WorkUnitKey::Segment {
                file_id: *file_id,
                seg_index: *seg_index,
            },
            Self::Pack { pack_id, .. } => WorkUnitKey::Pack { pack_id: *pack_id },
        }
    }

    /// Returns the byte length of this unit.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        match self {
            Self::Segment { len, .. } => *len as u64,
            Self::Pack { total_bytes, .. } => *total_bytes,
        }
    }
}

struct WorkQueueInner {
    pending: VecDeque<(u64, WorkUnit)>,
    in_flight_by_conn: HashMap<usize, HashSet<WorkUnitKey>>,
    in_flight_units: HashMap<WorkUnitKey, (u64, WorkUnit, usize)>,
    completed: HashSet<WorkUnitKey>,
    retry_counts: HashMap<WorkUnitKey, u32>,
    next_seq: u64,
    oldest_uncompleted_seq: u64,
    active_connections: usize,
    manifest_finished: bool,
}

impl WorkQueueInner {
    fn update_oldest_uncompleted(&mut self) {
        let mut min_seq = self.next_seq;

        if let Some((seq, _)) = self.pending.front() {
            min_seq = min_seq.min(*seq);
        }

        for (seq, _, _) in self.in_flight_units.values() {
            min_seq = min_seq.min(*seq);
        }

        self.oldest_uncompleted_seq = min_seq;
    }
}

/// Thread-safe shared work queue with reorder window enforcement (§6.9, §7.5).
#[derive(Clone)]
pub struct WorkQueue {
    inner: Arc<Mutex<WorkQueueInner>>,
    notify: Arc<Notify>,
}

impl WorkQueue {
    /// Creates a new empty `WorkQueue`.
    #[must_use]
    pub fn new(active_connections: usize) -> Self {
        let inner = WorkQueueInner {
            pending: VecDeque::new(),
            in_flight_by_conn: HashMap::new(),
            in_flight_units: HashMap::new(),
            completed: HashSet::new(),
            retry_counts: HashMap::new(),
            next_seq: 0,
            oldest_uncompleted_seq: 0,
            active_connections: active_connections.max(1),
            manifest_finished: false,
        };

        Self {
            inner: Arc::new(Mutex::new(inner)),
            notify: Arc::new(Notify::new()),
        }
    }

    /// Updates the active connection count used to calculate the reorder window.
    pub async fn set_active_connections(&self, count: usize) {
        let mut inner = self.inner.lock().await;
        inner.active_connections = count.max(1);
        self.notify.notify_waiters();
    }

    /// Signals that all manifest pages have been processed and no further units will be added.
    pub async fn mark_manifest_finished(&self) {
        let mut inner = self.inner.lock().await;
        inner.manifest_finished = true;
        self.notify.notify_waiters();
    }

    /// Enqueues work units for a manifest page according to receiver `dispositions`.
    pub async fn enqueue_page(
        &self,
        entries: &[Entry],
        packs: &[PackDesc],
        ack: &ManifestAckPayload,
    ) {
        let mut disp_map = HashMap::new();
        for disp in &ack.dispositions {
            disp_map.insert(disp.entry_id, &disp.disposition);
        }

        let mut units_to_add = Vec::new();

        // 1. Process segmented file entries
        for entry in entries {
            if entry.kind != EntryKind::File || entry.lane != Lane::Segmented {
                continue;
            }

            let disposition = match disp_map.get(&entry.id) {
                Some(d) => *d,
                None => continue,
            };

            let total_segments = if entry.size == 0 {
                0
            } else {
                entry.size.div_ceil(SEGMENT_LEN) as u32
            };

            match disposition {
                EntryDisposition::New => {
                    for seg_idx in 0..total_segments {
                        let offset = (seg_idx as u64).saturating_mul(SEGMENT_LEN);
                        let len =
                            std::cmp::min(SEGMENT_LEN, entry.size.saturating_sub(offset)) as u32;
                        let is_last = seg_idx + 1 == total_segments;

                        units_to_add.push(WorkUnit::Segment {
                            file_id: entry.id,
                            seg_index: seg_idx,
                            offset,
                            len,
                            is_last_segment: is_last,
                            total_segments,
                        });
                    }
                }
                EntryDisposition::Resume { bitmap } => {
                    for seg_idx in 0..total_segments {
                        if !ss_storage::is_segment_complete(bitmap, seg_idx) {
                            let offset = (seg_idx as u64).saturating_mul(SEGMENT_LEN);
                            let len = std::cmp::min(SEGMENT_LEN, entry.size.saturating_sub(offset))
                                as u32;
                            let is_last = seg_idx + 1 == total_segments;

                            units_to_add.push(WorkUnit::Segment {
                                file_id: entry.id,
                                seg_index: seg_idx,
                                offset,
                                len,
                                is_last_segment: is_last,
                                total_segments,
                            });
                        }
                    }
                }
                EntryDisposition::Skip(_) | EntryDisposition::Reject(_) => {}
            }
        }

        // 2. Process pack descriptors, retaining only active (New/Resume) members so
        // sender file completion counters match the receiver's written_members count.
        for pack in packs {
            let active_members: Vec<u32> = pack
                .members
                .iter()
                .copied()
                .filter(|member_id| {
                    matches!(
                        disp_map.get(member_id),
                        Some(EntryDisposition::New | EntryDisposition::Resume { .. })
                    )
                })
                .collect();

            if !active_members.is_empty() {
                units_to_add.push(WorkUnit::Pack {
                    pack_id: pack.pack_id,
                    total_bytes: pack.total_bytes,
                    members: active_members,
                });
            }
        }

        let mut inner = self.inner.lock().await;
        for unit in units_to_add {
            let seq = inner.next_seq;
            inner.next_seq += 1;
            inner.pending.push_back((seq, unit));
        }
        inner.update_oldest_uncompleted();
        self.notify.notify_waiters();
    }

    /// Attempts to pull the next eligible work unit without waiting.
    /// Returns None if no eligible unit is currently pending or allowed by the reorder window.
    pub async fn try_next_unit(&self, conn_id: usize) -> Option<WorkUnit> {
        let mut inner = self.inner.lock().await;

        if inner.pending.is_empty() {
            return None;
        }

        let eligible = if let Some((seq, _)) = inner.pending.front() {
            let max_window = (4 * inner.active_connections) as u64;
            let window_limit = inner.oldest_uncompleted_seq.saturating_add(max_window);
            *seq <= window_limit
        } else {
            false
        };

        if eligible {
            let (seq, unit) = inner.pending.pop_front().unwrap();
            let key = unit.key();
            inner
                .in_flight_by_conn
                .entry(conn_id)
                .or_default()
                .insert(key);
            inner
                .in_flight_units
                .insert(key, (seq, unit.clone(), conn_id));
            inner.update_oldest_uncompleted();
            Some(unit)
        } else {
            None
        }
    }

    /// Pulls the next eligible work unit for connection `conn_id`.
    ///
    /// Honors the **Reorder Window (§6.9)**: a connection cannot pull a unit whose sequence
    /// number is more than `4 * active_connections` ahead of the oldest uncompleted unit.
    ///
    /// # Errors
    /// Returns `TransferError::ChannelClosed` if queue was aborted.
    pub async fn next_unit(&self, conn_id: usize) -> Result<Option<WorkUnit>, TransferError> {
        loop {
            let notified = self.notify.notified();
            {
                let mut inner = self.inner.lock().await;

                if inner.pending.is_empty()
                    && inner.in_flight_units.is_empty()
                    && inner.manifest_finished
                {
                    return Ok(None);
                }

                let eligible = if let Some((seq, _)) = inner.pending.front() {
                    let max_window = (4 * inner.active_connections) as u64;
                    let window_limit = inner.oldest_uncompleted_seq.saturating_add(max_window);
                    *seq <= window_limit
                } else {
                    false
                };

                if eligible {
                    let (seq, unit) = inner.pending.pop_front().unwrap();
                    let key = unit.key();
                    inner
                        .in_flight_by_conn
                        .entry(conn_id)
                        .or_default()
                        .insert(key);
                    inner
                        .in_flight_units
                        .insert(key, (seq, unit.clone(), conn_id));
                    inner.update_oldest_uncompleted();
                    return Ok(Some(unit));
                }
            }

            notified.await;
        }
    }

    /// Marks a work unit as completed and durable.
    pub async fn mark_completed(&self, key: &WorkUnitKey) {
        let mut inner = self.inner.lock().await;
        if let Some((_, _, conn_id)) = inner.in_flight_units.remove(key) {
            if let Some(set) = inner.in_flight_by_conn.get_mut(&conn_id) {
                set.remove(key);
            }
        }
        inner.completed.insert(*key);
        inner.update_oldest_uncompleted();
        self.notify.notify_waiters();
    }

    /// Re-queues all in-flight units assigned to `conn_id` when the connection drops (§6.12).
    pub async fn requeue_in_flight(&self, conn_id: usize) {
        let mut inner = self.inner.lock().await;
        if let Some(keys) = inner.in_flight_by_conn.remove(&conn_id) {
            let mut to_requeue = Vec::new();
            for key in keys {
                if let Some((seq, unit, _)) = inner.in_flight_units.remove(&key) {
                    to_requeue.push((seq, unit));
                }
            }
            // Sort by seq to preserve order
            to_requeue.sort_by_key(|(seq, _)| *seq);

            // Re-insert at the appropriate sequence position
            for item in to_requeue.into_iter().rev() {
                inner.pending.push_front(item);
            }
            inner.update_oldest_uncompleted();
            self.notify.notify_waiters();
        }
    }

    /// Re-queues a failed unit on receiving `SEGMENT_NACK` (§6.10), up to 3 times.
    ///
    /// # Errors
    /// Returns `Err(WireErrorCode::HashMismatch)` if the unit fails more than 3 times.
    pub async fn requeue_unit_on_nack(&self, key: &WorkUnitKey) -> Result<(), WireErrorCode> {
        let mut inner = self.inner.lock().await;

        let retries = inner.retry_counts.entry(*key).or_insert(0);
        *retries += 1;
        if *retries > 3 {
            return Err(WireErrorCode::HashMismatch);
        }

        if let Some((seq, unit, conn_id)) = inner.in_flight_units.remove(key) {
            if let Some(set) = inner.in_flight_by_conn.get_mut(&conn_id) {
                set.remove(key);
            }
            inner.pending.push_front((seq, unit));
            inner.update_oldest_uncompleted();
            self.notify.notify_waiters();
        }

        Ok(())
    }

    /// Returns true if all queued and in-flight work has completed.
    pub async fn is_done(&self) -> bool {
        let inner = self.inner.lock().await;
        inner.pending.is_empty() && inner.in_flight_units.is_empty() && inner.manifest_finished
    }
}

/// Link classification rank per `docs/PLAN_V2.md` §4.5 & §7.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LinkClass {
    /// Thunderbolt 3/4 or USB4 >= 20 Gbps (Rank 1).
    ThunderboltOrUsb4 = 1,
    /// 2.5 Gbps, 5 Gbps, or 10 Gbps wired Ethernet (Rank 2).
    WiredEthernet2_5GPlus = 2,
    /// 1 Gbps wired Ethernet (Rank 3).
    WiredEthernet1G = 3,
    /// USB tethering / USB 3.x RNDIS/NCM (Rank 4).
    UsbTether = 4,
    /// Wi-Fi Direct, Aware, or Apple AWDL (Rank 5).
    WifiDirectOrP2p = 5,
    /// 5 GHz or 6 GHz Wi-Fi infrastructure (Rank 6).
    Wifi5or6GHz = 6,
    /// 2.4 GHz Wi-Fi or 100 Mbps Fast Ethernet (Rank 7).
    Wifi2_4GHzOrFastEthernet = 7,
}

impl LinkClass {
    /// Initial connection count recommended for this link class (§7.3).
    #[must_use]
    pub const fn initial_connections(&self) -> u8 {
        match self {
            Self::ThunderboltOrUsb4 => 4,
            Self::WiredEthernet2_5GPlus => 3,
            Self::WiredEthernet1G => 2,
            Self::UsbTether => 2,
            Self::WifiDirectOrP2p => 2,
            Self::Wifi5or6GHz => 2,
            Self::Wifi2_4GHzOrFastEthernet => 1,
        }
    }

    /// Hard maximum parallel connection cap (§7.3).
    #[must_use]
    pub const fn max_connections(&self) -> u8 {
        match self {
            Self::ThunderboltOrUsb4 => 8,
            Self::WiredEthernet2_5GPlus => 6,
            Self::WiredEthernet1G => 4,
            Self::UsbTether => 3,
            Self::WifiDirectOrP2p => 2,
            Self::Wifi5or6GHz => 3,
            Self::Wifi2_4GHzOrFastEthernet => 2,
        }
    }
}

/// Recommended action from the adaptive parallelism controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParallelismAction {
    /// Maintain current connection count.
    Hold,
    /// Add one parallel connection.
    Increase,
    /// Drop one parallel connection and hold.
    Decrease,
}

/// Dynamic parallelism controller (§7.3).
///
/// Evaluates aggregate goodput every 2 seconds. Adds a connection if goodput increased
/// by `>= 8%`, RTT did not inflate by `> 30%`, and CPU is below 85%.
/// Drops a connection and holds for 10 seconds if goodput dropped by `> 10%`.
pub struct AdaptiveParallelismController {
    min_conns: u8,
    max_conns: u8,
    current_conns: u8,
    eval_interval: tokio::time::Duration,
    hold_duration: tokio::time::Duration,
    last_eval: tokio::time::Instant,
    last_goodput_bps: u64,
    last_rtt_ms: u32,
    added_at_last_step: bool,
    hold_until: Option<tokio::time::Instant>,
}

impl AdaptiveParallelismController {
    /// Creates an adaptive parallelism controller for `link_class`.
    #[must_use]
    pub fn new(link_class: LinkClass) -> Self {
        Self::new_with_bounds(
            link_class,
            link_class.initial_connections(),
            link_class.max_connections(),
        )
    }

    /// Creates an adaptive parallelism controller with explicit initial and maximum connection bounds.
    #[must_use]
    pub fn new_with_bounds(link_class: LinkClass, initial_conns: u8, max_conns: u8) -> Self {
        let initial = initial_conns.clamp(1, 16);
        let max_cap = max_conns.clamp(initial, 16);
        let min_floor = link_class.initial_connections().min(initial).clamp(1, 2);
        Self {
            min_conns: min_floor,
            max_conns: max_cap,
            current_conns: initial,
            eval_interval: tokio::time::Duration::from_secs(2),
            hold_duration: tokio::time::Duration::from_secs(10),
            last_eval: tokio::time::Instant::now(),
            last_goodput_bps: 0,
            last_rtt_ms: 0,
            added_at_last_step: false,
            hold_until: None,
        }
    }

    /// Overrides the evaluation interval and backoff hold window (primarily for deterministic tests).
    #[must_use]
    pub fn with_intervals(
        mut self,
        eval_interval: tokio::time::Duration,
        hold_duration: tokio::time::Duration,
    ) -> Self {
        self.eval_interval = eval_interval;
        self.hold_duration = hold_duration;
        self
    }

    /// Current target connection count.
    #[must_use]
    pub fn current_connections(&self) -> u8 {
        self.current_conns
    }

    /// Maximum connection cap configured for this controller.
    #[must_use]
    pub fn max_connections(&self) -> u8 {
        self.max_conns
    }

    /// Reverts a failed `Increase` attempt (e.g., when dialing an auxiliary stream fails)
    /// and enters the backoff hold window so dialing does not spin.
    pub fn revert_increase(&mut self, now: tokio::time::Instant) {
        if self.added_at_last_step && self.current_conns > self.min_conns {
            self.current_conns = self.current_conns.saturating_sub(1);
        }
        self.added_at_last_step = false;
        self.hold_until = Some(now + self.hold_duration);
    }

    /// Evaluates transfer telemetry and decides parallelism adjustments.
    pub fn evaluate(
        &mut self,
        now: tokio::time::Instant,
        current_goodput_bps: u64,
        current_rtt_ms: u32,
        cpu_percent: f32,
    ) -> ParallelismAction {
        if let Some(hold) = self.hold_until {
            if now < hold {
                return ParallelismAction::Hold;
            }
            self.hold_until = None;
        }

        if now.duration_since(self.last_eval) < self.eval_interval {
            return ParallelismAction::Hold;
        }

        // Do not make scale decisions before any confirmed bytes have arrived.
        if current_goodput_bps == 0 {
            return ParallelismAction::Hold;
        }

        self.last_eval = now;

        // If goodput fell by > 10% after an addition: remove connection and hold for 10 s
        if self.added_at_last_step
            && self.last_goodput_bps > 0
            && (current_goodput_bps as f64) < (self.last_goodput_bps as f64 * 0.90)
        {
            self.added_at_last_step = false;
            self.hold_until = Some(now + self.hold_duration);
            self.last_goodput_bps = current_goodput_bps;
            self.last_rtt_ms = current_rtt_ms;
            if self.current_conns > self.min_conns {
                self.current_conns = self.current_conns.saturating_sub(1);
                return ParallelismAction::Decrease;
            }
            return ParallelismAction::Hold;
        }

        // Add if goodput increased >= 8%, RTT not inflated > 30%, CPU < 85%
        let can_add = self.current_conns < self.max_conns
            && cpu_percent < 85.0
            && (self.last_goodput_bps == 0
                || ((current_goodput_bps as f64 >= self.last_goodput_bps as f64 * 1.08)
                    && (self.last_rtt_ms == 0
                        || (current_rtt_ms as f64 <= self.last_rtt_ms as f64 * 1.30))));

        self.last_goodput_bps = current_goodput_bps;
        self.last_rtt_ms = current_rtt_ms;

        if can_add {
            self.current_conns += 1;
            self.added_at_last_step = true;
            ParallelismAction::Increase
        } else {
            self.added_at_last_step = false;
            ParallelismAction::Hold
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_proto::messages::PerEntryDisposition;

    #[tokio::test]
    async fn test_work_queue_enqueues_and_pulls_units() {
        let q = WorkQueue::new(2);

        let entries = vec![Entry {
            id: 1,
            kind: EntryKind::File,
            path: "bigfile.dat".into(),
            size: 20 * 1024 * 1024, // 3 segments: 8 MiB + 8 MiB + 4 MiB
            mtime_ns: 1234,
            mode_flags: 0,
            lane: Lane::Segmented,
        }];

        let ack = ManifestAckPayload {
            page_no: 0,
            dispositions: vec![PerEntryDisposition {
                entry_id: 1,
                disposition: EntryDisposition::New,
            }],
        };

        q.enqueue_page(&entries, &[], &ack).await;
        q.mark_manifest_finished().await;

        let u0 = q.next_unit(0).await.unwrap().unwrap();
        assert!(matches!(u0, WorkUnit::Segment { seg_index: 0, .. }));

        let u1 = q.next_unit(1).await.unwrap().unwrap();
        assert!(matches!(u1, WorkUnit::Segment { seg_index: 1, .. }));

        let u2 = q.next_unit(0).await.unwrap().unwrap();
        assert!(matches!(u2, WorkUnit::Segment { seg_index: 2, .. }));

        q.mark_completed(&u0.key()).await;
        q.mark_completed(&u1.key()).await;
        q.mark_completed(&u2.key()).await;

        assert!(q.is_done().await);
    }

    #[tokio::test]
    async fn test_work_queue_resume_bitmap() {
        let q = WorkQueue::new(2);

        let entries = vec![Entry {
            id: 1,
            kind: EntryKind::File,
            path: "resume.dat".into(),
            size: 20 * 1024 * 1024, // 3 segments (0, 1, 2)
            mtime_ns: 1234,
            mode_flags: 0,
            lane: Lane::Segmented,
        }];

        // Segments 0 and 1 completed in bitmap: 0b0000_0011 = 3
        let ack = ManifestAckPayload {
            page_no: 0,
            dispositions: vec![PerEntryDisposition {
                entry_id: 1,
                disposition: EntryDisposition::Resume {
                    bitmap: vec![0b0000_0011],
                },
            }],
        };

        q.enqueue_page(&entries, &[], &ack).await;
        q.mark_manifest_finished().await;

        // Only segment 2 should be queued
        let u2 = q.next_unit(0).await.unwrap().unwrap();
        assert!(matches!(u2, WorkUnit::Segment { seg_index: 2, .. }));

        q.mark_completed(&u2.key()).await;
        assert!(q.is_done().await);
    }

    #[tokio::test]
    async fn test_work_queue_requeue_on_nack_max_retries() {
        let q = WorkQueue::new(2);

        let entries = vec![Entry {
            id: 1,
            kind: EntryKind::File,
            path: "file.dat".into(),
            size: 8 * 1024 * 1024,
            mtime_ns: 1234,
            mode_flags: 0,
            lane: Lane::Segmented,
        }];

        let ack = ManifestAckPayload {
            page_no: 0,
            dispositions: vec![PerEntryDisposition {
                entry_id: 1,
                disposition: EntryDisposition::New,
            }],
        };

        q.enqueue_page(&entries, &[], &ack).await;

        let u0 = q.next_unit(0).await.unwrap().unwrap();
        let key = u0.key();

        // 3 retries succeed
        assert!(q.requeue_unit_on_nack(&key).await.is_ok());
        let _ = q.next_unit(0).await.unwrap().unwrap();

        assert!(q.requeue_unit_on_nack(&key).await.is_ok());
        let _ = q.next_unit(0).await.unwrap().unwrap();

        assert!(q.requeue_unit_on_nack(&key).await.is_ok());
        let _ = q.next_unit(0).await.unwrap().unwrap();

        // 4th retry fails with HashMismatch
        let err = q.requeue_unit_on_nack(&key).await.unwrap_err();
        assert_eq!(err, WireErrorCode::HashMismatch);
    }

    #[test]
    fn test_adaptive_parallelism_controller() {
        let mut ctrl = AdaptiveParallelismController::new(LinkClass::WiredEthernet1G);
        assert_eq!(ctrl.current_connections(), 2);
        assert_eq!(ctrl.max_connections(), 4);

        let t0 = tokio::time::Instant::now();
        // Immediate eval holds (too fast)
        assert_eq!(
            ctrl.evaluate(t0, 500_000_000, 1, 30.0),
            ParallelismAction::Hold
        );

        // After 2s: initial goodput recorded, increases to 3
        let t1 = t0 + tokio::time::Duration::from_millis(2100);
        assert_eq!(
            ctrl.evaluate(t1, 500_000_000, 1, 30.0),
            ParallelismAction::Increase
        );
        assert_eq!(ctrl.current_connections(), 3);

        // After another 2s: goodput increased by 15% (575 MB/s) -> increases to 4 (cap)
        let t2 = t1 + tokio::time::Duration::from_millis(2100);
        assert_eq!(
            ctrl.evaluate(t2, 575_000_000, 1, 30.0),
            ParallelismAction::Increase
        );
        assert_eq!(ctrl.current_connections(), 4);

        // After another 2s: goodput dropped to 400 MB/s (> 10% fall after addition) -> decreases to 3
        let t3 = t2 + tokio::time::Duration::from_millis(2100);
        assert_eq!(
            ctrl.evaluate(t3, 400_000_000, 1, 30.0),
            ParallelismAction::Decrease
        );
        assert_eq!(ctrl.current_connections(), 3);
    }

    #[tokio::test]
    async fn test_work_queue_pack_excludes_skipped_and_rejected_members() {
        let q = WorkQueue::new(1);
        let packs = vec![
            PackDesc {
                pack_id: 10,
                total_bytes: 300,
                members: vec![1, 2, 3, 4],
            },
            PackDesc {
                pack_id: 11,
                total_bytes: 100,
                members: vec![5],
            },
        ];
        let ack = ManifestAckPayload {
            page_no: 0,
            dispositions: vec![
                PerEntryDisposition {
                    entry_id: 1,
                    disposition: EntryDisposition::New,
                },
                PerEntryDisposition {
                    entry_id: 2,
                    disposition: EntryDisposition::Skip(ss_proto::messages::SkipReason::Identical),
                },
                PerEntryDisposition {
                    entry_id: 3,
                    disposition: EntryDisposition::Reject(WireErrorCode::Unsupported),
                },
                PerEntryDisposition {
                    entry_id: 4,
                    disposition: EntryDisposition::Resume { bitmap: vec![0] },
                },
                PerEntryDisposition {
                    entry_id: 5,
                    disposition: EntryDisposition::Skip(ss_proto::messages::SkipReason::Identical),
                },
            ],
        };

        q.enqueue_page(&[], &packs, &ack).await;
        q.mark_manifest_finished().await;

        match q.next_unit(0).await.unwrap() {
            Some(WorkUnit::Pack {
                pack_id, members, ..
            }) => {
                assert_eq!(pack_id, 10);
                assert_eq!(members, vec![1, 4]);
            }
            other => panic!("Expected Pack 10 with active members [1, 4], got {other:?}"),
        }
        q.mark_completed(&WorkUnitKey::Pack { pack_id: 10 }).await;
        assert!(q.next_unit(0).await.unwrap().is_none());
    }

    #[test]
    fn test_adaptive_parallelism_2_4ghz_bounds_and_zero_goodput_hold() {
        let mut ctrl = AdaptiveParallelismController::new(LinkClass::Wifi2_4GHzOrFastEthernet);
        assert_eq!(ctrl.current_connections(), 1);
        assert_eq!(ctrl.max_connections(), 2);

        let t0 = tokio::time::Instant::now();
        let t1 = t0 + tokio::time::Duration::from_millis(2100);
        // Zero goodput must hold (wait for first UnitCommit)
        assert_eq!(ctrl.evaluate(t1, 0, 8, 20.0), ParallelismAction::Hold);
        assert_eq!(ctrl.current_connections(), 1);

        // First confirmed goodput -> probes 2nd stream
        let t2 = t1 + tokio::time::Duration::from_millis(2100);
        assert_eq!(
            ctrl.evaluate(t2, 30_000_000, 8, 20.0),
            ParallelismAction::Increase
        );
        assert_eq!(ctrl.current_connections(), 2);

        // >10% goodput regression after adding stream 2 -> backs off to 1 and holds 10s
        let t3 = t2 + tokio::time::Duration::from_millis(2100);
        assert_eq!(
            ctrl.evaluate(t3, 24_000_000, 12, 20.0),
            ParallelismAction::Decrease
        );
        assert_eq!(ctrl.current_connections(), 1);

        let t4 = t3 + tokio::time::Duration::from_secs(5);
        assert_eq!(
            ctrl.evaluate(t4, 35_000_000, 8, 20.0),
            ParallelismAction::Hold
        );
        assert_eq!(ctrl.current_connections(), 1);
    }
}
