use eframe::egui::{self, epaint::CubicBezierShape, vec2, Color32, Pos2, Rect, Stroke};

pub(super) struct Wire {
    pub stroke: Stroke,
    scale: f32,
    strength: f32,
    dot: Color32,
    progress: Option<f32>,
    time: f64,
}

impl Wire {
    pub fn new(
        color: Color32,
        dot: Color32,
        strength: f32,
        scale: f32,
        progress: Option<f32>,
        time: f64,
    ) -> Self {
        let color = if strength > 0.0 {
            color.lerp_to_gamma(dot, 0.15 * strength)
        } else {
            color.gamma_multiply(0.32)
        };
        Self {
            stroke: Stroke::new((1.5 * scale).max(0.7), color),
            scale,
            strength,
            dot,
            progress,
            time,
        }
    }

    pub fn curve(&self, painter: &egui::Painter, curve: CubicBezierShape) {
        if !painter.clip_rect().intersects(curve.visual_bounding_rect()) {
            return;
        }
        let end = curve.points[3];
        let points: Option<[Pos2; 9]> =
            (self.strength > 0.0).then(|| std::array::from_fn(|i| curve.sample(i as f32 / 8.0)));
        painter.add(curve);
        self.arrow(painter, end);
        if let Some(points) = points {
            self.dot(painter, &points);
        }
    }

    pub fn path(&self, painter: &egui::Painter, points: &[Pos2]) {
        let bounds = points.iter().fold(Rect::NOTHING, |rect, &p| {
            rect.union(Rect::from_min_max(p, p))
        });
        if !painter
            .clip_rect()
            .intersects(bounds.expand(8.0 * self.scale))
        {
            return;
        }
        painter.add(egui::Shape::line(points.to_vec(), self.stroke));
        if let Some(&end) = points.last() {
            self.arrow(painter, end);
            self.dot(painter, points);
        }
    }

    fn dot(&self, painter: &egui::Painter, points: &[Pos2]) {
        if self.strength <= 0.0 {
            return;
        }
        let lengths = points.windows(2).map(|p| p[0].distance(p[1]));
        let length: f32 = lengths.clone().sum();
        if length <= f32::EPSILON {
            return;
        }
        let mut distance = if let Some(progress) = self.progress {
            progress * length
        } else {
            (self.time * f64::from(175.0 * self.scale)).rem_euclid(f64::from(length)) as f32
        };
        for (segment, length) in points.windows(2).zip(lengths) {
            if length > 0.0 && distance <= length {
                let point = segment[0].lerp(segment[1], distance / length);
                let radius = (2.7 * self.scale).max(1.5);
                if painter.clip_rect().expand(radius * 2.6).contains(point) {
                    painter.circle_filled(
                        point,
                        radius * 2.6,
                        self.dot.gamma_multiply(0.14 * self.strength),
                    );
                    painter.circle_filled(
                        point,
                        radius * 1.65,
                        self.dot.gamma_multiply(0.32 * self.strength),
                    );
                    painter.circle_filled(point, radius, self.dot.gamma_multiply(self.strength));
                }
                break;
            }
            distance -= length;
        }
    }

    fn arrow(&self, painter: &egui::Painter, tip: Pos2) {
        painter.add(egui::Shape::convex_polygon(
            vec![
                tip,
                tip - vec2(7.0, 3.5) * self.scale,
                tip - vec2(7.0, -3.5) * self.scale,
            ],
            self.stroke.color,
            Stroke::NONE,
        ));
    }
}
