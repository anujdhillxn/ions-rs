use std::collections::VecDeque;
use std::f32::consts::TAU;

use crate::config::Config;
use crate::rng::Rng;

/// The most time one step covers, in ticks. Frames stop while a page's tab is hidden or the
/// animation is stopped; making up the gap in one step would fling every particle to the edges
/// and end those that were shrinking.
pub const MAX_STEP: f32 = 10.0;

/// Particles per square pixel, held between the least and most a screen has.
const DENSITY: f32 = 0.00002;
const MIN_PARTICLES: usize = 20;
const MAX_PARTICLES: usize = 500;
/// How many particles a click makes, and how far past the usual count it may go.
const CLICK_PARTICLES: usize = 5;

/// Pixels per tick: a new particle's speed, and the most any reaches.
const SPEED_RANGE: [f32; 2] = [0.5, 1.0];
const MAX_SPEED: f32 = 2.0;
/// The share of its speed a particle keeps when it bounces off an edge.
const BOUNCE: f32 = 0.8;

/// A particle grows from 1 pixel to its size, then shrinks until it's gone: about 6 s in all.
const SIZE_RANGE: [f32; 2] = [4.0, 5.0];
const GROWTH: f32 = 0.01;
const SHRINK: f32 = 0.005;
const SATURATION_RANGE: [f32; 2] = [70.0, 100.0];

/// Particles this near push apart if alike, pull together if not.
const INTERACTION_REACH: f32 = 60.0;
const INTERACTION_FORCE: f32 = 0.05;
/// The cursor's charge reaches this far.
const CURSOR_REACH: f32 = 100.0;
const CURSOR_FORCE: f32 = 0.1;

#[derive(Clone, Debug)]
pub(crate) struct Particle {
    pub pos: [f32; 2],
    pub velocity: [f32; 2],
    pub size: f32,
    pub max_size: f32,
    pub growing: bool,
    /// -1 or 1.
    pub charge: i8,
    pub saturation: f32,
    pub pulse_phase: f32,
    /// Past positions, oldest first.
    pub trail: VecDeque<[f32; 2]>,
}

impl Particle {
    pub fn hue(&self) -> f32 {
        if self.charge < 0 { 240.0 } else { 0.0 }
    }

    pub fn opacity(&self) -> f32 {
        (self.size / self.max_size).clamp(0.0, 1.0)
    }
}

/// Charged particles on a screen: alike charges repel, opposite ones attract, and the cursor
/// carries a charge of its own. Positions are in pixels, time in ticks (5 ms).
pub struct Ionosphere {
    pub(crate) config: Config,
    size: [f32; 2],
    pub(crate) particles: Vec<Particle>,
    pointer: Option<[f32; 2]>,
    pub(crate) frame: u64,
    pub(crate) rng: Rng,
}

impl Ionosphere {
    pub fn new(config: Config, size: [f32; 2], seed: u64) -> Ionosphere {
        Ionosphere { config, size, particles: Vec::new(), pointer: None, frame: 0, rng: Rng::new(seed) }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn set_config(&mut self, config: Config) {
        self.config = config;
    }

    pub fn resize(&mut self, size: [f32; 2]) {
        self.size = size;
        let extra = self.particles.len().saturating_sub(self.capacity());
        self.particles.drain(..extra);
    }

    /// Where the cursor is, or None when it's off the screen.
    pub fn set_pointer(&mut self, pointer: Option<[f32; 2]>) {
        self.pointer = pointer;
    }

    /// A burst of particles at [at], as a click makes.
    pub fn burst(&mut self, at: [f32; 2]) {
        for _ in 0..CLICK_PARTICLES {
            self.spawn(Some(at), self.capacity() + CLICK_PARTICLES);
        }
    }

    /// Moves everything on by [ticks] (at most [MAX_STEP]): one frame.
    pub fn step(&mut self, ticks: f32) {
        let dt = ticks.clamp(0.0, MAX_STEP);
        self.frame += 1;
        self.spawn(None, self.capacity());
        for i in 0..self.particles.len() {
            self.age(i, dt);
            self.move_and_feel(i, dt);
        }
        self.particles.retain(|p| p.size > 0.0);
    }

    /// How many particles the screen holds.
    pub(crate) fn capacity(&self) -> usize {
        ((self.size[0] * self.size[1] * DENSITY) as usize).clamp(MIN_PARTICLES, MAX_PARTICLES)
    }

    /// The farthest a line reaches between two particles: [Config::connection_reach], or less on a small screen.
    pub(crate) fn connection_reach(&self) -> f32 {
        (self.size[0].hypot(self.size[1]) * 0.3).min(self.config.connection_reach)
    }

    fn spawn(&mut self, at: Option<[f32; 2]>, limit: usize) {
        if self.particles.len() >= limit {
            return;
        }
        let rng = &mut self.rng;
        let pos = at.unwrap_or_else(|| [rng.unit() * self.size[0], rng.unit() * self.size[1]]);
        let (speed, angle) = (rng.between(SPEED_RANGE), rng.unit() * TAU);
        self.particles.push(Particle {
            pos,
            velocity: [angle.cos() * speed, angle.sin() * speed],
            size: 1.0,
            max_size: rng.between(SIZE_RANGE),
            growing: true,
            charge: if rng.unit() < 0.5 { -1 } else { 1 },
            saturation: rng.between(SATURATION_RANGE),
            pulse_phase: rng.unit() * TAU,
            trail: VecDeque::with_capacity(self.config.trail_length + 1),
        });
    }

    fn age(&mut self, i: usize, dt: f32) {
        let p = &mut self.particles[i];
        if p.growing {
            p.size += GROWTH * dt;
            if p.size >= p.max_size {
                p.size = p.max_size;
                p.growing = false;
            }
        } else {
            p.size -= SHRINK * dt;
        }
    }

    fn move_and_feel(&mut self, i: usize, dt: f32) {
        let mut force = [0.0f32; 2];
        let (pos, charge) = (self.particles[i].pos, f32::from(self.particles[i].charge));
        for (j, other) in self.particles.iter().enumerate() {
            let d = [other.pos[0] - pos[0], other.pos[1] - pos[1]];
            let dist = d[0].hypot(d[1]);
            if j == i || dist >= INTERACTION_REACH || dist == 0.0 {
                continue;
            }
            // Away from an alike charge, towards an opposite one.
            let pull = -charge * f32::from(other.charge) * INTERACTION_FORCE;
            force[0] += d[0] / dist * pull;
            force[1] += d[1] / dist * pull;
        }

        let mut p = self.particles[i].clone();
        if let Some(pointer) = self.pointer {
            let d = [p.pos[0] - pointer[0], p.pos[1] - pointer[1]];
            let dist = d[0].hypot(d[1]);
            let wall = self.config.cursor_radius;
            if dist > 0.0 && dist < CURSOR_REACH.max(wall) {
                let out = [d[0] / dist, d[1] / dist];
                if dist < wall {
                    // Put back out at the wall, no longer heading in.
                    p.pos = [pointer[0] + out[0] * wall, pointer[1] + out[1] * wall];
                    let inward = p.velocity[0] * out[0] + p.velocity[1] * out[1];
                    if inward < 0.0 {
                        p.velocity[0] -= inward * out[0];
                        p.velocity[1] -= inward * out[1];
                    }
                } else {
                    let push = charge * f32::from(self.config.cursor_charge) * CURSOR_FORCE;
                    force[0] += out[0] * push;
                    force[1] += out[1] * push;
                }
            }
        }

        p.velocity = [p.velocity[0] + force[0] * dt, p.velocity[1] + force[1] * dt];
        let speed = p.velocity[0].hypot(p.velocity[1]);
        if speed > MAX_SPEED {
            p.velocity = p.velocity.map(|v| v / speed * MAX_SPEED);
        }

        p.trail.push_back(p.pos);
        while p.trail.len() > self.config.trail_length {
            p.trail.pop_front();
        }
        for axis in 0..2 {
            p.pos[axis] += p.velocity[axis] * dt;
            if p.pos[axis] < 0.0 {
                p.pos[axis] = 0.0;
                p.velocity[axis] = p.velocity[axis].abs() * BOUNCE;
            } else if p.pos[axis] > self.size[axis] {
                p.pos[axis] = self.size[axis];
                p.velocity[axis] = -p.velocity[axis].abs() * BOUNCE;
            }
        }
        self.particles[i] = p;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 1000×800 screen with fully grown, still particles placed by hand: (where, charge).
    pub fn screen(config: Config, particles: &[([f32; 2], i8)]) -> Ionosphere {
        let mut ions = Ionosphere::new(config, [1000.0, 800.0], 7);
        for &(pos, charge) in particles {
            ions.particles.push(Particle {
                pos,
                velocity: [0.0, 0.0],
                size: 4.0,
                max_size: 4.0,
                growing: false,
                charge,
                saturation: 80.0,
                pulse_phase: 0.0,
                trail: VecDeque::new(),
            });
        }
        ions
    }

    /// Moves only the hand-placed particles, without spawning more.
    fn step_placed(ions: &mut Ionosphere, dt: f32) {
        for i in 0..ions.particles.len() {
            ions.move_and_feel(i, dt);
        }
    }

    fn distance(ions: &Ionosphere) -> f32 {
        let [a, b] = [&ions.particles[0].pos, &ions.particles[1].pos];
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    #[test]
    fn alike_charges_repel_and_opposite_ones_attract() {
        let mut alike = screen(Config::default(), &[([500.0, 400.0], 1), ([530.0, 400.0], 1)]);
        let mut opposite = screen(Config::default(), &[([500.0, 400.0], 1), ([530.0, 400.0], -1)]);

        for _ in 0..5 {
            step_placed(&mut alike, 3.0);
            step_placed(&mut opposite, 3.0);
        }

        assert!(distance(&alike) > 30.0, "{}", distance(&alike));
        assert!(distance(&opposite) < 30.0, "{}", distance(&opposite));
    }

    #[test]
    fn particles_out_of_reach_leave_each_other_be() {
        let mut ions = screen(Config::default(), &[([100.0, 400.0], 1), ([500.0, 400.0], -1)]);

        step_placed(&mut ions, 3.0);

        assert_eq!(distance(&ions), 400.0);
    }

    #[test]
    fn speed_is_held_to_the_most() {
        let mut ions = screen(Config::default(), &[([500.0, 400.0], 1)]);
        ions.particles[0].velocity = [30.0, 40.0];

        step_placed(&mut ions, 0.0);

        assert_eq!(ions.particles[0].velocity, [1.2, 1.6]);
    }

    #[test]
    fn a_long_gap_is_stepped_over_as_one_short_step() {
        let mut long = screen(Config::default(), &[([500.0, 400.0], 1)]);
        let mut short = screen(Config::default(), &[([500.0, 400.0], 1)]);
        long.particles[0].velocity = [1.0, 0.0];
        short.particles[0].velocity = [1.0, 0.0];

        long.step(100_000.0);
        short.step(MAX_STEP);

        assert_eq!(long.particles[0].pos, short.particles[0].pos);
    }

    #[test]
    fn particles_bounce_off_the_edges_losing_speed() {
        let mut ions = screen(Config::default(), &[([999.0, 400.0], 1)]);
        ions.particles[0].velocity = [2.0, 0.0];

        step_placed(&mut ions, 1.0);

        assert_eq!(ions.particles[0].pos[0], 1000.0);
        assert_eq!(ions.particles[0].velocity[0], -1.6);
    }

    #[test]
    fn the_cursor_pushes_its_charge_away_and_pulls_the_other_in() {
        let mut ions = screen(Config { cursor_charge: 1, ..Config::default() }, &[([570.0, 400.0], 1), ([440.0, 360.0], -1)]);
        ions.set_pointer(Some([500.0, 400.0]));

        step_placed(&mut ions, 1.0);

        assert!(ions.particles[0].velocity[0] > 0.0);
        assert!(ions.particles[1].velocity[0] > 0.0 && ions.particles[1].velocity[1] > 0.0);
    }

    #[test]
    fn nothing_gets_inside_the_cursors_circle() {
        let mut ions = screen(Config { cursor_radius: 50.0, ..Config::default() }, &[([510.0, 400.0], -1)]);
        ions.particles[0].velocity = [-1.0, 0.0];
        ions.set_pointer(Some([500.0, 400.0]));

        step_placed(&mut ions, 1.0);

        assert_eq!(ions.particles[0].pos, [550.0, 400.0]);
        assert_eq!(ions.particles[0].velocity, [0.0, 0.0]);
    }

    #[test]
    fn an_uncharged_cursor_only_has_its_circle() {
        let mut ions = screen(Config { cursor_charge: 0, ..Config::default() }, &[([570.0, 400.0], 1)]);
        ions.set_pointer(Some([500.0, 400.0]));

        step_placed(&mut ions, 1.0);

        assert_eq!(ions.particles[0].velocity, [0.0, 0.0]);
    }

    #[test]
    fn particles_grow_then_shrink_away() {
        let mut ions = screen(Config::default(), &[]);
        ions.spawn(None, 1);
        let max = ions.particles[0].max_size;
        let mut sizes = vec![];

        for _ in 0..2000 {
            ions.age(0, 1.0);
            sizes.push(ions.particles[0].size);
        }

        let peak = sizes.iter().position(|&s| s == max).unwrap();
        assert!(sizes[..peak].windows(2).all(|w| w[0] < w[1]));
        assert!(sizes[peak..].windows(2).all(|w| w[0] > w[1]));
        assert!(sizes.iter().any(|&s| s <= 0.0));
    }

    #[test]
    fn the_screen_fills_with_particles_by_its_size() {
        let mut small = Ionosphere::new(Config::default(), [300.0, 300.0], 1);
        let mut big = Ionosphere::new(Config::default(), [5000.0, 5000.0], 1);
        let mut laptop = Ionosphere::new(Config::default(), [1920.0, 1080.0], 1);

        for _ in 0..501 {
            for ions in [&mut small, &mut big, &mut laptop] {
                ions.step(0.0);
            }
        }

        assert_eq!([small.particles.len(), laptop.particles.len(), big.particles.len()], [20, 41, 500]);
    }

    #[test]
    fn a_click_bursts_past_capacity_at_the_cursor() {
        let mut ions = Ionosphere::new(Config::default(), [300.0, 300.0], 1);
        for _ in 0..30 {
            ions.step(0.0);
        }

        ions.burst([200.0, 100.0]);

        assert_eq!(ions.particles.len(), 25);
        assert!(ions.particles[20..].iter().all(|p| p.pos == [200.0, 100.0]));
    }

    #[test]
    fn a_smaller_screen_lets_the_oldest_go() {
        let mut ions = Ionosphere::new(Config::default(), [1920.0, 1080.0], 1);
        for _ in 0..60 {
            ions.step(0.0);
        }
        let newest: Vec<[f32; 2]> = ions.particles[21..].iter().map(|p| p.pos).collect();

        ions.resize([300.0, 300.0]);

        assert_eq!(ions.particles.iter().map(|p| p.pos).collect::<Vec<_>>(), newest);
    }

    #[test]
    fn trails_keep_the_latest_positions() {
        let mut ions = screen(Config { trail_length: 2, ..Config::default() }, &[([500.0, 400.0], 1)]);
        ions.particles[0].velocity = [1.0, 0.0];

        for _ in 0..3 {
            step_placed(&mut ions, 1.0);
        }

        assert_eq!(ions.particles[0].trail, [[501.0, 400.0], [502.0, 400.0]]);
    }

    #[test]
    fn lines_reach_less_on_small_screens() {
        let small = Ionosphere::new(Config::default(), [300.0, 400.0], 1);
        let big = Ionosphere::new(Config::default(), [3000.0, 4000.0], 1);

        assert_eq!(small.connection_reach(), 150.0);
        assert_eq!(big.connection_reach(), 200.0);
    }
}
