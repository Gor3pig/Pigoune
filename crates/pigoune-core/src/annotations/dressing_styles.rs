use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Background, CanvasFormat, CaptureFrame, Dressing, DressingMemory};

pub const LONGEST_STYLE_NAME: usize = 40;
pub const MOST_STYLES: usize = 12;

const SOFT_GRAY: usize = 5;
const CONTRASTING: usize = 4;
const TRIES: usize = 8;
const MARGINS: [u32; 4] = [6, 8, 10, 13];
const CORNERS: [u32; 3] = [10, 20, 32];
const SHADOWS: [u32; 3] = [35, 55, 75];
const ONE_FRAME_IN: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DressingStyle {
    Plain,
    Tutorial,
    Announcement,
}

impl DressingStyle {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Tutorial, Self::Announcement];

    #[must_use]
    pub fn applied_to(
        self,
        current: &Dressing,
        gradients: &[Background],
        pictures: &[Background],
    ) -> Dressing {
        let gradient = |index: usize| gradients.get(index).copied();
        let (background, [margin, corners, shadow], frame, format) = match self {
            Self::Plain => (
                gradient(SOFT_GRAY),
                [7, 14, 35],
                CaptureFrame::None,
                CanvasFormat::Auto,
            ),
            Self::Tutorial => (
                gradient(0),
                [6, 16, 50],
                CaptureFrame::Browser,
                CanvasFormat::Wide,
            ),
            Self::Announcement => (
                picture_of(current)
                    .or_else(|| pictures.first().copied())
                    .or_else(|| gradient(CONTRASTING)),
                [11, 28, 80],
                CaptureFrame::Window,
                CanvasFormat::Wide,
            ),
        };
        let mut dressing = current.clone().with_hidden(false);
        dressing.background = background.unwrap_or(current.background);
        dressing.margin = margin;
        dressing.corners = corners;
        dressing.shadow = shadow;
        dressing.with_frame(frame).with_format(format)
    }
}

fn picture_of(dressing: &Dressing) -> Option<Background> {
    dressing.background_companion().map(|_| dressing.background)
}

#[must_use]
pub fn surprising_dressing(
    current: &Dressing,
    gradients: &[Background],
    pictures: &[Background],
    frames: &[CaptureFrame],
    mut pick: impl FnMut(usize) -> usize,
) -> Dressing {
    let mut drawn = current.clone();
    for _ in 0..TRIES {
        drawn = drawn_at_random(current, gradients, pictures, frames, &mut pick);
        if drawn != *current {
            break;
        }
    }
    drawn
}

fn drawn_at_random(
    current: &Dressing,
    gradients: &[Background],
    pictures: &[Background],
    frames: &[CaptureFrame],
    pick: &mut impl FnMut(usize) -> usize,
) -> Dressing {
    let family = match pick(4) {
        0 => &[Background::Blur],
        1 if !pictures.is_empty() => pictures,
        _ => gradients,
    };
    let mut dressing = current.clone().with_hidden(false);
    dressing.background = one_of(family, pick).unwrap_or(current.background);
    dressing.margin = one_of(&MARGINS, pick).unwrap_or(current.margin);
    dressing.corners = one_of(&CORNERS, pick).unwrap_or(current.corners);
    dressing.shadow = one_of(&SHADOWS, pick).unwrap_or(current.shadow);
    dressing.frame = if pick(ONE_FRAME_IN) == 0 {
        CaptureFrame::None
    } else {
        one_of(frames, pick).unwrap_or(current.frame)
    };
    dressing
}

fn one_of<Choice: Copy>(
    choices: &[Choice],
    pick: &mut impl FnMut(usize) -> usize,
) -> Option<Choice> {
    let chosen = pick(choices.len()).min(choices.len().checked_sub(1)?);
    choices.get(chosen).copied()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SavedStyle {
    name: String,
    settings: DressingMemory,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Entry {
    Known(SavedStyle),
    Unknown(Value),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SavedStyles {
    entries: Vec<Entry>,
}

#[must_use]
pub fn style_name(typed: &str) -> Option<String> {
    let words = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = words.chars().take(LONGEST_STYLE_NAME).collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

fn is_same_name(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

impl SavedStyles {
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    fn known(&self) -> impl Iterator<Item = &SavedStyle> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Known(style) => Some(style),
            Entry::Unknown(_) => None,
        })
    }

    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.known().map(|style| style.name.clone()).collect()
    }

    #[must_use]
    pub fn is_known(&self, name: &str) -> bool {
        self.known().any(|style| is_same_name(&style.name, name))
    }

    #[must_use]
    pub fn takes_another(&self) -> bool {
        self.known().count() < MOST_STYLES
    }

    pub fn keep(&mut self, name: &str, settings: DressingMemory) -> bool {
        let Some(name) = style_name(name) else {
            return false;
        };
        let kept = Entry::Known(SavedStyle {
            name: name.clone(),
            settings,
        });
        let former = self
            .entries
            .iter_mut()
            .find(|entry| matches!(entry, Entry::Known(style) if is_same_name(&style.name, &name)));
        if let Some(former) = former {
            *former = kept;
            return true;
        }
        if !self.takes_another() {
            return false;
        }
        self.entries.push(kept);
        true
    }

    pub fn forget(&mut self, name: &str) {
        self.entries
            .retain(|entry| !matches!(entry, Entry::Known(style) if style.name == name));
    }

    #[must_use]
    pub fn applied_to(
        &self,
        name: &str,
        current: &Dressing,
        gradients: &[Background],
    ) -> Option<Dressing> {
        let style = self.known().find(|style| style.name == name)?;
        Some(
            style
                .settings
                .for_image(gradients)
                .within_limits()
                .with_hidden(false)
                .with_layout(current.layout)
                .with_second(current.second),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DressingMemory, DressingStyle, LONGEST_STYLE_NAME, MOST_STYLES, SavedStyles, style_name,
    };
    use crate::Rgb;
    use crate::annotations::{
        Background, CanvasFormat, CaptureFrame, CaptureLayout, Color, Companion, CompanionFormat,
        Dressing, LARGEST_MARGIN, matched_gradients, surprising_dressing,
    };

    fn picture() -> Background {
        Background::Picture {
            file: Companion::of(b"pixels", CompanionFormat::Jpeg),
            tint: Color {
                r: 1,
                g: 2,
                b: 3,
                a: 255,
            },
        }
    }

    fn with_a_second_capture() -> Dressing {
        Dressing::new(matched_gradients(&[])[1], 3, 4, 5)
            .with_second(Some(Companion::of(b"second", CompanionFormat::Png)))
            .with_layout(CaptureLayout::Fan)
    }

    #[test]
    fn a_style_changes_the_look_and_keeps_the_captures() {
        let gradients = matched_gradients(&[]);
        let current = with_a_second_capture().with_hidden(true);
        for style in DressingStyle::ALL {
            let styled = style.applied_to(&current, &gradients, &[]);
            assert_eq!(
                (styled.second, styled.layout),
                (current.second, current.layout)
            );
            assert!(!styled.hidden);
            assert_eq!(styled.clone().within_limits(), styled);
            assert_eq!(style.applied_to(&styled, &gradients, &[]), styled);
        }
        let announced = DressingStyle::Announcement.applied_to(&current, &gradients, &[picture()]);
        assert_eq!(announced.background, picture());
        let other = Background::Picture {
            file: Companion::of(b"other", CompanionFormat::Jpeg),
            tint: Color {
                r: 9,
                g: 9,
                b: 9,
                a: 255,
            },
        };
        let pictured = current.clone().with_background(other);
        let kept = DressingStyle::Announcement.applied_to(&pictured, &gradients, &[picture()]);
        assert_eq!(kept.background, other, "the picture in place stays");
        assert_eq!(announced.format, CanvasFormat::Wide);
    }

    #[test]
    fn a_surprise_always_changes_something_reasonable() {
        let gradients = matched_gradients(&[]);
        let mut seed = 7_usize;
        let mut dressing = with_a_second_capture();
        let mut backgrounds = std::collections::HashSet::new();
        let mut frames = std::collections::HashSet::new();
        for _ in 0..200 {
            let next = surprising_dressing(
                &dressing,
                &gradients,
                &[picture()],
                &CaptureFrame::suited_to(1600, 1000),
                |count| {
                    seed = seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695);
                    (seed >> 33) % count.max(1)
                },
            );
            assert_ne!(next, dressing);
            assert!((6..=LARGEST_MARGIN).contains(&next.margin));
            assert_eq!(
                (next.second, next.layout),
                (dressing.second, dressing.layout)
            );
            assert_ne!(next.background, Background::Transparent);
            frames.insert(next.frame);
            backgrounds.insert(format!("{:?}", next.background));
            dressing = next;
        }
        assert_eq!(backgrounds.len(), 8, "every background is drawn some day");
        assert!(frames.len() > 15 && !frames.contains(&CaptureFrame::Phone));
    }

    #[test]
    fn a_surprise_never_fails_even_with_a_stuck_dice_or_nothing_to_offer() {
        let current = Dressing::new(Background::Transparent, 6, 10, 35);
        for face in [0, 1, 2, 3, usize::MAX] {
            let _ = surprising_dressing(&current, &[], &[], &[], |_| face);
        }
    }

    #[test]
    fn a_kept_style_comes_back_and_its_gradient_follows_the_image() {
        let red = matched_gradients(&[Rgb::new(224, 27, 36)]);
        let green = matched_gradients(&[Rgb::new(46, 160, 67)]);
        let mut styles = SavedStyles::default();
        let kept = with_a_second_capture()
            .with_background(red[2])
            .with_frame(CaptureFrame::Browser);
        assert!(styles.keep("  My   blog ", DressingMemory::of(&kept, &red)));
        let styles = SavedStyles::from_text(&styles.to_text());
        assert_eq!(styles.names(), ["My blog"]);
        let current = Dressing::new(Background::Blur, 1, 1, 1);
        let applied = styles
            .applied_to("My blog", &current, &green)
            .expect("kept");
        assert_eq!(
            applied,
            Dressing::new(green[2], 3, 4, 5).with_frame(CaptureFrame::Browser)
        );
        assert_eq!(styles.applied_to("Other", &current, &green), None);
    }

    #[test]
    fn a_name_is_unique_whatever_its_case_and_the_list_stays_short() {
        let gradients = matched_gradients(&[]);
        let look = Dressing::new(gradients[0], 3, 4, 5);
        let mut styles = SavedStyles::default();
        assert!(!styles.keep("   ", DressingMemory::of(&look, &gradients)));
        for number in 0..MOST_STYLES {
            assert!(styles.keep(
                &format!("Style {number}"),
                DressingMemory::of(&look, &gradients)
            ));
        }
        assert!(!styles.takes_another());
        assert!(!styles.keep("One more", DressingMemory::of(&look, &gradients)));
        assert!(styles.is_known("style 3"));
        assert!(
            styles.keep("STYLE 3", DressingMemory::of(&look, &gradients)),
            "replaced"
        );
        assert_eq!(styles.names().len(), MOST_STYLES);
        styles.forget("STYLE 3");
        assert_eq!(styles.names().len(), MOST_STYLES - 1);
        let long = style_name(&"é".repeat(90)).expect("a name");
        assert_eq!(long.chars().count(), LONGEST_STYLE_NAME);
    }

    #[test]
    fn a_damaged_list_is_never_a_danger_and_later_styles_are_kept() {
        for text in ["", "{}", "3", "null"] {
            assert_eq!(SavedStyles::from_text(text), SavedStyles::default());
        }
        let text = r#"[{"name":"Later","settings":{"hologram":true}},7]"#;
        let mut styles = SavedStyles::from_text(text);
        assert!(styles.names().is_empty());
        let gradients = matched_gradients(&[]);
        assert!(styles.keep(
            "Mine",
            DressingMemory::of(&Dressing::new(gradients[0], 3, 4, 5), &gradients)
        ));
        styles.forget("Mine");
        assert_eq!(styles.to_text(), text);
    }
}
