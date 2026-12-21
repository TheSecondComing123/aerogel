// Call core. Must not depend on GPUI, so it can run headless.
mod camera;

use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use livekit::options::{TrackPublishOptions, VideoCodec};
use livekit::prelude::*;
use livekit::webrtc::video_frame::BoxVideoFrame;
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::{RtcVideoSource, VideoResolution};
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

/// Joins the room, publishes the default camera, and sends a stream for each remote video
/// track. Each stream keeps only the latest frame.
pub fn join(url: String, token: String) -> mpsc::UnboundedReceiver<NativeVideoStream> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        // The source spawns a keepalive task, so it needs the runtime entered.
        let _guard = runtime.enter();
        let source = NativeVideoSource::new(
            VideoResolution {
                width: 1280,
                height: 720,
            },
            false,
        );
        let _camera = camera::start(source.clone());
        runtime.block_on(run(url, token, source, tx));
    });
    rx
}

async fn run(
    url: String,
    token: String,
    source: NativeVideoSource,
    tx: mpsc::UnboundedSender<NativeVideoStream>,
) {
    let (room, mut events) = Room::connect(&url, &token, RoomOptions::default())
        .await
        .expect("connect to room");
    let track = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source));
    let options = TrackPublishOptions {
        source: TrackSource::Camera,
        video_codec: VideoCodec::H264,
        ..Default::default()
    };
    room.local_participant()
        .publish_track(LocalTrack::Video(track), options)
        .await
        .expect("publish camera");
    while let Some(event) = events.recv().await {
        if let RoomEvent::TrackSubscribed {
            track: RemoteTrack::Video(track),
            ..
        } = event
        {
            tx.send(NativeVideoStream::new(track.rtc_track())).ok();
        }
    }
}

/// The frame's CVPixelBuffer, if the decoder produced one. Counts the frame either way.
pub fn pixel_buffer(
    frame: &BoxVideoFrame,
    stats: &FrameStats,
) -> Option<CFRetained<CVPixelBuffer>> {
    let Some(native) = frame.buffer.as_native() else {
        stats.needs_copy.fetch_add(1, Relaxed);
        return None;
    };
    stats.native.fetch_add(1, Relaxed);
    let buffer = NonNull::new(native.get_cv_pixel_buffer().cast())?;
    Some(unsafe { CFRetained::retain(buffer) })
}
