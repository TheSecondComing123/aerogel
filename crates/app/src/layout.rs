use gpui::{Bounds, Pixels, Size, point, size};

const ASPECT: f32 = 16. / 9.;

/// Bounds for `n` equal tiles filling `stage`, `gap` apart. Picks the column count whose cells
/// are closest to 16:9 (ties go to more columns) and centers a short last row.
pub fn grid(n: usize, stage: Size<Pixels>, gap: Pixels) -> Vec<Bounds<Pixels>> {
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
    use gpui::px;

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
