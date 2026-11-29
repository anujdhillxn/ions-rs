//! What a frame draws, as one list of shapes for the GPU to draw in a single call: the lines between
//! particles first, then each particle's trail and body.

use bytemuck::{Pod, Zeroable};

use crate::color::Rgba;
use crate::ionosphere::Ionosphere;

pub const CIRCLE: u32 = 0;
pub const LINE: u32 = 1;

/// Radians per frame, and how far a particle swells and shrinks as it pulses (±10%).
const PULSE_SPEED: f32 = 0.03;
const PULSE: f32 = 0.1;
const CORE_OPACITY: f32 = 0.7;
const TRAIL_OPACITY: f32 = 0.4;

const LINE_OPACITY: f32 = 0.6;
const LINE_WIDTH: f32 = 0.5;
/// Each line has a soft glow over it that pulses.
const GLOW_WIDTH: f32 = 0.5;
const GLOW_OPACITY: f32 = 0.3;
const GLOW_PULSE_SPEED: f32 = 0.05;
const GLOW_PULSE: f32 = 0.3;

/// A circle filled from its centre ([color_a]) to its edge ([color_b]), or a line shaded from [a]
/// ([color_a]) to [b] ([color_b]). Colours aren't premultiplied; [alpha] scales the whole shape.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Shape {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    /// A circle's radius, or a line's width, in pixels.
    pub width: f32,
    pub alpha: f32,
    pub kind: u32,
    pub _pad: u32,
}

impl Shape {
    fn circle(center: [f32; 2], radius: f32, inner: Rgba, outer: Rgba, alpha: f32) -> Shape {
        Shape { a: center, b: center, color_a: inner.0, color_b: outer.0, width: radius, alpha, kind: CIRCLE, _pad: 0 }
    }

    fn line(a: [f32; 2], b: [f32; 2], width: f32, from: Rgba, to: Rgba, alpha: f32) -> Shape {
        Shape { a, b, color_a: from.0, color_b: to.0, width, alpha, kind: LINE, _pad: 0 }
    }
}

impl Ionosphere {
    /// The background colour: [Config::background], or black if that isn't a colour.
    pub fn background(&self) -> Rgba {
        Rgba::parse(&self.config.background).unwrap_or(Rgba::BLACK)
    }

    /// The frame's shapes, into [shapes] (cleared first, so its memory is reused frame to frame).
    pub fn draw(&mut self, shapes: &mut Vec<Shape>) {
        shapes.clear();
        self.draw_lines(shapes);
        let frame = self.frame as f32;
        for p in &self.particles {
            let size = p.size * (1.0 + (p.pulse_phase + frame * PULSE_SPEED).sin() * PULSE);
            let (hue, sat) = (p.hue(), p.saturation);
            let len = p.trail.len() as f32;
            for (i, &at) in p.trail.iter().enumerate() {
                // Smaller and fainter the older it is.
                let t = i as f32 / len;
                let (inner, outer) = (Rgba::hsla(hue, sat, 100.0, 1.0), Rgba::hsla(hue, sat, 20.0, 0.5));
                shapes.push(Shape::circle(at, size * (0.5 + t * 0.5), inner, outer, t * p.opacity() * TRAIL_OPACITY));
            }
            let (inner, outer) = (Rgba::hsla(hue, sat, 100.0, CORE_OPACITY), Rgba::hsla(hue, sat, 20.0, 1.0));
            shapes.push(Shape::circle(p.pos, size, inner, outer, 1.0));
        }
    }

    /// Each particle draws a line to every one near it, fading in from its end: white between
    /// alike charges, a flickering violet between opposite ones.
    fn draw_lines(&mut self, shapes: &mut Vec<Shape>) {
        let reach_sq = self.connection_reach().powi(2);
        let glow = LINE_OPACITY * GLOW_OPACITY * (1.0 + (self.frame as f32 * GLOW_PULSE_SPEED).sin() * GLOW_PULSE);
        let end_alpha = LINE_OPACITY * 0.5;
        for p in &self.particles {
            for q in &self.particles {
                let dist_sq = (q.pos[0] - p.pos[0]).powi(2) + (q.pos[1] - p.pos[1]).powi(2);
                if std::ptr::eq(p, q) || dist_sq >= reach_sq {
                    continue;
                }
                let fade = (1.0 - dist_sq / reach_sq) * LINE_OPACITY * p.opacity().min(q.opacity());
                let start = Rgba::hsla(p.hue(), p.saturation, 70.0, 0.0);
                let end = if p.charge == q.charge {
                    Rgba::hsla(p.hue(), 100.0, 100.0, end_alpha)
                } else {
                    Rgba::hsla(self.rng.between([260.0, 280.0]), 100.0, 50.0, end_alpha)
                };
                shapes.push(Shape::line(p.pos, q.pos, LINE_WIDTH * fade, start, end, 1.0));
                shapes.push(Shape::line(p.pos, q.pos, GLOW_WIDTH, start, end, glow));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::Config;
    use crate::ionosphere::tests::screen;

    use super::*;

    #[test]
    fn a_particle_is_its_trail_then_its_body() {
        let mut ions = screen(Config { trail_length: 4, ..Config::default() }, &[([500.0, 400.0], 1)]);
        ions.particles[0].trail.extend([[496.0, 400.0], [497.0, 400.0], [498.0, 400.0], [499.0, 400.0]]);
        let mut shapes = vec![];

        ions.draw(&mut shapes);

        assert!(shapes.iter().all(|s| s.kind == CIRCLE));
        let at: Vec<[f32; 2]> = shapes.iter().map(|s| s.a).collect();
        assert_eq!(at, [[496.0, 400.0], [497.0, 400.0], [498.0, 400.0], [499.0, 400.0], [500.0, 400.0]]);
        // Trails fade in towards the particle, which is drawn whole.
        let alphas: Vec<f32> = shapes.iter().map(|s| s.alpha).collect();
        assert!(alphas.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(alphas[0], 0.0);
        assert_eq!(alphas[4], 1.0);
    }

    #[test]
    fn lines_join_particles_within_reach_from_each_end() {
        let mut near = screen(Config::default(), &[([500.0, 400.0], 1), ([600.0, 400.0], -1)]);
        let mut far = screen(Config::default(), &[([100.0, 400.0], 1), ([600.0, 400.0], -1)]);
        let mut shapes = vec![];

        near.draw(&mut shapes);
        let lines: Vec<([f32; 2], [f32; 2])> = shapes.iter().filter(|s| s.kind == LINE).map(|s| (s.a, s.b)).collect();
        far.draw(&mut shapes);

        let (p, q) = ([500.0, 400.0], [600.0, 400.0]);
        assert_eq!(lines, [(p, q), (p, q), (q, p), (q, p)]); // a line and its glow, from each end
        assert!(shapes.iter().all(|s| s.kind == CIRCLE));
    }

    #[test]
    fn the_background_is_the_configured_colour_or_black() {
        let ions = Ionosphere::new(Config { background: "rgb(255, 255, 255)".into(), ..Config::default() }, [1.0, 1.0], 1);
        let nonsense = Ionosphere::new(Config { background: "paisley".into(), ..Config::default() }, [1.0, 1.0], 1);

        assert_eq!(ions.background(), Rgba([1.0, 1.0, 1.0, 1.0]));
        assert_eq!(nonsense.background(), Rgba::BLACK);
    }
}
