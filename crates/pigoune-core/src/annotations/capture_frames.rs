use serde::{Deserialize, Serialize};

use super::Edges;

const BAR: f64 = 5.0;
const PHONE_CORNERS: f64 = 3.4;
const TABLET_CORNERS: f64 = 1.0;
const TELEVISION_CORNERS: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureFrame {
    #[default]
    None,
    Window,
    Browser,
    DarkWindow,
    DarkBrowser,
    GnomeWindow,
    TabbedBrowser,
    Terminal,
    Retro,
    Laptop,
    Desktop,
    Tablet,
    Phone,
    InstantPhoto,
    TapedPaper,
    Painting,
    Notebook,
    Film,
    Stamp,
    Glass,
    DoubleOutline,
    Stack,
    Viewfinder,
    CodeEditor,
    VideoPlayer,
    SketchedWindow,
    Television,
    Console,
    ProjectionScreen,
    CorkBoard,
    Chalkboard,
    Folder,
    Neon,
    Comic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFamily {
    Windows,
    Devices,
    Paper,
    Effects,
}

impl FrameFamily {
    pub const ALL: [Self; 4] = [Self::Windows, Self::Devices, Self::Paper, Self::Effects];

    #[must_use]
    pub fn frames(self) -> &'static [CaptureFrame] {
        match self {
            Self::Windows => &[
                CaptureFrame::Window,
                CaptureFrame::Browser,
                CaptureFrame::DarkWindow,
                CaptureFrame::DarkBrowser,
                CaptureFrame::GnomeWindow,
                CaptureFrame::TabbedBrowser,
                CaptureFrame::Terminal,
                CaptureFrame::Retro,
                CaptureFrame::CodeEditor,
                CaptureFrame::VideoPlayer,
                CaptureFrame::SketchedWindow,
            ],
            Self::Devices => &[
                CaptureFrame::Laptop,
                CaptureFrame::Desktop,
                CaptureFrame::Tablet,
                CaptureFrame::Phone,
                CaptureFrame::Television,
                CaptureFrame::Console,
                CaptureFrame::ProjectionScreen,
            ],
            Self::Paper => &[
                CaptureFrame::InstantPhoto,
                CaptureFrame::TapedPaper,
                CaptureFrame::Painting,
                CaptureFrame::Notebook,
                CaptureFrame::Film,
                CaptureFrame::Stamp,
                CaptureFrame::CorkBoard,
                CaptureFrame::Chalkboard,
                CaptureFrame::Folder,
            ],
            Self::Effects => &[
                CaptureFrame::Glass,
                CaptureFrame::DoubleOutline,
                CaptureFrame::Stack,
                CaptureFrame::Viewfinder,
                CaptureFrame::Neon,
                CaptureFrame::Comic,
            ],
        }
    }
}

const fn sides(left: f64, top: f64, right: f64, bottom: f64) -> Edges {
    Edges {
        left,
        top,
        right,
        bottom,
    }
}

const fn evenly(side: f64) -> Edges {
    sides(side, side, side, side)
}

impl CaptureFrame {
    pub const ALL: [Self; 34] = [
        Self::None,
        Self::Window,
        Self::Browser,
        Self::DarkWindow,
        Self::DarkBrowser,
        Self::GnomeWindow,
        Self::TabbedBrowser,
        Self::Terminal,
        Self::Retro,
        Self::Laptop,
        Self::Desktop,
        Self::Tablet,
        Self::Phone,
        Self::InstantPhoto,
        Self::TapedPaper,
        Self::Painting,
        Self::Notebook,
        Self::Film,
        Self::Stamp,
        Self::Glass,
        Self::DoubleOutline,
        Self::Stack,
        Self::Viewfinder,
        Self::CodeEditor,
        Self::VideoPlayer,
        Self::SketchedWindow,
        Self::Television,
        Self::Console,
        Self::ProjectionScreen,
        Self::CorkBoard,
        Self::Chalkboard,
        Self::Folder,
        Self::Neon,
        Self::Comic,
    ];

    #[must_use]
    pub fn thickness(self, is_upright: bool) -> Edges {
        match self {
            Self::None => evenly(0.0),
            Self::Window | Self::Browser | Self::DarkWindow | Self::DarkBrowser => {
                sides(0.0, BAR, 0.0, 0.0)
            }
            Self::GnomeWindow => sides(0.0, 5.8, 0.0, 0.0),
            Self::TabbedBrowser => sides(0.0, 9.2, 0.0, 0.0),
            Self::Terminal => sides(0.9, 4.8, 0.9, 0.9),
            Self::Retro => sides(0.9, 5.5, 0.9, 0.9),
            Self::Laptop => sides(7.9, 1.9, 7.9, 5.4),
            Self::Desktop => sides(1.3, 1.3, 1.3, 11.2),
            Self::Tablet | Self::DoubleOutline => evenly(3.4),
            Self::Phone if is_upright => sides(2.0, 2.0, 2.6, 2.0),
            Self::Phone => sides(2.0, 2.6, 2.0, 2.0),
            Self::InstantPhoto => sides(3.0, 3.0, 3.0, 11.0),
            Self::TapedPaper => sides(7.1, 7.1, 7.1, 1.8),
            Self::Painting | Self::Neon => evenly(8.0),
            Self::Notebook => sides(2.0, 8.2, 2.0, 2.0),
            Self::Film => sides(0.0, 6.4, 0.0, 6.4),
            Self::Stamp => evenly(3.6),
            Self::Glass => evenly(2.8),
            Self::Stack => sides(0.0, 5.6, 0.0, 0.0),
            Self::Viewfinder => evenly(3.3),
            Self::CodeEditor => sides(8.0, 8.0, 0.0, 3.0),
            Self::VideoPlayer => sides(0.0, 0.0, 0.0, 9.0),
            Self::SketchedWindow => sides(2.8, 7.8, 2.8, 2.8),
            Self::Television => sides(5.0, 18.0, 17.0, 11.0),
            Self::Console if is_upright => sides(5.0, 5.0, 5.0, 30.0),
            Self::Console => sides(17.0, 4.5, 17.0, 4.5),
            Self::ProjectionScreen => sides(3.0, 7.0, 3.0, 25.0),
            Self::CorkBoard => evenly(10.0),
            Self::Chalkboard => sides(8.0, 8.0, 8.0, 11.0),
            Self::Folder => sides(5.0, 11.0, 5.0, 5.0),
            Self::Comic => sides(2.6, 2.6, 7.6, 7.6),
        }
    }

    #[must_use]
    pub fn has_a_title_bar(self) -> bool {
        matches!(
            self,
            Self::Window
                | Self::Browser
                | Self::DarkWindow
                | Self::DarkBrowser
                | Self::GnomeWindow
                | Self::TabbedBrowser
        )
    }

    #[must_use]
    pub fn follows_the_corners(self) -> bool {
        self.has_a_title_bar()
            || matches!(
                self,
                Self::None
                    | Self::Glass
                    | Self::DoubleOutline
                    | Self::Stack
                    | Self::Viewfinder
                    | Self::VideoPlayer
            )
    }

    pub(super) fn own_corners(self) -> f64 {
        match self {
            Self::Phone => PHONE_CORNERS,
            Self::Tablet => TABLET_CORNERS,
            Self::Television => TELEVISION_CORNERS,
            _ => 0.0,
        }
    }

    #[must_use]
    pub fn suited_to(width: u32, height: u32) -> Vec<Self> {
        let is_upright = height > width;
        FrameFamily::ALL
            .into_iter()
            .flat_map(FrameFamily::frames)
            .copied()
            .filter(|frame| match frame {
                Self::Laptop | Self::Desktop | Self::ProjectionScreen => !is_upright,
                Self::Phone => is_upright,
                _ => true,
            })
            .collect()
    }

    pub(super) fn thickest(is_upright: bool) -> Edges {
        Self::ALL
            .into_iter()
            .map(|frame| frame.thickness(is_upright))
            .fold(evenly(0.0), |thickest, frame| Edges {
                left: thickest.left.max(frame.left),
                top: thickest.top.max(frame.top),
                right: thickest.right.max(frame.right),
                bottom: thickest.bottom.max(frame.bottom),
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{CaptureFrame, FrameFamily};

    #[test]
    fn every_frame_belongs_to_one_family() {
        let sorted: Vec<_> = FrameFamily::ALL
            .into_iter()
            .flat_map(FrameFamily::frames)
            .copied()
            .collect();
        let unique: HashSet<_> = sorted.iter().copied().collect();
        assert_eq!(unique.len(), sorted.len());
        assert_eq!(sorted.len() + 1, CaptureFrame::ALL.len());
        assert!(!unique.contains(&CaptureFrame::None));
    }

    #[test]
    fn a_device_is_only_suggested_for_a_capture_of_its_shape() {
        let wide = CaptureFrame::suited_to(1600, 1000);
        let tall = CaptureFrame::suited_to(900, 1800);
        assert!(wide.contains(&CaptureFrame::Laptop) && !wide.contains(&CaptureFrame::Phone));
        assert!(!tall.contains(&CaptureFrame::ProjectionScreen));
        assert!(tall.contains(&CaptureFrame::Phone) && !tall.contains(&CaptureFrame::Desktop));
        assert!(wide.contains(&CaptureFrame::Glass) && tall.contains(&CaptureFrame::Glass));
    }
}
