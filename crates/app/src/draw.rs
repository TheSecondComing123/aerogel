//! Drawing on a shared screen: on the picture of it here, and over the real one if it is ours.
use std::time::{Duration, Instant};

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
use crate::{Stage, hidden};

/// Seen on anything, and told apart. The same in web/src/lib/draw.ts.
const COLORS: [u32; 6] = [0xfe640b, 0x1e66f5, 0x40a02b, 0xea76cb, 0xdf8e1d, 0x179299];
/// How long a stroke stays, and then takes to fade.
const STAYS: Duration = Duration::from_secs(3);
const FADES: Duration = Duration::from_millis(500);
/// A limit on what someone can make us draw.
const MOST: usize = 200;
/// Between two pictures of a fade.
const FRAME: Duration = Duration::from_millis(16);

#[derive(Default)]
pub struct Drawing {
    strokes: Vec<Stroke>,
    /// Where our mouse is on the picture, while it draws.
    pub pen: Option<(f32, f32)>,
    /// Takes strokes away again. None without any.
    fading: Option<Task<()>>,
    /// Lies over what we share, while someone draws on it.
    pub cover: Option<AnyWindowHandle>,
    opening: Option<Task<()>>,
}

#[derive(Clone)]
struct Stroke {
    id: u64,
    /// Whose screen it is on. None is ours.
    on: Option<String>,
    color: Rgba,
    points: Vec<(f32, f32)>,
    /// When it last grew.
    at: Instant,
}

impl Drawing {
    pub fn clear(&mut self) {
        self.strokes.clear();
        self.pen = None;
    }
}

impl Stroke {
    fn opacity(&self, now: Instant) -> f32 {
        let over = now.saturating_duration_since(self.at + STAYS);
        1. - (over.as_secs_f32() / FADES.as_secs_f32()).min(1.)
    }

    fn paint(&self, area: Bounds<Pixels>, now: Instant, window: &mut Window) {
        let at = |(x, y): (f32, f32)| area.origin + point(area.size.width * x, area.size.height * y);
        let between = |a: Point<Pixels>, b: Point<Pixels>| a + (b - a) * 0.5;
        let points: Vec<_> = self.points.iter().map(|point| at(*point)).collect();
        let [first, .., last] = points[..] else { return self.dot(at(self.points[0]), now, window) };
        let opacity = self.opacity(now);
        // White around it, or orange is lost on orange.
        for (width, color) in [(7., rgb(0xffffff)), (4., self.color)] {
            let options = StrokeOptions {
                line_width: width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            let mut path = PathBuilder::default().with_style(PathStyle::Stroke(options));
            path.move_to(first);
            for pair in points[1..].windows(2) {
                path.curve_to(between(pair[0], pair[1]), pair[0]);
            }
            path.line_to(last);
            if let Ok(path) = path.build() {
                window.paint_path(path, Rgba { a: opacity, ..color });
            }
        }
    }

    /// A click.
    fn dot(&self, at: Point<Pixels>, now: Instant, window: &mut Window) {
        let opacity = self.opacity(now);
        for (width, color) in [(7., rgb(0xffffff)), (4., self.color)] {
            let side = px(width);
            let bounds = Bounds::centered_at(at, size(side, side));
            window.paint_quad(gpui::fill(bounds, Rgba { a: opacity, ..color }).corner_radii(side / 2.));
        }
    }
}

impl Stage {
    /// Someone's stroke got longer, or ours did.
    pub fn drawn(&mut self, mark: call::Mark, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let strokes = &mut self.drawing.strokes;
        match strokes.iter_mut().find(|stroke| stroke.id == mark.stroke) {
            Some(stroke) => {
                stroke.points.extend(mark.points);
                stroke.at = now;
            }
            None if mark.points.is_empty() => return,
            None => {
                if strokes.len() == MOST {
                    strokes.remove(0);
                }
                let color = rgb(COLORS[mark.color % COLORS.len()]);
                strokes.push(Stroke { id: mark.stroke, on: mark.on, color, points: mark.points, at: now });
            }
        }
        if self.drawing.fading.is_none() {
            self.drawing.fading = Some(self.fade_strokes(cx));
        }
        self.cover(cx);
    }

    fn fade_strokes(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let strokes = &mut this.drawing.strokes;
                    strokes.retain(|stroke| stroke.opacity(now) > 0.);
                    let next = strokes.iter().map(|stroke| (stroke.at + STAYS).saturating_duration_since(now)).min();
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
        self.drawing.strokes.retain(|stroke| stroke.on.is_some());
        self.cover(cx);
    }

    /// Ends our stroke.
    pub fn lift(&mut self) {
        if self.drawing.pen.take().is_some() {
            self.call.lift();
        }
    }

    /// The strokes on someone's screen, and our mouse on it. It fills the picture.
    pub fn sheet(&self, on: &str, cx: &mut Context<Self>) -> Canvas<gpui::Hitbox> {
        let strokes: Vec<_> =
            self.drawing.strokes.iter().filter(|stroke| stroke.on.as_deref() == Some(on)).cloned().collect();
        let (stage, on) = (cx.entity().downgrade(), on.to_string());
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let now = cx.background_executor().now();
                strokes.iter().for_each(|stroke| stroke.paint(bounds, now, window));
                window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
                let draw = move |this: &mut Self, mouse: Point<Pixels>| {
                    let part = |at: Pixels, of: Pixels| (at / of).clamp(0., 1.);
                    let mouse = mouse - bounds.origin;
                    let to = (part(mouse.x, bounds.size.width), part(mouse.y, bounds.size.height));
                    if this.drawing.pen.replace(to) != Some(to) {
                        this.call.draw(on.clone(), to);
                    }
                };
                let (this, start) = (stage.clone(), draw.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                        // The keyboard stays where it was.
                        window.prevent_default();
                        this.update(cx, |this, _| {
                            this.lift();
                            start(this, event.position);
                        })
                        .ok();
                    }
                });
                let this = stage.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        this.update(cx, |this, _| match event.pressed_button {
                            _ if this.drawing.pen.is_none() => {}
                            Some(MouseButton::Left) => draw(this, event.position),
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
        let wanted = self.drawing.strokes.iter().any(|stroke| stroke.on.is_none());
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
            // The strokes may be gone already.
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
        let ours = self.0.read(cx).drawing.strokes.iter().filter(|stroke| stroke.on.is_none());
        // Nothing while it is minimized or on another desktop.
        let strokes: Vec<_> = ours.filter(|_| area.is_some()).cloned().collect();
        let native = ns_window(window);
        if let Some(frame) = area.and_then(frame)
            && native.frame() != frame
        {
            // Later, as GPUI only hears of its new size when it isn't busy.
            cx.spawn(async move |_, _| native.setFrame_display(frame, false)).detach();
        }
        // What is shared may be moved meanwhile.
        window.request_animation_frame();
        div().size_full().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let now = cx.background_executor().now();
                    strokes.iter().for_each(|stroke| stroke.paint(bounds, now, window));
                },
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
impl Drawing {
    /// How many strokes there are, and how many points in all.
    pub fn count(&self) -> (usize, usize) {
        (self.strokes.len(), self.strokes.iter().map(|stroke| stroke.points.len()).sum())
    }
}
