use serde::{Deserialize, Serialize};

use super::{Background, Dressing};

const DEFAULT_MARGIN: u32 = 8;
const DEFAULT_CORNERS: u32 = 16;
const DEFAULT_SHADOW: u32 = 55;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DressingMemory {
    dressing: Dressing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    matched: Option<usize>,
}

impl Default for DressingMemory {
    fn default() -> Self {
        Self {
            dressing: Dressing::new(
                Background::Transparent,
                DEFAULT_MARGIN,
                DEFAULT_CORNERS,
                DEFAULT_SHADOW,
            ),
            matched: Some(0),
        }
    }
}

impl DressingMemory {
    #[must_use]
    pub fn of(dressing: &Dressing, gradients: &[Background]) -> Self {
        Self {
            matched: gradients
                .iter()
                .position(|gradient| *gradient == dressing.background),
            dressing: dressing.clone().with_hidden(false),
        }
    }

    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let mut memory: Self = serde_json::from_str(text).ok()?;
        memory.dressing = memory.dressing.within_limits();
        memory.dressing.hidden = false;
        Some(memory)
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    #[must_use]
    pub fn for_image(&self, gradients: &[Background]) -> Dressing {
        let matched = self.matched.and_then(|index| gradients.get(index));
        let background = matched.copied().unwrap_or(self.dressing.background);
        self.dressing.clone().with_background(background)
    }
}

#[cfg(test)]
mod tests {
    use super::DressingMemory;
    use crate::Rgb;
    use crate::annotations::{Background, Color, Dressing, matched_gradients};

    const WHITE: Background = Background::Color {
        color: Color {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
    };

    #[test]
    fn a_matched_gradient_follows_the_colors_of_the_next_image() {
        let red = matched_gradients(&[Rgb::new(224, 27, 36)]);
        let green = matched_gradients(&[Rgb::new(46, 160, 67)]);
        let memory = DressingMemory::of(&Dressing::new(red[3], 12, 30, 80), &red);
        assert_eq!(
            memory.for_image(&green),
            Dressing::new(green[3], 12, 30, 80)
        );
    }

    #[test]
    fn a_chosen_color_stays_the_same_on_the_next_image() {
        let gradients = matched_gradients(&[]);
        let memory = DressingMemory::of(&Dressing::new(WHITE, 5, 0, 0), &gradients);
        assert_eq!(
            memory.for_image(&matched_gradients(&[Rgb::new(224, 27, 36)])),
            Dressing::new(WHITE, 5, 0, 0)
        );
    }

    #[test]
    fn what_is_remembered_is_never_hidden_and_survives_its_text() {
        let gradients = matched_gradients(&[]);
        let mut dressing = Dressing::new(gradients[1], 5, 7, 9);
        dressing.hidden = true;
        let memory = DressingMemory::of(&dressing, &gradients);
        assert!(!memory.for_image(&gradients).hidden);
        assert_eq!(
            DressingMemory::from_text(&memory.to_text()).as_ref(),
            Some(&memory)
        );
    }

    #[test]
    fn a_damaged_text_or_excessive_values_are_never_a_danger() {
        for text in ["", "{}", "[1]", "{\"dressing\":3}"] {
            assert_eq!(DressingMemory::from_text(text), None);
        }
        let text = r#"{"dressing":{"background":{"kind":"transparent"},"margin":9000,"corners":9000,"shadow":9000,"hidden":true},"matched":77}"#;
        let dressing = DressingMemory::from_text(text)
            .expect("readable")
            .for_image(&matched_gradients(&[]));
        assert_eq!(
            dressing,
            Dressing::new(Background::Transparent, 9000, 9000, 9000)
        );
    }

    #[test]
    fn the_first_dressing_ever_uses_the_first_matched_gradient() {
        let gradients = matched_gradients(&[Rgb::new(46, 160, 67)]);
        let dressing = DressingMemory::default().for_image(&gradients);
        assert_eq!(dressing, Dressing::new(gradients[0], 8, 16, 55));
    }
}
