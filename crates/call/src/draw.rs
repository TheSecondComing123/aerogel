//! Drawing on a shared screen. Each stroke is a text stream of its own, encrypted like the chat,
//! with the points as they come. web/src/lib/draw.ts does the same.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use futures_util::StreamExt;
use livekit::prelude::*;
use livekit::{StreamReader, StreamTextOptions, StreamWriter, TextStreamReader};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};

use crate::Event;

pub const TOPIC: &str = "draw";
/// How often what was drawn since goes out.
const EVERY: Duration = Duration::from_millis(33);
/// A mouse held still says so this often, so that its stroke stays.
const STILL: Duration = Duration::from_secs(1);
/// Then whoever drew it is gone.
const GONE: Duration = Duration::from_secs(5);
/// The most points in one stroke, whoever sends it.
const MOST: usize = 5000;
/// Points are whole numbers from 0 to this, across and down the picture.
const SCALE: f32 = 10_000.;

/// More of a stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub stroke: u64,
    /// Who draws. None is us.
    pub by: Option<String>,
    /// Whose screen it is on. None is ours.
    pub on: Option<String>,
    /// The same for everyone in the call.
    pub color: usize,
    /// Across and down the picture, from 0 to 1. The last one again while the mouse is held still.
    pub points: Vec<(f32, f32)>,
}

/// Our stroke, until dropped.
pub type Pen = mpsc::UnboundedSender<(f32, f32)>;

/// Starts a stroke of ours on the screen `on` shares.
pub fn start(room: &Room, on: String, tx: mpsc::UnboundedSender<Event>) -> Pen {
    let (pen, points) = mpsc::unbounded_channel();
    let us = room.local_participant();
    // By place among everyone here, so that no two people draw in the same color.
    let others = room.remote_participants();
    let color = others.keys().filter(|id| **id < us.identity()).count();
    let mark = Mark { stroke: next(), by: None, on: Some(on), color, points: Vec::new() };
    tokio::spawn(async move {
        if let Err(e) = send(us, mark, points, tx).await {
            eprintln!("draw: {e}");
        }
    });
    pen
}

fn next() -> u64 {
    static STROKES: AtomicU64 = AtomicU64::new(0);
    STROKES.fetch_add(1, Relaxed)
}

async fn send(
    us: LocalParticipant,
    mark: Mark,
    mut points: mpsc::UnboundedReceiver<(f32, f32)>,
    tx: mpsc::UnboundedSender<Event>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let attributes = HashMap::from([
        ("on".to_string(), mark.on.clone().unwrap_or_default()),
        ("color".to_string(), mark.color.to_string()),
    ]);
    let options = StreamTextOptions::new_with_topic(TOPIC).with_attributes(attributes);
    let writer = us.stream_text(options);
    tokio::pin!(writer);
    let mut open = None;
    let mut unsent = Vec::new();
    let mut last = None;
    let mut due = Instant::now();
    let mut over = false;
    // Opening takes a moment, and what is drawn meanwhile waits.
    while !over || open.is_none() {
        tokio::select! {
            writer = &mut writer, if open.is_none() => open = Some(writer?),
            point = timeout(STILL, points.recv()), if !over => {
                let fresh: Vec<_> = match point {
                    Ok(Some(point)) => std::iter::once(point).chain(std::iter::from_fn(|| points.try_recv().ok())).collect(),
                    Ok(None) => {
                        over = true;
                        continue;
                    }
                    Err(_) => last.into_iter().collect(),
                };
                last = fresh.last().copied();
                unsent.extend(&fresh);
                // We see our own at once.
                tx.send(Event::Drawn(Mark { points: fresh, ..mark.clone() })).ok();
            }
            () = sleep_until(due), if open.is_some() && !unsent.is_empty() => {
                if let Some(writer) = &open {
                    writer.write(&write(&std::mem::take(&mut unsent))).await?;
                }
                due = Instant::now() + EVERY;
            }
        }
    }
    if let Some(writer) = open {
        if !unsent.is_empty() {
            writer.write(&write(&unsent)).await?;
        }
        writer.close().await?;
    }
    Ok(())
}

/// Someone else's stroke.
pub async fn follow(reader: TextStreamReader, by: String, us: String, tx: mpsc::UnboundedSender<Event>) {
    let info = reader.info();
    let attributes = info.attributes();
    let (Some(on), Some(Ok(color))) = (attributes.get("on"), attributes.get("color").map(|color| color.parse())) else {
        return;
    };
    let on = Some(on.clone()).filter(|on| *on != us);
    let stroke = next();
    let mut reader = reader;
    let mut left = MOST;
    while let Ok(Some(Ok(text))) = timeout(GONE, reader.next()).await {
        let points = read(&text);
        let Some(fewer) = left.checked_sub(points.len().max(1)) else { return };
        left = fewer;
        let mark = Mark { stroke, by: Some(by.clone()), on: on.clone(), color, points };
        if tx.send(Event::Drawn(mark)).is_err() {
            return;
        }
    }
}

fn write(points: &[(f32, f32)]) -> String {
    let whole = |side: f32| (side.clamp(0., 1.) * SCALE).round() as u32;
    points.iter().map(|(x, y)| format!("{},{} ", whole(*x), whole(*y))).collect()
}

fn read(text: &str) -> Vec<(f32, f32)> {
    let part = |side: &str| side.parse::<u32>().ok().map(|side| (side as f32 / SCALE).min(1.));
    text.split_ascii_whitespace()
        .filter_map(|point| {
            let (x, y) = point.split_once(',')?;
            Some((part(x)?, part(y)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes() {
        // web/src/lib/lib.test.ts checks the same.
        assert_eq!(write(&[(0., 1.), (0.25, 2.)]), "0,10000 2500,10000 ");
        assert_eq!(read("0,10000 2500,99999 "), [(0., 1.), (0.25, 1.)]);
        assert_eq!(read("1 a,2 -1,5 ,  7,NaN"), []);
    }
}
