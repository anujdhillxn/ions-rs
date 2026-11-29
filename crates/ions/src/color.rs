/// Red, green, blue and alpha, each 0 to 1, not premultiplied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub [f32; 4]);

impl Rgba {
    pub const BLACK: Rgba = Rgba([0.0, 0.0, 0.0, 1.0]);

    /// Hue in degrees; saturation, lightness in percent; alpha 0 to 1, as CSS's hsla().
    pub fn hsla(hue: f32, saturation: f32, lightness: f32, alpha: f32) -> Rgba {
        let (s, l) = ((saturation / 100.0).clamp(0.0, 1.0), (lightness / 100.0).clamp(0.0, 1.0));
        let a = s * l.min(1.0 - l);
        let channel = |n: f32| {
            let k = (n + hue.rem_euclid(360.0) / 30.0) % 12.0;
            l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        Rgba([channel(0.0), channel(8.0), channel(4.0), alpha.clamp(0.0, 1.0)])
    }

    /// A colour as hex (#rgb, #rgba, #rrggbb, #rrggbbaa) or as a browser's computed style gives it
    /// (rgb(r, g, b), rgba(r, g, b, a)).
    pub fn parse(css: &str) -> Option<Rgba> {
        let css = css.trim();
        if let Some(hex) = css.strip_prefix('#') {
            return parse_hex(hex);
        }
        let inner = css.strip_prefix("rgba(").or_else(|| css.strip_prefix("rgb("))?.strip_suffix(')')?;
        let numbers: Vec<f32> = inner.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
        match numbers[..] {
            [r, g, b] => Some(Rgba([r / 255.0, g / 255.0, b / 255.0, 1.0])),
            [r, g, b, a] => Some(Rgba([r / 255.0, g / 255.0, b / 255.0, a])),
            _ => None,
        }
        .map(|Rgba(c)| Rgba(c.map(|c| c.clamp(0.0, 1.0))))
    }
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    let channels: Vec<u8> = match digits.len() {
        3 | 4 => digits.iter().map(|d| d * 17).collect(),
        6 | 8 => digits.chunks(2).map(|pair| pair[0] * 16 + pair[1]).collect(),
        _ => return None,
    };
    let unit = |c: u8| c as f32 / 255.0;
    Some(Rgba([unit(channels[0]), unit(channels[1]), unit(channels[2]), channels.get(3).map_or(1.0, |&a| unit(a))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Rgba, b: [f32; 4]) -> bool {
        a.0.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.002)
    }

    #[test]
    fn hsl_gives_css_colours() {
        assert!(close(Rgba::hsla(0.0, 100.0, 50.0, 1.0), [1.0, 0.0, 0.0, 1.0]));
        assert!(close(Rgba::hsla(240.0, 100.0, 50.0, 0.5), [0.0, 0.0, 1.0, 0.5]));
        assert!(close(Rgba::hsla(270.0, 100.0, 50.0, 1.0), [0.5, 0.0, 1.0, 1.0]));
        assert!(close(Rgba::hsla(0.0, 80.0, 100.0, 1.0), [1.0, 1.0, 1.0, 1.0]));
        assert!(close(Rgba::hsla(0.0, 80.0, 20.0, 1.0), [0.36, 0.04, 0.04, 1.0]));
    }

    #[test]
    fn hex_and_computed_style_colours() {
        assert!(close(Rgba::parse("#000").unwrap(), [0.0, 0.0, 0.0, 1.0]));
        assert!(close(Rgba::parse("#ff8000").unwrap(), [1.0, 0.502, 0.0, 1.0]));
        assert!(close(Rgba::parse("#ff800080").unwrap(), [1.0, 0.502, 0.0, 0.502]));
        assert!(close(Rgba::parse("rgb(18, 18, 18)").unwrap(), [0.0706, 0.0706, 0.0706, 1.0]));
        assert!(close(Rgba::parse(" rgba(0, 0, 0, 0.25) ").unwrap(), [0.0, 0.0, 0.0, 0.25]));
    }

    #[test]
    fn anything_else_is_not_a_colour() {
        for css in ["", "#12", "#ggg", "rgb(1, 2)", "rgb(1, 2, 3, 4, 5)", "rgb(a, b, c)", "red", "hsl(0, 0%, 0%)"] {
            assert_eq!(Rgba::parse(css), None, "{css}");
        }
    }
}
