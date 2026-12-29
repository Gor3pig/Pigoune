use super::{Background, Color};
use crate::Rgb;

pub const MATCHED_GRADIENTS: usize = 6;

const FALLBACK: Rgb = Rgb::new(0x35, 0x84, 0xe4);
const BYTE_MAX: f64 = 255.0;
const FULL_TURN: f64 = 360.0;
const SIXTH_OF_A_TURN: f64 = 60.0;
const FAINTEST_CHROMA: f64 = 0.12;
const CLOSEST_HUES: f64 = 40.0;
const OPPOSITE_HUE: f64 = 180.0;
const NEXT_HUE: f64 = 48.0;
const PREVIOUS_HUE: f64 = -42.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Tone {
    hue: f64,
    saturation: f64,
    lightness: f64,
}

impl Tone {
    fn of(color: Rgb) -> Self {
        let [red, green, blue] =
            [color.red, color.green, color.blue].map(|channel| f64::from(channel) / BYTE_MAX);
        let brightest = red.max(green).max(blue);
        let darkest = red.min(green).min(blue);
        let chroma = brightest - darkest;
        let lightness = f64::midpoint(brightest, darkest);
        if chroma <= 0.0 {
            return Self {
                hue: 0.0,
                saturation: 0.0,
                lightness,
            };
        }
        let sixth = if red >= green && red >= blue {
            ((green - blue) / chroma).rem_euclid(6.0)
        } else if green >= blue {
            (blue - red) / chroma + 2.0
        } else {
            (red - green) / chroma + 4.0
        };
        Self {
            hue: sixth * SIXTH_OF_A_TURN,
            saturation: chroma / (1.0 - (2.0 * lightness - 1.0).abs()),
            lightness,
        }
    }

    fn chroma(self) -> f64 {
        self.saturation * (1.0 - (2.0 * self.lightness - 1.0).abs())
    }

    fn turned(self, degrees: f64) -> Self {
        Self {
            hue: (self.hue + degrees).rem_euclid(FULL_TURN),
            ..self
        }
    }

    fn with(self, saturation: f64, lightness: f64) -> Self {
        Self {
            hue: self.hue,
            saturation,
            lightness,
        }
    }

    fn vivid(self) -> Self {
        self.with(
            self.saturation.clamp(0.55, 0.8),
            self.lightness.clamp(0.45, 0.6),
        )
    }

    fn color(self) -> Color {
        let chroma = self.chroma();
        let sixth = self.hue / SIXTH_OF_A_TURN;
        let second = chroma * (1.0 - (sixth % 2.0 - 1.0).abs());
        let floor = self.lightness - chroma / 2.0;
        let (red, green, blue) = match sixth {
            sixth if sixth < 1.0 => (chroma, second, 0.0),
            sixth if sixth < 2.0 => (second, chroma, 0.0),
            sixth if sixth < 3.0 => (0.0, chroma, second),
            sixth if sixth < 4.0 => (0.0, second, chroma),
            sixth if sixth < 5.0 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        Color {
            r: byte(red + floor),
            g: byte(green + floor),
            b: byte(blue + floor),
            a: u8::MAX,
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to a byte first"
)]
fn byte(share: f64) -> u8 {
    (share * BYTE_MAX).round().clamp(0.0, BYTE_MAX) as u8
}

fn gap(one: f64, other: f64) -> f64 {
    let apart = (one - other).abs() % FULL_TURN;
    apart.min(FULL_TURN - apart)
}

fn gradient(start: Tone, end: Tone) -> Background {
    Background::Gradient {
        start: start.color(),
        end: end.color(),
    }
}

#[must_use]
pub fn matched_gradients(dominant: &[Rgb]) -> [Background; MATCHED_GRADIENTS] {
    let colored: Vec<Tone> = dominant
        .iter()
        .map(|color| Tone::of(*color))
        .filter(|tone| tone.chroma() >= FAINTEST_CHROMA)
        .collect();
    let main = colored
        .first()
        .copied()
        .unwrap_or_else(|| Tone::of(FALLBACK))
        .vivid();
    let second = colored
        .iter()
        .copied()
        .map(Tone::vivid)
        .find(|tone| gap(tone.hue, main.hue) >= CLOSEST_HUES)
        .unwrap_or_else(|| main.turned(OPPOSITE_HUE));
    [
        gradient(main, main.with(main.saturation, 0.3)),
        gradient(main.with(0.7, 0.85), main.with(0.65, 0.62)),
        gradient(main, main.turned(NEXT_HUE)),
        gradient(main, main.turned(PREVIOUS_HUE)),
        gradient(second, main),
        gradient(main.with(0.18, 0.96), main.with(0.25, 0.8)),
    ]
}

#[cfg(test)]
mod tests {
    use super::{FALLBACK, Tone, gap, matched_gradients};
    use crate::Rgb;
    use crate::annotations::{Background, Color};

    fn ends(background: Background) -> (Rgb, Rgb) {
        let rgb = |color: Color| Rgb::new(color.r, color.g, color.b);
        match background {
            Background::Gradient { start, end } => (rgb(start), rgb(end)),
            other => panic!("{other:?} is not a gradient"),
        }
    }

    #[test]
    fn a_color_survives_the_trip_through_its_tone() {
        for color in [
            FALLBACK,
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(255, 0, 0),
            Rgb::new(12, 200, 90),
            Rgb::new(120, 119, 121),
            Rgb::new(200, 10, 199),
        ] {
            let back = Tone::of(color).color();
            for (before, after) in [
                (color.red, back.r),
                (color.green, back.g),
                (color.blue, back.b),
            ] {
                assert!(before.abs_diff(after) <= 1, "{color:?} became {back:?}");
            }
        }
    }

    #[test]
    fn every_gradient_is_opaque_and_different_from_the_others() {
        for dominant in [
            vec![],
            vec![Rgb::new(255, 255, 255)],
            vec![Rgb::new(224, 27, 36), Rgb::new(53, 132, 228)],
            vec![Rgb::new(30, 30, 30), Rgb::new(46, 160, 67)],
        ] {
            let gradients = matched_gradients(&dominant);
            for (index, gradient) in gradients.iter().enumerate() {
                assert!(!gradients[..index].contains(gradient), "{gradients:?}");
                let Background::Gradient { start, end } = gradient else {
                    panic!("only gradients are matched");
                };
                assert_eq!((start.a, end.a), (255, 255));
            }
        }
    }

    #[test]
    fn the_first_gradient_keeps_the_hue_of_the_image() {
        for color in [
            Rgb::new(224, 27, 36),
            Rgb::new(46, 160, 67),
            Rgb::new(145, 65, 172),
        ] {
            let (start, end) = ends(matched_gradients(&[color])[0]);
            let hue = Tone::of(color).hue;
            assert!(gap(Tone::of(start).hue, hue) < 2.0);
            assert!(gap(Tone::of(end).hue, hue) < 2.0);
        }
    }

    #[test]
    fn grays_are_passed_over_for_the_first_real_color() {
        let (start, _) =
            ends(matched_gradients(&[Rgb::new(250, 250, 250), Rgb::new(46, 160, 67)])[0]);
        assert!(gap(Tone::of(start).hue, Tone::of(Rgb::new(46, 160, 67)).hue) < 2.0);
    }

    #[test]
    fn two_colors_of_the_image_meet_in_one_gradient() {
        let red = Rgb::new(224, 27, 36);
        let blue = Rgb::new(53, 132, 228);
        let (start, end) = ends(matched_gradients(&[blue, red])[4]);
        assert!(gap(Tone::of(start).hue, Tone::of(red).hue) < 2.0);
        assert!(gap(Tone::of(end).hue, Tone::of(blue).hue) < 2.0);
    }
}
