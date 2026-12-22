//! CPU rasterization of shared cell operations; no editor or widget logic.
use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use edutor::presentation::{
    frame::Screen,
    layout::Size,
    paint::{self, Canvas, Cursor, Op},
    theme::{Rgb, Theme},
};
use std::{collections::HashMap, io};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn rgb(value: Rgb) -> u32 {
    (u32::from(value.r) << 16) | (u32::from(value.g) << 8) | u32::from(value.b)
}

fn blend(dst: u32, src: u32, alpha: u8) -> u32 {
    let a = u32::from(alpha);
    let channel =
        |shift: u32| (((src >> shift) & 255u32) * a + ((dst >> shift) & 255u32) * (255 - a) + 127) / 255;
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

// Widget borders are cell geometry, not font metrics. Drawing each arm to
// its cell edge keeps adjacent cells joined at every line height and DPI.
fn frame_arms(grapheme: &str) -> Option<(bool, bool, bool, bool)> {
    // left, right, up, down
    Some(match grapheme {
        "─" => (true, true, false, false),
        "│" => (false, false, true, true),
        "┌" => (false, true, false, true),
        "┐" => (true, false, false, true),
        "└" => (false, true, true, false),
        "┘" => (true, false, true, false),
        _ => return None,
    })
}

fn frame_pixel(arms: (bool, bool, bool, bool), width: usize, height: usize, x: usize, y: usize) -> bool {
    let (left, right, up, down) = arms;
    let cx = width / 2;
    let cy = height / 2;
    let stroke = (height / 20).max(1);
    let half = stroke / 2;
    let x0 = cx.saturating_sub(half);
    let y0 = cy.saturating_sub(half);
    let x1 = x0 + stroke;
    let y1 = y0 + stroke;
    ((y0..y1).contains(&y) && (left && x < x1 || right && x >= x0))
        || ((x0..x1).contains(&x) && (up && y < y1 || down && y >= y0))
}

struct Pixel {
    x: usize,
    y: usize,
    color: u32,
    alpha: u8,
}

pub(super) struct Raster {
    fonts: FontSystem,
    cache: SwashCache,
    buffer: Buffer,
    glyphs: HashMap<(String, u32, bool), Vec<Pixel>>,
    pub cell_width: usize,
    pub cell_height: usize,
    scale: f64,
}

fn metrics(scale: f64) -> Metrics {
    let scale = scale.clamp(0.75, 3.0) as f32;
    Metrics::new((15.0 * scale).round(), (20.0 * scale).round())
}

impl Raster {
    pub fn new(scale: f64) -> Self {
        let mut fonts = FontSystem::new();
        let buffer = Buffer::new(&mut fonts, metrics(scale));
        let mut raster = Self {
            fonts,
            cache: SwashCache::new(),
            buffer,
            glyphs: HashMap::new(),
            cell_width: 1,
            cell_height: 1,
            scale,
        };
        raster.measure();
        raster
    }

    fn measure(&mut self) {
        let metric = metrics(self.scale);
        let mut buffer = self.buffer.borrow_with(&mut self.fonts);
        buffer.set_size(None, Some(metric.line_height));
        buffer.set_text(
            "M",
            &Attrs::new().family(Family::Monospace),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(true);
        self.cell_width = buffer
            .layout_runs()
            .next()
            .map_or(metric.font_size * 0.62, |run| run.line_w)
            .ceil()
            .max(1.0) as usize;
        self.cell_height = metric.line_height as usize;
    }

    pub fn set_scale(&mut self, scale: f64) {
        if self.scale != scale {
            self.scale = scale;
            self.buffer = Buffer::new(&mut self.fonts, metrics(scale));
            self.glyphs.clear();
            self.cache = SwashCache::new();
            self.measure();
        }
    }

    pub fn size(&self, width: u32, height: u32) -> Size {
        Size {
            width: width as usize / self.cell_width,
            height: height as usize / self.cell_height,
        }
    }

    fn glyph(&mut self, grapheme: &str, cells: usize, color: Rgb, bold: bool) -> &[Pixel] {
        let key = (grapheme.to_owned(), rgb(color), bold);
        if !self.glyphs.contains_key(&key) {
            // Bounded cache, independent of document size.
            if self.glyphs.len() >= 1024 {
                self.glyphs.clear();
                self.cache = SwashCache::new();
            }
            let width = self.cell_width * cells;
            let height = self.cell_height;
            let attrs = Attrs::new().family(Family::Monospace).weight(if bold {
                Weight::BOLD
            } else {
                Weight::NORMAL
            });
            let mut buffer = self.buffer.borrow_with(&mut self.fonts);
            buffer.set_size(None, Some(height as f32));
            buffer.set_text(grapheme, &attrs, Shaping::Advanced);
            buffer.shape_until_scroll(true);
            let mut pixels = Vec::new();
            buffer.draw(
                &mut self.cache,
                Color::rgb(color.r, color.g, color.b),
                |x, y, w, h, color| {
                    let (r, g, b, alpha) = color.as_rgba_tuple();
                    if alpha == 0 {
                        return;
                    }
                    let color = rgb(Rgb { r, g, b });
                    for dy in 0..h as i32 {
                        for dx in 0..w as i32 {
                            let (px, py) = (x + dx, y + dy);
                            if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height
                            {
                                pixels.push(Pixel {
                                    x: px as usize,
                                    y: py as usize,
                                    color,
                                    alpha,
                                });
                            }
                        }
                    }
                },
            );
            self.glyphs.insert(key.clone(), pixels);
        }
        &self.glyphs[&key]
    }

    pub fn draw(
        &mut self,
        pixels: &mut [u32],
        width: u32,
        height: u32,
        screen: &Screen,
    ) -> io::Result<()> {
        pixels.fill(rgb(screen.theme.background));
        let size = self.size(width, height);
        let mut canvas = PixelCanvas {
            raster: self,
            pixels,
            width: width as usize,
            height: height as usize,
            position: (0, 0),
            foreground: screen.theme.text,
            background: screen.theme.background,
            theme: screen.theme,
            bold: false,
            cursor: Cursor::Bar,
        };
        paint::draw(&mut canvas, screen, size)?;
        // A physical-pixel accent belongs to the backend, not the shared
        // cell layout. The text area and mouse coordinates stay identical.
        desktop_accent(pixels, width as usize, size, self.cell_width, self.cell_height, screen.theme);
        Ok(())
    }
}

/// A short, one-pixel accent below the final (reserved) status cell.
fn desktop_accent(pixels: &mut [u32], width: usize, size: Size, cell_width: usize, cell_height: usize, theme: Theme) {
    if width == 0 || size.height < 2 || size.width < 2 {
        return;
    }
    let y = size.height * cell_height - 1;
    // The painter deliberately reserves the final status cell. Use the
    // rightmost part of the window, without adding layout or consuming cells.
    if let Some(row) = pixels.get_mut(y * width..(y + 1) * width) {
        let start = (size.width - 1) * cell_width;
        let end = size.width * cell_width;
        row[start..end].fill(blend(rgb(theme.bar), rgb(theme.insert_mode), 90));
    }
}

struct PixelCanvas<'a> {
    raster: &'a mut Raster,
    pixels: &'a mut [u32],
    width: usize,
    height: usize,
    position: (usize, usize),
    theme: Theme,
    foreground: Rgb,
    background: Rgb,
    bold: bool,
    cursor: Cursor,
}

impl PixelCanvas<'_> {
    fn origin(&self) -> (usize, usize) {
        (
            self.position.0.saturating_mul(self.raster.cell_width),
            self.position.1.saturating_mul(self.raster.cell_height),
        )
    }

    fn rectangle(&mut self, width: usize, height: usize, color: u32, alpha: u8) {
        let (x, y) = self.origin();
        if x >= self.width || y >= self.height {
            return;
        }
        let end_x = x.saturating_add(width).min(self.width);
        let end_y = y.saturating_add(height).min(self.height);
        for row in y..end_y {
            let line = &mut self.pixels[row * self.width + x..row * self.width + end_x];
            if alpha == 255 {
                line.fill(color);
            } else {
                for pixel in line {
                    *pixel = blend(*pixel, color, alpha);
                }
            }
        }
    }

    fn text(&mut self, value: &str) {
        for grapheme in value.graphemes(true) {
            let cells = UnicodeWidthStr::width(grapheme);
            if cells == 0 {
                continue;
            }
            let (x, y) = self.origin();
            if x >= self.width || y >= self.height {
                break;
            }
            self.rectangle(
                self.raster.cell_width * cells,
                self.raster.cell_height,
                rgb(self.background),
                255,
            );
            if self.foreground == self.theme.border && let Some(arms) = frame_arms(grapheme) {
                let width = self.raster.cell_width;
                let height = self.raster.cell_height;
                for dy in 0..height.min(self.height - y) {
                    for dx in 0..width.min(self.width - x) {
                        if frame_pixel(arms, width, height, dx, dy) {
                            self.pixels[(y + dy) * self.width + x + dx] = rgb(self.foreground);
                        }
                    }
                }
            } else if grapheme != " " {
                let pixels = self
                    .raster
                    .glyph(grapheme, cells, self.foreground, self.bold);
                for pixel in pixels {
                    let (px, py) = (x + pixel.x, y + pixel.y);
                    if px < self.width && py < self.height {
                        let dst = &mut self.pixels[py * self.width + px];
                        *dst = blend(*dst, pixel.color, pixel.alpha);
                    }
                }
            }
            self.position.0 += cells;
        }
    }
}

impl Canvas for PixelCanvas<'_> {
    fn apply(&mut self, op: Op<'_>) -> io::Result<()> {
        match op {
            Op::Position(x, y) => self.position = (x, y),
            Op::Foreground(color) => self.foreground = color,
            Op::Background(color) => self.background = color,
            Op::Bold(value) => self.bold = value,
            Op::ClearLine => self.rectangle(
                self.width.saturating_sub(self.origin().0),
                self.raster.cell_height,
                rgb(self.background),
                255,
            ),
            Op::Text(value) => self.text(&value),
            Op::CursorShape(shape) => self.cursor = shape,
            Op::Show => {
                let (width, color, alpha) = match self.cursor {
                    Cursor::Bar => (2, rgb(self.theme.text), 255),
                    Cursor::Block => (self.raster.cell_width, rgb(self.theme.active_filename), 100),
                };
                self.rectangle(width, self.raster.cell_height, color, alpha);
            }
            Op::Hide | Op::Reset => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_strokes_join_at_cell_edges_at_any_dpi() {
        for (w, h) in [(9, 20), (13, 27), (18, 40)] {
            let horizontal = frame_arms("─").unwrap();
            let vertical = frame_arms("│").unwrap();
            let corner = frame_arms("┌").unwrap();
            assert!(frame_pixel(horizontal, w, h, 0, h / 2));
            assert!(frame_pixel(horizontal, w, h, w - 1, h / 2));
            assert!(frame_pixel(vertical, w, h, w / 2, 0));
            assert!(frame_pixel(vertical, w, h, w / 2, h - 1));
            assert!(frame_pixel(corner, w, h, w - 1, h / 2));
            assert!(frame_pixel(corner, w, h, w / 2, h - 1));
            assert!(!frame_pixel(corner, w, h, 0, h / 2));
            assert!(!frame_pixel(corner, w, h, w / 2, 0));
        }
    }

    #[test]
    fn desktop_accent_only_changes_reserved_status_cell_edge() {
        use edutor::presentation::theme::ThemeName;
        for theme in [ThemeName::EduDark.palette(), ThemeName::EduLight.palette()] {
            let width = 32;
            let size = Size { width: 3, height: 2 };
            let mut pixels = vec![rgb(theme.bar); width * 41];
            desktop_accent(&mut pixels, width, size, 10, 20, theme);
            let accent = blend(rgb(theme.bar), rgb(theme.insert_mode), 90);
            assert_ne!(accent, rgb(theme.bar));
            for (i, &pixel) in pixels.iter().enumerate() {
                let expected = if i / width == 39 && (20..30).contains(&(i % width)) {
                    accent
                } else {
                    rgb(theme.bar)
                };
                assert_eq!(pixel, expected);
            }
        }
    }

    #[test]
    fn pixel_blending_preserves_rgb_endpoints() {
        assert_eq!(blend(0x0000ff, 0xff0000, 0), 0x0000ff);
        assert_eq!(blend(0x0000ff, 0xff0000, 255), 0xff0000);
        assert_eq!(blend(0x0000ff, 0xff0000, 128), 0x80007f);
    }
}
