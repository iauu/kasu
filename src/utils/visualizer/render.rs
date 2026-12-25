use tiny_skia::{Color, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

pub struct RenderStyle {
    pub width: u32,
    pub height: u32,
    pub trail_len: usize,
    pub alpha_decay: f32,
    pub scale_decay: f32,
    pub line_width: f32,
}

impl Default for RenderStyle {
    fn default() -> Self {
        Self {
            width: 540,
            height: 540,
            trail_len: 40,
            alpha_decay: 0.92,
            scale_decay: 0.985,
            line_width: 1.5,
        }
    }
}

pub fn build_path(points: &[(f32, f32)]) -> Option<Path> {
    let n = points.len();
    if n == 0 {
        return None;
    }
    let get = |i: isize| points[(((i % n as isize) + n as isize) % n as isize) as usize];
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].0, points[0].1);
    for i in 0..n {
        let p0 = get(i as isize - 1);
        let p1 = get(i as isize);
        let p2 = get(i as isize + 1);
        let p3 = get(i as isize + 2);
        let cp1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let cp2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        pb.cubic_to(cp1.0, cp1.1, cp2.0, cp2.1, p2.0, p2.1);
    }
    pb.close();
    pb.finish()
}

pub fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let h = hue.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = lightness - c / 2.0;
    let to_u8 = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to_u8(r), to_u8(g), to_u8(b)]
}

struct TrailFrame {
    path: Path,
    rgb: [u8; 3],
}

pub struct Renderer {
    style: RenderStyle,
    pixmap: Pixmap,
    history: Vec<TrailFrame>,
}

impl Renderer {
    pub fn new(style: RenderStyle) -> Option<Self> {
        let pixmap = Pixmap::new(style.width, style.height)?;
        Some(Self {
            style,
            pixmap,
            history: Vec::new(),
        })
    }

    pub fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    pub fn frame_data(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn push_frame(&mut self, points: &[(f32, f32)], rgb: [u8; 3]) {
        if let Some(path) = build_path(points) {
            self.history.push(TrailFrame { path, rgb });
            let max = self.style.trail_len.max(1);
            if self.history.len() > max {
                let drop = self.history.len() - max;
                self.history.drain(..drop);
            }
        }
        self.redraw();
    }

    fn redraw(&mut self) {
        self.pixmap.fill(Color::BLACK);
        let (cx, cy) = (self.style.width as f32 / 2.0, self.style.height as f32 / 2.0);
        let len = self.history.len();

        for (idx, frame) in self.history.iter().enumerate() {
            let age = (len - 1 - idx) as i32;
            let alpha = self.style.alpha_decay.powi(age);
            if alpha <= 1.0 / 255.0 {
                continue;
            }
            let scale = self.style.scale_decay.powi(age);
            let xf = Transform::from_row(scale, 0.0, 0.0, scale, cx - cx * scale, cy - cy * scale);

            let mut paint = Paint::default();
            paint.set_color_rgba8(frame.rgb[0], frame.rgb[1], frame.rgb[2], (alpha * 255.0) as u8);
            paint.anti_alias = true;

            let stroke = Stroke {
                width: self.style.line_width,
                ..Stroke::default()
            };
            self.pixmap.stroke_path(&frame.path, &paint, &stroke, xf, None);
        }
    }
}
