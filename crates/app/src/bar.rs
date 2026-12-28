//! What is where in the bar. Everything in it can be picked up and put somewhere else, here or in
//! the settings.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, CursorStyle, Div, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, Size, Subscription, Window, anchored, canvas, deferred, div, point,
    prelude::*, px,
};

use crate::theme::Edge;
use crate::{Stage, icon, settings};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Mic,
    Camera,
    /// Or draw, while someone else shares.
    Share,
    Record,
    Hand,
    Everyone,
    Missed,
    Chat,
    Invite,
    Leave,
}

const ITEMS: [(Item, &str, &[u8]); 10] = [
    (Item::Mic, "mute", icon::MIC),
    (Item::Camera, "camera", icon::CAMERA),
    (Item::Share, "share", icon::SHARE),
    (Item::Record, "record", icon::RECORD),
    (Item::Hand, "hand", icon::HAND),
    (Item::Everyone, "everyone", icon::EVERYONE),
    (Item::Missed, "missed that", icon::AGAIN),
    (Item::Chat, "chat", icon::CHAT),
    (Item::Invite, "invite", icon::INVITE),
    (Item::Leave, "leave", icon::LEAVE),
];

/// Left, middle and right.
pub type Order = [Vec<Item>; 3];

/// How long the others take to make room.
const SLIDE: Duration = Duration::from_millis(220);

/// A hand that moves less than this means to click.
const SLIP: f32 = 6.;

/// This far above or below the bar, what is held goes back to where it was.
const AWAY: Pixels = px(60.);

pub fn usual() -> Order {
    use Item::*;
    [vec![Mic, Camera], vec![Share, Record, Hand, Everyone, Missed, Chat], vec![Invite, Leave]]
}

impl Item {
    fn face(self) -> (&'static str, &'static [u8]) {
        let &(_, name, svg) = ITEMS.iter().find(|(item, ..)| *item == self).unwrap();
        (name, svg)
    }
}

/// For the file. None if nothing was moved.
pub fn names(order: &Order) -> Option<Vec<Vec<String>>> {
    (*order != usual()).then(|| order.iter().map(|part| part.iter().map(|item| item.face().0.into()).collect()).collect())
}

/// Each of them once, whatever the file says: one it doesn't know of is where it usually is.
pub fn read(names: Option<Vec<Vec<String>>>) -> Order {
    let Some(names) = names else { return usual() };
    let mut order = Order::default();
    for (part, names) in names.iter().take(3).enumerate() {
        for name in names {
            let item = ITEMS.iter().find(|(_, known, _)| known == name).map(|(item, ..)| *item);
            order[part].extend(item.filter(|item| !order.iter().flatten().any(|there| there == item)));
        }
    }
    for (part, items) in usual().into_iter().enumerate() {
        for item in items {
            if !order.iter().flatten().any(|there| *there == item) {
                order[part].push(item);
            }
        }
    }
    order
}

fn put(order: &mut Order, item: Item, part: usize, before: Option<Item>) {
    order.iter_mut().for_each(|part| part.retain(|there| *there != item));
    let at = before.and_then(|before| order[part].iter().position(|there| *there == before)).unwrap_or(order[part].len());
    order[part].insert(at, item);
}

/// The part that something held at `x` belongs in, and what it goes before. `others` are the ones
/// that show, from left to right, each with its part and its two sides. `empty` is where each part
/// is with nothing in it.
fn spot(others: &[(Item, usize, f32, f32)], empty: [f32; 3], x: f32) -> (usize, Option<Item>) {
    let i = others.iter().filter(|(.., left, right)| (left + right) / 2. < x).count();
    let (last, next) = (i.checked_sub(1).map(|i| others[i]), others.get(i));
    let (from, to) = (last.map_or(0, |last| last.1), next.map_or(2, |next| next.1));
    let away = |part: usize| {
        let edges = [
            last.filter(|last| last.1 == part).map(|last| last.3),
            next.filter(|next| next.1 == part).map(|next| next.2),
        ];
        let edges = if edges == [None, None] { [Some(empty[part]), None] } else { edges };
        edges.into_iter().flatten().map(|edge| (edge - x).abs()).fold(f32::MAX, f32::min)
    };
    let part = (from..=to).min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(from);
    (part, next.filter(|next| next.1 == part).map(|next| next.0))
}

/// Where everything was last drawn, and the three parts.
#[derive(Default)]
pub struct Seen {
    pub items: Vec<(Item, Bounds<Pixels>)>,
    parts: [Bounds<Pixels>; 3],
}

pub type Spots = Rc<RefCell<Seen>>;

/// The mouse is down on one of them.
pub struct Carry {
    pub item: Item,
    /// The one in a call, or the one in the settings.
    bar: usize,
    from: Point<Pixels>,
    at: Point<Pixels>,
    /// From its top left to the mouse.
    grip: Point<Pixels>,
    was: Order,
    held: Option<Held>,
}

/// It was moved, so it isn't a click.
struct Held {
    /// Where the others were when it was picked up, so they can move without changing what is meant.
    others: Vec<(Item, usize, f32, f32)>,
    empty: [f32; 3],
    /// Escape was pressed, and only the mouse is still down.
    gone: bool,
    _escape: Subscription,
}

impl Stage {
    /// Makes what is in the bar something to pick up. `bar` is the one it is in.
    pub fn slot(&self, item: Item, bar: usize, face: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        let carry = self.carry.as_ref().filter(|carry| carry.item == item && carry.bar == bar);
        let held = carry.filter(|carry| carry.held.as_ref().is_some_and(|held| !held.gone)).map(|carry| carry.at - carry.grip);
        let slot = div()
            .when(held.is_some(), |slot| slot.rounded(self.theme.px(5.)).bg(self.theme.base).shadow_md())
            .child(face)
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, _| this.press(item, bar, event.position)));
        Slide {
            id: ("slide", item as usize).into(),
            child: match held {
                // Over the others.
                Some(_) => deferred(slot).priority(1).into_any_element(),
                None => slot.into_any_element(),
            },
            spot: Some((item, self.spots[bar].clone())),
            held,
            moves: self.shifting(),
        }
        .into_any_element()
    }

    /// One of the three parts of a bar, which tells where it is.
    pub fn bar_part_at(&self, bar: usize, part: usize) -> Div {
        let spots = self.spots[bar].clone();
        div().relative().flex().items_center().child(canvas(move |bounds, _, _| spots.borrow_mut().parts[part] = bounds, |_, _, _, _| ()).absolute().size_full())
    }

    pub fn shifting(&self) -> bool {
        !self.still && (self.carrying() || self.shifted.is_some_and(|at| at.elapsed() < SLIDE))
    }

    /// Something is in the hand.
    pub fn carrying(&self) -> bool {
        self.carry.as_ref().is_some_and(|carry| carry.held.is_some())
    }

    fn press(&mut self, item: Item, bar: usize, at: Point<Pixels>) {
        let Some(slot) = self.spots[bar].borrow().items.iter().find(|(there, _)| *there == item).map(|(_, slot)| slot.origin) else { return };
        self.carry = Some(Carry { item, bar, from: at, at, grip: at - slot, was: self.bar.clone(), held: None });
    }

    fn pick_up(&self, item: Item, bar: usize, cx: &mut Context<Self>) -> Held {
        let part = |item: Item| self.bar.iter().position(|part| part.contains(&item)).unwrap();
        let seen = self.spots[bar].borrow();
        let others = seen.items.iter().filter(|(other, _)| *other != item);
        let mut others: Vec<_> = others.map(|(other, at)| (*other, part(*other), f32::from(at.left()), f32::from(at.right()))).collect();
        others.sort_by(|a, b| a.2.total_cmp(&b.2));
        let [left, middle, right] = seen.parts;
        let stage = cx.entity().downgrade();
        let _escape = cx.intercept_keystrokes(move |event, _, cx| {
            if event.keystroke.key == "escape" {
                stage.update(cx, |stage, cx| stage.take_back(cx)).ok();
                cx.stop_propagation();
            }
        });
        Held { others, empty: [left.left(), middle.center().x, right.right()].map(f32::from), gone: false, _escape }
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        if let Some(carry) = &mut self.carry && let Some(held) = &mut carry.held {
            held.gone = true;
            self.bar = carry.was.clone();
            cx.notify();
        }
    }

    fn carried(&mut self, at: Point<Pixels>, room: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(carry) = &self.carry else { return };
        if carry.held.is_none() {
            if (at - carry.from).magnitude() < SLIP as f64 {
                return;
            }
            let held = self.pick_up(carry.item, carry.bar, cx);
            self.carry.as_mut().unwrap().held = Some(held);
        }
        let carry = self.carry.as_mut().unwrap();
        let held = carry.held.as_ref().unwrap();
        if held.gone {
            return;
        }
        carry.at = at;
        self.bar.clone_from(&carry.was);
        if at.y > room.top() - AWAY && at.y < room.bottom() + AWAY {
            let (part, before) = spot(&held.others, held.empty, at.x.into());
            put(&mut self.bar, carry.item, part, before);
        }
        cx.notify();
    }

    fn set_down(&mut self, cx: &mut Context<Self>) {
        if let Some(carry) = self.carry.take() && carry.held.is_some() {
            self.shifted = Some(Instant::now());
            if carry.was != self.bar {
                self.keep();
            }
            cx.notify();
        }
    }

    /// `row`, which what is picked up in it can be moved along.
    pub fn takes(&self, row: Div, bar: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let stage = cx.entity().downgrade();
        let follow = canvas(
            |_, _, _| (),
            move |room, _, window, _| {
                let this = stage.clone();
                let ours = move |stage: &Stage| stage.carry.as_ref().is_some_and(|carry| carry.bar == bar);
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        this.update(cx, |this, cx| match event.pressed_button {
                            _ if !ours(this) => {}
                            Some(MouseButton::Left) => this.carried(event.position, room, cx),
                            // Let go where we couldn't see it.
                            _ => this.set_down(cx),
                        })
                        .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        stage.update(cx, |this, cx| if ours(this) { this.set_down(cx) }).ok();
                    }
                });
            },
        );
        // Over everything, so letting go isn't a click on what is under the mouse.
        let over = self.carry.as_ref().filter(|carry| carry.bar == bar && carry.held.is_some()).map(|_| {
            let size = window.viewport_size();
            let over = div().w(size.width).h(size.height).occlude().cursor(CursorStyle::ClosedHand);
            deferred(anchored().position(Point::default()).child(over)).priority(2)
        });
        row.relative().child(follow.absolute().inset_0()).children(over)
    }

    /// What a right click on the bar offers.
    pub fn bar_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let spot = self.bar_asked?;
        let theme = &self.theme;
        let row = |id: &'static str, words: &'static str| {
            div()
                .id(id)
                .debug_selector(|| id.into())
                .px(px(12.))
                .py(px(5.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink }))
                .active(|row| row.bg(Rgba { a: 0.16, ..theme.ink }))
                .child(words)
        };
        let change = row("change bar", "change the order").on_click(cx.listener(|this, _, _, cx| {
            this.bar_asked = None;
            this.part = settings::Part::Bar;
            let stage = cx.entity();
            cx.defer(move |cx| settings::open(stage, cx));
            cx.notify();
        }));
        let back = self.moved_bar().then(|| {
            row("reset bar", "back to the usual order").on_click(cx.listener(|this, _, _, cx| {
                this.bar_asked = None;
                this.usual_bar(cx);
            }))
        });
        let hint = div().px(px(12.)).py(px(5.)).text_color(theme.quiet).child("you can also drag what's in it");
        let corner = if theme.bar_at == Edge::Bottom { Anchor::BottomLeft } else { Anchor::TopLeft };
        let menu = anchored().anchor(corner).position(spot).snap_to_window_with_margin(px(8.)).child(self.panel().child(change).children(back).child(hint));
        Some(div().absolute().child(deferred(self.backdrop(window, cx))).child(deferred(menu).priority(1)))
    }

    /// The bar as it is in the settings: every part is there to put something in.
    pub fn small_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        self.spots[1].borrow_mut().items.clear();
        let mut parts = (0..3).map(|i| {
            let items: Vec<_> = self.bar[i]
                .iter()
                .map(|&item| {
                    let (name, svg) = item.face();
                    let ink = if item == Item::Leave { theme.leave } else { theme.ink };
                    let face = div()
                        .debug_selector(move || format!("bar {name}"))
                        .w(px(56.))
                        .py(px(7.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.))
                        .rounded(px(5.))
                        .cursor_grab()
                        .hover(|face| face.bg(Rgba { a: 0.08, ..theme.ink }))
                        .child(icon(svg, theme.text + 7., ink))
                        .child(div().text_size(px(theme.text - 2.5)).whitespace_nowrap().child(if item == Item::Missed { "missed" } else { name }));
                    self.slot(item, 1, face, cx)
                })
                .collect();
            self.bar_part_at(1, i).debug_selector(move || format!("part {i}")).flex_none().min_w(px(40.)).h(px(62.)).p(px(3.)).rounded(px(6.)).bg(theme.tints[0]).children(items)
        });
        let (left, middle, right) = (parts.next(), parts.next(), parts.next());
        drop(parts);
        // As the one in a call: the middle stays in the middle while there is room.
        let row = div()
            .debug_selector(|| "small bar".into())
            .w_full()
            .flex()
            .gap(px(6.))
            .child(div().flex_1().flex().children(left))
            .children(middle)
            .child(div().flex_1().flex().justify_end().children(right));
        self.takes(row, 1, window, cx)
    }

    pub fn usual_bar(&mut self, cx: &mut Context<Self>) {
        self.bar = usual();
        self.shifted = Some(Instant::now());
        self.keep();
        cx.notify();
    }

    pub fn moved_bar(&self) -> bool {
        self.bar != usual()
    }
}

/// Slides what is in it to its new place when that changes, if it `moves`.
pub struct Slide {
    pub id: ElementId,
    pub child: AnyElement,
    pub spot: Option<(Item, Spots)>,
    /// Where it is in the hand.
    pub held: Option<Point<Pixels>>,
    pub moves: bool,
}

/// Where it goes, and how far off it started and when.
#[derive(Clone, Copy)]
struct Way {
    to: Pixels,
    off: Point<Pixels>,
    since: Instant,
    /// Everything moves when the window changes, and nothing should slide then.
    window: Size<Pixels>,
}

impl Way {
    fn off(&self, now: Instant) -> Point<Pixels> {
        let gone = now.duration_since(self.since).as_secs_f32() / SLIDE.as_secs_f32();
        self.off.map(|off| off * (1. - gone.min(1.)).powi(3))
    }
}

impl Element for Slide {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        if let Some((item, spots)) = &self.spot {
            spots.borrow_mut().items.push((*item, bounds));
        }
        let (now, to, size) = (Instant::now(), bounds.left(), window.viewport_size());
        let off = window.with_element_state(id.unwrap(), |way: Option<Way>, _| {
            let off = match (self.held, way) {
                (Some(at), _) => at - bounds.origin,
                (None, Some(way)) if self.moves && way.window == size => way.off(now) + point(way.to - to, px(0.)),
                _ => Point::default(),
            };
            let way = match way {
                Some(way) if self.held.is_none() && way.to == to && off == way.off(now) => way,
                _ => Way { to, off, since: now, window: size },
            };
            (off, way)
        });
        if self.held.is_none() && off != Point::default() {
            window.request_animation_frame();
        }
        window.with_element_offset(off, |window| self.child.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_in_the_bar_once() {
        assert_eq!(names(&usual()), None);
        let mut order = usual();
        put(&mut order, Item::Chat, 0, Some(Item::Camera));
        assert_eq!(order[0], [Item::Mic, Item::Chat, Item::Camera]);
        assert_eq!(read(names(&order)), order);
        let odd = read(Some(vec![vec!["leave".into(), "leave".into(), "a thing of the past".into()], vec![], vec!["mute".into()]]));
        assert_eq!((&odd[0], &odd[2]), (&vec![Item::Leave, Item::Camera], &vec![Item::Mic, Item::Invite]));
        assert_eq!(odd.iter().flatten().count(), ITEMS.len());
    }

    #[test]
    fn it_goes_where_it_is_held() {
        let others = [(Item::Mic, 0, 10., 90.), (Item::Share, 1, 400., 480.), (Item::Chat, 1, 480., 560.), (Item::Leave, 2, 900., 990.)];
        let at = |x| spot(&others, [0., 500., 1000.], x);
        assert_eq!(at(5.), (0, Some(Item::Mic)));
        assert_eq!(at(120.), (0, None));
        assert_eq!(at(380.), (1, Some(Item::Share)));
        assert_eq!(at(470.), (1, Some(Item::Chat)));
        assert_eq!(at(600.), (1, None));
        assert_eq!(at(850.), (2, Some(Item::Leave)));
        assert_eq!(at(980.), (2, None));
        // Into a part with nothing in it.
        let ends = [others[0], others[3]];
        assert_eq!(spot(&ends, [0., 500., 1000.], 520.), (1, None));
        // Also where the left has pushed it past the middle of the bar.
        assert_eq!(spot(&[(Item::Mic, 0, 10., 700.), others[3]], [0., 750., 1000.], 740.), (1, None));
        assert_eq!(spot(&others[..1], [0., 500., 1000.], 950.), (2, None));
    }
}
