/// What a page or locker sets; the physics and the looks are constants.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase", default))]
pub struct Config {
    /// A CSS colour: #rgb, #rgba, #rrggbb, #rrggbbaa, rgb() or rgba().
    pub background: String,
    /// Past positions drawn behind each particle.
    pub trail_length: usize,
    /// The farthest a line between two particles reaches, in pixels (less on small screens).
    pub connection_reach: f32,
    /// -1 (blue), 0 (none) or 1 (red): the cursor pushes particles of its charge away and pulls the others in.
    pub cursor_charge: i8,
    /// The circle around the cursor no particle enters, in pixels.
    pub cursor_radius: f32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            background: "#000".to_string(),
            trail_length: 30,
            connection_reach: 200.0,
            cursor_charge: 1,
            cursor_radius: 50.0,
        }
    }
}
