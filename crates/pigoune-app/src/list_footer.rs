use gettextrs::{gettext, ngettext};

use crate::asset_facts::byte_size_text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FooterFigures {
    pub shown: u32,
    pub shown_bytes: u64,
    pub selected: u32,
    pub selected_bytes: u64,
}

pub fn footer_text(figures: FooterFigures) -> String {
    let shown = format!(
        "{} ({})",
        ngettext("{count} asset", "{count} assets", figures.shown)
            .replace("{count}", &figures.shown.to_string()),
        byte_size_text(figures.shown_bytes)
    );
    if figures.selected == 0 {
        return shown;
    }
    let selected = format!(
        "{} ({})",
        ngettext("{count} selected", "{count} selected", figures.selected)
            .replace("{count}", &figures.selected.to_string()),
        byte_size_text(figures.selected_bytes)
    );
    format!("{shown} · {selected}")
}

pub fn empty_text() -> String {
    gettext("No assets")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_selection_only_the_shown_assets_are_counted() {
        let text = footer_text(FooterFigures {
            shown: 3,
            shown_bytes: 3000,
            ..FooterFigures::default()
        });
        assert!(text.starts_with("3 assets ("), "{text}");
        assert!(!text.contains("selected"), "{text}");
    }

    #[test]
    fn a_selection_adds_its_own_count_and_weight() {
        let text = footer_text(FooterFigures {
            shown: 1,
            shown_bytes: 2_000_000,
            selected: 2,
            selected_bytes: 1_000_000,
        });
        assert!(text.starts_with("1 asset ("), "{text}");
        assert!(text.contains(" · 2 selected ("), "{text}");
    }
}
