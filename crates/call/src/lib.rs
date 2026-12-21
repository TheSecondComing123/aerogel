// Call core. Must not depend on GPUI, so it can run headless.
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use livekit::prelude::*;
use livekit::webrtc::video_frame::BoxVideoFrame;
pub use livekit::webrtc::video_stream::native::NativeVideoStream;
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use tokio::sync::mpsc;

/// Frames that arrived as a decoder-owned CVPixelBuffer, against frames in CPU memory
/// that would need a copy to reach the screen.
#[derive(Default)]
pub struct FrameStats {
    pub native: AtomicU64,
    pub needs_copy: AtomicU64,
}

/// Joins the room and sends a stream for each remote video track. Each stream keeps only
/// the latest frame.
pub fn join(url: String, token: String) -> mpsc::UnboundedReceiver<NativeVideoStream> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run(url, token, tx));
    });
    rx
}

async fn run(url: String, token: String, tx: mpsc::UnboundedSender<NativeVideoStream>) {
    let (_room, mut events) = Room::connect(&url, &token, RoomOptions::default())
        .await
        .expect("connect to room");
    while let Some(event) = events.recv().await {
        if let RoomEvent::TrackSubscribed { track: RemoteTrack::Video(track), .. } = event {
            tx.send(NativeVideoStream::new(track.rtc_track())).ok();
        }
    }
}

/// The frame's CVPixelBuffer, if the decoder produced one. Counts the frame either way.
pub fn pixel_buffer(frame: &BoxVideoFrame, stats: &FrameStats) -> Option<CFRetained<CVPixelBuffer>> {
    let Some(native) = frame.buffer.as_native() else {
        stats.needs_copy.fetch_add(1, Relaxed);
        return None;
    };
    stats.native.fetch_add(1, Relaxed);
    let buffer = NonNull::new(native.get_cv_pixel_buffer().cast())?;
    Some(unsafe { CFRetained::retain(buffer) })
}
