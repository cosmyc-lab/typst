//! A circle with angles written around it, such as the trigonometric one.

use super::collect::Drawing;
use super::geom::B;

/// The fewest angles around a circle.
const LEAST: usize = 5;

pub fn read(d: &mut Drawing) -> Option<String> {
    let circle = d
        .paths
        .iter()
        .filter(|p| p.closed && p.visible() && p.points.len() > 4)
        .map(|p| p.bbox)
        .filter(|b| b.w() > 40.0 && (b.w() - b.h()).abs() < 1.0)
        .max_by(|a, b| a.w().total_cmp(&b.w()))?;
    let (center, radius) = (circle.center(), circle.w() / 2.0);
    let is_angle = |text: &str| text.contains(['π', '°']);
    // Its degrees from the right, up first, as angles are counted.
    let turn = |b: &B| {
        let (x, y) = b.center();
        libm::atan2(center.1 - y, x - center.0).to_degrees()
    };
    let mut around: Vec<(f64, String)> = Vec::new();
    let mut said: Vec<usize> = Vec::new();
    for (i, label) in d.labels.iter().enumerate() {
        let (x, y) = label.bbox.center();
        let far = libm::hypot(x - center.0, y - center.1) / radius;
        let is_named = is_angle(&label.text) || label.text == "0";
        if label.used || !is_named || !(1.0..1.6).contains(&far) {
            continue;
        }
        // A stroke of the drawing can cut a sign from its number.
        let sign = (0..d.labels.len()).find(|&s| {
            let b = d.labels[s].bbox;
            d.labels[s].text == "−"
                && (-1.0..4.0).contains(&(label.bbox.x0 - b.x1))
                && (b.center().1 - y).abs() < 3.0
        });
        said.extend([i].into_iter().chain(sign));
        let sign = if sign.is_some() { "−" } else { "" };
        around.push((turn(&label.bbox), format!("{sign}{}", label.text)));
    }
    if around.iter().filter(|(_, text)| is_angle(text)).count() < LEAST {
        return None;
    }
    around.sort_by(|a, b| a.0.total_cmp(&b.0));
    // From the right on; two names of one angle are one place.
    let first = around.iter().position(|(turn, _)| *turn > -8.0).unwrap_or(0);
    around.rotate_left(first);
    let mut places: Vec<(f64, Vec<String>)> = Vec::new();
    for (turn, text) in around {
        // The end of the left half meets the start of the other.
        let turn = if turn < -172.0 { turn + 360.0 } else { turn };
        match places.iter_mut().find(|(at, _)| (at - turn).abs() < 8.0) {
            Some((_, names)) => names.push(text),
            None => places.push((turn, vec![text])),
        }
    }
    for label in said {
        d.labels[label].used = true;
    }
    for path in &mut d.paths {
        path.used = true;
    }
    let places: Vec<String> = places.into_iter().map(|(_, n)| n.join(" or ")).collect();
    Some(format!(
        "Around the circle, counterclockwise from the right: {}",
        places.join(", ")
    ))
}
