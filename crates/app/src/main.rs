use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use call::FrameStats;
use futures_util::StreamExt;
use gpui::{
    App, Bounds, Context, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, size, surface,
};
use objc2_core_foundation::CFRetained;
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetPixelFormatType};

struct Stage {
    frame: Option<CFRetained<CVPixelBuffer>>,
}

impl Stage {
    fn new(url: String, token: String, cx: &mut Context<Self>) -> Self {
        let stats = Arc::new(FrameStats::default());

        let frame_stats = stats.clone();
        cx.spawn(async move |this, cx| {
            let mut streams = call::join(url, token);
            while let Some(mut stream) = streams.recv().await {
                while let Some(frame) = stream.next().await {
                    let Some(buffer) = call::pixel_buffer(&frame, &frame_stats) else {
                        continue;
                    };
                    if frame_stats.native.load(Relaxed) == 1 {
                        let format = CVPixelBufferGetPixelFormatType(&buffer).to_be_bytes();
                        eprintln!("first frame pixel format: {}", String::from_utf8_lossy(&format));
                    }
                    let alive = this.update(cx, |this, cx| {
                        this.frame = Some(buffer);
                        cx.notify();
                    });
                    if alive.is_err() {
                        return;
                    }
                }
            }
        })
        .detach();

        let executor = cx.background_executor().clone();
        cx.background_executor()
            .spawn(async move {
                loop {
                    executor.timer(Duration::from_secs(2)).await;
                    eprintln!(
                        "frames: native {} needs_copy {}",
                        stats.native.load(Relaxed),
                        stats.needs_copy.load(Relaxed)
                    );
                }
            })
            .detach();

        Self { frame: None }
    }
}

impl Render for Stage {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let stage = div().size_full().bg(gpui::black());
        match &self.frame {
            Some(frame) => stage.child(surface(frame.clone()).size_full()),
            None => stage,
        }
    }
}

fn main() {
    env_logger::init();
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let token = std::env::var("AEROGEL_TOKEN").expect("set AEROGEL_TOKEN");

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.), px(600.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Aerogel".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| Stage::new(url, token, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
