//! Drawing on a shared screen. Each line is a text stream of its own, encrypted like the chat,
//! with the points as they come. web/src/lib/draw.ts does the same.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use futures_util::StreamExt;
use livekit::prelude::*;
use livekit::{SendTextOptions, StreamReader, StreamTextOptions, StreamWriter, TextStreamReader};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

use crate::Event;

pub const TOPIC: &str = "draw";
/// How many colors there are.
pub const COLORS: usize = 6;
/// How often what was drawn since goes out.
const EVERY: Duration = Duration::from_millis(33);
/// A mouse held still says so this often, so that its line stays.
const STILL: Duration = Duration::from_secs(1);
/// Then whoever drew it is gone.
const GONE: Duration = Duration::from_secs(5);
/// The most points in one line, whoever sends it.
const MOST: usize = 5000;
/// At most two 9-digit coordinates, a comma and a separator per point.
const MAX_BYTES: usize = 20 * MOST;
/// Points are whole numbers from 0 to this, across and down the picture.
const SCALE: f32 = 10_000.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    #[default]
    Pen,
    Marker,
    Arrow,
    Box,
    /// One point, and what it says there.
    Text,
    /// Takes marks of ours away. It is never sent.
    Eraser,
}

impl Tool {
    pub const ALL: [Self; 6] = [Self::Pen, Self::Marker, Self::Arrow, Self::Box, Self::Text, Self::Eraser];
    /// Those that leave a mark.
    const SENT: [Self; 5] = [Self::Pen, Self::Marker, Self::Arrow, Self::Box, Self::Text];

    /// From one point to another, whatever the way.
    pub fn is_shape(self) -> bool {
        matches!(self, Self::Arrow | Self::Box)
    }

    fn name(self) -> &'static str {
        ["pen", "marker", "arrow", "box", "text", "eraser"][self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub tool: Tool,
    pub color: usize,
    /// From 1 to `rules::ink::SIZES`.
    pub size: u8,
    /// It doesn't fade.
    pub keep: bool,
}

/// More of a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Tells apart the lines of whoever draws them.
    pub line: u64,
    /// Who draws. None is us.
    pub by: Option<String>,
    /// Whose screen it is on. None is ours.
    pub on: Option<String>,
    pub look: Look,
    /// What a text says. Empty for anything else.
    pub text: String,
    /// When its sharer had last wiped the screen, by the sharer's clock. Older builds don't say.
    pub page: Option<u64>,
    /// It starts here.
    pub first: bool,
    /// Across and down the picture, from 0 to 1. The last one again while the mouse is held still.
    pub points: Vec<(f32, f32)>,
}

/// What to take away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    Line(u64),
    /// All by whoever says so.
    Mine,
    /// Only whoever shares the screen can.
    All,
}

/// Tells our marks apart.
static LINES: AtomicU64 = AtomicU64::new(0);

/// Sends what we draw, one thing after another.
pub struct Desk {
    us: String,
    jobs: mpsc::UnboundedSender<Job>,
    tx: mpsc::UnboundedSender<Event>,
    pen: Option<(mpsc::UnboundedSender<(f32, f32)>, Mark)>,
}

enum Job {
    Line(Mark, mpsc::UnboundedReceiver<(f32, f32)>),
    Whole(Mark, Option<String>),
    Say(HashMap<String, String>, Option<String>),
}

impl Desk {
    pub fn new(us: LocalParticipant, tx: mpsc::UnboundedSender<Event>) -> Self {
        let (jobs, mut todo) = mpsc::unbounded_channel();
        let desk = Self { us: us.identity().to_string(), jobs, tx: tx.clone(), pen: None };
        tokio::spawn(async move {
            while let Some(job) = todo.recv().await {
                let sent = match job {
                    Job::Line(mark, points) => send(&us, mark, points, &tx).await,
                    Job::Whole(mark, to) => whole(&us, &mark, to).await,
                    Job::Say(what, to) => say(&us, what, to).await,
                };
                if let Err(e) = sent {
                    eprintln!("draw: {e}");
                }
            }
        });
        desk
    }

    /// Draws to a point on the screen `on` shares.
    pub fn draw(&mut self, on: String, look: Look, page: u64, to: (f32, f32)) {
        let first = self.pen.is_none();
        let (pen, mark) = self.pen.get_or_insert_with(|| {
            let line = LINES.fetch_add(1, Relaxed);
            let mark = Mark { line, by: None, on: Some(on), look, text: String::new(), page: Some(page), first: false, points: Vec::new() };
            let (pen, points) = mpsc::unbounded_channel();
            self.jobs.send(Job::Line(mark.clone(), points)).ok();
            (pen, mark)
        });
        pen.send(to).ok();
        // We see our own at once.
        self.tx.send(Event::Drawn(Mark { first, points: vec![to], ..mark.clone() })).ok();
    }

    pub fn lift(&mut self) {
        self.pen = None;
    }

    /// Puts words at a point on the screen `on` shares.
    pub fn write(&mut self, on: String, look: Look, page: u64, at: (f32, f32), text: String) {
        let line = LINES.fetch_add(1, Relaxed);
        let mark = Mark { line, by: None, on: Some(on), look, text, page: Some(page), first: true, points: vec![at] };
        self.jobs.send(Job::Whole(mark.clone(), None)).ok();
        self.tx.send(Event::Drawn(mark)).ok();
    }

    pub fn cut(&self, on: Option<String>, cut: Cut) {
        let on = on.unwrap_or_else(|| self.us.clone());
        let what = match cut {
            Cut::Line(line) => line.to_string(),
            Cut::Mine => "mine".into(),
            Cut::All => "all".into(),
        };
        self.jobs.send(Job::Say(attributes([("on", on), ("cut", what)]), None)).ok();
    }

    /// Says when we last wiped our screen, to one person or to all.
    pub fn page(&self, page: u64, to: Option<String>) {
        let what = attributes([("on", self.us.clone()), ("page", page.to_string())]);
        self.jobs.send(Job::Say(what, to)).ok();
    }

    /// Has everyone send the lines of theirs that stay.
    pub fn ask(&self) {
        self.jobs.send(Job::Say(attributes([("ask", "1".into())]), None)).ok();
    }

    /// Sends lines once more, to one person or to all. Whoever has them already won't notice.
    pub fn again(&self, to: Option<String>, lines: Vec<Mark>) {
        for line in lines {
            self.jobs.send(Job::Whole(line, to.clone())).ok();
        }
    }
}

type Sent = Result<(), Box<dyn std::error::Error + Send + Sync>>;

async fn say(us: &LocalParticipant, what: HashMap<String, String>, to: Option<String>) -> Sent {
    let to = to.into_iter().map(ParticipantIdentity::from).collect();
    let options = SendTextOptions::new_with_topic(TOPIC).with_attributes(what).with_destination_identities(to);
    us.send_text(" ", options).await?;
    Ok(())
}

async fn whole(us: &LocalParticipant, mark: &Mark, to: Option<String>) -> Sent {
    let to = to.into_iter().map(ParticipantIdentity::from).collect();
    let options = StreamTextOptions::new_with_topic(TOPIC)
        .with_attributes(describe(mark))
        .with_destination_identities(to);
    let writer = us.stream_text(options).await?;
    // In small pieces, or the SDK would cut it anywhere, inside a number too.
    for points in mark.points.chunks(500) {
        writer.write(&write(points)).await?;
    }
    writer.close().await?;
    Ok(())
}

async fn send(
    us: &LocalParticipant,
    mark: Mark,
    mut points: mpsc::UnboundedReceiver<(f32, f32)>,
    tx: &mpsc::UnboundedSender<Event>,
) -> Sent {
    let options = StreamTextOptions::new_with_topic(TOPIC).with_attributes(describe(&mark));
    let writer = us.stream_text(options).await?;
    let mut last = None;
    loop {
        let mut unsent = Vec::new();
        match timeout(STILL, points.recv()).await {
            Ok(Some(point)) => unsent.push(point),
            Ok(None) => break,
            Err(_) => {
                unsent.extend(last);
                tx.send(Event::Drawn(Mark { points: unsent.clone(), ..mark.clone() })).ok();
            }
        }
        unsent.extend(std::iter::from_fn(|| points.try_recv().ok()));
        last = unsent.last().copied();
        if mark.look.tool.is_shape() && unsent.len() > 2 {
            unsent.drain(1..unsent.len() - 1);
        }
        writer.write(&write(&unsent)).await?;
        sleep(EVERY).await;
    }
    writer.close().await?;
    Ok(())
}

/// Something about drawing from someone else. Read at once, so that it stays in order.
pub fn hear(reader: TextStreamReader, by: String, us: &str, tx: &mpsc::UnboundedSender<Event>) {
    let said = reader.info().attributes();
    match understand(&said, &by) {
        Some(Said::Ask) => drop(tx.send(Event::Asked(by))),
        Some(Said::Cut(on, cut)) => {
            let on = Some(on).filter(|on| on != us);
            tx.send(Event::Cut { by, on, cut }).ok();
        }
        Some(Said::Page(on, page)) => drop(tx.send(Event::Paged { on, page })),
        Some(Said::Line(on, line, look, text)) => {
            let page = said.get("page").and_then(|page| digits(page, 15));
            let on = Some(on).filter(|on| on != us);
            let mark = Mark { line, by: Some(by), on, look, text, page, first: true, points: Vec::new() };
            if tx.send(Event::Drawn(mark.clone())).is_ok() {
                tokio::spawn(follow(reader, Mark { first: false, ..mark }, tx.clone()));
            }
        }
        None => {}
    }
}

async fn follow(mut reader: TextStreamReader, mark: Mark, tx: mpsc::UnboundedSender<Event>) {
    let mut left = MOST;
    let mut bytes = MAX_BYTES;
    while let Ok(Some(Ok(text))) = timeout(GONE, reader.next()).await {
        let Some(fewer) = bytes.checked_sub(text.len().max(1)) else { return };
        bytes = fewer;
        let points = read(&text);
        let Some(fewer) = left.checked_sub(points.len().max(1)) else { return };
        left = fewer;
        if tx.send(Event::Drawn(Mark { points, ..mark.clone() })).is_err() {
            return;
        }
    }
}

fn attributes<const N: usize>(all: [(&str, String); N]) -> HashMap<String, String> {
    all.into_iter().map(|(key, value)| (key.to_string(), value)).collect()
}

fn describe(mark: &Mark) -> HashMap<String, String> {
    let flag = |on: bool| (if on { "1" } else { "0" }).to_string();
    let mut all = attributes([
        ("on", mark.on.clone().unwrap_or_default()),
        ("line", mark.line.to_string()),
        ("tool", mark.look.tool.name().into()),
        ("color", mark.look.color.to_string()),
        ("size", mark.look.size.to_string()),
        // For builds that know two sizes.
        ("thick", flag(mark.look.size > rules::ink::THIN)),
        ("keep", flag(mark.look.keep)),
    ]);
    if mark.look.tool == Tool::Text {
        all.insert("text".into(), mark.text.clone());
    }
    all.extend(mark.page.map(|page| ("page".into(), page.to_string())));
    all
}

#[derive(Debug, PartialEq)]
enum Said {
    Ask,
    Cut(String, Cut),
    Page(String, u64),
    Line(String, u64, Look, String),
}

/// Interpret the attributes identically to the web client.
fn understand(said: &HashMap<String, String>, by: &str) -> Option<Said> {
    if let Some(ask) = said.get("ask") {
        return (ask == "1").then_some(Said::Ask);
    }
    let on = said.get("on").filter(|on| !on.is_empty())?.clone();
    if let Some(cut) = said.get("cut") {
        let cut = read_cut(cut, by == on)?;
        return Some(Said::Cut(on, cut));
    }
    let page = said.get("page").and_then(|page| digits(page, 15));
    if let (false, Some(page)) = (said.contains_key("tool"), page) {
        return (by == on).then_some(Said::Page(on, page));
    }
    let (line, look) = read_look(said)?;
    let text = said.get("text").filter(|_| look.tool == Tool::Text).map(|text| rules::ink::label(text)).unwrap_or_default();
    // Words, or it isn't a text.
    (text.is_empty() != (look.tool == Tool::Text)).then_some(Said::Line(on, line, look, text))
}

fn read_look(said: &HashMap<String, String>) -> Option<(u64, Look)> {
    let flag = |key| said.get(key).is_some_and(|value| value == "1");
    let tool = said.get("tool")?;
    let look = Look {
        tool: Tool::SENT.into_iter().find(|known| known.name() == tool)?,
        color: digits(said.get("color")?, 1).map(|color| color as usize).filter(|color| *color < COLORS)?,
        size: match said.get("size") {
            Some(size) => digits(size, 1).map(|size| size as u8).filter(|size| (1..=rules::ink::SIZES).contains(size))?,
            None => rules::ink::of_old(flag("thick")),
        },
        keep: flag("keep"),
    };
    Some((digits(said.get("line")?, 15)?, look))
}

fn read_cut(cut: &str, sharer: bool) -> Option<Cut> {
    match cut {
        "mine" => Some(Cut::Mine),
        "all" => sharer.then_some(Cut::All),
        line => digits(line, 15).map(Cut::Line),
    }
}

fn write(points: &[(f32, f32)]) -> String {
    let whole = |side: f32| (side.clamp(0., 1.) * SCALE).round() as u32;
    points.iter().map(|(x, y)| format!("{},{} ", whole(*x), whole(*y))).collect()
}

/// Only whole decimal numbers, with the same bounds as the web client.
fn digits(text: &str, most: usize) -> Option<u64> {
    ((1..=most).contains(&text.len()) && text.bytes().all(|digit| digit.is_ascii_digit()))
        .then(|| text.parse().unwrap())
}

fn read(text: &str) -> Vec<(f32, f32)> {
    let part = |side: &str| digits(side, 9).map(|side| (side as f32 / SCALE).min(1.));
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
        assert_eq!(write(&[(0., 1.), (0.25, 2.)]), "0,10000 2500,10000 ");
        let look = Look { tool: Tool::Arrow, color: 5, size: 7, keep: false };
        let mark = Mark { line: 7, by: None, on: Some("ana".into()), look, text: "no".into(), page: Some(3), first: false, points: Vec::new() };
        assert_eq!(understand(&describe(&mark), "ben"), Some(Said::Line("ana".into(), 7, look, String::new())));
        assert_eq!(describe(&mark)["thick"], "1", "for older builds");
        let look = Look { tool: Tool::Text, color: 0, size: 3, keep: true };
        let mark = Mark { look, text: " hi\u{202e} there\n".into(), ..mark };
        assert_eq!(understand(&describe(&mark), "ben"), Some(Said::Line("ana".into(), 7, look, "hi there".into())));
        assert_eq!(understand(&describe(&Mark { look: Look { tool: Tool::Eraser, ..look }, ..mark }), "ben"), None);
    }

    #[test]
    fn shared_wire_contract() {
        use serde_json::{Value, json};
        let cases: Value = serde_json::from_str(include_str!("../../../contracts/call.json")).unwrap();
        for case in cases["drawPoints"].as_array().unwrap() {
            let text = case[0].as_str().unwrap();
            let points: Vec<_> = read(text).into_iter().map(|(x, y)| {
                [(x * SCALE).round() as u32, (y * SCALE).round() as u32]
            }).collect();
            assert_eq!(json!(points), case[1], "{text:?}");
        }
        for case in cases["drawMetadata"].as_array().unwrap() {
            let attrs: HashMap<String, String> = serde_json::from_value(case[0].clone()).unwrap();
            let by = case[1].as_str().unwrap();
            let got = match understand(&attrs, by) {
                None => Value::Null,
                Some(Said::Ask) => json!({"ask": true}),
                Some(Said::Cut(on, cut)) => {
                    let cut = match cut {
                        Cut::Line(line) => json!(line),
                        Cut::Mine => json!("mine"),
                        Cut::All => json!("all"),
                    };
                    json!({"on": on, "cut": cut})
                }
                Some(Said::Page(on, page)) => json!({"on": on, "page": page}),
                Some(Said::Line(on, line, look, text)) => {
                    let mut said = json!({
                        "on": on, "line": line, "look": {
                            "tool": look.tool.name(), "color": look.color, "size": look.size, "keep": look.keep,
                        }
                    });
                    if look.tool == Tool::Text {
                        said["text"] = json!(text);
                    }
                    if let Some(page) = attrs.get("page") {
                        said["page"] = json!(digits(page, 15));
                    }
                    said
                }
            };
            assert_eq!(got, case[2], "{attrs:?}");
        }
        for case in cases["drawLabels"].as_array().unwrap() {
            assert_eq!(rules::ink::label(case[0].as_str().unwrap()), case[1].as_str().unwrap(), "{case}");
        }
        for case in cases["drawWheel"].as_array().unwrap() {
            let mut wheel = rules::ink::Wheel::default();
            let turn = |turn: &Value| wheel.turn(turn[0].as_f64().unwrap() as f32, turn[1].as_bool().unwrap(), turn[2].as_f64().unwrap());
            let sizes: Vec<i8> = case[0].as_array().unwrap().iter().map(turn).collect();
            assert_eq!(json!(sizes), case[1], "{case}");
        }
    }
}
