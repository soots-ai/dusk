//! The icons the client uses, from Lucide. Their licence is in `assets/icons/LICENSE-lucide.txt`.

/// One shape of an icon, on a grid of 24 by 24.
#[derive(Clone, Copy)]
pub enum Shape {
    /// A path with this `d`.
    Path(&'static str),
    /// A circle around the centre of the grid with this radius.
    Circle(&'static str),
}

use leptos::prelude::*;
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
    LogOut,
    #[cfg(any(feature = "gallery", test))]
    Package,
    #[cfg(any(feature = "gallery", test))]
    Check,
    #[cfg(any(feature = "gallery", test))]
    X,
    #[cfg(any(feature = "gallery", test))]
    ArrowLeft,
    #[cfg(any(feature = "gallery", test))]
    CircleQuestionMark,
    #[cfg(any(feature = "gallery", test))]
    Info,
    #[cfg(feature = "gallery")]
    TriangleAlert,
}

impl Icon {
    /// The icon as lines in the colour of the text, hidden from assistive software.
    pub fn draw(self, class: &'static str) -> impl IntoView {
        let shapes = self
            .shapes()
            .iter()
            .map(|shape| match *shape {
                Shape::Path(d) => view! { <path d=d/> }.into_any(),
                Shape::Circle(r) => view! { <circle cx="12" cy="12" r=r/> }.into_any(),
            })
            .collect_view();

        view! {
            <svg
                class=class
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
            >
                {shapes}
            </svg>
        }
    }

    fn shapes(self) -> &'static [Shape] {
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
            Self::LogOut => &[
                Path("m16 17 5-5-5-5"),
                Path("M21 12H9"),
                Path("M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"),
            ],
            #[cfg(any(feature = "gallery", test))]
            Self::Check => &[Path("M20 6 9 17l-5-5")],
            #[cfg(any(feature = "gallery", test))]
            Self::X => &[Path("M18 6 6 18"), Path("m6 6 12 12")],
            #[cfg(any(feature = "gallery", test))]
            Self::ArrowLeft => &[Path("m12 19-7-7 7-7"), Path("M19 12H5")],
            #[cfg(any(feature = "gallery", test))]
            Self::CircleQuestionMark => &[
                Circle("10"),
                Path("M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"),
                Path("M12 17h.01"),
            ],
            #[cfg(any(feature = "gallery", test))]
            Self::Info => &[Circle("10"), Path("M12 16v-4"), Path("M12 8h.01")],
            #[cfg(feature = "gallery")]
            Self::TriangleAlert => &[
                Path("m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"),
                Path("M12 9v4"),
                Path("M12 17h.01"),
            ],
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
            #[cfg(any(feature = "gallery", test))]
            Self::Package => &[
                Path("M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"),
                Path("M12 22V12"),
                Path("M3.29 7 12 12l8.71-5"),
                Path("m7.5 4.27 9 5.15"),
            ],
        }
    }
}
