use gtk::prelude::*;
use gtk::{gdk, graphene, gsk};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    red: u8,
    green: u8,
    blue: u8,
    opacity: f32,
}

impl Tone {
    pub const WHITE: Self = Self::new(255, 255, 255);

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red,
            green,
            blue,
            opacity: 1.0,
        }
    }

    pub const fn faded(self, opacity: f32) -> Self {
        Self { opacity, ..self }
    }

    fn rgba(self) -> gdk::RGBA {
        let share = |channel: u8| f32::from(channel) / f32::from(u8::MAX);
        gdk::RGBA::new(
            share(self.red),
            share(self.green),
            share(self.blue),
            self.opacity,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Block {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn enlarged(self, by: f32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.width + by * 2.0,
            self.height + by * 2.0,
        )
    }

    pub fn rect(self) -> graphene::Rect {
        graphene::Rect::new(self.x, self.y, self.width.max(0.0), self.height.max(0.0))
    }

    pub fn rounded(self, radius: f32) -> gsk::RoundedRect {
        let most = self.width.min(self.height).max(0.0) / 2.0;
        gsk::RoundedRect::from_rect(self.rect(), radius.min(most))
    }
}

pub fn polygon(points: &[(f32, f32)]) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    let mut points = points.iter();
    if let Some((x, y)) = points.next() {
        builder.move_to(*x, *y);
    }
    for (x, y) in points {
        builder.line_to(*x, *y);
    }
    builder.close();
    builder.to_path()
}

pub struct Pen<'pen> {
    pub snapshot: &'pen gtk::Snapshot,
}

impl Pen<'_> {
    pub fn fill(&self, block: Block, radius: f32, tone: Tone) {
        if block.width <= 0.0 || block.height <= 0.0 {
            return;
        }
        if radius <= 0.0 {
            self.snapshot.append_color(&tone.rgba(), &block.rect());
            return;
        }
        self.snapshot.push_rounded_clip(&block.rounded(radius));
        self.snapshot.append_color(&tone.rgba(), &block.rect());
        self.snapshot.pop();
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, tone: Tone) {
        self.fill(
            Block::new(x - radius, y - radius, radius * 2.0, radius * 2.0),
            radius,
            tone,
        );
    }

    pub fn border(&self, outer: Block, radius: f32, width: f32, tone: Tone) {
        let color = tone.rgba();
        self.snapshot
            .append_border(&outer.rounded(radius), &[width; 4], &[color; 4]);
    }

    pub fn shade(&self, path: &gsk::Path, area: Block, (above, below): (Tone, Tone)) {
        self.snapshot.push_fill(path, gsk::FillRule::Winding);
        self.gradient(area, (above, below));
        self.snapshot.pop();
    }

    pub fn gradient(&self, area: Block, (above, below): (Tone, Tone)) {
        self.snapshot.append_linear_gradient(
            &area.rect(),
            &graphene::Point::new(area.x, area.y),
            &graphene::Point::new(area.x, area.y + area.height),
            &[
                gsk::ColorStop::new(0.0, above.rgba()),
                gsk::ColorStop::new(1.0, below.rgba()),
            ],
        );
    }

    pub fn shape(&self, path: &gsk::Path, tone: Tone) {
        self.snapshot
            .append_fill(path, gsk::FillRule::Winding, &tone.rgba());
    }

    pub fn trace(&self, path: &gsk::Path, width: f32, tone: Tone) {
        let stroke = gsk::Stroke::new(width);
        stroke.set_line_cap(gsk::LineCap::Round);
        stroke.set_line_join(gsk::LineJoin::Round);
        self.snapshot.append_stroke(path, &stroke, &tone.rgba());
    }

    pub fn lines(&self, lines: &[&[(f32, f32)]], width: f32, tone: Tone) {
        let builder = gsk::PathBuilder::new();
        for line in lines {
            let mut points = line.iter();
            if let Some((x, y)) = points.next() {
                builder.move_to(*x, *y);
            }
            for (x, y) in points {
                builder.line_to(*x, *y);
            }
        }
        self.trace(&builder.to_path(), width, tone);
    }
}
