//! Charged particles that attract, repel, trail and link up: the simulation, and what each frame
//! draws for a renderer to put on screen.

mod color;
mod config;
mod ionosphere;
mod rng;
mod scene;

pub use color::Rgba;
pub use config::Config;
pub use ionosphere::{Ionosphere, MAX_STEP};
pub use scene::{CIRCLE, LINE, Shape};

/// The unit of time [Ionosphere::step] takes, in milliseconds.
pub const TICK_MS: f64 = 5.0;
