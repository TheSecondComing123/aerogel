use gpui::{Bounds, Pixels, Point, Size, point, px, size};

const ASPECT: f32 = 16. / 9.;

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

/// How many others get a tile. With us that is nine; more would be too small to see.
pub const SHOWN: usize = 8;

/// How wide someone is beside a shared screen, at most.
const BESIDE: Pixels = px(192.);
/// And at least. A name needs that much.
pub const NARROWEST: Pixels = px(96.);

/// How wide our own picture is before a call, and the room the controls under it need.
const MIRROR: Pixels = px(412.);
const CONTROLS: Pixels = px(180.);
/// And the line over it.
pub const TITLE: Pixels = px(54.);

/// The room the drawing tools have under a shared screen.
pub const TOOLS: Pixels = px(52.);

/// The calls to get back to, beside our picture, and what is between them.
const RECENTS: Pixels = px(260.);
const BETWEEN: Pixels = px(36.);

/// Our own picture before a call, so that it and what is around it are centered in `stage`. The
/// second is the room beside it for the calls to get back to, if there are any.
pub fn mirror(stage: Size<Pixels>, recents: bool) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let tallest = (stage.height - TITLE - CONTROLS).max(px(90.));
    let width = MIRROR.min(stage.width - px(48.)).min(tallest * ASPECT);
    let height = width / ASPECT;
    let top = TITLE + ((stage.height - TITLE - height - CONTROLS) / 2.).max(px(0.));
    let beside = RECENTS.min(stage.width - px(48.) - width - BETWEEN);
    let left = (stage.width - width - if recents { BETWEEN + beside } else { px(0.) }) / 2.;
    let list = point(left + width + BETWEEN, top);
    (Bounds::new(point(left, top), size(width, height)), Bounds::new(list, size(beside, stage.height - top)))
}

/// Bounds for `others` people and then us: alone we fill the stage, with one other we sit in
/// `corner` over them, and past that we are the last tile of the grid.
pub fn people(others: usize, corner: Corner, stage: Size<Pixels>, gap: Pixels) -> Vec<Bounds<Pixels>> {
    if others != 1 {
        return grid(others + 1, stage, gap);
    }
    vec![Bounds::new(point(px(0.), px(0.)), stage), corner.slot(stage)]
}

/// How many people, with us, there is room for beside a shared screen.
pub fn beside(stage: Size<Pixels>, gap: Pixels) -> usize {
    let (long, side) = match stage.width >= stage.height {
        true => (stage.height, NARROWEST / ASPECT),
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
            let height = each.min(BESIDE / ASPECT);
            size(height * ASPECT, height)
        }
        false => {
            let width = each.min(BESIDE);
            size(width, width / ASPECT)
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

    /// web/src/lib/lib.test.ts has the same numbers.
    #[test]
    fn a_shared_screen_leaves_a_column_for_people() {
        let stage = size(px(960.), px(520.));
        let (share, people) = with_share(2, stage, px(1.));
        assert_eq!(share, Bounds::new(point(px(0.), px(0.)), size(px(767.), px(520.))));
        assert_eq!(people[0], Bounds::new(point(px(768.), px(151.5)), size(px(192.), px(108.))));
        assert_eq!(people[1].origin.y, px(260.5));
        // Nine still fit, in a window either way up.
        for stage in [stage, size(px(520.), px(960.))] {
            let (share, people) = with_share(9, stage, px(1.));
            let whole = Bounds::new(point(px(0.), px(0.)), stage);
            assert!(people.iter().all(|tile| whole.dilate(px(0.01)).contains(&tile.origin)));
            assert!(people[8].right() <= stage.width + px(0.01) && people[8].bottom() <= stage.height + px(0.01));
            assert!(people.iter().all(|tile| !share.intersects(tile)));
        }
    }

    #[test]
    fn people_beside_a_screen_stay_readable() {
        assert_eq!(beside(size(px(960.), px(520.)), px(1.)), 9);
        assert_eq!(beside(size(px(600.), px(364.)), px(1.)), 6);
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
