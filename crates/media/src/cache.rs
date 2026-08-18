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

use std::collections::BTreeMap;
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

/// How thin the run ahead may get before the cache asks for the next one.
///
/// 🔴 **This is a race against the playhead, and the numbers decide it.** One run
/// costs about 45 ms for the process plus 5 ms a frame, so 12 frames take about
/// 105 ms. Six frames of lead is 200 ms at 30 fps and 100 ms at 60. The decode
/// finishes inside that at 30, and it arrives just in time at 60.
///
/// Ask later and the picture stalls. Ask sooner and the cache spends its memory
/// on frames the user may never reach, because a play can stop at any moment.
pub const PREFETCH_BELOW: u32 = RUN_LENGTH / 2;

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
    /// The frame number last asked for.
    ///
    /// 🔴 **Eviction reads this, and that is the whole of `TASK-0702`.** A cache
    /// that threw out the OLDEST frame threw out the one just decoded ahead of
    /// the playhead, because it arrived last and it is needed next.
    playhead: i64,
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
    /// The first frame number that answered with nothing. The file ends here.
    ///
    /// 🔴 **Without this the cache asks a dead question forever.** A playhead past
    /// the last picture misses, asks, gets an empty run, and the next redraw asks
    /// again: about 60 ffmpeg processes a second, measured on 2026-08-18. The
    /// export never had this defect, because `SourceReader` carries the same
    /// field. `TASK-0705`.
    ended_at: Option<i64>,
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
            playhead: 0,
            bytes: 0,
            byte_cap,
            fps,
            frame_size,
            colour,
            requests,
            results,
            worker,
            in_flight: None,
            ended_at: None,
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
                    // 🔴 An EMPTY run is an answer, not a failure. It says the
                    // file holds no picture from there on. Recording it is what
                    // stops the next redraw from asking the same dead question.
                    if frames.is_empty() {
                        if let Some(asked) = self.in_flight {
                            self.ended_at = Some(self.ended_at.map_or(asked, |end| end.min(asked)));
                        }
                    }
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
        // Eviction reads this. A scrub that jumps keeps the frames around where
        // the hand stopped, not the ones that happened to arrive last.
        self.playhead = index;
        if self.frames.contains_key(&index) {
            self.stats.hits += 1;
            return self.frames.get(&index);
        }
        self.stats.misses += 1;
        self.request(index);
        None
    }

    /// The best picture for a position: the exact frame, or the nearest held one.
    ///
    /// It returns the frame AND the number it sits on, so a caller can tell what
    /// is on screen from what was asked for.
    ///
    /// 🔴 **The PREVIEW may show a neighbour. The export may not**, and it does
    /// not use this cache. `sprints/sprints.md` states the difference: the preview
    /// drops frames and stays usable, the export must not drop one.
    ///
    /// 🔑 **Without this a slow source does not stutter, it DIES.** Measured on
    /// 2026-08-18 against the phone capture: one run of 12 frames costs 341 ms and
    /// covers 400 ms of video, so the decode never builds a lead. The playhead ran
    /// away from the frames in memory, the exact number was never there again, and
    /// the picture froze for good while the playhead kept moving. The user saw a
    /// couple of frames and then a dead window.
    ///
    /// It prefers the newest frame AT OR BEFORE the position. Video runs forward:
    /// a picture from the past is a late picture, and one from the future is the
    /// wrong picture.
    pub fn frame_near(&mut self, at: Ticks) -> Option<(i64, &Frame)> {
        let index = self.index_of(at);
        self.playhead = index;
        if self.frames.contains_key(&index) {
            self.stats.hits += 1;
            return self.frames.get(&index).map(|frame| (index, frame));
        }
        self.stats.misses += 1;
        self.request(index);
        self.frames
            .range(..index)
            .next_back()
            .or_else(|| self.frames.range(index..).next())
            .map(|(number, frame)| (*number, frame))
    }

    /// How many frames sit ready from a position forward, with no gap.
    ///
    /// 🔑 **A gap counts as the end.** Twenty frames with a hole at the third one
    /// buy the playhead three frames of time, not twenty. The number this returns
    /// is what the status bar shows, so the user reads the real lead.
    #[must_use]
    pub fn ready_ahead(&self, at: Ticks) -> u32 {
        let start = self.index_of(at);
        // The count cannot pass what memory holds, so the walk always ends.
        let limit = u32::try_from(self.frames.len()).unwrap_or(u32::MAX);
        let mut count = 0;
        while count < limit && self.frames.contains_key(&(start + i64::from(count))) {
            count += 1;
        }
        count
    }

    /// Walk forward from a position, and keep the run ahead full.
    ///
    /// 🔴 **Call this BEFORE [`FrameCache::frame_at`], and only while the
    /// transport plays.** A scrub must not prefetch: it jumps, so the frames
    /// after the last position are the ones least likely to be wanted next.
    ///
    /// It asks for the run that starts where the ready run ENDS, never the one
    /// under the playhead. Asking under the playhead re-decodes what is already
    /// in memory, which is how a cache built for a scrub starves a playback.
    pub fn play_from(&mut self, at: Ticks) {
        let index = self.index_of(at);
        self.playhead = index;
        let ahead = self.ready_ahead(at);
        if ahead <= PREFETCH_BELOW {
            self.request(index + i64::from(ahead));
        }
    }

    /// Ask for a run at a position, without counting a miss.
    ///
    /// 🔑 **This is how the NEXT clip is ready before the playhead reaches the
    /// cut.** Nobody asked to see that frame yet, so counting a miss would make
    /// the hit rate in the status bar lie about the picture on screen.
    ///
    /// It does nothing when the frame is already here or a decode is out.
    pub fn warm(&mut self, at: Ticks) {
        let index = self.index_of(at);
        if self.frames.contains_key(&index) || self.in_flight.is_some() {
            return;
        }
        self.request(index);
    }

    /// Whether a position sits past the last picture of the file.
    ///
    /// 🔑 **It answers "there is no frame there and there never will be", which is
    /// not the same as "not yet".** The window needs the difference: it asks to be
    /// woken 16 ms later for the second one, and a window woken for an answer that
    /// cannot come never goes idle.
    ///
    /// It answers `false` until an empty run proves an end. The cache measures the
    /// file; it never reads a duration and believes it.
    #[must_use]
    pub fn past_the_end(&self, at: Ticks) -> bool {
        self.ended_at.is_some_and(|end| self.index_of(at) >= end)
    }

    /// Ask the worker for a run that starts at a frame number.
    fn request(&mut self, index: i64) {
        // A request is already out for this run. Asking again buys nothing.
        if self.in_flight == Some(index) {
            return;
        }
        // The file already answered with nothing from here on. Asking again buys
        // one ffmpeg process and the same empty answer.
        if self.ended_at.is_some_and(|end| index >= end) {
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
    }

    /// Throw out the least useful frames until the memory fits.
    fn evict_to_cap(&mut self) {
        while self.bytes > self.byte_cap {
            let Some(victim) = self.victim() else {
                break;
            };
            if let Some(frame) = self.frames.remove(&victim) {
                self.bytes -= frame.rgba.len();
                self.stats.evicted += 1;
            } else {
                break;
            }
        }
    }

    /// The frame worth least, given where the playhead sits.
    ///
    /// 🔴 **Oldest first is wrong while the transport plays, and it fails in the
    /// worst way: it throws out exactly the frame that was just fetched to be
    /// shown next.** A run that arrives ahead of the playhead is the NEWEST thing
    /// in memory and the SOONEST thing needed, and those two facts point opposite
    /// ways under an insertion order.
    ///
    /// So the rule reads position, not arrival:
    ///
    /// 1. A frame behind the playhead goes first, furthest behind first. The
    ///    playhead does not go back on its own.
    /// 2. When everything sits at or ahead of the playhead, the furthest ahead
    ///    goes. It is the one the playhead reaches last.
    ///
    /// Returns `None` when memory is empty.
    fn victim(&self) -> Option<i64> {
        let first = *self.frames.keys().next()?;
        if first < self.playhead {
            return Some(first);
        }
        self.frames.keys().next_back().copied()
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

    /// The lowest and highest frame number in memory, or `None` when it is empty.
    ///
    /// The status bar and the tests read it. It is the only way to see WHICH
    /// frames survived an eviction, and `TASK-0702` changed exactly that.
    #[must_use]
    pub fn held_range(&self) -> Option<(i64, i64)> {
        Some((
            *self.frames.keys().next()?,
            *self.frames.keys().next_back()?,
        ))
    }

    /// The frame number eviction measures against.
    #[must_use]
    pub const fn playhead(&self) -> i64 {
        self.playhead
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
        self.bytes = 0;
        self.in_flight = None;
        // A new colour re-reads the file, so what it measured about the end is
        // measured again.
        self.ended_at = None;
    }

    /// How the frames in memory are being read.
    #[must_use]
    pub const fn colour(&self) -> ColourInterpretation {
        self.colour
    }
}

impl Drop for FrameCache {
    /// End the worker, and **do not wait for it**.
    ///
    /// Replacing the sender drops the real one, so the worker's `recv` fails and
    /// its loop ends. Dropping the handle without a join detaches the thread.
    ///
    /// 🔴 **The join used to be here, and it is what made the window hang.** A
    /// worker inside `decode_run` sits in `Command::output()`, which waits for a
    /// whole `ffmpeg` process. There is ONE CACHE PER SOURCE and the drops run
    /// one after another, so the window paid the sum of them.
    ///
    /// Measured on 2026-08-18 in WSL, four sources with a decode out on every
    /// one: the join cost **408 ms**. The user runs full size frames on Windows,
    /// where starting a process costs more, and reported **4 to 5 seconds**
    /// between the click and the window going away. `TASK-0703`.
    ///
    /// 🔑 **Nothing here is unsafe without the join.** The worker owns its
    /// `MediaInfo` and talks only over channels. It touches no memory of this
    /// cache, so nothing it does after the cache dies can reach freed data.
    ///
    /// The `ffmpeg` child it may still hold writes into a pipe this process
    /// reads. When the process exits, that reader closes and the child stops on
    /// its own.
    fn drop(&mut self) {
        let (dead, _) = channel();
        let _ = std::mem::replace(&mut self.requests, dead);
        // Dropping the handle detaches the thread. Never join here.
        drop(self.worker.take());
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
