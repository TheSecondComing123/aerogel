//! Drawing on a shared screen: on the picture of it here, and over the real one if it is ours.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use call::{Cut, Look, Tool};
use gpui::{
    AnyWindowHandle, App, Bounds, Canvas, Context, CursorStyle, Entity, HitboxBehavior, LineCap, LineJoin, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions, Task,
    Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, canvas, div, point, prelude::*, px,
    rgb, size,
};
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CGPoint, CGRect};

use crate::bubbles::ns_window;
use crate::kept::Kept;
use crate::sign::now_ms;
use crate::{COME_BACK, Stage, hidden};

/// Seen on anything, and told apart. The same in web/src/lib/draw.ts.
pub const COLORS: [u32; call::COLORS] = [0xfe640b, 0x1e66f5, 0x40a02b, 0xea76cb, 0xdf8e1d, 0x179299];
/// How long a line stays, and then takes to fade.
const STAYS: Duration = Duration::from_secs(3);
const FADES: Duration = Duration::from_millis(500);
/// Limits on what someone can make us draw: in all, and what stays of one person's.
const MOST: usize = 400;
const KEEPS: usize = 100;
/// Between two pictures of a fade.
const FRAME: Duration = Duration::from_millis(16);
/// How often someone can have us send everything again.
const AGAIN: Duration = Duration::from_secs(5);
/// The mouse moves this far before it draws with the tools closed, or a click would leave a dot.
const SLACK: f64 = 4.;

pub struct Drawing {
    lines: Vec<Line>,
    /// Where our mouse is on the picture, while it draws.
    pub pen: Option<(f32, f32)>,
    pub tool: Tool,
    pub thick: bool,
    /// None until one is picked.
    pub color: Option<usize>,
    /// Draws with the pen, but its lines fade.
    pub laser: bool,
    /// The tool that isn't the pen or the laser and has a place in the bar.
    pub third: Tool,
    /// The bar has the tools.
    pub open: bool,
    /// Where the mouse went down with the tools closed.
    down: Option<Point<Pixels>>,
    /// The colors are open.
    pub inking: bool,
    /// The list of the other tools is.
    pub more: bool,
    /// Our id in the call.
    pub us: String,
    /// Whom we last sent our lines, and when.
    answered: HashMap<String, Instant>,
    /// When each sharer last wiped their screen. None is ours.
    pages: HashMap<Option<String>, u64>,
    /// Whom we told that their line was older than our wipe, and which.
    behind: HashMap<String, u64>,
    /// Who gets them once our line is done.
    waiting: Vec<String>,
    /// Screens that went and may be back: whose, the name of its track, and the wait until what is on it is forgotten.
    held: HashMap<String, (String, Option<Task<()>>)>,
    /// Takes lines away again. None without any that fade.
    fading: Option<Task<()>>,
    /// Lets the lines of others grow. None once all of them is on show.
    gliding: Option<Task<()>>,
    /// Lies over what we share, while there is something on it.
    pub cover: Option<AnyWindowHandle>,
    opening: Option<Task<()>>,
}

impl Drawing {
    pub fn new(kept: &Kept) -> Self {
        let tool = |kept: Option<usize>| kept.and_then(|tool| Tool::ALL.get(tool).copied());
        Self {
            lines: Vec::new(),
            pen: None,
            tool: tool(kept.tool).unwrap_or_default(),
            thick: kept.thick,
            color: kept.color.filter(|color| *color < call::COLORS),
            laser: false,
            third: tool(kept.third).filter(|tool| *tool != Tool::Pen).unwrap_or(Tool::Marker),
            open: false,
            down: None,
            inking: false,
            more: false,
            us: String::new(),
            answered: HashMap::new(),
            pages: HashMap::new(),
            behind: HashMap::new(),
            waiting: Vec::new(),
            held: HashMap::new(),
            fading: None,
            gliding: None,
            cover: None,
            opening: None,
        }
    }

    /// The call is over.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.pen = None;
        self.close();
        self.answered.clear();
        self.pages.clear();
        self.behind.clear();
        self.waiting.clear();
        self.held.clear();
    }

    /// Someone is gone, and so is what they drew. What is on their screen waits, if that may be back.
    pub fn forget(&mut self, id: &str) {
        // They may be right back, having kept none of what we told them.
        self.answered.remove(id);
        self.behind.remove(id);
        let held = self.held.contains_key(id);
        self.lines.retain(|line| line.by.as_deref() != Some(id) && (held || line.on.as_deref() != Some(id)));
    }

    pub fn forget_screen(&mut self, on: &str) {
        self.drop_lines(on);
        self.close();
    }

    fn drop_lines(&mut self, on: &str) {
        self.lines.retain(|line| line.on.as_deref() != Some(on));
    }

    /// The next line is one that stays.
    pub fn close(&mut self) {
        (self.open, self.laser, self.inking, self.more, self.down) = (false, false, false, false, None);
    }

    /// Lines of ours that stay, on `on`'s screen.
    fn ours<'a>(&'a self, on: &'a str) -> impl DoubleEndedIterator<Item = &'a Line> {
        self.lines.iter().filter(move |line| line.look.keep && line.by.is_none() && line.on.as_deref() == Some(on))
    }

    /// There is something to undo on `on`'s screen.
    pub fn has_ours(&self, on: &str) -> bool {
        self.ours(on).next().is_some()
    }

    /// What stays on `on`'s screen, and may be kept.
    pub fn taped(&self, on: &Option<String>, recording: u64) -> Vec<Line> {
        self.lines.iter().filter(|line| line.look.keep && line.taped == Some(recording) && line.on == *on).cloned().collect()
    }

    /// Something stays on our screen.
    pub fn marked(&self) -> bool {
        self.lines.iter().any(|line| line.look.keep && line.on.is_none())
    }
}

#[derive(Clone)]
pub struct Line {
    /// Unique among those of `by`.
    id: u64,
    /// Who drew it. None is us.
    by: Option<String>,
    /// Whose screen it is on. None is ours.
    on: Option<String>,
    pub look: Look,
    /// The page of the screen it was drawn on, if they said.
    page: Option<u64>,
    pub points: Vec<(f32, f32)>,
    /// What came of someone else's and isn't on show yet.
    late: Vec<(f32, f32)>,
    /// When it last grew.
    at: Instant,
    /// The recording during which all of it was drawn.
    taped: Option<u64>,
}

/// A continuation or replay can't make an old or unconsented line eligible again.
fn still_taped(previous: Option<u64>, now: Option<u64>) -> Option<u64> {
    previous.filter(|old| Some(*old) == now)
}

/// How many of the points that wait go on show with a picture. The site does the same, web/src/lib/draw.ts.
fn step(late: usize) -> usize {
    // A whole line, sent once more.
    if late > 200 { late } else { late.div_ceil(6) }
}

impl Line {
    fn grow(&mut self, most: usize) {
        self.points.extend(self.late.drain(..most.min(self.late.len())));
        if self.look.tool.is_shape() && self.points.len() > 2 {
            self.points.drain(1..self.points.len() - 1);
        }
    }

    #[cfg(test)]
    pub fn new(look: Look, points: Vec<(f32, f32)>) -> Self {
        Self { id: 0, by: None, on: None, look, page: None, points, late: vec![], at: Instant::now(), taped: Some(0) }
    }

    fn opacity(&self, now: Instant) -> f32 {
        if self.look.keep {
            return 1.;
        }
        let over = now.saturating_duration_since(self.at + STAYS);
        1. - (over.as_secs_f32() / FADES.as_secs_f32()).min(1.)
    }

    pub fn width(&self) -> f32 {
        match (self.look.tool, self.look.thick) {
            (Tool::Marker, false) => 14.,
            (Tool::Marker, true) => 24.,
            (_, false) => 4.,
            (_, true) => 8.,
        }
    }

    fn paint(&self, area: Bounds<Pixels>, now: Instant, window: &mut Window) {
        let at = |(x, y): &(f32, f32)| area.origin + point(area.size.width * *x, area.size.height * *y);
        let points: Vec<_> = self.points.iter().map(at).collect();
        let (color, width, opacity) = (rgb(COLORS[self.look.color % COLORS.len()]), self.width(), self.opacity(now));
        let marker = [(width, Rgba { a: 0.4 * opacity, ..color })];
        // White around it, or orange is lost on orange.
        let edged = [(width + 3., Rgba { a: opacity, ..rgb(0xffffff) }), (width, Rgba { a: opacity, ..color })];
        let layers: &[_] = if self.look.tool == Tool::Marker { &marker } else { &edged };
        for (stroke, color) in layers {
            match points[..] {
                [] => {}
                // A click.
                [point] => {
                    let bounds = Bounds::centered_at(point, size(px(*stroke), px(*stroke)));
                    window.paint_quad(gpui::fill(bounds, *color).corner_radii(px(stroke / 2.)));
                }
                _ => {
                    let options = StrokeOptions {
                        line_width: *stroke,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Default::default()
                    };
                    let mut path = PathBuilder::default().with_style(PathStyle::Stroke(options));
                    for step in trace(self.look.tool, &points, width) {
                        match step {
                            Step::Move(to) => path.move_to(to),
                            Step::Line(to) => path.line_to(to),
                            Step::Curve(to, by) => path.curve_to(to, by),
                            Step::Close => path.close(),
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, *color);
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Step {
    Move(Point<Pixels>),
    Line(Point<Pixels>),
    /// To the first, bent towards the second.
    Curve(Point<Pixels>, Point<Pixels>),
    Close,
}

/// `points` are two at least.
pub fn trace(tool: Tool, points: &[Point<Pixels>], width: f32) -> Vec<Step> {
    use Step::{Close, Curve, Line, Move};
    let (first, last) = (points[0], points[points.len() - 1]);
    let mut path = vec![Move(first)];
    match tool {
        Tool::Pen | Tool::Marker => {
            path.extend(points[1..].windows(2).map(|pair| Curve(pair[0] + (pair[1] - pair[0]) * 0.5, pair[0])));
            path.push(Line(last));
        }
        Tool::Arrow => {
            path.push(Line(last));
            if let Some([one, two]) = head(first, last, width) {
                path.extend([Move(one), Line(last), Line(two)]);
            }
        }
        Tool::Box => path.extend([Line(point(last.x, first.y)), Line(last), Line(point(first.x, last.y)), Close]),
    }
    path
}

/// Where the two ends of an arrow's head are.
fn head(from: Point<Pixels>, to: Point<Pixels>, width: f32) -> Option<[Point<Pixels>; 2]> {
    let shaft = (from - to).map(f32::from);
    let length = shaft.x.hypot(shaft.y);
    let scale = (4. * width + 8.).min(length) / length;
    let (sin, cos) = 28_f32.to_radians().sin_cos();
    let wing = |sin: f32| to + point(px((shaft.x * cos - shaft.y * sin) * scale), px((shaft.x * sin + shaft.y * cos) * scale));
    (length > 0.).then(|| [wing(sin), wing(-sin)])
}

impl Stage {
    /// Someone's line got longer, or ours did.
    pub fn drawn(&mut self, mark: call::Mark, cx: &mut Context<Self>) {
        let wiped = self.drawing.pages.get(&mark.on).copied().unwrap_or(0);
        if mark.first && mark.page.is_some_and(|page| page < wiped) {
            // From before we wiped our screen, so they missed that.
            if let (None, Some(by)) = (mark.on, mark.by)
                && self.drawing.behind.insert(by.clone(), wiped) != Some(wiped)
            {
                self.call.page(wiped, Some(by));
            }
            return;
        }
        let now = cx.background_executor().now();
        let taped = self.drawing_period().map(|(recording, _)| recording);
        let page = mark.look.keep.then(|| mark.on.clone());
        let lines = &mut self.drawing.lines;
        let known = lines.iter().position(|line| line.id == mark.line && line.by == mark.by);
        if mark.first {
            // Sent once more.
            let taped = match known {
                Some(i) => still_taped(lines.remove(i).taped, taped),
                None => taped,
            };
            let mut theirs = lines.iter().enumerate().filter(|(_, line)| line.look.keep && line.by == mark.by);
            let oldest = theirs.next().map(|(i, _)| i);
            if mark.look.keep && theirs.count() + 1 >= KEEPS {
                oldest.map(|i| lines.remove(i));
            }
            if lines.len() >= MOST {
                lines.remove(lines.iter().position(|line| !line.look.keep).unwrap_or(0));
            }
            lines.push(Line { id: mark.line, by: mark.by, on: mark.on, look: mark.look, page: mark.page, points: mark.points, late: vec![], at: now, taped });
        } else if let Some(i) = known {
            let line = &mut lines[i];
            line.late.extend(mark.points);
            line.taped = still_taped(line.taped, taped);
            line.at = now;
            match line.by {
                // Ours is at the mouse at once.
                None => line.grow(usize::MAX),
                Some(_) if self.drawing.gliding.is_none() => self.drawing.gliding = Some(self.glide(cx)),
                Some(_) => {}
            }
        }
        if self.drawing.fading.is_none() {
            self.drawing.fading = Some(self.fade_lines(cx));
        }
        self.cover(cx);
        if let Some(on) = page {
            self.keep_page(&on, cx);
        }
    }

    /// Points come in batches, and on a bad line many at once. This way the lines of others still grow evenly.
    fn glide(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let more = this.update(cx, |this, cx| {
                    let mut pages = vec![];
                    for line in this.drawing.lines.iter_mut().filter(|line| !line.late.is_empty()) {
                        line.grow(step(line.late.len()));
                        if line.look.keep && line.late.is_empty() {
                            pages.push(line.on.clone());
                        }
                    }
                    pages.iter().for_each(|on| this.keep_page(on, cx));
                    let more = this.drawing.lines.iter().any(|line| !line.late.is_empty());
                    if !more {
                        this.drawing.gliding = None;
                    }
                    this.cover(cx);
                    cx.notify();
                    more
                });
                let Ok(true) = more else { return };
                cx.background_executor().timer(FRAME).await;
            }
        })
    }

    fn fade_lines(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let lines = &mut this.drawing.lines;
                    lines.retain(|line| line.opacity(now) > 0.);
                    let fading = lines.iter().filter(|line| !line.look.keep);
                    let next = fading.map(|line| (line.at + STAYS).saturating_duration_since(now)).min();
                    if next.is_none() {
                        this.drawing.fading = None;
                    }
                    this.cover(cx);
                    cx.notify();
                    next
                });
                let Ok(Some(next)) = next else { return };
                cx.background_executor().timer(next.max(FRAME)).await;
            }
        })
    }

    /// Takes away what was drawn on our screen.
    pub fn wipe(&mut self, cx: &mut Context<Self>) {
        self.drawing.lines.retain(|line| line.on.is_some());
        self.turn_page(&None);
        self.cover(cx);
    }

    /// Someone takes lines away, or we do.
    pub fn cut(&mut self, by: Option<String>, on: Option<String>, cut: Cut, cx: &mut Context<Self>) {
        self.drawing.lines.retain(|line| {
            line.on != on
                || match cut {
                    Cut::Line(id) => line.by != by || line.id != id,
                    Cut::Mine => line.by != by,
                    Cut::All => false,
                }
        });
        self.taken(on, !matches!(cut, Cut::Line(_)), cx);
    }

    /// Someone wiped their screen then, maybe while we were cut off.
    pub fn paged(&mut self, on: String, page: u64, cx: &mut Context<Self>) {
        let on = Some(on);
        if self.drawing.pages.get(&on).is_some_and(|known| page <= *known) {
            return;
        }
        self.drawing.pages.insert(on.clone(), page);
        self.drawing.lines.retain(|line| line.on != on || line.page.is_none_or(|drawn| drawn >= page));
        self.taken(on, true, cx);
    }

    /// Lines are gone from `on`'s screen.
    fn taken(&mut self, on: Option<String>, many: bool, cx: &mut Context<Self>) {
        let empty = self.drawing.taped(&on, self.tape.generation).is_empty();
        match many && empty {
            // It would show on the next page.
            true => self.turn_page(&on),
            false => self.keep_page(&on, cx),
        }
        self.cover(cx);
        cx.notify();
    }

    pub fn undo(&mut self, on: &str, cx: &mut Context<Self>) {
        let last = self.drawing.ours(on).next_back().map(|line| line.id);
        if let Some(id) = last {
            self.call.cut(Some(on.into()), Cut::Line(id));
            self.cut(None, Some(on.into()), Cut::Line(id), cx);
        }
    }

    /// Ours from someone's screen, or everything from ours.
    pub fn clear_lines(&mut self, on: Option<String>, cx: &mut Context<Self>) {
        let cut = if on.is_some() { Cut::Mine } else { Cut::All };
        self.call.cut(on.clone(), cut);
        if on.is_none() {
            // Whoever is cut off hears of it by the page, once back.
            let next = self.drawing.pages.get(&None).map_or(0, |page| page + 1);
            let page = next.max(now_ms());
            self.drawing.pages.insert(None, page);
            self.call.page(page, None);
        }
        self.cut(None, on, cut, cx);
    }

    /// Someone is new here, or was cut off.
    pub fn asked_for_lines(&mut self, by: String, cx: &App) {
        let now = cx.background_executor().now();
        if self.drawing.answered.get(&by).is_some_and(|at| now - *at < AGAIN) {
            return;
        }
        self.drawing.answered.insert(by.clone(), now);
        if let Some(&page) = self.drawing.pages.get(&None) {
            self.call.page(page, Some(by.clone()));
        }
        self.drawing.waiting.push(by);
        self.answer();
    }

    fn answer(&mut self) {
        // The line being drawn would be cut short.
        if self.drawing.pen.is_none() {
            for by in std::mem::take(&mut self.drawing.waiting) {
                self.call.again(Some(by.clone()), self.staying(Some(&by)));
            }
        }
    }

    /// Our lines that stay, for `to` or for everyone. What waits for a screen is only for its owner.
    pub fn staying(&self, to: Option<&str>) -> Vec<call::Mark> {
        let waits = |on: &str| self.drawing.held.contains_key(on) && to != Some(on);
        let ours = self.drawing.lines.iter().filter(|line| line.look.keep && line.by.is_none() && !line.on.as_deref().is_some_and(waits));
        ours.map(|line| call::Mark {
            line: line.id,
            by: None,
            on: line.on.clone(),
            look: line.look,
            page: line.page,
            first: true,
            points: line.points.clone(),
        })
        .collect()
    }

    /// We were cut off, and others may have missed our lines. For theirs we ask along with their hands.
    pub fn catch_up(&mut self) {
        self.call.again(None, self.staying(None));
    }

    /// Has the others send their lines again.
    pub fn ask_lines(&mut self) {
        self.drawing.lines.retain(|line| line.by.is_none());
        self.call.ask();
    }

    /// A screen is gone. That may be its owner's connection starting over, or ours, so what is on it
    /// waits, shown on nothing, for a screen of theirs under the same name.
    pub fn screen_gone(&mut self, on: &str, capture: &str) {
        // Older builds name every screen alike, and only while we are cut off is that enough.
        if self.state == call::State::Reconnecting || capture.starts_with("screen ") {
            self.drawing.close();
            self.drawing.held.insert(on.into(), (capture.into(), None));
        } else {
            self.drawing.forget_screen(on);
        }
    }

    pub fn screen_back(&mut self, on: &str, capture: &str) {
        let Some((was, _)) = self.drawing.held.remove(on) else { return };
        if was != capture {
            self.drawing.drop_lines(on);
        } else if self.state == call::State::Connected {
            // We didn't send these again before we knew it was the same screen.
            let mut ours = self.staying(None);
            ours.retain(|line| line.on.as_deref() == Some(on));
            self.call.again(None, ours);
        }
    }

    /// Starts the wait for what is held. It does not run while we are cut off.
    pub fn time_held(&mut self, cx: &mut Context<Self>) {
        let cut_off = self.state == call::State::Reconnecting;
        for (on, (_, wait)) in &mut self.drawing.held {
            if cut_off {
                *wait = None;
            } else if wait.is_none() {
                let on = on.clone();
                *wait = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(COME_BACK).await;
                    this.update(cx, |this, _| {
                        this.drawing.held.remove(&on);
                        this.drawing.drop_lines(&on);
                    })
                    .ok();
                }));
            }
        }
    }

    pub fn known_as(&mut self, us: String) {
        self.drawing.us = us;
    }

    /// The one picked, or else by our place among everyone here, so that no two people have the same.
    pub fn color(&self) -> usize {
        let place = || self.tiles.iter().filter(|tile| tile.id < self.drawing.us).count() % call::COLORS;
        self.drawing.color.unwrap_or_else(place)
    }

    /// Ends our line.
    pub fn lift(&mut self) {
        self.drawing.down = None;
        if self.drawing.pen.take().is_some() {
            self.call.lift();
            self.answer();
        }
    }

    /// The lines on someone's screen, and our mouse on it. It fills the picture.
    pub fn sheet(&self, on: &str, cx: &mut Context<Self>) -> Canvas<gpui::Hitbox> {
        let lines: Vec<_> = self.drawing.lines.iter().filter(|line| line.on.as_deref() == Some(on)).cloned().collect();
        let look = Look {
            tool: if self.drawing.laser { Tool::Pen } else { self.drawing.tool },
            color: self.color(),
            thick: self.drawing.thick,
            keep: !self.drawing.laser,
        };
        let (stage, on, open) = (cx.entity().downgrade(), on.to_string(), self.drawing.open);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let now = cx.background_executor().now();
                lines.iter().for_each(|line| line.paint(bounds, now, window));
                if open {
                    window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
                }
                let draw = move |this: &mut Self, mouse: Point<Pixels>| {
                    let part = |at: Pixels, of: Pixels| (at / of).clamp(0., 1.);
                    let mouse = mouse - bounds.origin;
                    let to = (part(mouse.x, bounds.size.width), part(mouse.y, bounds.size.height));
                    if this.drawing.pen.replace(to) != Some(to) {
                        let page = this.drawing.pages.get(&Some(on.clone())).copied().unwrap_or(0);
                        this.call.draw(on.clone(), look, page, to);
                    }
                };
                let (this, start) = (stage.clone(), draw.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                        // The keyboard stays where it was.
                        window.prevent_default();
                        this.update(cx, |this, _| {
                            this.lift();
                            match this.drawing.open {
                                true => start(this, event.position),
                                false => this.drawing.down = Some(event.position),
                            }
                        })
                        .ok();
                    }
                });
                let this = stage.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        this.update(cx, |this, cx| match (event.pressed_button, this.drawing.down) {
                            (Some(MouseButton::Left), Some(down)) if (event.position - down).magnitude() > SLACK => {
                                (this.drawing.open, this.drawing.down) = (true, None);
                                draw(this, down);
                                draw(this, event.position);
                                cx.notify();
                            }
                            _ if this.drawing.pen.is_none() => {}
                            (Some(MouseButton::Left), _) => draw(this, event.position),
                            // Let go where we couldn't see it.
                            _ => this.lift(),
                        })
                        .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        stage.update(cx, |this, _| this.lift()).ok();
                    }
                });
            },
        )
    }

    /// Opens the window over what we share when there is something to show on it, or closes it.
    fn cover(&mut self, cx: &mut Context<Self>) {
        let wanted = self.drawing.lines.iter().any(|line| line.on.is_none());
        if !wanted {
            self.drawing.opening = None;
            if let Some(cover) = self.drawing.cover.take() {
                cx.defer(move |cx| drop(cover.update(cx, |_, window, _| window.remove_window())));
            }
        } else if self.drawing.cover.is_none() && self.drawing.opening.is_none() && call::shared_area().is_some() {
            let stage = cx.entity();
            // The window needs the stage, which is busy until this returns.
            self.drawing.opening = Some(cx.spawn(async move |_, cx| {
                if let Err(e) = cx.update(|cx| open(stage, cx)).await {
                    eprintln!("draw: {e}");
                }
            }));
        }
    }
}

/// Lets clicks through to what is under it.
struct Cover(Entity<Stage>);

fn open(stage: Entity<Stage>, cx: &mut App) -> Task<gpui::Result<gpui::WindowHandle<Cover>>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(Point::default(), size(px(100.), px(100.))))),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::PopUp,
        titlebar: None,
        focus: false,
        show: !hidden(),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let native = ns_window(window);
        native.setIgnoresMouseEvents(true);
        native.setHasShadow(false);
        let handle = Window::window_handle(window);
        stage.update(cx, |stage, cx| {
            stage.drawing.cover = Some(handle);
            stage.drawing.opening = None;
            // The lines may be gone already.
            stage.cover(cx);
        });
        cx.new(|cx| {
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            Cover(stage)
        })
    })
}

/// `area`, which counts from the top left of the first screen, as windows count: from its bottom left.
fn frame(area: CGRect) -> Option<CGRect> {
    let screens = NSScreen::screens(MainThreadMarker::new()?);
    let y = screens.firstObject()?.frame().size.height - area.origin.y - area.size.height;
    Some(CGRect::new(CGPoint::new(area.origin.x, y), area.size))
}

impl Render for Cover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let area = call::shared_area();
        let ours = self.0.read(cx).drawing.lines.iter().filter(|line| line.on.is_none());
        // Nothing while it is minimized or on another desktop.
        let lines: Vec<_> = ours.filter(|_| area.is_some()).cloned().collect();
        let native = ns_window(window);
        if let Some(frame) = area.and_then(frame)
            && native.frame() != frame
        {
            // Later, as GPUI only hears of its new size when it isn't busy.
            cx.spawn(async move |_, _| native.setFrame_display(frame, false)).detach();
        }
        // What is shared may be moved meanwhile.
        // ponytail: asks at every frame, for as long as lines stay; less often if it shows in CPU.
        window.request_animation_frame();
        div().size_full().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let now = cx.background_executor().now();
                    lines.iter().for_each(|line| line.paint(bounds, now, window));
                },
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
impl Drawing {
    /// Whether `id` would have to wait to be sent our lines again.
    pub fn answered(&self, id: &str) -> bool {
        self.answered.contains_key(id)
    }

    /// How many lines there are, and how many points in all.
    pub fn count(&self) -> (usize, usize) {
        (self.lines.len(), self.lines.iter().map(|line| line.points.len()).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_belong_to_one_recording() {
        let mut drawing = Drawing::new(&Kept::default());
        let look = Look { tool: Tool::Pen, color: 0, thick: false, keep: true };
        let mut old = Line::new(look, vec![(0., 0.)]);
        old.taped = Some(1);
        let mut new = Line::new(look, vec![(1., 1.)]);
        new.taped = Some(2);
        drawing.lines = vec![old, new];
        assert_eq!(drawing.taped(&None, 2).len(), 1);
        assert_eq!(drawing.taped(&None, 2)[0].points, vec![(1., 1.)]);
        assert_eq!(still_taped(Some(1), Some(2)), None);
        assert_eq!(still_taped(Some(2), None), None, "continued during a pause");
        assert_eq!(still_taped(None, Some(2)), None, "resuming cannot restore consent");
        assert_eq!(still_taped(Some(2), Some(2)), Some(2));
    }

    #[test]
    fn arrows_have_a_head() {
        let at = |x: f32, y: f32| point(px(x), px(y));
        // The same as in web/src/lib/lib.test.ts.
        let [one, two] = head(at(0., 0.), at(100., 0.), 4.).unwrap().map(|at| at.map(|side| f32::from(side).round()));
        assert_eq!((one, two), (point(79., -11.), point(79., 11.)));
        let [short, _] = head(at(0., 0.), at(10., 0.), 4.).unwrap();
        assert!(f32::from(short.x) > 0., "no longer than the arrow");
        assert_eq!(head(at(5., 5.), at(5., 5.), 4.), None);
    }
}
