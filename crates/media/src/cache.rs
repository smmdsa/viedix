//! Frames kept in memory, and a worker that fetches the ones we lack.
//!
//! # Why this exists
//!
//! **Measured on 2026-08-16: one decode of a 1418x754 frame costs about 105 ms.**
//! A window redraws sixty times a second, which leaves 16 ms. A decode on the UI
//! thread stalls the window for the length of six frames, every time the playhead
//! moves one pixel.
//!
//! So the decode moves to a worker, and the UI reads whatever is already here.
//!
//! # The three rules of this cache
//!
//! 1. **The UI thread never waits.** [`FrameCache::frame_at`] answers from memory
//!    or answers nothing. It never decodes.
//! 2. **The cap is in BYTES, never in frames.** A frame of 1418x754 is 4,3 MB and
//!    one of 3840x2160 is 33 MB. A cap of "200 frames" means 800 MB on one file
//!    and 6 GB on another.
//! 3. **A stale request is dropped, not queued.** A user who drags across ten
//!    seconds asks for hundreds of positions and wants only the last one. A queue
//!    that honours them all arrives late for every single one.

use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;

use vedit_core::{Rational, Ticks};

use crate::decode::{ColourInterpretation, Frame, decode_run, frame_bytes};
use crate::probe::MediaInfo;

/// How many frames one request asks for.
///
/// The process costs about 45 ms and each further frame costs about 5. Twelve
/// frames spread the fixed cost well and still fit in the byte cap.
pub const RUN_LENGTH: u32 = 12;

/// How much memory the frames may take.
///
/// 192 MB holds about 44 frames of 1418x754, or 23 of full HD.
pub const DEFAULT_BYTE_CAP: usize = 192 * 1024 * 1024;

/// What the worker was asked for.
struct Request {
    from: Ticks,
    count: u32,
    colour: ColourInterpretation,
}

/// How the cache is doing. The UI shows this, so a person can see it work.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CacheStats {
    /// Frames answered from memory.
    pub hits: u64,
    /// Frames that were not here when they were asked for.
    pub misses: u64,
    /// Frames thrown out to stay under the cap.
    pub evicted: u64,
    /// Runs the worker decoded.
    pub runs: u64,
}

/// Frames in memory, and a worker thread that fills them in.
pub struct FrameCache {
    frames: BTreeMap<i64, Frame>,
    order: VecDeque<i64>,
    bytes: usize,
    byte_cap: usize,
    fps: Rational,
    frame_size: usize,
    colour: ColourInterpretation,
    requests: Sender<Request>,
    results: Receiver<Result<Vec<Frame>, String>>,
    worker: Option<JoinHandle<()>>,
    /// A request is out, so a second one for the same place is waste.
    in_flight: Option<i64>,
    /// The last error the worker reported.
    error: Option<String>,
    stats: CacheStats,
}

impl FrameCache {
    /// Start a cache and its worker over one file, on a render grid.
    #[must_use]
    pub fn new(
        info: MediaInfo,
        colour: ColourInterpretation,
        byte_cap: usize,
        grid: Rational,
    ) -> Self {
        let (requests, request_rx) = channel::<Request>();
        let (result_tx, results) = channel::<Result<Vec<Frame>, String>>();
        // 🔴 The grid comes from the CALLER, never from the file. `D2`: the
        // declared rate lies, and a phone capture declared 90000 fps.
        let fps = grid;
        let frame_size = frame_bytes(info.width, info.height);

        let worker = std::thread::Builder::new()
            .name("vedit-decode".to_owned())
            .spawn(move || worker_loop(&info, &request_rx, &result_tx, grid))
            .ok();

        Self {
            frames: BTreeMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            byte_cap,
            fps,
            frame_size,
            colour,
            requests,
            results,
            worker,
            in_flight: None,
            error: None,
            stats: CacheStats::default(),
        }
    }

    /// The frame number a position falls on.
    #[must_use]
    pub fn index_of(&self, at: Ticks) -> i64 {
        at.to_frame(self.fps)
    }

    /// The position of a frame number.
    #[must_use]
    pub fn tick_of(&self, index: i64) -> Ticks {
        Ticks::from_frame(index, self.fps)
    }

    /// Read whatever finished, and put it in memory.
    ///
    /// Returns `true` when something new arrived, so the caller knows to redraw.
    pub fn poll(&mut self) -> bool {
        let mut arrived = false;
        loop {
            match self.results.try_recv() {
                Ok(Ok(frames)) => {
                    self.stats.runs += 1;
                    for frame in frames {
                        let index = frame.at.to_frame(self.fps);
                        self.insert(index, frame);
                        arrived = true;
                    }
                    self.in_flight = None;
                }
                Ok(Err(message)) => {
                    self.error = Some(message);
                    self.in_flight = None;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("the decode worker stopped".to_owned());
                    break;
                }
            }
        }
        if arrived {
            self.evict_to_cap();
        }
        arrived
    }

    /// The frame at a position, when it is already here.
    ///
    /// 🔴 **This never decodes and never waits.** When the frame is missing it
    /// asks the worker and returns `None`, and the caller keeps drawing the last
    /// good picture.
    pub fn frame_at(&mut self, at: Ticks) -> Option<&Frame> {
        let index = self.index_of(at);
        if self.frames.contains_key(&index) {
            self.stats.hits += 1;
            return self.frames.get(&index);
        }
        self.stats.misses += 1;
        self.request(index);
        None
    }

    /// Ask the worker for a run that starts at a frame number.
    fn request(&mut self, index: i64) {
        // A request is already out for this run. Asking again buys nothing.
        if self.in_flight == Some(index) {
            return;
        }
        let from = self.tick_of(index);
        // 🔑 The worker keeps only the newest request, so a drag that fires a
        // hundred of these still lands on the position the hand stopped at.
        if self
            .requests
            .send(Request {
                from,
                count: RUN_LENGTH,
                colour: self.colour,
            })
            .is_ok()
        {
            self.in_flight = Some(index);
        }
    }

    fn insert(&mut self, index: i64, frame: Frame) {
        if self.frames.contains_key(&index) {
            return;
        }
        self.bytes += frame.rgba.len();
        self.frames.insert(index, frame);
        self.order.push_back(index);
    }

    /// Throw out the oldest frames until the memory fits.
    fn evict_to_cap(&mut self) {
        while self.bytes > self.byte_cap {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(frame) = self.frames.remove(&oldest) {
                self.bytes -= frame.rgba.len();
                self.stats.evicted += 1;
            }
        }
    }

    /// How much memory the frames take.
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }

    /// The cap this cache holds itself to.
    #[must_use]
    pub const fn byte_cap(&self) -> usize {
        self.byte_cap
    }

    /// How many frames are in memory.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether the cache holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// How many frames the cap allows, at this frame size.
    #[must_use]
    pub const fn capacity_in_frames(&self) -> usize {
        if self.frame_size == 0 {
            0
        } else {
            self.byte_cap / self.frame_size
        }
    }

    /// How the cache is doing.
    #[must_use]
    pub const fn stats(&self) -> CacheStats {
        self.stats
    }

    /// The last error the worker reported.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether a decode is out right now.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Read the frames a different way, and forget what we had.
    ///
    /// Forcing a colour matrix makes every frame in memory wrong.
    pub fn set_colour(&mut self, colour: ColourInterpretation) {
        if self.colour == colour {
            return;
        }
        self.colour = colour;
        self.frames.clear();
        self.order.clear();
        self.bytes = 0;
        self.in_flight = None;
    }

    /// How the frames in memory are being read.
    #[must_use]
    pub const fn colour(&self) -> ColourInterpretation {
        self.colour
    }
}

impl Drop for FrameCache {
    /// Let the worker finish. Dropping the sender ends its loop.
    fn drop(&mut self) {
        let (dead, _) = channel();
        let _ = std::mem::replace(&mut self.requests, dead);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The worker. It decodes the newest request and drops the stale ones.
fn worker_loop(
    info: &MediaInfo,
    requests: &Receiver<Request>,
    results: &Sender<Result<Vec<Frame>, String>>,
    grid: Rational,
) {
    while let Ok(first) = requests.recv() {
        // 🔴 Drain the queue and keep the last one. A drag fires a request per
        // redraw, and honouring them in order means arriving late for all of them.
        let mut request = first;
        while let Ok(newer) = requests.try_recv() {
            request = newer;
        }

        let answer = decode_run(info, request.from, request.count, request.colour, grid)
            .map_err(|error| error.to_string());
        if results.send(answer).is_err() {
            return;
        }
    }
}
