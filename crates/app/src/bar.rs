//! What is where in the bar. Everything in it can be picked up and put somewhere else, here or in
//! the settings.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, CursorStyle, Div, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, SharedString, Size, Subscription, Window, anchored, canvas,
    deferred, div, point, prelude::*, px,
};

use crate::theme::{CORNER, CORNER_LARGE, CORNER_SMALL, Edge, Theme};
use crate::tools::tip;
use crate::{Stage, ended, icon, settings};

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

/// Left, middle and right, and what was put away.
pub type Order = [Vec<Item>; 4];

pub const SHELF: usize = 3;

/// How long the others take to make room.
const SLIDE: Duration = Duration::from_millis(220);

/// A hand that moves less than this means to click.
const SLIP: f32 = 6.;

/// This far above or below the bar, what is held goes back to where it was.
const AWAY: Pixels = px(60.);

pub fn usual() -> Order {
    use Item::*;
    [vec![Mic, Camera], vec![Share, Record, Hand, Everyone, Missed, Chat], vec![Invite, Leave], Vec::new()]
}

impl Item {
    fn face(self) -> (&'static str, &'static [u8]) {
        let &(_, name, svg) = ITEMS.iter().find(|(item, ..)| *item == self).unwrap();
        (name, svg)
    }

    /// A call can't do without it, so it can't be put away, and it has a word in the narrowest bar too.
    fn stays(self) -> bool {
        matches!(self, Item::Mic | Item::Camera | Item::Leave)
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
    for (part, names) in names.iter().take(4).enumerate() {
        for name in names {
            let item = ITEMS.iter().find(|(_, known, _)| known == name).map(|(item, ..)| *item).filter(|item| part != SHELF || !item.stays());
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

/// The part it usually is in.
pub fn home(item: Item) -> usize {
    usual().iter().position(|part| part.contains(&item)).unwrap()
}

/// Where it usually is, before what usually comes after it.
fn put_back(order: &mut Order, item: Item) {
    let (usual, part) = (usual(), home(item));
    let before = usual[part].iter().skip_while(|there| **there != item).skip(1).copied().find(|next| order[part].contains(next));
    put(order, item, part, before);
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
    parts: [Bounds<Pixels>; 4],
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
    /// What is put away, each with its middle.
    shelved: Vec<(Item, f32)>,
    /// Escape was pressed, and only the mouse is still down.
    gone: bool,
    _escape: Subscription,
}

/// A call in `its` colors, with `bar` where that has it.
pub fn small_call(its: &Theme, theme: &Theme, bar: impl IntoElement) -> Div {
    let people = ["you", "ana", "ben"].into_iter().enumerate().map(|(i, who)| {
        let color = its.person(i);
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .pb(theme.px(7.))
            .gap(theme.px(3.))
            .rounded(theme.px(CORNER_SMALL))
            .bg(its.tints[0])
            .child(ended::person(color, i == 1, theme.size * if i == 1 { 46. } else { 58. }, Point::default()))
            .child(div().map(|word| if i == 2 { word.text_color(color).font_weight(FontWeight(800.)) } else { word }).child(who))
    });
    let people = div().h(theme.px(136.)).flex().gap(theme.px(3.)).children(people);
    let call = div().p(theme.px(5.)).flex().flex_col().gap(theme.px(4.)).rounded(theme.px(CORNER_LARGE)).bg(its.base).text_color(its.ink).border_1().border_color(Rgba { a: 0.22, ..theme.ink });
    match its.bar_at {
        Edge::Top => call.child(bar).child(people),
        Edge::Bottom => call.child(people).child(bar),
    }
}

impl Stage {
    /// Makes what is in the bar something to pick up. `bar` is the one it is in.
    pub fn slot(&self, item: Item, bar: usize, face: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        let carry = self.carry.as_ref().filter(|carry| carry.item == item && carry.bar == bar);
        let held = carry.filter(|carry| carry.held.as_ref().is_some_and(|held| !held.gone)).map(|carry| carry.at - carry.grip);
        let slot = div()
            .when(held.is_some(), |slot| slot.rounded(self.theme.px(CORNER)).bg(self.theme.base).shadow_md())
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
        let shelved = others.iter().filter(|other| other.1 == SHELF).map(|other| (other.0, (other.2 + other.3) / 2.)).collect();
        others.retain(|other| other.1 != SHELF);
        let [left, middle, right, _] = seen.parts;
        let stage = cx.entity().downgrade();
        let _escape = cx.intercept_keystrokes(move |event, _, cx| {
            if event.keystroke.key == "escape" {
                stage.update(cx, |stage, cx| stage.take_back(cx)).ok();
                cx.stop_propagation();
            }
        });
        Held { others, empty: [left.left(), middle.center().x, right.right()].map(f32::from), shelved, gone: false, _escape }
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
        let x = f32::from(at.x);
        if self.spots[carry.bar].borrow().parts[SHELF].contains(&at) {
            if !carry.item.stays() {
                let before = held.shelved.iter().find(|(_, middle)| x < *middle).map(|(item, _)| *item);
                put(&mut self.bar, carry.item, SHELF, before);
            }
        } else if at.y > room.top() - AWAY && at.y < room.bottom() + AWAY {
            let (part, before) = spot(&held.others, held.empty, x);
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

    /// What a right click on the bar offers: first about the button under it, then about all of it.
    pub fn bar_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (spot, under) = self.bar_asked?;
        let theme = &self.theme;
        let row = |id: String, svg: Option<&'static [u8]>, words: String| {
            let picture = div().flex_none().size(px(theme.icon_large())).children(svg.map(|svg| icon(svg, theme.icon_large(), theme.ink)));
            self.choice(SharedString::from(id.clone())).debug_selector(move || id).child(picture).child(words)
        };
        let line = || div().my(px(4.)).h(px(1.)).bg(Rgba { a: 0.14, ..theme.ink });
        let out = under.filter(|item| !item.stays()).map(|item| {
            let (name, svg) = item.face();
            let out = row("take out".into(), Some(svg), format!("take {name} out of the bar"));
            div().child(out.on_click(cx.listener(move |this, _, _, cx| this.change_bar(|bar| put(bar, item, SHELF, None), cx)))).child(line())
        });
        let back: Vec<_> = self.bar[SHELF]
            .iter()
            .map(|&item| {
                let (name, svg) = item.face();
                row(format!("back {name}"), Some(svg), format!("put {name} back")).on_click(cx.listener(move |this, _, _, cx| this.change_bar(|bar| put_back(bar, item), cx)))
            })
            .collect();
        let any = !back.is_empty();
        let bare = row("bare bar".into(), self.bare.then_some(icon::CHECK), "only icons".into()).on_click(cx.listener(|this, _, _, cx| {
            this.bare = !this.bare;
            this.change_bar(|_| (), cx);
        }));
        let top = row("top bar".into(), self.style.top.then_some(icon::CHECK), "bar on top".into()).on_click(cx.listener(|this, _, _, cx| {
            this.bar_asked = None;
            this.pick_style(|style| style.top = !style.top, cx);
        }));
        let change = row("change bar".into(), Some(icon::SETTINGS), "change the bar".into()).on_click(cx.listener(|this, _, _, cx| {
            this.bar_asked = None;
            this.part = settings::Part::Bar;
            let stage = cx.entity();
            cx.defer(move |cx| settings::open(stage, cx));
            cx.notify();
        }));
        let usual = self.moved_bar().then(|| row("reset bar".into(), Some(icon::BACK), "back to the usual".into()).on_click(cx.listener(|this, _, _, cx| this.usual_bar(cx))));
        let corner = if theme.bar_at == Edge::Bottom { Anchor::BottomLeft } else { Anchor::TopLeft };
        let list = self.panel().children(out).children(back).when(any, |list| list.child(line())).child(bare).child(top).child(line()).child(change).children(usual);
        let menu = anchored().anchor(corner).position(spot).snap_to_window_with_margin(px(8.)).child(list);
        Some(div().absolute().child(deferred(self.backdrop(window, cx))).child(deferred(menu).priority(1)))
    }

    /// Something in the bar as it is in the settings: its picture, over its name if the bar has words.
    fn small(&self, item: Item, named: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let (name, svg) = item.face();
        let name = if item == Item::Missed { "missed" } else { name };
        let face = div()
            .id(("small", item as usize))
            .debug_selector(move || format!("bar {}", item.face().0))
            .w(theme.px(56.))
            .py(theme.px(7.))
            .flex()
            .flex_col()
            .items_center()
            .gap(theme.px(4.))
            .rounded(theme.px(CORNER))
            .cursor_grab()
            .map(|face| match item {
                Item::Leave => face.bg(theme.leave).text_color(theme.dark).font_weight(FontWeight(600.)),
                _ => face.hover(|face| face.bg(Rgba { a: 0.08, ..theme.ink })),
            })
            .child(icon(svg, theme.icon_large(), if item == Item::Leave { theme.dark } else { theme.ink }))
            .map(|face| match named {
                true => face.child(div().text_size(px(theme.small())).whitespace_nowrap().child(name)),
                false => face.when(self.carry.is_none(), |face| face.tooltip(tip(name, theme))),
            });
        self.slot(item, 1, face, cx)
    }

    /// The bar as it is in the settings: in a small call, over what was put away. Every part is
    /// there to put something in.
    pub fn small_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        self.spots[1].borrow_mut().items.clear();
        let held = self.carry.as_ref().filter(|carry| carry.bar == 1 && carry.held.as_ref().is_some_and(|held| !held.gone)).map(|carry| carry.item);
        let room = Rgba { a: if held.is_some() { 0.07 } else { 0. }, ..theme.ink };
        let [left, middle, right, away] = [0, 1, 2, SHELF].map(|i| {
            let tiles: Vec<_> = self.bar[i].iter().map(|&item| self.small(item, i == SHELF || !self.bare || item.stays(), cx)).collect();
            self.bar_part_at(1, i).debug_selector(move || format!("part {i}")).flex_none().items_start().min_w(theme.px(40.)).min_h(theme.px(44.)).p(theme.px(3.)).gap(theme.px(2.)).rounded(theme.px(CORNER_LARGE)).bg(room).children(tiles)
        });
        // As the one in a call: the middle stays in the middle while there is room.
        let row = div()
            .debug_selector(|| "small bar".into())
            .w_full()
            .flex()
            .gap(theme.px(6.))
            .child(div().flex_1().flex().child(left))
            .child(middle)
            .child(div().flex_1().flex().justify_end().child(right));
        let row = self.takes(row, 1, window, cx);
        let call = small_call(theme, theme, row);
        let (words, edge) = match held {
            Some(item) if item.stays() => ("mute, camera and leave always stay in the bar.", theme.leave),
            Some(_) => ("let go here to put it away.", theme.accent),
            None if self.bar[SHELF].is_empty() => ("nothing is put away. drag down here what you never use.", Rgba { a: 0.3, ..theme.ink }),
            None => ("put away. to use one again, drag it back up or right click the bar in a call.", Rgba { a: 0.3, ..theme.ink }),
        };
        // Where what is held doesn't cover them on its way down.
        let across = held.is_some() && self.carry.as_ref().is_some_and(|carry| carry.from.x < self.spots[1].borrow().parts[1].center().x);
        let shelf = away
            .debug_selector(|| "shelf".into())
            .min_h(theme.px(70.))
            .rounded(theme.px(CORNER_LARGE))
            .bg(Rgba { a: 0., ..theme.ink })
            .border_1()
            .border_dashed()
            .border_color(edge)
            .items_center()
            .child(div().flex_1().min_w_0().px(theme.px(12.)).text_color(theme.quiet).when(across, |words| words.text_right()).child(words));
        div().flex().flex_col().gap(theme.px(8.)).child(call).child(shelf)
    }

    /// Something in the bar was put elsewhere without being carried there.
    fn change_bar(&mut self, change: impl FnOnce(&mut Order), cx: &mut Context<Self>) {
        self.bar_asked = None;
        change(&mut self.bar);
        self.shifted = Some(Instant::now());
        self.keep();
        cx.notify();
    }

    pub fn usual_bar(&mut self, cx: &mut Context<Self>) {
        self.bare = false;
        self.style.top = false;
        self.change_bar(|bar| *bar = usual(), cx);
        self.restyle(cx);
    }

    pub fn moved_bar(&self) -> bool {
        self.bar != usual() || self.bare || self.style.top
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
    to: Point<Pixels>,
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
        let (now, to, size) = (Instant::now(), bounds.origin, window.viewport_size());
        // Only what is in a bar goes up and down: the rest would lag behind a page that is scrolled.
        let tall = self.spot.is_some();
        let off = window.with_element_state(id.unwrap(), |way: Option<Way>, _| {
            let off = match (self.held, way) {
                (Some(at), _) => at - bounds.origin,
                (None, Some(way)) if self.moves && way.window == size => way.off(now) + point(way.to.x - to.x, if tall { way.to.y - to.y } else { px(0.) }),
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
        // What was put away stays away, but a file can't put away what a call needs, and one from before has nothing put away.
        put(&mut order, Item::Hand, SHELF, None);
        assert_eq!(read(names(&order)), order);
        let away = |names: &[&str]| read(Some(vec![vec![], vec![], vec![], names.iter().map(|name| name.to_string()).collect()]));
        assert_eq!((away(&["mute", "leave", "record"])[SHELF].clone(), away(&["mute"])), (vec![Item::Record], usual()));
        assert_eq!(read(Some(vec![vec!["mute".into()]; 3])), usual());
        put_back(&mut order, Item::Hand);
        assert_eq!(order[1], [Item::Share, Item::Record, Item::Hand, Item::Everyone, Item::Missed]);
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
