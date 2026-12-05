//! Zeroizing frame ring buffer with best-effort `mlock`.
//!
//! Frames are the only place pixels exist, and they never leave the process.
//! Every buffer is overwritten with [`GUARD_BYTE`] when released or reused, so
//! a stale frame cannot be read back after it leaves the ring.
//!
//! A ring also enforces a time window: every frame that is at least
//! `retention` old, relative to a supplied `now`, is dropped. [`RingBuffer::push`]
//! passes the incoming capture time and [`RingBuffer::prune`] takes a caller
//! clock; both scan every occupied slot, because a capture clock that steps
//! backward can put an expired frame behind a fresh head. The slot count is
//! only a ceiling; retention is what keeps the window short when capture stalls
//! or slows.
//!
//! Retention moves only when `push` or `prune` is called. `get`, `latest`, and
//! `iter` take `&self` and never advance the clock, so the ring's owner must
//! call [`RingBuffer::prune`] on the read path when capture stops or stalls.
//!
//! `mlock` is attempted through an [`MlockBackend`]. Safe, dependency-free Rust
//! cannot issue the `mlock(2)` syscall, so the default backend is [`NoMlock`]
//! and reports [`MlockStatus::Unsupported`]. A platform adapter supplies a real
//! backend; the ring treats every non-`Locked` result as non-fatal.

use std::fmt;
use std::time::Duration;

use curbcut_core::error::{CurbCutError, Result};
use curbcut_core::id::FrameId;

/// Default ring length in seconds.
pub const RING_SECONDS: u32 = 2;
/// Default capture rate in frames per second.
pub const DEFAULT_FPS: u32 = 30;
/// Largest accepted frame: 64 MiB, enough for a 4K RGBA frame.
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
/// Largest accepted slot count.
///
/// A 30-minute ring at 60 fps needs 108,000 slots; 500,000 covers 120 fps for
/// 30 minutes. The bound exists so a bad rate cannot request an unbounded
/// allocation, which aborts rather than returning an error.
pub const MAX_RING_CAPACITY: usize = 500_000;
/// Byte written over a released frame.
///
/// Re-exported from `curbcut_core::secure`, so the workspace has one guard byte
/// rather than one per crate.
pub use curbcut_core::secure::GUARD_BYTE;

/// Pattern used by the guard-byte test.
#[cfg(test)]
pub(crate) const TEST_PATTERN: u8 = 0xA5;

// Counts buffers dropped on the current thread, for the zeroization guard
// test. Thread-local so parallel tests cannot race on a process-global
// counter.
#[cfg(test)]
thread_local! {
    pub(crate) static ZEROIZED_ON_DROP: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// An owned frame buffer that zeroes itself on release.
pub struct FrameBuffer {
    data: Vec<u8>,
}

impl FrameBuffer {
    /// Allocates a buffer of `len` bytes, prefilled with [`GUARD_BYTE`].
    ///
    /// # Errors
    ///
    /// Returns [`CurbCutError::InvalidInput`] when `len` exceeds
    /// [`MAX_FRAME_BYTES`].
    pub fn new(len: usize) -> Result<Self> {
        if len > MAX_FRAME_BYTES {
            return Err(CurbCutError::InvalidInput {
                field: format!("frame length exceeds {}", MAX_FRAME_BYTES),
            });
        }
        Ok(Self {
            data: vec![GUARD_BYTE; len],
        })
    }

    /// Allocates a buffer prefilled with `fill`. Test helper; production code
    /// uses [`FrameBuffer::new`], which starts from [`GUARD_BYTE`].
    #[cfg(test)]
    pub fn with_fill(len: usize, fill: u8) -> Self {
        Self {
            data: vec![fill; len],
        }
    }

    /// Overwrites every byte with [`GUARD_BYTE`].
    pub fn zeroize(&mut self) {
        self.data.fill(GUARD_BYTE);
    }

    /// Whether every byte is the guard byte.
    pub fn is_zeroized(&self) -> bool {
        self.data.iter().all(|byte| *byte == GUARD_BYTE)
    }

    /// The frame bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    /// The frame bytes, mutably.
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// Buffer length in bytes.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Whether the buffer has length zero.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

impl Drop for FrameBuffer {
    fn drop(&mut self) {
        self.zeroize();
        #[cfg(test)]
        ZEROIZED_ON_DROP.with(|counter| counter.set(counter.get() + 1));
    }
}

impl fmt::Debug for FrameBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameBuffer")
            .field("len", &self.data.len())
            .field("zeroized", &self.is_zeroized())
            .finish()
    }
}

/// Content-free metadata for one frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameMeta {
    /// Frame id.
    pub id: FrameId,
    /// Capture time relative to process start.
    pub captured_at: Duration,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// 32-byte correlation hash of the frame.
    pub hash: [u8; 32],
}

/// The result of asking a backend to lock a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MlockStatus {
    /// The range is locked in RAM.
    Locked,
    /// The platform does not expose `mlock` to this build.
    Unsupported,
    /// The call was made and failed.
    Failed,
}

/// A best-effort page-locking backend.
pub trait MlockBackend: fmt::Debug + Send + Sync {
    /// Attempts to lock the pages holding `data`. Never fails the caller.
    ///
    /// The slice is the frame's own storage, so a real backend can pass
    /// `data.as_ptr()` and `data.len()` to `mlock(2)`.
    fn lock(&self, data: &[u8]) -> MlockStatus;

    /// Releases a previously locked range. `data` is the same storage the
    /// matching [`MlockBackend::lock`] call received.
    fn unlock(&self, data: &[u8]);
}

/// The default backend. Safe std-only Rust cannot call `mlock(2)`, so it always
/// reports [`MlockStatus::Unsupported`], which the ring treats as non-fatal.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoMlock;

impl MlockBackend for NoMlock {
    fn lock(&self, _data: &[u8]) -> MlockStatus {
        MlockStatus::Unsupported
    }

    fn unlock(&self, _data: &[u8]) {}
}

#[derive(Debug)]
struct Slot {
    frame: Option<FrameBuffer>,
    meta: Option<FrameMeta>,
    /// Bytes the backend actually locked for this frame. Zero when the lock
    /// was unsupported or failed, so eviction only unlocks what was locked.
    locked_bytes: usize,
}

/// Aggregate ring counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RingStats {
    /// Slot count.
    pub capacity: usize,
    /// Occupied slots.
    pub occupied: usize,
    /// Bytes currently held.
    pub resident_bytes: usize,
    /// Byte budget.
    pub budget_bytes: usize,
    /// Frames accepted.
    pub pushed: u64,
    /// Frames overwritten or evicted.
    pub overwritten: u64,
    /// Bytes counted as locked. A `Locked` result is counted as the frame
    /// length; a page-rounding backend may lock slightly more.
    pub mlock_locked_bytes: usize,
}

/// A fixed-capacity ring of frames.
///
/// `head` is the slot index of the oldest occupied frame and `occupied` is how
/// many slots are live. A push writes at `(head + occupied) % capacity`, which is
/// always an empty slot unless the ring is full, in which case the oldest frame
/// is evicted first. This keeps the occupied region contiguous and makes
/// `latest` and `iter` O(1) to reason about.
pub struct RingBuffer {
    slots: Vec<Slot>,
    capacity: usize,
    budget_bytes: usize,
    /// How long a frame may stay after the newest capture time.
    retention: Duration,
    head: usize,
    next_id: u64,
    occupied: usize,
    resident_bytes: usize,
    pushed: u64,
    overwritten: u64,
    mlock_locked_bytes: usize,
    mlock: Box<dyn MlockBackend>,
}

impl RingBuffer {
    /// Creates a ring with `capacity` slots and a byte budget.
    ///
    /// The retention window is [`RING_SECONDS`]; use [`RingBuffer::with_fps`]
    /// to size the window from the capture rate and duration.
    ///
    /// # Errors
    ///
    /// Returns [`CurbCutError::InvalidInput`] when `capacity` is zero or
    /// exceeds [`MAX_RING_CAPACITY`], or when `budget_bytes` is zero.
    pub fn new(capacity: usize, budget_bytes: usize, mlock: Box<dyn MlockBackend>) -> Result<Self> {
        if capacity == 0 {
            return Err(CurbCutError::InvalidInput {
                field: "capacity".to_string(),
            });
        }
        if capacity > MAX_RING_CAPACITY {
            return Err(CurbCutError::InvalidInput {
                field: "capacity".to_string(),
            });
        }
        if budget_bytes == 0 {
            return Err(CurbCutError::InvalidInput {
                field: "budget_bytes".to_string(),
            });
        }
        Ok(Self {
            slots: (0..capacity)
                .map(|_| Slot {
                    frame: None,
                    meta: None,
                    locked_bytes: 0,
                })
                .collect(),
            capacity,
            budget_bytes,
            retention: Duration::from_secs(u64::from(RING_SECONDS)),
            head: 0,
            next_id: 0,
            occupied: 0,
            resident_bytes: 0,
            pushed: 0,
            overwritten: 0,
            mlock_locked_bytes: 0,
            mlock,
        })
    }

    /// Creates a ring sized for `seconds` at `fps`.
    ///
    /// The retention window is also `seconds`.
    ///
    /// # Errors
    ///
    /// Returns [`CurbCutError::InvalidInput`] when `fps` is zero, when
    /// `fps * seconds` is zero, overflows, or exceeds [`MAX_RING_CAPACITY`],
    /// or when `budget_bytes` is zero.
    pub fn with_fps(
        fps: u32,
        seconds: u32,
        budget_bytes: usize,
        mlock: Box<dyn MlockBackend>,
    ) -> Result<Self> {
        if fps == 0 {
            return Err(CurbCutError::InvalidInput {
                field: "fps".to_string(),
            });
        }
        let capacity = (fps as u64)
            .checked_mul(u64::from(seconds))
            .and_then(|slots| usize::try_from(slots).ok())
            .ok_or_else(|| CurbCutError::InvalidInput {
                field: "fps * seconds".to_string(),
            })?;
        let mut ring = Self::new(capacity, budget_bytes, mlock)?;
        ring.retention = Duration::from_secs(u64::from(seconds));
        Ok(ring)
    }

    /// Inserts a frame, evicting frames that have reached the end of the
    /// retention window and then any that the byte budget or the slot capacity
    /// requires.
    ///
    /// Retention is measured from `meta.captured_at`, so a capture stall drops
    /// stale frames instead of keeping them until the slot count wraps. A
    /// backward timestamp reads as age zero and never evicts a newer frame; the
    /// stale frame is dropped by the next push or [`RingBuffer::prune`] whose
    /// clock is past the window. Validation runs before pruning, so a rejected
    /// push leaves the ring untouched.
    ///
    /// The ring assigns the frame id; `meta.id` is ignored.
    ///
    /// # Errors
    ///
    /// Returns [`CurbCutError::InvalidInput`] when the frame is empty, larger
    /// than [`MAX_FRAME_BYTES`], or larger than the whole budget.
    pub fn push(&mut self, data: &[u8], meta: FrameMeta) -> Result<FrameId> {
        let len = data.len();
        if len == 0 {
            return Err(CurbCutError::InvalidInput {
                field: "frame is empty".to_string(),
            });
        }
        if len > MAX_FRAME_BYTES {
            return Err(CurbCutError::InvalidInput {
                field: format!("frame length exceeds {}", MAX_FRAME_BYTES),
            });
        }
        if len > self.budget_bytes {
            return Err(CurbCutError::InvalidInput {
                field: "frame exceeds the ring budget".to_string(),
            });
        }

        self.prune(meta.captured_at);
        while self.occupied == self.capacity
            || (self.occupied > 0 && self.resident_bytes.saturating_add(len) > self.budget_bytes)
        {
            self.evict_oldest();
        }

        let index = (self.head + self.occupied) % self.capacity;
        debug_assert!(self.slots[index].frame.is_none());

        let mut frame = FrameBuffer::new(len)?;
        frame.as_mut_slice().copy_from_slice(data);
        let locked_bytes = match self.mlock.lock(frame.as_slice()) {
            MlockStatus::Locked => len,
            MlockStatus::Unsupported | MlockStatus::Failed => 0,
        };
        self.resident_bytes += len;
        self.mlock_locked_bytes += locked_bytes;

        let id = FrameId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.slots[index] = Slot {
            frame: Some(frame),
            meta: Some(FrameMeta { id, ..meta }),
            locked_bytes,
        };
        self.occupied += 1;
        self.pushed += 1;
        Ok(id)
    }

    /// Finds a frame by id.
    pub fn get(&self, id: FrameId) -> Option<(&[u8], &FrameMeta)> {
        self.slots
            .iter()
            .find_map(|slot| match (&slot.frame, &slot.meta) {
                (Some(frame), Some(meta)) if meta.id == id => Some((frame.as_slice(), meta)),
                _ => None,
            })
    }

    /// The most recently pushed frame.
    pub fn latest(&self) -> Option<(&[u8], &FrameMeta)> {
        if self.occupied == 0 {
            return None;
        }
        let index = (self.head + self.occupied - 1) % self.capacity;
        match (&self.slots[index].frame, &self.slots[index].meta) {
            (Some(frame), Some(meta)) => Some((frame.as_slice(), meta)),
            _ => None,
        }
    }

    /// Iterates occupied slots oldest first.
    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &FrameMeta)> {
        (0..self.occupied).filter_map(move |offset| {
            let index = (self.head + offset) % self.capacity;
            match (&self.slots[index].frame, &self.slots[index].meta) {
                (Some(frame), Some(meta)) => Some((frame.as_slice(), meta)),
                _ => None,
            }
        })
    }

    /// Occupied slot count.
    pub fn len(&self) -> usize {
        self.occupied
    }

    /// Whether the ring is empty.
    pub fn is_empty(&self) -> bool {
        self.occupied == 0
    }

    /// Slot count.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Bytes currently held.
    pub fn resident_bytes(&self) -> usize {
        self.resident_bytes
    }

    /// Byte budget.
    pub fn budget_bytes(&self) -> usize {
        self.budget_bytes
    }

    /// Frames accepted.
    pub fn pushed(&self) -> u64 {
        self.pushed
    }

    /// Frames overwritten or evicted.
    pub fn overwritten(&self) -> u64 {
        self.overwritten
    }

    /// Bytes counted as locked.
    pub fn mlock_locked_bytes(&self) -> usize {
        self.mlock_locked_bytes
    }

    /// The window used to expire frames: a frame is dropped once the supplied
    /// clock is at least this far past its capture time.
    pub fn retention(&self) -> Duration {
        self.retention
    }

    /// Drops every frame that is at least `retention` old relative to `now`.
    ///
    /// A frame that reaches the window boundary is evicted, so a two-second
    /// window holds frames with an age strictly below two seconds. Every
    /// occupied slot is checked, not only the head, because a capture clock
    /// that steps backward can leave an expired frame behind a fresh head;
    /// survivors are compacted toward `head` so the occupied region stays
    /// contiguous.
    ///
    /// [`RingBuffer::push`] calls this with the incoming capture time, so
    /// `prune` is needed when capture stops but reads continue. Callers must
    /// call it on the read path while idle; readers cannot prune themselves.
    pub fn prune(&mut self, now: Duration) {
        let occupied = self.occupied;
        let mut survivors = 0usize;
        for offset in 0..occupied {
            let index = (self.head + offset) % self.capacity;
            let expired = match (&self.slots[index].frame, &self.slots[index].meta) {
                (Some(_), Some(meta)) => now.saturating_sub(meta.captured_at) >= self.retention,
                // A frame with no metadata cannot be proven fresh, so drop it.
                (Some(_), None) => true,
                // A hollow slot from an interrupted earlier prune holds no
                // frame; it is neither a survivor nor a newly dropped frame.
                (None, _) => {
                    self.clear_slot_frame(index);
                    continue;
                }
            };
            if expired {
                // Count before the fallible call: the frame is already taken,
                // so a panic here must not make the drop uncounted.
                self.overwritten += 1;
                self.clear_slot_frame(index);
                continue;
            }
            if offset != survivors {
                let destination = (self.head + survivors) % self.capacity;
                let slot = std::mem::replace(
                    &mut self.slots[index],
                    Slot {
                        frame: None,
                        meta: None,
                        locked_bytes: 0,
                    },
                );
                self.slots[destination] = slot;
            }
            survivors += 1;
        }
        // Rebuilt once, after the loop, so a panic in `clear_slot_frame` leaves
        // the previous span intact for a retry to revisit.
        self.occupied = survivors;
    }

    /// Snapshot of the counters.
    pub fn stats(&self) -> RingStats {
        RingStats {
            capacity: self.capacity,
            occupied: self.occupied,
            resident_bytes: self.resident_bytes,
            budget_bytes: self.budget_bytes,
            pushed: self.pushed,
            overwritten: self.overwritten,
            mlock_locked_bytes: self.mlock_locked_bytes,
        }
    }

    fn evict_oldest(&mut self) {
        if self.occupied == 0 {
            return;
        }
        let index = self.head;
        self.clear_slot(index);
        self.head = (self.head + 1) % self.capacity;
        self.overwritten += 1;
    }

    /// Removes the frame at `index`, zeroizing it before the lock is released,
    /// and reconciles the byte counters. Returns whether a frame was present.
    ///
    /// `occupied` is deliberately left alone: [`RingBuffer::prune`] rebuilds it
    /// once after its loop, so an `unlock` that panics mid-prune cannot shrink
    /// the occupied region past a frame the retry still has to visit.
    fn clear_slot_frame(&mut self, index: usize) -> bool {
        let taken = match self.slots.get_mut(index) {
            Some(slot) => {
                let frame = slot.frame.take();
                let locked_bytes = std::mem::take(&mut slot.locked_bytes);
                slot.meta = None;
                (frame, locked_bytes)
            }
            None => return false,
        };
        match taken {
            (Some(mut frame), locked_bytes) => {
                let len = frame.len();
                // Zeroize before unlock so the backend observes a scrubbed range.
                frame.zeroize();
                // Reconcile before the fallible call: if `unlock` panics, the
                // frame is already gone and must not stay counted.
                self.mlock_locked_bytes = self.mlock_locked_bytes.saturating_sub(locked_bytes);
                self.resident_bytes = self.resident_bytes.saturating_sub(len);
                if locked_bytes > 0 {
                    self.mlock.unlock(frame.as_slice());
                }
                true
            }
            // A phantom lock count with no frame; reconcile it without
            // pretending a frame left.
            (None, locked_bytes) => {
                self.mlock_locked_bytes = self.mlock_locked_bytes.saturating_sub(locked_bytes);
                false
            }
        }
    }

    fn clear_slot(&mut self, index: usize) {
        if self.clear_slot_frame(index) {
            self.occupied = self.occupied.saturating_sub(1);
        }
    }
}

impl Drop for RingBuffer {
    fn drop(&mut self) {
        for index in 0..self.capacity {
            self.clear_slot(index);
        }
    }
}

impl fmt::Debug for RingBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RingBuffer")
            .field("capacity", &self.capacity)
            .field("occupied", &self.occupied)
            .field("resident_bytes", &self.resident_bytes)
            .field("budget_bytes", &self.budget_bytes)
            .field("pushed", &self.pushed)
            .field("overwritten", &self.overwritten)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Debug, Default)]
    struct CountingMlock {
        locked: AtomicUsize,
        failed: bool,
    }

    impl MlockBackend for CountingMlock {
        fn lock(&self, data: &[u8]) -> MlockStatus {
            if self.failed {
                return MlockStatus::Failed;
            }
            self.locked.fetch_add(data.len(), Ordering::Relaxed);
            MlockStatus::Locked
        }

        fn unlock(&self, data: &[u8]) {
            self.locked.fetch_sub(data.len(), Ordering::Relaxed);
        }
    }

    fn meta(id: u64) -> FrameMeta {
        FrameMeta {
            id: FrameId(id),
            captured_at: Duration::from_millis(id),
            width: 8,
            height: 8,
            hash: [0; 32],
        }
    }

    fn ring(capacity: usize, budget: usize) -> RingBuffer {
        RingBuffer::new(capacity, budget, Box::new(NoMlock)).expect("ring")
    }

    #[test]
    fn zeroize_writes_the_guard_byte() {
        let mut buffer = FrameBuffer::with_fill(1024, TEST_PATTERN);
        assert!(!buffer.is_zeroized());
        buffer.zeroize();
        assert!(buffer.is_zeroized());
        assert!(buffer.as_slice().iter().all(|byte| *byte == GUARD_BYTE));
    }

    #[test]
    fn drop_zeroizes_the_buffer() {
        ZEROIZED_ON_DROP.with(|counter| counter.set(0));
        {
            let _buffer = FrameBuffer::with_fill(64, TEST_PATTERN);
            assert_eq!(ZEROIZED_ON_DROP.with(|counter| counter.get()), 0);
        }
        assert_eq!(ZEROIZED_ON_DROP.with(|counter| counter.get()), 1);
    }

    #[test]
    fn an_empty_frame_is_rejected() {
        let mut ring = ring(4, 1024);
        let err = ring.push(&[], meta(1)).expect_err("empty frame");
        assert!(err.to_string().contains("empty"), "{err}");
        assert!(ring.is_empty());
    }

    #[test]
    fn a_zero_frame_rate_is_rejected() {
        let err = RingBuffer::with_fps(0, 10, 1024, Box::new(NoMlock)).expect_err("zero fps");
        assert!(err.to_string().contains("fps"), "{err}");
    }

    #[test]
    fn a_zero_duration_is_rejected() {
        let err = RingBuffer::with_fps(30, 0, 1024, Box::new(NoMlock)).expect_err("zero seconds");
        assert!(err.to_string().contains("capacity"), "{err}");
    }

    #[test]
    fn a_huge_ring_is_rejected_without_allocating() {
        let err = RingBuffer::new(MAX_RING_CAPACITY + 1, 1024, Box::new(NoMlock))
            .expect_err("over the slot bound");
        assert!(err.to_string().contains("capacity"), "{err}");

        assert!(
            RingBuffer::with_fps(u32::MAX, u32::MAX, 1024, Box::new(NoMlock)).is_err(),
            "a bad rate must not request an unbounded table"
        );
    }

    #[test]
    fn an_oversized_frame_is_rejected() {
        let mut ring = ring(4, 1024);
        let err = ring
            .push(&vec![0u8; 2048], meta(1))
            .expect_err("over budget");
        assert!(err.to_string().contains("budget"), "{err}");
        assert!(ring.is_empty());
    }

    #[test]
    fn a_zero_capacity_ring_is_rejected() {
        assert!(RingBuffer::new(0, 1024, Box::new(NoMlock)).is_err());
    }

    #[test]
    fn the_ring_overwrites_the_oldest_frame() {
        let mut ring = ring(3, 1024);
        let first = ring.push(&[1, 1, 1], meta(1)).expect("push");
        ring.push(&[2, 2, 2], meta(2)).expect("push");
        ring.push(&[3, 3, 3], meta(3)).expect("push");
        assert_eq!(ring.len(), 3);
        ring.push(&[4, 4, 4], meta(4)).expect("push");
        assert_eq!(ring.len(), 3, "capacity is fixed");
        assert!(
            ring.get(first).is_none(),
            "the oldest frame was overwritten"
        );
        assert_eq!(ring.overwritten(), 1);
        assert_eq!(ring.latest().expect("latest").1.id, FrameId(3));
    }

    #[test]
    fn the_byte_budget_evicts_old_frames() {
        let mut ring = ring(8, 64);
        for id in 0..8 {
            ring.push(&[0u8; 16], meta(id)).expect("push");
        }
        assert_eq!(ring.resident_bytes(), 64, "the budget is respected");
        assert_eq!(ring.len(), 4, "only four 16-byte frames fit in 64 bytes");
        assert_eq!(ring.overwritten(), 4);
        assert!(ring.latest().is_some());
    }

    #[test]
    fn mlock_failure_is_non_fatal() {
        let backend = Box::new(CountingMlock {
            locked: AtomicUsize::new(0),
            failed: true,
        });
        let mut buffer = RingBuffer::new(4, 1024, backend).expect("ring");
        let id = buffer.push(&[9u8; 8], meta(1)).expect("push succeeds");
        assert_eq!(buffer.get(id).expect("frame").0, &[9u8; 8]);
        assert_eq!(buffer.mlock_locked_bytes(), 0);
    }

    #[test]
    fn a_locking_backend_is_tracked() {
        let backend = Box::new(CountingMlock {
            locked: AtomicUsize::new(0),
            failed: false,
        });
        let mut buffer = RingBuffer::new(4, 1024, backend).expect("ring");
        buffer.push(&[1u8; 10], meta(1)).expect("push");
        assert_eq!(buffer.mlock_locked_bytes(), 10);
    }

    #[test]
    fn memory_stays_within_budget_over_a_long_run() {
        // 30 minutes at 2 fps is 3600 frames.
        let mut ring =
            RingBuffer::with_fps(2, 30 * 60, 128 * 1024, Box::new(NoMlock)).expect("ring");
        assert_eq!(ring.capacity(), 3600);
        for id in 0..3600u64 {
            ring.push(&[0u8; 64], meta(id)).expect("push");
            assert!(
                ring.resident_bytes() <= ring.budget_bytes(),
                "budget exceeded at frame {id}"
            );
        }
        assert_eq!(ring.pushed(), 3600);
        // 128 KiB / 64 B = 2048 resident frames; the rest were evicted.
        assert_eq!(ring.len(), 2048);
        assert_eq!(ring.resident_bytes(), 2048 * 64);
        assert_eq!(ring.overwritten(), 3600 - 2048);
    }

    #[test]
    fn a_small_budget_bounds_a_long_run() {
        let mut ring = RingBuffer::with_fps(2, 30 * 60, 2048, Box::new(NoMlock)).expect("ring");
        for id in 0..3600u64 {
            ring.push(&[0u8; 64], meta(id)).expect("push");
            assert!(ring.resident_bytes() <= 2048);
        }
        assert_eq!(ring.len(), 2048 / 64);
        assert_eq!(ring.overwritten(), 3600 - 32);
    }

    #[test]
    fn iter_yields_oldest_first_after_wrap() {
        let mut ring = ring(3, 1024);
        for id in 0..5u64 {
            ring.push(&[id as u8; 1], meta(id)).expect("push");
        }
        let ids: Vec<FrameId> = ring.iter().map(|(_, frame_meta)| frame_meta.id).collect();
        assert_eq!(ids, vec![FrameId(2), FrameId(3), FrameId(4)]);
        assert_eq!(ring.latest().expect("latest").1.id, FrameId(4));
        assert!(ring.get(FrameId(0)).is_none());
        assert_eq!(ring.get(FrameId(2)).expect("frame").0, &[2u8; 1]);
    }

    #[test]
    fn debug_impls_print_no_pixels() {
        let mut ring = ring(2, 1024);
        ring.push(&[7u8; 16], meta(1)).expect("push");
        assert_eq!(
            format!("{ring:?}"),
            "RingBuffer { capacity: 2, occupied: 1, resident_bytes: 16, \
             budget_bytes: 1024, pushed: 1, overwritten: 0 }"
        );

        let mut buffer = FrameBuffer::with_fill(16, 7);
        assert_eq!(
            format!("{buffer:?}"),
            "FrameBuffer { len: 16, zeroized: false }"
        );
        buffer.zeroize();
        assert_eq!(
            format!("{buffer:?}"),
            "FrameBuffer { len: 16, zeroized: true }"
        );
    }

    #[derive(Debug, Default)]
    struct ProbeState {
        unlocks: AtomicUsize,
        dirty: AtomicUsize,
    }

    #[derive(Debug, Default, Clone)]
    struct ZeroizeProbe {
        state: std::sync::Arc<ProbeState>,
    }

    impl MlockBackend for ZeroizeProbe {
        fn lock(&self, _data: &[u8]) -> MlockStatus {
            MlockStatus::Locked
        }

        fn unlock(&self, data: &[u8]) {
            self.state.unlocks.fetch_add(1, Ordering::Relaxed);
            if !data.iter().all(|byte| *byte == GUARD_BYTE) {
                self.state.dirty.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    #[test]
    fn eviction_unlocks_a_zeroized_range() {
        let probe = ZeroizeProbe::default();
        let state = probe.state.clone();
        let mut ring = RingBuffer::new(2, 1024, Box::new(probe)).expect("ring");
        for id in 0..4u64 {
            ring.push(&[id as u8; 8], meta(id)).expect("push");
        }
        assert_eq!(
            state.unlocks.load(Ordering::Relaxed),
            2,
            "two frames were evicted"
        );
        assert_eq!(
            state.dirty.load(Ordering::Relaxed),
            0,
            "every evicted range was scrubbed before unlock"
        );
    }

    fn meta_at(id: u64, captured_at: Duration) -> FrameMeta {
        FrameMeta {
            captured_at,
            ..meta(id)
        }
    }

    #[test]
    fn a_frame_older_than_the_retention_window_is_evicted() {
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        let old = ring
            .push(&[1u8; 8], meta_at(0, Duration::ZERO))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_secs(10)))
            .expect("push");
        assert_eq!(
            ring.len(),
            1,
            "the frame from 0 ms is older than the two-second window"
        );
        assert!(ring.get(old).is_none());
        assert_eq!(ring.overwritten(), 1);
    }

    #[test]
    fn prune_drops_frames_that_reach_the_window_boundary() {
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        ring.push(&[1u8; 8], meta_at(0, Duration::ZERO))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_millis(1500)))
            .expect("push");
        ring.prune(Duration::from_millis(1_999));
        assert_eq!(ring.len(), 2, "both frames are inside the window");
        ring.prune(Duration::from_millis(2_000));
        assert_eq!(ring.len(), 1, "a frame exactly two seconds old is gone");
        assert!(ring.get(FrameId(0)).is_none());
        assert!(ring.get(FrameId(1)).is_some());
    }

    #[test]
    fn a_backward_capture_time_does_not_evict_newer_frames() {
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        ring.push(&[1u8; 8], meta_at(0, Duration::from_secs(5)))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_secs(1)))
            .expect("push");
        assert_eq!(
            ring.len(),
            2,
            "a late, older frame must not evict a newer one"
        );
    }

    #[test]
    fn prune_drops_every_expired_frame_not_only_a_prefix() {
        // A@0s, B@1s, C@0.5s; retention 2 s. At 2.5 s A and C are expired but
        // B is not, so the expired set is not a prefix of insertion order.
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        ring.push(&[1u8; 8], meta_at(0, Duration::ZERO))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_secs(1)))
            .expect("push");
        ring.push(&[3u8; 8], meta_at(2, Duration::from_millis(500)))
            .expect("push");
        ring.prune(Duration::from_millis(2_500));
        assert_eq!(ring.len(), 1, "only the 1 s frame is inside the window");
        assert!(ring.get(FrameId(0)).is_none());
        assert!(ring.get(FrameId(1)).is_some(), "the 1 s frame is fresh");
        assert!(ring.get(FrameId(2)).is_none());
        let (_, meta) = ring.latest().expect("one frame");
        assert_eq!(meta.id, FrameId(1), "survivors keep their order");
        assert_eq!(ring.overwritten(), 2);
    }

    #[test]
    fn prune_drops_an_expired_frame_behind_a_fresh_head() {
        // A capture clock that steps backward can leave an expired frame
        // behind a head that is still inside the window. Retention must drop
        // every expired frame, not just a head prefix.
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        ring.push(&[1u8; 8], meta_at(0, Duration::from_secs(5)))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_secs(1)))
            .expect("push");
        ring.prune(Duration::from_secs(6));
        assert_eq!(ring.len(), 1, "the frame from 1 s is five seconds old");
        assert!(
            ring.get(FrameId(0)).is_some(),
            "the 5 s frame is one second old"
        );
        assert!(ring.get(FrameId(1)).is_none(), "the 1 s frame is expired");
    }

    #[test]
    fn prune_compacts_survivors_and_keeps_them_readable() {
        // A@9s, B@8s, C@9s; retention 2 s. Every push-prune sees an age of at
        // most 1 s, so all three survive until the explicit prune at 10 s. Only
        // then is B (age 2 s) dropped, and its slot must be closed by moving C
        // from offset 2 to offset 1. This is the compaction path the earlier
        // 5s/1s/4.5s timings never reached, because push already dropped B.
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        ring.push(&[1u8; 8], meta_at(0, Duration::from_secs(9)))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_secs(8)))
            .expect("push");
        ring.push(&[3u8; 8], meta_at(2, Duration::from_secs(9)))
            .expect("push");
        assert_eq!(ring.len(), 3, "no push-prune dropped a frame");
        assert_eq!(ring.overwritten(), 0, "the explicit prune does the work");
        ring.prune(Duration::from_secs(10));
        assert_eq!(ring.len(), 2);
        let ids: Vec<u64> = ring.iter().map(|(_, meta)| meta.id.0).collect();
        assert_eq!(ids, vec![0, 2], "survivors are compacted in order");
        assert_eq!(ring.resident_bytes(), 16, "the dropped frame's bytes left");
        assert_eq!(ring.overwritten(), 1, "only B was dropped");
        // A push after compaction reuses the free slot, not an overwritten one.
        ring.push(&[4u8; 8], meta_at(3, Duration::from_millis(10_100)))
            .expect("push");
        assert_eq!(ring.len(), 3);
        assert!(ring.get(FrameId(3)).is_some());
        let ids: Vec<u64> = ring.iter().map(|(_, meta)| meta.id.0).collect();
        assert_eq!(
            ids,
            vec![0, 2, 3],
            "the new frame lands after the survivors"
        );
    }

    #[test]
    fn prune_reconciles_counters_when_every_frame_expires() {
        let mut ring = RingBuffer::with_fps(30, 2, 1 << 20, Box::new(NoMlock)).expect("ring");
        for id in 0..3u64 {
            ring.push(&[id as u8; 8], meta_at(id, Duration::from_millis(id)))
                .expect("push");
        }
        assert_eq!(ring.resident_bytes(), 24);
        ring.prune(Duration::from_secs(10));
        assert_eq!(ring.len(), 0);
        assert_eq!(ring.resident_bytes(), 0);
        assert_eq!(ring.mlock_locked_bytes(), 0);
        assert_eq!(ring.overwritten(), 3, "each dropped frame is counted once");
        assert!(ring.latest().is_none());
    }

    #[test]
    fn prune_unlocks_every_zeroized_range() {
        let probe = ZeroizeProbe::default();
        let state = probe.state.clone();
        let mut ring = RingBuffer::new(3, 1024, Box::new(probe)).expect("ring");
        for id in 0..3u64 {
            ring.push(&[id as u8; 8], meta(id)).expect("push");
        }
        ring.prune(Duration::from_secs(10));
        assert_eq!(ring.len(), 0);
        assert_eq!(
            state.unlocks.load(Ordering::Relaxed),
            3,
            "every expired frame was unlocked"
        );
        assert_eq!(
            state.dirty.load(Ordering::Relaxed),
            0,
            "every pruned range was scrubbed before unlock"
        );
        assert_eq!(ring.mlock_locked_bytes(), 0);
    }

    /// Panics inside `unlock` on the chosen call, then stops panicking so a
    /// retry can finish. Used to model a backend whose unlock unwinds.
    #[derive(Debug)]
    struct PanicOnUnlock {
        state: std::sync::Arc<ProbeState>,
        calls: AtomicUsize,
        panic_on: AtomicUsize,
    }

    impl MlockBackend for PanicOnUnlock {
        fn lock(&self, _data: &[u8]) -> MlockStatus {
            MlockStatus::Locked
        }

        fn unlock(&self, data: &[u8]) {
            let call = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
            self.state.unlocks.fetch_add(1, Ordering::Relaxed);
            if !data.iter().all(|byte| *byte == GUARD_BYTE) {
                self.state.dirty.fetch_add(1, Ordering::Relaxed);
            }
            if call == self.panic_on.load(Ordering::Relaxed) {
                panic!("the mlock backend unwound mid-prune");
            }
        }
    }

    #[test]
    fn a_prune_that_unwinds_mid_loop_can_be_retried_cleanly() {
        // A@8, B@9, C@8, D@9; retention 2 s; prune at 10 s drops A then C.
        // Unlock panics on the second drop (C), after B has already been
        // compacted into A's slot. The retry must see the same four slots,
        // skip the two hollow ones, keep B and D, and leave the counters and
        // iteration consistent.
        let probe = PanicOnUnlock {
            state: std::sync::Arc::new(ProbeState::default()),
            calls: AtomicUsize::new(0),
            panic_on: AtomicUsize::new(2),
        };
        let state = probe.state.clone();
        let mut ring = RingBuffer::new(4, 1 << 20, Box::new(probe)).expect("ring");
        ring.push(&[1u8; 8], meta_at(0, Duration::from_secs(8)))
            .expect("push");
        ring.push(&[2u8; 8], meta_at(1, Duration::from_secs(9)))
            .expect("push");
        ring.push(&[3u8; 8], meta_at(2, Duration::from_secs(8)))
            .expect("push");
        ring.push(&[4u8; 8], meta_at(3, Duration::from_secs(9)))
            .expect("push");

        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ring.prune(Duration::from_secs(10));
        }));
        assert!(unwound.is_err(), "the backend unwound as arranged");

        // Heal with a second prune, then assert every reader agrees.
        ring.prune(Duration::from_secs(10));
        assert_eq!(ring.len(), 2, "only B and D survive");
        let ids: Vec<u64> = ring.iter().map(|(_, meta)| meta.id.0).collect();
        assert_eq!(ids, vec![1, 3], "the survivors are readable, in order");
        assert_eq!(
            ring.latest().map(|(_, meta)| meta.id.0),
            Some(3),
            "the newest survivor is still latest"
        );
        assert_eq!(
            ring.resident_bytes(),
            16,
            "the counters match the survivors"
        );
        assert_eq!(
            ring.mlock_locked_bytes(),
            16,
            "no phantom lock outlives its frame"
        );
        assert_eq!(ring.overwritten(), 2, "each dropped frame is counted once");
        assert_eq!(
            state.dirty.load(Ordering::Relaxed),
            0,
            "every released range was scrubbed first"
        );
        for dropped in [0u64, 2] {
            assert!(
                ring.get(FrameId(dropped)).is_none(),
                "dropped frames are gone"
            );
        }
        for kept in [1u64, 3] {
            assert!(
                ring.get(FrameId(kept)).is_some(),
                "kept frames are readable"
            );
        }
        // A later push reuses the freed slots without disturbing the survivors.
        ring.push(&[5u8; 8], meta_at(4, Duration::from_secs(10)))
            .expect("push");
        assert_eq!(ring.len(), 3);
        let ids: Vec<u64> = ring.iter().map(|(_, meta)| meta.id.0).collect();
        assert_eq!(ids, vec![1, 3, 4]);
    }

    #[test]
    fn with_fps_sets_the_retention_window() {
        let ring = RingBuffer::with_fps(30, 5, 1 << 20, Box::new(NoMlock)).expect("ring");
        assert_eq!(ring.retention(), Duration::from_secs(5));
    }

    #[test]
    fn a_default_ring_uses_the_published_window() {
        let ring = ring(4, 1024);
        assert_eq!(
            ring.retention(),
            Duration::from_secs(u64::from(RING_SECONDS))
        );
    }
}
