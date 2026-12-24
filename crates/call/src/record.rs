//! Films a call: the pictures laid out as one, and everything heard mixed together. Runs on its
//! own thread, so that a slow disk is never felt in the call.
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use futures_util::{FutureExt, StreamExt};
use livekit::webrtc::audio_stream::native::{NativeAudioStream, NativeAudioStreamOptions};
use livekit::webrtc::audio_track::RtcAudioTrack;
use livekit::webrtc::native::apm::AudioProcessingModule;
use livekit::webrtc::video_frame::native::NativeBuffer;
use livekit::webrtc::native::yuv_helper::i420_to_abgr;
use livekit::webrtc::video_frame::{BoxVideoFrame, I420Buffer};
use livekit::webrtc::video_stream::native::NativeVideoStream;
use livekit::webrtc::video_track::RtcVideoTrack;
use objc2::rc::autoreleasepool;
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetPixelFormatType, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange};
use tokio::sync::oneshot;

use crate::ear::{self, RATE};
use crate::film::{Film, HEIGHT, WIDTH};

const FPS: u32 = 15;
/// 10 ms, as libwebrtc takes it.
const FRAME: usize = RATE as usize / 100;

/// A track to take in.
#[derive(Clone)]
pub enum Source {
    Face(RtcVideoTrack),
    Screen(RtcVideoTrack),
    Sound(RtcAudioTrack),
}

/// One picture, as red, green, blue and 255 for each of its points.
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

enum Order {
    Open(bool),
    Still(String, oneshot::Sender<Still>),
    /// Each by its id, in the order they are laid out.
    Sources(Vec<(String, Source)>),
    /// Listens to our microphone, or to the system's without its name.
    Mic(Option<Option<String>>),
}

/// Ends and closes the file when it is dropped, which waits for that.
pub struct Recorder {
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
    ms: Arc<AtomicU64>,
    sources: Vec<String>,
    mic: Option<Option<String>>,
}

impl Recorder {
    /// Keeps nothing until it is opened. `done` gets how long it became, and why it had to stop.
    pub fn start(path: PathBuf, done: impl FnOnce(u64, Option<String>) + Send + 'static) -> Result<Self, String> {
        let (orders, order) = channel();
        let (tell, started) = channel();
        let ms = Arc::new(AtomicU64::new(0));
        let thread = std::thread::spawn({
            let ms = ms.clone();
            // The film can't leave the thread it was started on.
            move || {
                let film = match Film::start(&path) {
                    Ok(film) => film,
                    Err(e) => return drop(tell.send(Err(e))),
                };
                tell.send(Ok(())).ok();
                let trouble = run(film, order, &ms).err();
                done(ms.load(Relaxed), trouble);
            }
        });
        started.recv().unwrap_or(Err("it never started".into()))?;
        Ok(Self { orders: Some(orders), thread: Some(thread), ms, sources: vec![], mic: None })
    }

    fn order(&self, order: Order) {
        self.orders.as_ref().unwrap().send(order).ok();
    }

    /// Nothing seen or heard while it is shut is ever kept.
    pub fn open(&self, open: bool) {
        self.order(Order::Open(open));
    }

    pub fn take(&mut self, sources: Vec<(String, Source)>) {
        let ids: Vec<_> = sources.iter().map(|(id, _)| id.clone()).collect();
        if ids != self.sources {
            self.sources = ids;
            self.order(Order::Sources(sources));
        }
    }

    /// The last picture taken in of a source. Nothing comes while it is shut.
    pub fn still(&self, id: String, to: oneshot::Sender<Still>) {
        self.order(Order::Still(id, to));
    }

    pub fn mic(&mut self, mic: Option<Option<String>>) {
        if mic != self.mic {
            self.mic = mic.clone();
            self.order(Order::Mic(mic));
        }
    }

    pub fn ms(&self) -> u64 {
        self.ms.load(Relaxed)
    }

    /// The file couldn't be written any further.
    pub fn failed(&self) -> bool {
        self.thread.as_ref().unwrap().is_finished()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.orders.take();
        self.thread.take().unwrap().join().ok();
    }
}

struct View {
    screen: bool,
    stream: NativeVideoStream,
    last: Option<BoxVideoFrame>,
    /// The last one, as large as it is shown.
    fitted: Option<(Spot, I420Buffer)>,
}

struct Mic {
    uid: Option<String>,
    ear: Option<ear::Ear>,
    heard: Receiver<Vec<i16>>,
}

impl Mic {
    fn start(uid: Option<String>) -> Self {
        let (tx, heard) = channel();
        let ear = ear::start(uid.as_deref(), move |samples| drop(tx.send(samples.to_vec())));
        let ear = ear.map_err(|e| eprintln!("record: {e}")).ok();
        Self { uid, ear, heard }
    }
}

fn run(mut film: Film, orders: Receiver<Order>, ms: &AtomicU64) -> Result<(), String> {
    let mut views: Vec<(String, View)> = vec![];
    let mut sounds: HashMap<String, (NativeAudioStream, Line)> = HashMap::new();
    let mut mic: Option<Mic> = None;
    let mut ours = Line::default();
    // Takes what our speakers play out of our microphone, or everyone would be there twice.
    let mut clean = AudioProcessingModule::new(true, true, true, true);
    let mut open = false;
    let (mut filmed, mut mixed) = (Duration::ZERO, 0);
    let mut at = Instant::now();
    // macOS hands out pictures to let go of later, which on this thread nobody else does.
    while autoreleasepool(|_| -> Result<bool, String> {
        // What came in since the last picture goes, even if it is opened again at once.
        let mut fresh = false;
        let next = at + Duration::from_secs(1) / FPS;
        loop {
            match orders.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Order::Open(now)) => {
                    fresh |= now != open;
                    open = now;
                }
                Ok(Order::Still(id, to)) => {
                    let view = views.iter().find(|(known, _)| open && *known == id);
                    if let Some(frame) = view.and_then(|(_, view)| view.last.as_ref()) {
                        to.send(still(frame)).ok();
                    }
                }
                Ok(Order::Mic(wanted)) => {
                    ours = Line::default();
                    // The old one first, as both may be the same device.
                    drop(mic.take());
                    mic = wanted.map(Mic::start);
                }
                Ok(Order::Sources(mut wanted)) => {
                    let mut old: HashMap<_, _> = std::mem::take(&mut views).into_iter().collect();
                    sounds.retain(|id, _| wanted.iter().any(|(wanted, _)| wanted == id));
                    for (id, source) in wanted.drain(..) {
                        let (screen, track) = match source {
                            Source::Sound(track) => {
                                sounds.entry(id).or_insert_with(|| {
                                    let options = NativeAudioStreamOptions { queue_size_frames: Some(100) };
                                    (NativeAudioStream::with_options(track, RATE as i32, 1, options), Line::default())
                                });
                                continue;
                            }
                            Source::Face(track) => (false, track),
                            Source::Screen(track) => (true, track),
                        };
                        let view = old.remove(&id).unwrap_or_else(|| View {
                            screen,
                            stream: NativeVideoStream::new(track),
                            last: None,
                            fitted: None,
                        });
                        views.push((id, view));
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ok(false),
            }
        }
        let now = Instant::now();
        let passed = now - at;
        at = now;

        // Taken in either way, so that nothing is left over from while it was shut.
        for (_, view) in &mut views {
            while let Some(Some(frame)) = view.stream.next().now_or_never() {
                view.last = Some(frame);
                view.fitted = None;
            }
        }
        for (stream, line) in sounds.values_mut() {
            while let Some(Some(frame)) = stream.next().now_or_never() {
                line.hear(&frame.data);
            }
        }
        if let Some(mic) = &mut mic {
            mic.heard.try_iter().for_each(|samples| ours.hear(&samples));
            if mic.ear.as_ref().is_some_and(ear::Ear::gone) {
                *mic = Mic::start(mic.uid.take());
            }
        }
        if !open || fresh {
            sounds.values_mut().map(|(_, line)| line).chain([&mut ours]).for_each(|line| *line = Line::default());
            views.iter_mut().for_each(|(_, view)| (view.last, view.fitted) = (None, None));
            return Ok(true);
        }

        film.picture(&lay_out(&mut views), filmed.as_millis() as u64)?;
        filmed += passed;
        ms.store(filmed.as_millis() as u64, Relaxed);
        let due = (filmed.as_millis() as usize / 10).saturating_sub(mixed);
        mixed += due;
        let mut mix = vec![0i16; due * FRAME];
        for (_, line) in sounds.values_mut() {
            add(&mut mix, &line.take(due * FRAME));
        }
        let mut said = ours.take(due * FRAME);
        if mic.is_some() {
            for (played, said) in mix.chunks_mut(FRAME).zip(said.chunks_mut(FRAME)) {
                clean.process_reverse_stream(&mut played.to_vec(), RATE as i32, 1).ok();
                clean.set_stream_delay_ms(0).ok();
                clean.process_stream(said, RATE as i32, 1).ok();
            }
            add(&mut mix, &said);
        }
        if !mix.is_empty() {
            film.sound(&mix)?;
        }
        Ok(true)
    })? {}
    film.finish()
}

fn add(mix: &mut [i16], sound: &[i16]) {
    mix.iter_mut().zip(sound).for_each(|(mix, sound)| *mix = mix.saturating_add(*sound));
}

/// Someone's sound on its way into the mix. It comes unevenly, so a little is kept waiting.
#[derive(Default)]
struct Line {
    waiting: VecDeque<i16>,
    flowing: bool,
}

impl Line {
    const AHEAD: usize = 8 * FRAME;
    /// More only piles up if clocks differ or the Mac was busy. Then it is late, and goes.
    const MOST: usize = 40 * FRAME;

    fn hear(&mut self, samples: &[i16]) {
        self.waiting.extend(samples);
        if self.waiting.len() > Self::MOST {
            self.waiting.drain(..self.waiting.len() - Self::AHEAD);
        }
    }

    fn take(&mut self, count: usize) -> Vec<i16> {
        self.flowing |= self.waiting.len() >= Self::AHEAD;
        let ready = if self.flowing { count.min(self.waiting.len()) } else { 0 };
        let mut taken: Vec<_> = self.waiting.drain(..ready).collect();
        self.flowing &= ready == count;
        taken.resize(count, 0);
        taken
    }
}

/// Where a picture goes: x, y, width and height, all even as colors come in pairs.
type Spot = (u32, u32, u32, u32);

const GAP: u32 = 12;

/// Places for `faces` in the part of the picture from `x` on, as large as they fit.
fn grid(faces: u32, x: u32) -> Vec<Spot> {
    let room = WIDTH - x;
    let fit = |across: u32| {
        let down = faces.div_ceil(across);
        let (w, h) = ((room - GAP * (across + 1)) / across, (HEIGHT - GAP * (down + 1)) / down);
        // Nobody taller than 4:3, nor wider than 16:9.
        (w.min(h * 16 / 9) & !1, h.min(w * 3 / 4) & !1, across, down)
    };
    let Some((w, h, across, down)) = (1..=faces).map(fit).max_by_key(|(w, h, ..)| w * h) else { return vec![] };
    let spot = |i: u32| {
        let row = i / across;
        let here = across.min(faces - row * across);
        let left = x + (room - here * w - (here - 1) * GAP) / 2;
        let top = (HEIGHT - down * h - (down - 1) * GAP) / 2;
        ((left + i % across * (w + GAP)) & !1, (top + row * (h + GAP)) & !1, w, h)
    };
    (0..faces).map(spot).collect()
}

/// One picture of everyone who is seen, or of a shared screen with some of them next to it.
fn lay_out(views: &mut [(String, View)]) -> I420Buffer {
    // ponytail: the first 16, or 4 next to a screen, whoever talks.
    const MOST: usize = 16;
    const BESIDE: usize = 4;
    const SIDE: u32 = 1040;
    let mut picture = I420Buffer::new(WIDTH, HEIGHT);
    let (y, u, v) = picture.data_mut();
    // The window's own blue.
    y.fill(71);
    u.fill(143);
    v.fill(112);
    let mut seen: Vec<_> = views.iter_mut().map(|(_, view)| view).filter(|view| view.last.is_some()).collect();
    // The last one that was shared.
    let screen = seen.iter().rposition(|view| view.screen).map(|i| seen.remove(i));
    seen.retain(|view| !view.screen);
    seen.truncate(if screen.is_some() { BESIDE } else { MOST });
    let spots = grid(seen.len() as u32, if screen.is_some() { SIDE } else { 0 });
    for (view, spot) in seen.iter_mut().zip(&spots) {
        put(&mut picture, view, *spot, true);
    }
    if let Some(screen) = screen {
        let room = if spots.is_empty() { WIDTH } else { SIDE };
        put(&mut picture, screen, (0, 0, room, HEIGHT), false);
    }
    picture
}

/// Shows what fits of it, or all of it unless it is to `fill` the spot.
fn put(picture: &mut I420Buffer, view: &mut View, spot: Spot, fill: bool) {
    let frame = &view.last.as_ref().unwrap().buffer;
    let (w, h) = (frame.width() as f32, frame.height() as f32);
    let (across, down) = (spot.2 as f32 / w, spot.3 as f32 / h);
    let by = if fill { across.max(down) } else { across.min(down) };
    let even = |size: f32| (size.round() as u32).next_multiple_of(2);
    let (w, h) = (even(w * by), even(h * by));
    if view.fitted.as_ref().is_none_or(|(at, _)| *at != spot) {
        view.fitted = Some((spot, scaled(view.last.as_ref().unwrap(), w, h)));
    }
    let fitted = &view.fitted.as_ref().unwrap().1;
    // Half of what is over on each side, in the spot or in the picture.
    let middle = |room: u32, size: u32| ((room.saturating_sub(size) / 2) & !1, (size.saturating_sub(room) / 2) & !1, room.min(size));
    let ((to_x, from_x, w), (to_y, from_y, h)) = (middle(spot.2, w), middle(spot.3, h));
    let (from, from_strides) = (fitted.data(), fitted.strides());
    let to_strides = picture.strides();
    let to = picture.data_mut();
    let planes = [
        (from.0, from_strides.0, to.0, to_strides.0, 1),
        (from.1, from_strides.1, to.1, to_strides.1, 2),
        (from.2, from_strides.2, to.2, to_strides.2, 2),
    ];
    for (from, from_stride, to, to_stride, half) in planes {
        for row in 0..h / half {
            let from_start = ((from_y / half + row) * from_stride + from_x / half) as usize;
            let to_start = (((spot.1 + to_y) / half + row) * to_stride + (spot.0 + to_x) / half) as usize;
            let length = (w / half) as usize;
            to[to_start..][..length].copy_from_slice(&from[from_start..][..length]);
        }
    }
}

/// `frame` in this size, where black is 16 and white 235, not 0 and 255.
fn scaled(frame: &BoxVideoFrame, w: u32, h: u32) -> I420Buffer {
    let mut scaled = frame.buffer.to_i420().scale(w as i32, h as i32);
    if frame.buffer.as_native().is_some_and(full_range) {
        let (y, u, v) = scaled.data_mut();
        y.iter_mut().for_each(|y| *y = (16 + *y as u16 * 219 / 255) as u8);
        [u, v].into_iter().flatten().for_each(|c| *c = (16 + *c as u16 * 224 / 255) as u8);
    }
    scaled
}

fn still(frame: &BoxVideoFrame) -> Still {
    let (width, height) = (frame.buffer.width(), frame.buffer.height());
    let mut data = vec![0; (width * height * 4) as usize];
    let picture = scaled(frame, width, height);
    let ((y, u, v), (y_stride, u_stride, v_stride)) = (picture.data(), picture.strides());
    // Named from the last byte to the first.
    i420_to_abgr(y, y_stride, u, u_stride, v, v_stride, &mut data, width * 4, width as i32, height as i32);
    Still { width, height, data }
}

/// As cameras and what decodes video on a Mac have it.
fn full_range(buffer: &NativeBuffer) -> bool {
    let buffer = buffer.get_cv_pixel_buffer().cast::<CVPixelBuffer>();
    // SAFETY: it is null or a pixel buffer that lives as long as the frame.
    unsafe { buffer.as_ref() }.is_some_and(|buffer| CVPixelBufferGetPixelFormatType(buffer) == kCVPixelFormatType_420YpCbCr8BiPlanarFullRange)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_fits() {
        for x in [0, 1040] {
            for faces in 0..=16 {
                let spots = grid(faces, x);
                assert_eq!(spots.len(), faces as usize);
                for (i, a) in spots.iter().enumerate() {
                    assert!(a.0 >= x && a.0 + a.2 <= WIDTH && a.1 + a.3 <= HEIGHT && a.2 > 0 && a.3 > 0, "{faces}: {a:?}");
                    assert!([a.0, a.1, a.2, a.3].iter().all(|n| n % 2 == 0), "{faces}: {a:?}");
                    let apart = |b: &Spot| a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
                    assert!(spots[i + 1..].iter().all(apart), "{faces}");
                }
            }
        }
    }

    #[test]
    fn sound_waits_a_little_then_flows() {
        let mut line = Line::default();
        line.hear(&[1; FRAME]);
        assert_eq!(line.take(FRAME), [0; FRAME], "not yet");
        line.hear(&[1; Line::AHEAD]);
        for _ in 0..9 {
            assert_eq!(line.take(FRAME), [1; FRAME]);
        }
        assert_eq!(line.take(FRAME), [0; FRAME], "ran out");
        line.hear(&[1; FRAME]);
        assert_eq!(line.take(FRAME), [0; FRAME], "waits again");
        line.hear(&[2; Line::MOST]);
        assert_eq!(line.waiting.len(), Line::AHEAD, "what is late goes");
    }

    #[test]
    fn loud_and_loud_is_not_quiet() {
        let mut mix = [30000, -30000, 5];
        add(&mut mix, &[30000, -30000, 5]);
        assert_eq!(mix, [i16::MAX, i16::MIN, 10]);
    }
}
