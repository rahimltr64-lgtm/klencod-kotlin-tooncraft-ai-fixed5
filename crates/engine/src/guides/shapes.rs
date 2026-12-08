//! The guides' shapes as points are put on them: lines, ellipses and rectangles (turned about
//! their middles), canvas space. Shapes take points along the ray from their middle (a radial
//! projection), as strokes held to them do.

use crate::geom::Vec2;

/// The point of the line through `p` along `d` nearest `q`.
pub fn onto_line(q: Vec2, p: Vec2, d: Vec2) -> Vec2 {
    let d = d.normalized_or(Vec2::new(1.0, 0.0));
    p + d * (q - p).dot(d)
}

/// `v` turned by `angle`.
pub fn turned(v: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(c * v.x - s * v.y, s * v.x + c * v.y)
}

/// `q` (in the shape's own frame: its middle at zero, unturned) along the ray from the middle
/// onto the ellipse of half axes `half` (a point on the middle goes to the end of the first axis).
fn ellipse_ray(l: Vec2, half: Vec2) -> Vec2 {
    let (a, b) = (half.x.abs().max(1e-6), half.y.abs().max(1e-6));
    let u = Vec2::new(l.x / a, l.y / b);
    let n = u.length();
    let u = if n > 1e-9 { u * (1.0 / n) } else { Vec2::new(1.0, 0.0) };
    Vec2::new(u.x * a, u.y * b)
}

/// `q` along the ray from the middle onto the rectangle of half sides `half`.
fn rectangle_ray(l: Vec2, half: Vec2) -> Vec2 {
    let (a, b) = (half.x.abs().max(1e-6), half.y.abs().max(1e-6));
    let m = (l.x.abs() / a).max(l.y.abs() / b);
    if m > 1e-9 { l * (1.0 / m) } else { Vec2::new(a, 0.0) }
}

/// The point of the ellipse round `centre` (half axes `half`, turned by `angle`) on the ray from
/// its middle through `q`.
pub fn onto_ellipse(q: Vec2, centre: Vec2, half: Vec2, angle: f32) -> Vec2 {
    centre + turned(ellipse_ray(turned(q - centre, -angle), half), angle)
}

/// The point of the rectangle's outline round `centre` (half sides `half`, turned by `angle`) on
/// the ray from its middle through `q`.
pub fn onto_rectangle(q: Vec2, centre: Vec2, half: Vec2, angle: f32) -> Vec2 {
    centre + turned(rectangle_ray(turned(q - centre, -angle), half), angle)
}

/// The half axes of the ellipse round `centre` shaped as one of half axes `half` (turned by
/// `angle`) that passes through `p`.
pub fn ellipse_through(p: Vec2, centre: Vec2, half: Vec2, angle: f32) -> Vec2 {
    let l = turned(p - centre, -angle);
    let (a, b) = (half.x.abs().max(1e-6), half.y.abs().max(1e-6));
    let t = Vec2::new(l.x / a, l.y / b).length();
    half * t
}

/// The half sides of the rectangle round `centre` shaped as one of half sides `half` (turned by
/// `angle`) whose outline passes through `p`.
pub fn rectangle_through(p: Vec2, centre: Vec2, half: Vec2, angle: f32) -> Vec2 {
    let l = turned(p - centre, -angle);
    let (a, b) = (half.x.abs().max(1e-6), half.y.abs().max(1e-6));
    half * (l.x.abs() / a).max(l.y.abs() / b)
}

/// The rectangle's corners, clockwise from its top left.
pub fn rectangle_corners(centre: Vec2, half: Vec2, angle: f32) -> [Vec2; 4] {
    [Vec2::new(-half.x, -half.y), Vec2::new(half.x, -half.y), Vec2::new(half.x, half.y), Vec2::new(-half.x, half.y)]
        .map(|c| centre + turned(c, angle))
}

/// Points round the ellipse, `n` of them, from its first axis's end.
pub fn ellipse_points(centre: Vec2, half: Vec2, angle: f32, n: usize) -> Vec<Vec2> {
    let n = n.max(3);
    (0..n)
        .map(|k| {
            let t = std::f32::consts::TAU * k as f32 / n as f32;
            centre + turned(Vec2::new(half.x * t.cos(), half.y * t.sin()), angle)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec2, b: Vec2, e: f32) -> bool {
        a.distance(b) < e
    }

    #[test]
    fn points_go_onto_lines_and_along_rays_onto_ellipses_and_rectangles() {
        assert_eq!(onto_line(Vec2::new(3.0, 4.0), Vec2::ZERO, Vec2::new(2.0, 0.0)), Vec2::new(3.0, 0.0));
        let c = Vec2::new(10.0, 10.0);
        assert!(near(onto_ellipse(Vec2::new(30.0, 10.0), c, Vec2::new(5.0, 5.0), 0.0), Vec2::new(15.0, 10.0), 1e-4));
        // an ellipse 20 × 10 (half axes): straight above lands on its top, along the ray
        assert!(near(onto_ellipse(Vec2::new(10.0, -20.0), c, Vec2::new(20.0, 10.0), 0.0), Vec2::new(10.0, 0.0), 1e-4));
        let p = onto_ellipse(Vec2::new(40.0, 25.0), c, Vec2::new(20.0, 10.0), 0.3);
        let l = turned(p - c, -0.3);
        assert!(((l.x / 20.0).powi(2) + (l.y / 10.0).powi(2) - 1.0).abs() < 1e-4);
        // turned a quarter: its long axis upright
        let p = onto_ellipse(Vec2::new(10.0, -40.0), c, Vec2::new(20.0, 10.0), std::f32::consts::FRAC_PI_2);
        assert!(near(p, Vec2::new(10.0, -10.0), 1e-4), "{p:?}");
        // rectangles: out (or in) along the ray from the middle
        assert_eq!(onto_rectangle(Vec2::new(30.0, 20.0), c, Vec2::new(5.0, 5.0), 0.0), Vec2::new(15.0, 12.5));
        assert_eq!(onto_rectangle(Vec2::new(12.0, 11.0), c, Vec2::new(5.0, 5.0), 0.0), Vec2::new(15.0, 12.5));
        assert_eq!(onto_rectangle(c, c, Vec2::new(5.0, 3.0), 0.0), Vec2::new(15.0, 10.0));
        // the shapes through a point keep their proportions
        assert!(near(
            ellipse_through(Vec2::new(10.0, 30.0), c, Vec2::new(20.0, 10.0), 0.0),
            Vec2::new(40.0, 20.0),
            1e-4
        ));
        assert_eq!(rectangle_through(Vec2::new(25.0, 12.0), c, Vec2::new(5.0, 2.0), 0.0), Vec2::new(15.0, 6.0));
        assert_eq!(ellipse_points(c, Vec2::new(2.0, 1.0), 0.0, 4)[0], Vec2::new(12.0, 10.0));
        assert_eq!(rectangle_corners(c, Vec2::new(2.0, 1.0), 0.0)[2], Vec2::new(12.0, 11.0));
    }
}
