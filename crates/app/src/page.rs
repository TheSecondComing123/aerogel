//! What people draw on a shared screen while it is recorded, as pictures of it with the lines on.
//! Lines aren't in the film.
use std::fmt::Write;
use std::path::Path;
use std::time::Duration;

use call::{Still, Tool};
use gpui::{Context, SvgRenderer, point, px};

use crate::Stage;
use crate::draw::{COLORS, Line, Step, trace};

/// Nobody has drawn for this long, so it is worth a picture.
// ponytail: what is drawn in the last moment of a recording isn't in it.
const STILL: Duration = Duration::from_millis(700);
/// How many points of a picture are one of the window's, about.
const WIDE: f32 = 1000.;

/// The lines, as large as the picture they go on.
fn svg(lines: &[Line], width: u32, height: u32) -> String {
    let (w, h) = (width as f32, height as f32);
    let by = (w / WIDE).max(1.);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" fill="none" stroke-linecap="round" stroke-linejoin="round">"#);
    for line in lines {
        let points: Vec<_> = line.points.iter().map(|(x, y)| point(px(x * w), px(y * h))).collect();
        let (color, thick) = (COLORS[line.look.color % COLORS.len()], line.width() * by);
        let path = match points[..] {
            // ponytail: a text is not on the kept page, as the renderer has no fonts; drawn as letters if someone misses it.
            _ if line.look.tool == Tool::Text => continue,
            [] => continue,
            // A click. Without a length it would have no round ends.
            [at] => format!("M{} {}l.01 0", f32::from(at.x), f32::from(at.y)),
            _ => trace(line.look.tool, &points, thick).iter().fold(String::new(), |mut path, step| {
                let mut go = |letter: char, points: &[gpui::Point<gpui::Pixels>]| {
                    path.push(letter);
                    points.iter().for_each(|at| write!(path, "{} {} ", f32::from(at.x), f32::from(at.y)).unwrap());
                };
                match *step {
                    Step::Move(to) => go('M', &[to]),
                    Step::Line(to) => go('L', &[to]),
                    Step::Curve(to, by) => go('Q', &[by, to]),
                    Step::Close => go('Z', &[]),
                }
                path
            }),
        };
        let marker = line.look.tool == Tool::Marker;
        if !marker {
            write!(svg, r##"<path d="{path}" stroke="#fff" stroke-width="{}"/>"##, thick + 3. * by).unwrap();
        }
        write!(svg, r##"<path d="{path}" stroke="#{color:06x}" stroke-width="{thick}" stroke-opacity="{}"/>"##, if marker { 0.4 } else { 1. }).unwrap();
    }
    svg + "</svg>"
}

fn save(mut still: Still, lines: &[Line], renderer: &SvgRenderer, path: &Path) -> Result<(), String> {
    let parsed = renderer.parse_svg(svg(lines, still.width, still.height).as_bytes()).map_err(|e| e.to_string())?;
    let size = gpui::size(gpui::DevicePixels(still.width as i32), gpui::DevicePixels(still.height as i32));
    let drawn = renderer.render_parsed(&parsed, gpui::SvgSize::ExactSize(size)).map_err(|e| e.to_string())?;
    let drawn = drawn.as_bytes(0).unwrap_or_default();
    for (under, over) in still.data.chunks_exact_mut(4).zip(drawn.chunks_exact(4)) {
        let much = over[3] as u32;
        for (under, over) in under.iter_mut().zip([over[2], over[1], over[0]]) {
            *under = ((over as u32 * much + *under as u32 * (255 - much)) / 255) as u8;
        }
    }
    let picture = image::RgbaImage::from_raw(still.width, still.height, still.data).ok_or("not a whole picture")?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    picture.save(path).map_err(|e| e.to_string())
}

impl Stage {
    /// Something that stays was drawn on `on`'s screen, or taken away.
    pub fn keep_page(&mut self, on: &Option<String>, cx: &mut Context<Self>) {
        let Some(period) = self.drawing_period() else { return };
        if self.taping_into().is_none_or(|(folder, ..)| folder.page(on).is_none()) {
            return;
        }
        let screen = on.clone();
        let page = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STILL).await;
            let ready = this.update(cx, |this, cx| {
                if this.drawing_period() != Some(period) { return None; }
                let lines = this.drawing.taped(&screen, period.0);
                let (folder, ..) = this.taping_into()?;
                let page = folder.page(&screen).filter(|_| !lines.is_empty())?;
                Some((page, lines, this.call.still(screen.clone()), cx.svg_renderer()))
            });
            let Ok(Some((page, lines, still, renderer))) = ready else { return };
            let Some(still) = still.await else { return };
            if !this.update(cx, |this, _| this.drawing_period() == Some(period)).unwrap_or(false) { return; }
            let saving = cx.background_executor().spawn(async move { save(still, &lines, &renderer, &page) });
            if let Err(e) = saving.await {
                eprintln!("drawing: {e}");
            }
            this.update(cx, |this, _| this.tape.folder.iter_mut().chain(&mut this.tape.done).for_each(|folder| folder.count_pages())).ok();
        });
        self.tape.pages.insert(on.clone(), page);
    }

    /// Nothing is left on `on`'s screen of what was drawn.
    pub fn turn_page(&mut self, on: &Option<String>) {
        if let Some(folder) = &mut self.tape.folder {
            folder.turn_page(on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn lines_land_on_the_picture(cx: &mut gpui::TestAppContext) {
        let look = |tool, color| call::Look { tool, color, size: 3, keep: true };
        let line = |look, points: &[(f32, f32)]| Line::new(look, points.to_vec());
        let lines = [line(look(Tool::Box, 1), &[(0.1, 0.1), (0.5, 0.9)]), line(look(Tool::Pen, 0), &[(0.8, 0.5)])];
        let still = Still { width: 200, height: 101, data: [10, 20, 30, 255].repeat(200 * 101) };
        let path = std::env::temp_dir().join(format!("aerogel-page-{}/drawings/1.png", std::process::id()));
        let renderer = cx.update(|cx| cx.svg_renderer());
        save(still, &lines, &renderer, &path).unwrap();
        let page = image::open(&path).unwrap().to_rgb8();
        assert_eq!(page.dimensions(), (200, 101));
        assert_eq!(page.get_pixel(60, 50).0, [10, 20, 30], "what was shared is still there");
        assert_eq!(page.get_pixel(20, 50).0, [0x1e, 0x66, 0xf5]);
        assert_eq!(page.get_pixel(160, 50).0, [0xfe, 0x64, 0x0b]);
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }
}
