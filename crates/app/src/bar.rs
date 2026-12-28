//! What is where in the bar. Everything in it can be picked up and put somewhere else, here or in
//! the settings.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, DragMoveEvent, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Rgba, Window, div, point, prelude::*, px,
};

use crate::theme::Theme;
use crate::{Stage, icon};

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
pub fn names(order: &Order) -> Option<[Vec<String>; 3]> {
    (*order != usual()).then(|| order.clone().map(|part| part.into_iter().map(|item| item.face().0.into()).collect()))
}

/// Each of them once, whatever the file says: one it doesn't know of is where it usually is.
pub fn read(names: Option<[Vec<String>; 3]>) -> Order {
    let Some(names) = names else { return usual() };
    let mut order = Order::default();
    for (part, names) in names.iter().enumerate() {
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
/// that show, from left to right, each with its part and its two sides.
fn spot(others: &[(Item, usize, f32, f32)], room: (f32, f32), x: f32) -> (usize, Option<Item>) {
    let i = others.iter().filter(|(.., left, right)| (left + right) / 2. < x).count();
    let (last, next) = (i.checked_sub(1).map(|i| others[i]), others.get(i));
    let (from, to) = (last.map_or(0, |last| last.1), next.map_or(2, |next| next.1));
    let away = |part: usize| {
        let edges = [
            last.filter(|last| last.1 == part).map(|last| last.3),
            next.filter(|next| next.1 == part).map(|next| next.2),
        ];
        let empty = [room.0, (room.0 + room.1) / 2., room.1][part];
        let edges = if edges == [None, None] { [Some(empty), None] } else { edges };
        edges.into_iter().flatten().map(|edge| (edge - x).abs()).fold(f32::MAX, f32::min)
    };
    let part = (from..=to).min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(from);
    (part, next.filter(|next| next.1 == part).map(|next| next.0))
}

/// Where each was last drawn.
pub type Spots = Rc<RefCell<Vec<(Item, Bounds<Pixels>)>>>;

/// One of them in the hand.
pub struct Carry {
    pub item: Item,
    /// Where the others were when it was picked up, so they can move without changing what is meant.
    others: Vec<(Item, usize, f32, f32)>,
}

struct Held;

/// What is seen of it under the mouse.
struct Ghost(Item, Theme);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Self(item, theme) = self;
        let (name, svg) = item.face();
        div()
            .flex()
            .items_center()
            .gap(theme.px(6.))
            .px(theme.px(10.))
            .py(theme.px(5.))
            .rounded(theme.px(5.))
            .bg(theme.base)
            .border_1()
            .border_color(Rgba { a: 0.4, ..theme.ink })
            .shadow_md()
            .font_family(theme.font.clone())
            .text_size(px(theme.text))
            .text_color(theme.ink)
            .child(icon(svg, theme.text + 5. * theme.size, theme.ink))
            .child(name)
    }
}

impl Stage {
    /// Makes what is in the bar something to pick up. `spots` are those of the bar it is in.
    pub fn slot(&self, item: Item, spots: &Spots, face: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        let (stage, theme, kept) = (cx.entity(), self.theme.clone(), spots.clone());
        let held = self.carry.as_ref().is_some_and(|carry| carry.item == item);
        let slot = div()
            .id(item.face().0)
            .when(held, |slot| slot.opacity(0.25))
            .child(face)
            .on_drag(Held, move |_, _, _, cx| {
                stage.update(cx, |stage, cx| stage.pick_up(item, &kept, cx));
                cx.new(|_| Ghost(item, theme.clone()))
            });
        Slide { id: format!("slide {}", item.face().0).into(), child: slot.into_any_element(), spot: Some((item, spots.clone())), moves: self.shifting() }
            .into_any_element()
    }

    /// Lets go of what was held once the mouse has.
    pub fn put_back(&mut self, cx: &mut Context<Self>) {
        if self.carry.is_some() && !cx.has_active_drag() {
            self.carry = None;
            self.shifted = Some(Instant::now());
            self.keep();
            cx.notify();
        }
    }

    fn shifting(&self) -> bool {
        !self.still && (self.carry.is_some() || self.shifted.is_some_and(|at| at.elapsed() < SLIDE))
    }

    fn pick_up(&mut self, item: Item, spots: &Spots, cx: &mut Context<Self>) {
        let part = |item: Item| self.bar.iter().position(|part| part.contains(&item)).unwrap();
        let mut others: Vec<_> = spots
            .borrow()
            .iter()
            .filter(|(other, _)| *other != item)
            .map(|(other, at)| (*other, part(*other), f32::from(at.left()), f32::from(at.right())))
            .collect();
        others.sort_by(|a, b| a.2.total_cmp(&b.2));
        self.carry = Some(Carry { item, others });
        cx.notify();
    }

    fn carried(&mut self, x: Pixels, room: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(carry) = &self.carry else { return };
        let (part, before) = spot(&carry.others, (room.left().into(), room.right().into()), x.into());
        let was = self.bar.clone();
        put(&mut self.bar, carry.item, part, before);
        if was != self.bar {
            cx.notify();
        }
    }

    /// `bar`, which what is picked up in it can be moved along.
    pub fn takes<T: InteractiveElement>(&self, bar: T, cx: &mut Context<Self>) -> T {
        bar.on_drag_move(cx.listener(|this, event: &DragMoveEvent<Held>, _, cx| this.carried(event.event.position.x, event.bounds, cx)))
    }

    /// The bar as it is in the settings: every part is there to put something in.
    pub fn small_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        self.spots[1].borrow_mut().clear();
        let parts: Vec<_> = self
            .bar
            .iter()
            .map(|part| {
                let items: Vec<_> = part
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
                        self.slot(item, &self.spots[1], face, cx)
                    })
                    .collect();
                div().min_w(px(40.)).h(px(62.)).p(px(3.)).flex().items_center().rounded(px(6.)).bg(theme.tints[0]).children(items)
            })
            .collect();
        self.takes(div().debug_selector(|| "small bar".into()).w_full().flex().justify_between().children(parts), cx)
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
    pub moves: bool,
}

/// Where it goes, and how far off it started and when.
#[derive(Clone, Copy)]
struct Way {
    to: Pixels,
    off: Pixels,
    since: Instant,
}

impl Way {
    fn off(&self, now: Instant) -> Pixels {
        let gone = now.duration_since(self.since).as_secs_f32() / SLIDE.as_secs_f32();
        self.off * (1. - gone.min(1.)).powi(3)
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
            spots.borrow_mut().push((*item, bounds));
        }
        let (now, to) = (Instant::now(), bounds.left());
        let off = window.with_element_state(id.unwrap(), |way: Option<Way>, _| {
            let way = match way {
                Some(way) if way.to == to => way,
                Some(way) if self.moves => Way { to, off: way.to + way.off(now) - to, since: now },
                _ => Way { to, off: px(0.), since: now },
            };
            (way.off(now), way)
        });
        if off != px(0.) {
            window.request_animation_frame();
        }
        window.with_element_offset(point(off, px(0.)), |window| self.child.prepaint(window, cx));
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
        let odd = read(Some([vec!["leave".into(), "leave".into(), "a thing of the past".into()], vec![], vec!["mute".into()]]));
        assert_eq!((&odd[0], &odd[2]), (&vec![Item::Leave, Item::Camera], &vec![Item::Mic, Item::Invite]));
        assert_eq!(odd.iter().flatten().count(), ITEMS.len());
    }

    #[test]
    fn it_goes_where_it_is_held() {
        let others = [(Item::Mic, 0, 10., 90.), (Item::Share, 1, 400., 480.), (Item::Chat, 1, 480., 560.), (Item::Leave, 2, 900., 990.)];
        let at = |x| spot(&others, (0., 1000.), x);
        assert_eq!(at(5.), (0, Some(Item::Mic)));
        assert_eq!(at(120.), (0, None));
        assert_eq!(at(380.), (1, Some(Item::Share)));
        assert_eq!(at(470.), (1, Some(Item::Chat)));
        assert_eq!(at(600.), (1, None));
        assert_eq!(at(850.), (2, Some(Item::Leave)));
        assert_eq!(at(980.), (2, None));
        // Into a part with nothing in it.
        let ends = [others[0], others[3]];
        assert_eq!(spot(&ends, (0., 1000.), 520.), (1, None));
        assert_eq!(spot(&others[..1], (0., 1000.), 950.), (2, None));
    }
}
