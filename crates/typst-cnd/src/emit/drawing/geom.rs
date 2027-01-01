//! Points, boxes and distances, in points of the page.

pub type P = (f64, f64);

pub fn dist(a: P, b: P) -> f64 {
    libm::hypot(a.0 - b.0, a.1 - b.1)
}

/// By how much two ways to compute one distance may differ, and more.
const ROUNDING: f64 = 1e-3;

/// Whether `p` may be within `reach` of a line through `points`: quicker to
/// tell than how far it is.
pub fn may_reach(p: P, points: &[P], reach: f64) -> bool {
    B::of(points).dist(p) <= reach + ROUNDING
}

/// The distance from `p` to the segment `a b`.
pub fn dist_segment(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    if len < 1e-9 {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0);
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

/// The distance from `p` to a line through `points`.
pub fn dist_path(p: P, points: &[P]) -> f64 {
    match points {
        [only] => dist(p, *only),
        _ => points
            .windows(2)
            .map(|w| dist_segment(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct B {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl B {
    pub fn of(points: &[P]) -> Self {
        let mut b = Self {
            x0: f64::INFINITY,
            y0: f64::INFINITY,
            x1: f64::NEG_INFINITY,
            y1: f64::NEG_INFINITY,
        };
        for &(x, y) in points {
            b.x0 = b.x0.min(x);
            b.y0 = b.y0.min(y);
            b.x1 = b.x1.max(x);
            b.y1 = b.y1.max(y);
        }
        b
    }

    pub fn union(self, o: Self) -> Self {
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }

    pub fn diag(&self) -> f64 {
        libm::hypot(self.w(), self.h())
    }

    pub fn area(&self) -> f64 {
        self.w() * self.h()
    }

    pub fn center(&self) -> P {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }

    /// Whether `o` lies in this box, `slack` points of overhang allowed.
    pub fn holds(&self, o: &Self, slack: f64) -> bool {
        o.x0 >= self.x0 - slack
            && o.y0 >= self.y0 - slack
            && o.x1 <= self.x1 + slack
            && o.y1 <= self.y1 + slack
    }

    /// The distance from `p`, zero inside.
    pub fn dist(&self, p: P) -> f64 {
        let dx = (self.x0 - p.0).max(p.0 - self.x1).max(0.0);
        let dy = (self.y0 - p.1).max(p.1 - self.y1).max(0.0);
        // Most of what is asked is inside, or right beside.
        if dx == 0.0 {
            dy
        } else if dy == 0.0 {
            dx
        } else {
            libm::hypot(dx, dy)
        }
    }

    /// How far the two boxes overlap on the horizontal, negative when they
    /// are apart.
    pub fn overlap_x(&self, o: &Self) -> f64 {
        self.x1.min(o.x1) - self.x0.max(o.x0)
    }

    /// As [`B::overlap_x`], on the vertical.
    pub fn overlap_y(&self, o: &Self) -> f64 {
        self.y1.min(o.y1) - self.y0.max(o.y0)
    }

    /// [`B::dist_path`] when it is at most `reach`; what is returned past it
    /// is only known to be greater.
    pub fn dist_path_within(&self, points: &[P], reach: f64) -> f64 {
        let line = Self::of(points);
        let apart = (-self.overlap_x(&line)).max(-self.overlap_y(&line));
        if apart > reach + ROUNDING { f64::INFINITY } else { self.dist_path(points) }
    }

    /// The distance from this box to a line through `points`, zero when
    /// the line crosses it.
    pub fn dist_path(&self, points: &[P]) -> f64 {
        let corners = [
            (self.x0, self.y0),
            (self.x1, self.y0),
            (self.x1, self.y1),
            (self.x0, self.y1),
        ];
        let mut best = corners
            .iter()
            .chain([&self.center()])
            .map(|c| dist_path(*c, points))
            .fold(f64::INFINITY, f64::min);
        for w in points.windows(2) {
            // The line sampled against the box: exact enough for a label.
            let n = (dist(w[0], w[1]) / 2.0).ceil().clamp(1.0, 200.0) as usize;
            for i in 0..=n {
                let t = i as f64 / n as f64;
                let p = (w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1));
                best = best.min(self.dist(p));
            }
        }
        best
    }
}

/// The area inside a closed outline.
pub fn area(outline: &[P]) -> f64 {
    let twice: f64 = outline.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum();
    twice.abs() / 2.0
}

/// Whether `p` is inside a closed outline.
pub fn inside(p: P, outline: &[P]) -> bool {
    let mut odd = false;
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        if (a.1 > p.1) != (b.1 > p.1)
            && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0
        {
            odd = !odd;
        }
    }
    odd
}
