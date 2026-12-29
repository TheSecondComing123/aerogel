use gpui::{Bounds, Pixels, Point, Size, point, px, size};

pub const ASPECT: f32 = 16. / 9.;

/// Our own tile in a call with one other person, and its distance from the edges.
const CORNER: Size<Pixels> = size(px(160.), px(90.));
const INSET: Pixels = px(12.);

/// Which corner of the stage we sit in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub right: bool,
    pub bottom: bool,
}

impl Corner {
    pub const BOTTOM_LEFT: Self = Self { right: false, bottom: true };
    pub const BOTTOM_RIGHT: Self = Self { right: true, bottom: true };

    pub fn nearest(at: Point<Pixels>, stage: Size<Pixels>) -> Self {
        Self { right: at.x > stage.width / 2., bottom: at.y > stage.height / 2. }
    }

    pub fn slot(self, stage: Size<Pixels>) -> Bounds<Pixels> {
        let along = |far: bool, stage: Pixels, ours: Pixels| match far {
            true => stage - ours - INSET,
            false => INSET,
        };
        let x = along(self.right, stage.width, CORNER.width);
        let y = along(self.bottom, stage.height, CORNER.height);
        Bounds::new(point(x, y), CORNER)
    }
}

/// Under each picture once there are several, for who it is: nothing is written on a face.
pub const FOOT: Pixels = px(30.);
pub const FOOT_SMALL: Pixels = px(24.);
/// A picture lower than this has the small one.
pub const LOW: Pixels = px(200.);

pub fn foot(tile: Size<Pixels>) -> Pixels {
    if tile.height < LOW { FOOT_SMALL } else { FOOT }
}

/// How many others get a tile. With us that is nine; more would be too small to see.
pub const SHOWN: usize = 8;

/// A name needs a picture this wide.
pub const NARROWEST: Pixels = px(96.);

/// How wide our own picture is before a call, and the room the controls under it need.
const MIRROR: Pixels = px(412.);
const CONTROLS: Pixels = px(112.);
/// Beside it: the devices, the name and the way in.
pub const CHECK: Pixels = px(252.);
pub const CHECK_GAP: Pixels = px(30.);
const CHECK_TALL: Pixels = px(350.);
/// And the line over it.
pub const TITLE: Pixels = px(54.);

/// The room under a shared screen for what whoever shares it says.
pub const UNDER: Pixels = px(52.);

/// How much larger than in a small window the words before a call are, in `stage`.
pub fn grown(stage: Size<Pixels>) -> f32 {
    (stage.width / px(1144.)).min(stage.height / px(671.)).clamp(1., 1.6)
}

/// Our own picture before a call, so that it and what is around it are centered in `stage`.
pub fn mirror(stage: Size<Pixels>) -> Bounds<Pixels> {
    let by = grown(stage);
    let (title, controls, beside) = (TITLE * by, CONTROLS * by, (CHECK_GAP + CHECK) * by);
    let tallest = (stage.height - title - controls).max(px(90.));
    let most = MIRROR.max((stage.width * 0.8 - beside).min(stage.height * 0.5 * ASPECT));
    let width = most.min(stage.width - beside - px(48.)).min(tallest * ASPECT);
    let height = width / ASPECT;
    let top = title + ((stage.height - title - (height + controls).max(CHECK_TALL * by)) / 2.).max(px(0.));
    Bounds::new(point((stage.width - width - beside) / 2., top), size(width, height))
}

/// Bounds for `others` people and then us: alone we fill the stage, with one other we sit in
/// `corner` over them, and past that we are the last tile of the grid.
pub fn people(others: usize, corner: Corner, stage: Size<Pixels>, gap: Pixels) -> Vec<Bounds<Pixels>> {
    if others != 1 {
        return grid(others + 1, stage, gap);
    }
    vec![Bounds::new(point(px(0.), px(0.)), stage), corner.slot(stage)]
}

/// How much of the long side the others get at most beside the large ones.
pub const BESIDE: f32 = 0.3;
/// How wide someone is beside a shared screen, at most.
const BESIDE_SHARE: Pixels = px(192.);

/// Bounds for the one, two or three people in the large picture. The first has the most of it,
/// and their picture has the shape `first`. They are beside each other or over each other,
/// whichever cuts less off the one who loses the most.
pub fn large(n: usize, stage: Size<Pixels>, gap: Pixels, first: f32) -> Vec<Bounds<Pixels>> {
    let split = |share: f32, whole: Pixels| ((whole - gap) * share, (whole - gap) * (1. - share));
    let at = |x, y, width, height| Bounds::new(point(x, y), size(width, height));
    let zero = px(0.);
    let (beside, over) = match n {
        0 => return Vec::new(),
        1 => return vec![at(zero, zero, stage.width, stage.height)],
        2 => {
            let ((wide, _), (high, _)) = (split(0.5, stage.width), split(0.5, stage.height));
            (vec![at(zero, zero, wide, stage.height), at(wide + gap, zero, wide, stage.height)], vec![at(zero, zero, stage.width, high), at(zero, high + gap, stage.width, high)])
        }
        _ => {
            let (most, _) = split(0.6, stage.width);
            // The tall one is wide enough to be filled, if that leaves the other two a place.
            let most = most.max(((stage.height - FOOT) * ASPECT / 1.95).min((stage.width - gap) * 0.7));
            let (less, (each, _)) = (stage.width - gap - most, split(0.5, stage.height));
            let beside = vec![at(zero, zero, most, stage.height), at(most + gap, zero, less, each), at(most + gap, each + gap, less, each)];
            let ((most, less), (each, _)) = (split(2. / 3., stage.height), split(0.5, stage.width));
            (beside, vec![at(zero, zero, stage.width, most), at(zero, most + gap, each, less), at(each + gap, most + gap, each, less)])
        }
    };
    let worst = |tiles: &[Bounds<Pixels>]| {
        let off = |(i, tile): (usize, &Bounds<Pixels>)| {
            let height = (tile.size.height - foot(tile.size)).max(px(1.));
            cut(tile.size.width / height / if i == 0 { first } else { ASPECT })
        };
        tiles.iter().enumerate().map(off).fold(0., f32::max)
    };
    if worst(&beside) <= worst(&over) { beside } else { over }
}

/// The least of a picture's width that fills a place beside others.
pub const NARROW: f32 = 0.37;

/// How much a picture loses in a place `wide` times as wide as itself. A head is at the top
/// of a picture, so what is lost above and below counts for more than at the sides.
fn cut(wide: f32) -> f32 {
    // Past these it is shown whole, with empty bands.
    let bands = if (NARROW..=2.).contains(&wide) { 0. } else { 10. };
    wide.ln().abs() * if wide > 1. { 2.5 } else { 1. } + bands
}

/// A place this narrow shows less than half of a picture's width.
const HALF: f32 = 0.7;

/// Where we are in a film: a small picture in the corner of the large ones, over the words there.
pub fn mine(large: &[Bounds<Pixels>]) -> Bounds<Pixels> {
    let small = size(px(96.), px(72.));
    let right = large.iter().map(|tile| tile.right()).fold(px(0.), Pixels::max);
    let bottom = large.iter().map(|tile| tile.bottom()).fold(px(0.), Pixels::max);
    Bounds::new(point(right - small.width - px(8.), bottom - UNDER - small.height - px(8.)), small)
}

/// `k` large pictures and `n` more in a block beside them, on the right or below in a tall window.
/// Together they fill `stage`. The block has one or two lines of tiles; an odd one out is the
/// first, across both lines. `lead` is the shape of the first large one's picture.
pub fn cast(k: usize, n: usize, stage: Size<Pixels>, gap: Pixels, most: f32, lead: f32) -> (Vec<Bounds<Pixels>>, Vec<Bounds<Pixels>>) {
    let (large, beside) = block(k, n, stage, gap, most, lead);
    let lost = |tile: &Bounds<Pixels>| cut(tile.size.width / (tile.size.height - foot(tile.size)).max(px(1.)) / ASPECT);
    // Three who would each lose half of themselves are two, and the third is first in the block.
    match k == 3 && n > 0 && large.iter().skip(1).map(lost).fold(0., f32::max) > HALF {
        true => block(2, n + 1, stage, gap, most, lead),
        false => (large, beside),
    }
}

fn block(k: usize, n: usize, stage: Size<Pixels>, gap: Pixels, most: f32, lead: f32) -> (Vec<Bounds<Pixels>>, Vec<Bounds<Pixels>>) {
    if n == 0 {
        return (large(k, stage, gap, lead), Vec::new());
    }
    let wide = stage.width >= stage.height;
    // Laid out as if wide, and turned over at the end.
    let turn = |b: Bounds<Pixels>| match wide {
        true => b,
        false => Bounds::new(point(b.origin.y, b.origin.x), size(b.size.height, b.size.width)),
    };
    // Two side by side need more of it to show both whole faces.
    let most = if k == 2 { most.min(0.25) } else { most };
    let (long, short) = if wide { (stage.width, stage.height) } else { (stage.height, stage.width) };
    let at = |x, y, width, height| Bounds::new(point(x, y), size(width, height));
    let lay = |lines: usize, side: Pixels| {
        let x = long - side;
        let each = (side - gap * (lines - 1) as f32) / lines as f32;
        let (odd, rows) = (n % lines, n / lines);
        // The one across both lines is as high as its width asks for, if that leaves the rest room.
        let first = if odd > 0 && rows > 0 { (side / ASPECT + FOOT).min(short / 2.) + gap } else { px(0.) };
        let high = (short - first - gap * (rows.max(1) - 1) as f32) / rows.max(1) as f32;
        let mut tiles = Vec::new();
        if odd > 0 {
            tiles.push(at(x, px(0.), side, if rows > 0 { first - gap } else { short }));
        }
        for i in 0..rows * lines {
            tiles.push(at(x + (each + gap) * (i % lines) as f32, first + (high + gap) * (i / lines) as f32, each, high));
        }
        let tiles: Vec<_> = tiles.into_iter().map(turn).collect();
        (large(k, turn(at(px(0.), px(0.), x - gap, short)).size, gap, lead), tiles)
    };
    // A tile's picture is over its foot. How far it is from a camera's shape, and how wide a
    // whole camera picture would be in it, less for what is cut.
    let picture = |tile: &Bounds<Pixels>| size(tile.size.width, (tile.size.height - foot(tile.size)).max(px(1.)));
    let off = |tile: &Bounds<Pixels>| (picture(tile).width / picture(tile).height / ASPECT).ln().abs();
    let whole = |tile: &Bounds<Pixels>| f32::from(picture(tile).width.min(picture(tile).height * ASPECT)) * (-off(tile)).exp();
    // Each number of lines is as wide as cuts the least off those in the block, and the lines
    // that show the most of the smallest of them win. The large ones have the rest.
    (1..=2.min(n))
        .map(|lines| {
            let sides = (0..=20).map(|step| lay(lines, long * (0.14 + (most - 0.14) * step as f32 / 20.)));
            sides.min_by(|a, b| a.1.iter().map(off).fold(0., f32::max).total_cmp(&b.1.iter().map(off).fold(0., f32::max))).unwrap()
        })
        .rev()
        .max_by(|a, b| a.1.iter().map(whole).fold(f32::MAX, f32::min).total_cmp(&b.1.iter().map(whole).fold(f32::MAX, f32::min)))
        .unwrap()
}

/// How many people, with us, there is room for beside a shared screen.
pub fn beside(stage: Size<Pixels>, gap: Pixels) -> usize {
    let (long, side) = match stage.width >= stage.height {
        true => (stage.height, NARROWEST / ASPECT + FOOT_SMALL),
        false => (stage.width, NARROWEST),
    };
    (((long + gap) / (side + gap)) as usize).clamp(1, SHOWN + 1)
}

/// A shared screen, as large as it gets, and `n` people in a line beside it: on the right, or
/// below in a tall window.
pub fn with_share(n: usize, stage: Size<Pixels>, gap: Pixels) -> (Bounds<Pixels>, Vec<Bounds<Pixels>>) {
    let wide = stage.width >= stage.height;
    let long = if wide { stage.height } else { stage.width };
    let each = (long - gap * (n - 1) as f32) / n as f32;
    let tile = match wide {
        true => {
            // Their picture is over a foot, and the screen has what that leaves.
            let height = each.min(BESIDE_SHARE / ASPECT + FOOT_SMALL);
            size((height - FOOT_SMALL) * ASPECT, height)
        }
        false => {
            let width = each.min(BESIDE_SHARE);
            size(width, width / ASPECT + FOOT_SMALL)
        }
    };
    let side = if wide { tile.height } else { tile.width };
    let start = (long - side * n as f32 - gap * (n - 1) as f32) / 2.;
    let along = |i: usize| start + (side + gap) * i as f32;
    let (share, at): (_, Box<dyn Fn(usize) -> Point<Pixels>>) = match wide {
        true => (
            size(stage.width - tile.width - gap, stage.height),
            Box::new(|i| point(stage.width - tile.width, along(i))),
        ),
        false => (
            size(stage.width, stage.height - tile.height - gap),
            Box::new(|i| point(along(i), stage.height - tile.height)),
        ),
    };
    (Bounds::new(point(px(0.), px(0.)), share), (0..n).map(|i| Bounds::new(at(i), tile)).collect())
}

/// Bounds for `n` equal tiles filling `stage`, `gap` apart. Picks the column count whose cells
/// are closest to 16:9 (ties go to more columns) and centers a short last row.
fn grid(n: usize, stage: Size<Pixels>, gap: Pixels) -> Vec<Bounds<Pixels>> {
    if n == 0 {
        return Vec::new();
    }
    let cell = |columns: usize| {
        let rows = n.div_ceil(columns);
        size(
            (stage.width - gap * (columns - 1) as f32) / columns as f32,
            (stage.height - gap * (rows - 1) as f32) / rows as f32,
        )
    };
    let off = |columns: usize| {
        let cell = cell(columns);
        (cell.width / cell.height / ASPECT).ln().abs()
    };
    let columns = (1..=n)
        .rev()
        .min_by(|a, b| off(*a).total_cmp(&off(*b)))
        .unwrap();
    let cell = cell(columns);
    (0..n)
        .map(|i| {
            let (row, column) = (i / columns, i % columns);
            let in_row = columns.min(n - row * columns);
            let row_width = cell.width * in_row as f32 + gap * (in_row - 1) as f32;
            let left = (stage.width - row_width) / 2.;
            Bounds::new(
                point(
                    left + (cell.width + gap) * column as f32,
                    (cell.height + gap) * row as f32,
                ),
                cell,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fills(stage: Size<Pixels>, tiles: &[Bounds<Pixels>]) {
        let whole = Bounds::new(point(px(0.), px(0.)), stage);
        let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.01);
        for (i, tile) in tiles.iter().enumerate() {
            assert!(tile.left() >= whole.left() - px(0.01) && tile.top() >= px(-0.01), "{tile:?} in {stage:?}");
            assert!(tile.right() <= whole.right() + px(0.01) && tile.bottom() <= whole.bottom() + px(0.01), "{tile:?} in {stage:?}");
            assert!(tiles[..i].iter().all(|other| !other.intersects(tile)), "{tile:?} in {stage:?}");
        }
        // The block's edges are flush: someone touches each of them.
        assert!(tiles.iter().any(|t| near(t.left(), whole.left())) && tiles.iter().any(|t| near(t.right(), whole.right())));
        assert!(tiles.iter().any(|t| near(t.top(), whole.top())) && tiles.iter().any(|t| near(t.bottom(), whole.bottom())));
    }

    /// Nothing but gaps between them: no empty sheet.
    fn covers(stage: Size<Pixels>, tiles: &[Bounds<Pixels>], gap: Pixels) {
        let area = |s: Size<Pixels>| f32::from(s.width) * f32::from(s.height);
        let covered: f32 = tiles.iter().map(|tile| area(tile.size + size(gap, gap))).sum();
        let whole = area(size(stage.width + gap, stage.height + gap));
        assert!((covered / whole - 1.).abs() < 0.001, "{covered} of {whole} in {stage:?}");
    }

    #[test]
    fn the_large_ones_and_the_rest_fill_the_stage() {
        let gap = px(1.);
        for stage in [size(px(1100.), px(620.)), size(px(720.), px(400.)), size(px(1728.), px(1000.)), size(px(500.), px(900.)), size(px(360.), px(400.))] {
            for (k, n) in (1..=3).flat_map(|k| (0..=SHOWN - k).map(move |n| (k, n))) {
                let (large, rest) = cast(k, n, stage, gap, BESIDE, ASPECT);
                assert_eq!(large.len() + rest.len(), k + n);
                let all: Vec<_> = large.iter().chain(&rest).copied().collect();
                fills(stage, &all);
                covers(stage, &all, gap);
                // Nobody beside them is larger than the first of the large ones.
                let area = |tile: &Bounds<Pixels>| f32::from(tile.size.width) * f32::from(tile.size.height);
                assert!(rest.iter().all(|tile| area(tile) <= area(&large[0])), "{k} and {n} in {stage:?}");
            }
        }
    }

    /// A low strip cuts heads off: at 1.5 times too wide a third of the height is lost.
    #[test]
    fn two_large_ones_are_no_low_strips() {
        for (stage, n) in [size(px(1200.), px(670.)), size(px(720.), px(400.)), size(px(1728.), px(1000.))].into_iter().flat_map(|stage| (2..=6).map(move |n| (stage, n))) {
            // The first one's camera can be a squarer one.
            for (lead, tile) in [ASPECT, 4. / 3.].into_iter().flat_map(|lead| cast(2, n, stage, px(1.), BESIDE, lead).0.into_iter().zip([lead, ASPECT]).map(|(tile, lead)| (lead, tile))) {
                let shape = f32::from(tile.size.width / (tile.size.height - foot(tile.size))) / lead;
                assert!((NARROW..1.5).contains(&shape), "with {n} in {stage:?}: {shape} {tile:?}");
            }
        }
    }

    /// Without their feet, and those beside the large ones are not cut in half.
    #[test]
    fn pictures_keep_most_of_the_stage() {
        let area = |s: Size<Pixels>| f32::from(s.width) * f32::from(s.height);
        let shape = |tile: &Bounds<Pixels>| f32::from(tile.size.width / (tile.size.height - foot(tile.size))) / ASPECT;
        for stage in [size(px(1200.), px(670.)), size(px(720.), px(400.)), size(px(1728.), px(1000.))] {
            // One alone beside the others is never asked for.
            for (k, n) in (1..=3).flat_map(|k| (0..=SHOWN - k).map(move |n| (k, n))).filter(|(_, n)| *n != 1) {
                let (large, rest) = cast(k, n, stage, px(1.), BESIDE, ASPECT);
                let pictures: f32 = rest.iter().chain(&large).map(|tile| area(size(tile.size.width, tile.size.height - foot(tile.size)))).sum();
                assert!(pictures / area(stage) > 0.8, "{k} and {n} in {stage:?}: {}", pictures / area(stage));
                println!("{k} large and {n} beside in {stage:?}: {:.3} {:?}", pictures / area(stage), rest.first().map(|tile| tile.size));
                for tile in &rest {
                    assert!((0.5..=2.).contains(&shape(tile)), "{k} and {n} in {stage:?}: {tile:?} is {}", shape(tile));
                }
            }
        }
    }

    #[test]
    fn a_shared_screen_has_what_the_people_beside_it_leave() {
        let stage = size(px(960.), px(520.));
        let (share, people) = with_share(2, stage, px(1.));
        assert_eq!(share, Bounds::new(point(px(0.), px(0.)), size(px(767.), px(520.))), "as wide as without their feet");
        assert_eq!(people[0].size, size(px(192.), px(108.) + FOOT_SMALL));
        // Nine still fit, in a window either way up.
        for stage in [stage, size(px(520.), px(960.))] {
            let (share, people) = with_share(9, stage, px(1.));
            let whole = Bounds::new(point(px(0.), px(0.)), stage);
            assert!(people.iter().all(|tile| whole.dilate(px(0.01)).contains(&tile.origin)));
            assert!(people[8].right() <= stage.width + px(0.01) && people[8].bottom() <= stage.height + px(0.01));
            assert!(people.iter().all(|tile| !share.intersects(tile)));
        }
    }

    fn columns_rows(n: usize, w: f32, h: f32) -> (usize, usize) {
        let tiles = grid(n, size(px(w), px(h)), px(1.));
        let mut xs: Vec<f32> = tiles.iter().map(|b| b.origin.x.into()).collect();
        let mut ys: Vec<f32> = tiles.iter().map(|b| b.origin.y.into()).collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        xs.dedup();
        ys.sort_by(|a, b| a.total_cmp(b));
        ys.dedup();
        (xs.len(), ys.len())
    }

    #[test]
    fn picks_the_grid() {
        // Stage of a 960x600 window minus both bars.
        for (n, want) in [(1, (1, 1)), (2, (2, 1)), (4, (2, 2)), (6, (3, 2)), (9, (3, 3))] {
            assert_eq!(columns_rows(n, 960., 520.), want, "{n} tiles");
        }
        // A tall window stacks.
        assert_eq!(columns_rows(2, 500., 900.), (1, 2));
    }

    #[test]
    fn we_come_last_and_sit_in_the_corner_of_a_pair() {
        let stage = size(px(960.), px(520.));
        let whole = Bounds::new(point(px(0.), px(0.)), stage);
        let corner = Corner::BOTTOM_RIGHT;
        assert_eq!(people(0, corner, stage, px(1.)), [whole]);
        let pair = people(1, corner, stage, px(1.));
        assert_eq!(pair[0], whole);
        assert_eq!(pair[1], Bounds::new(point(px(788.), px(418.)), size(px(160.), px(90.))));
        assert_eq!(people(3, corner, stage, px(1.)), grid(4, stage, px(1.)));
    }

    #[test]
    fn people_beside_a_screen_stay_readable() {
        assert_eq!(beside(size(px(960.), px(520.)), px(1.)), 6);
        assert_eq!(beside(size(px(390.), px(600.)), px(1.)), 4);
        assert_eq!(beside(size(px(40.), px(30.)), px(1.)), 1);
    }

    #[test]
    fn every_corner_is_nearest_to_itself() {
        let stage = size(px(960.), px(520.));
        for (right, bottom) in [(false, false), (false, true), (true, false), (true, true)] {
            let corner = Corner { right, bottom };
            assert_eq!(Corner::nearest(corner.slot(stage).center(), stage), corner);
        }
    }

    #[test]
    fn centers_a_short_last_row() {
        let stage = size(px(960.), px(520.));
        let tiles = grid(3, stage, px(1.));
        assert_eq!(tiles[0].size, tiles[2].size);
        let last = tiles[2];
        let left = last.origin.x;
        let right = stage.width - (last.origin.x + last.size.width);
        assert!((left - right).abs() < px(0.01), "{left:?} vs {right:?}");
        let five = grid(5, stage, px(1.));
        assert_eq!(five[3].origin.y, five[4].origin.y);
        assert!(five[3].origin.x > px(0.));
    }

    #[test]
    fn fills_the_stage() {
        let stage = size(px(960.), px(520.));
        for n in 1..=9 {
            for tile in grid(n, stage, px(1.)) {
                assert!(tile.origin.x >= px(0.) && tile.origin.y >= px(0.));
                assert!(tile.origin.x + tile.size.width <= stage.width + px(0.01));
                assert!(tile.origin.y + tile.size.height <= stage.height + px(0.01));
            }
        }
    }
}
