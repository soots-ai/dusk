//! The icons the client uses, from Lucide. Their licence is in `assets/icons/LICENSE-lucide.txt`.

/// One shape of an icon, on a grid of 24 by 24.
#[derive(Clone, Copy)]
pub enum Shape {
    /// A path with this `d`.
    Path(&'static str),
    /// A circle around the centre of the grid with this radius.
    Circle(&'static str),
}

use Shape::{Circle, Path};

/// An icon, by what it stands for in Lucide.
#[derive(Clone, Copy)]
pub enum Icon {
    House,
    ListChecks,
    Library,
    CircleCheck,
    FileText,
    Settings,
}

impl Icon {
    pub fn shapes(self) -> &'static [Shape] {
        match self {
            Self::House => &[
                Path("M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"),
                Path("M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
            ],
            Self::ListChecks => &[
                Path("m3 17 2 2 4-4"),
                Path("m3 7 2 2 4-4"),
                Path("M13 6h8"),
                Path("M13 12h8"),
                Path("M13 18h8"),
            ],
            Self::Library => &[
                Path("m16 6 4 14"),
                Path("M12 6v14"),
                Path("M8 8v12"),
                Path("M4 4v16"),
            ],
            Self::CircleCheck => &[Circle("10"), Path("m9 12 2 2 4-4")],
            Self::FileText => &[
                Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
                Path("M14 2v4a2 2 0 0 0 2 2h4"),
                Path("M10 9H8"),
                Path("M16 13H8"),
                Path("M16 17H8"),
            ],
            Self::Settings => &[
                Path("M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"),
                Circle("3"),
            ],
        }
    }
}
