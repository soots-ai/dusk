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
    User,
    Palette,
    Languages,
    Building,
    Sun,
    Moon,
    Monitor,
    Users,
    Mail,
    Shield,
    ShieldCheck,
    ScrollText,
    Download,
    BookOpen,
    Package,
    Compass,
    Info,
    SlidersHorizontal,
    ChevronUp,
    Bookmark,
    Funnel,
    FilterX,
    KeyRound,
    Plus,
    Pencil,
    Flame,
    ArrowLeft,
    ExternalLink,
    ArrowRight,
    RotateCcw,
    OctagonAlert,
    Hand,
    Check,
    X,
    UserPlus,
    UserX,
    UserCog,
    Pause,
    Send,
    Terminal,
    Copy,
    CircleQuestionMark,
    Link,
    ClipboardCheck,
    Stamp,
    Menu,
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
            Self::User => &[
                Path("M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"),
                Path("M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0z"),
            ],
            Self::Palette => &[
                Path("M14 6.5a.5.5 0 1 1-1 0 .5.5 0 0 1 1 0z"),
                Path("M18 10.5a.5.5 0 1 1-1 0 .5.5 0 0 1 1 0z"),
                Path("M9 7.5a.5.5 0 1 1-1 0 .5.5 0 0 1 1 0z"),
                Path("M7 12.5a.5.5 0 1 1-1 0 .5.5 0 0 1 1 0z"),
                Path("M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"),
            ],
            Self::Languages => &[
                Path("m5 8 6 6"),
                Path("m4 14 6-6 2-3"),
                Path("M2 5h12"),
                Path("M7 2h1"),
                Path("m22 22-5-10-5 10"),
                Path("M14 18h6"),
            ],
            Self::Building => &[
                Path("M6 22V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v18Z"),
                Path("M6 12H4a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h2"),
                Path("M18 9h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-2"),
                Path("M10 6h4"),
                Path("M10 10h4"),
                Path("M10 14h4"),
                Path("M10 18h4"),
            ],
            Self::Users => &[
                Path("M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"),
                Path("M13 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0z"),
                Path("M22 21v-2a4 4 0 0 0-3-3.87"),
                Path("M16 3.13a4 4 0 0 1 0 7.75"),
            ],
            Self::Mail => &[
                Path("M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"),
                Path("m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7"),
            ],
            Self::Shield => &[Path("M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z")],
            Self::ShieldCheck => &[
                Path("M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"),
                Path("m9 12 2 2 4-4"),
            ],
            Self::ScrollText => &[
                Path("M15 12h-5"),
                Path("M15 8h-5"),
                Path("M19 17V5a2 2 0 0 0-2-2H4"),
                Path("M8 21h12a2 2 0 0 0 2-2v-1a1 1 0 0 0-1-1H11a1 1 0 0 0-1 1v1a2 2 0 1 1-4 0V5a2 2 0 1 0-4 0v2a1 1 0 0 0 1 1h3"),
            ],
            Self::Download => &[
                Path("M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"),
                Path("M7 10l5 5 5-5"),
                Path("M12 15V3"),
            ],
            Self::BookOpen => &[
                Path("M12 7v14"),
                Path("M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"),
            ],
            Self::Check => &[Path("M20 6 9 17l-5-5")],
            Self::X => &[Path("M18 6 6 18"), Path("m6 6 12 12")],
            Self::UserPlus => &[
                Path("M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"),
                Path("M5 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0"),
                Path("M19 8v6"),
                Path("M22 11h-6"),
            ],
            Self::UserX => &[
                Path("M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"),
                Path("M5 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0"),
                Path("m17 8 5 5"),
                Path("m22 8-5 5"),
            ],
            Self::Pause => &[
                Path("M15 4h2a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z"),
                Path("M7 4h2a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z"),
            ],
            Self::UserCog => &[
                Path("M10 15H6a4 4 0 0 0-4 4v2"),
                Path("M13 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0z"),
                Path("M21 15a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"),
                Path("m21.7 16.4-.9-.3"),
                Path("m15.2 13.9-.9-.3"),
                Path("m16.6 18.7.3-.9"),
                Path("m19.1 12.2.3-.9"),
                Path("m19.6 18.7-.4-1"),
                Path("m16.8 12.3-.4-1"),
                Path("m14.3 16.6 1-.4"),
                Path("m20.7 13.8 1-.4"),
            ],
            Self::Send => &[
                Path("M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z"),
                Path("m21.854 2.147-10.94 10.939"),
            ],
            Self::Terminal => &[Path("M12 19h8"), Path("m4 17 6-6-6-6")],
            Self::Link => &[
                Path("M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"),
                Path("M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"),
            ],
            Self::ClipboardCheck => &[
                Path("M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z"),
                Path("M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"),
                Path("m9 14 2 2 4-4"),
            ],
            Self::Stamp => &[
                Path("M5 22h14"),
                Path("M19.27 13.73A2.5 2.5 0 0 0 17.5 13h-11A2.5 2.5 0 0 0 4 15.5V17a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-1.5c0-.66-.26-1.3-.73-1.77Z"),
                Path("M14 13V8.5C14 7 15 7 15 5a3 3 0 0 0-3-3c-1.66 0-3 1-3 3s1 2 1 3.5V13"),
            ],
            Self::Copy => &[
                Path("M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2z"),
                Path("M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"),
            ],
            Self::ArrowLeft => &[Path("m12 19-7-7 7-7"), Path("M19 12H5")],
            Self::ExternalLink => &[
                Path("M15 3h6v6"),
                Path("M10 14 21 3"),
                Path("M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"),
            ],
            Self::ArrowRight => &[Path("M5 12h14"), Path("m12 5 7 7-7 7")],
            Self::RotateCcw => &[
                Path("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"),
                Path("M3 3v5h5"),
            ],
            Self::OctagonAlert => &[
                Path("M12 16h.01"),
                Path("M12 8v4"),
                Path("M15.312 2a2 2 0 0 1 1.414.586l4.688 4.688A2 2 0 0 1 22 8.688v6.624a2 2 0 0 1-.586 1.414l-4.688 4.688a2 2 0 0 1-1.414.586H8.688a2 2 0 0 1-1.414-.586l-4.688-4.688A2 2 0 0 1 2 15.312V8.688a2 2 0 0 1 .586-1.414l4.688-4.688A2 2 0 0 1 8.688 2z"),
            ],
            Self::Hand => &[
                Path("M18 11V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2"),
                Path("M14 10V4a2 2 0 0 0-2-2a2 2 0 0 0-2 2v2"),
                Path("M10 10.5V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2v8"),
                Path("M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15"),
            ],
            Self::CircleQuestionMark => &[
                Circle("10"),
                Path("M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"),
                Path("M12 17h.01"),
            ],
            Self::Menu => &[Path("M4 6h16"), Path("M4 12h16"), Path("M4 18h16")],
            Self::SlidersHorizontal => &[
                Path("M21 4h-7"),
                Path("M10 4H3"),
                Path("M21 12h-9"),
                Path("M8 12H3"),
                Path("M21 20h-5"),
                Path("M12 20H3"),
                Path("M14 2v4"),
                Path("M8 10v4"),
                Path("M16 18v4"),
            ],
            Self::ChevronUp => &[Path("m18 15-6-6-6 6")],
            Self::Bookmark => &[Path("m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z")],
            Self::Funnel => &[Path("M10 20a1 1 0 0 0 .553.895l2 1A1 1 0 0 0 14 21v-7a2 2 0 0 1 .517-1.341L21.74 4.67A1 1 0 0 0 21 3H3a1 1 0 0 0-.742 1.67l7.225 7.989A2 2 0 0 1 10 14z")],
            Self::FilterX => &[
                Path("M12.531 3H3a1 1 0 0 0-.742 1.67l7.225 7.989A2 2 0 0 1 10 14v6a1 1 0 0 0 .553.895l2 1A1 1 0 0 0 14 21v-7a2 2 0 0 1 .517-1.341l.427-.473"),
                Path("m16.5 3.5 5 5"),
                Path("m21.5 3.5-5 5"),
            ],
            Self::Info => &[Circle("10"), Path("M12 16v-4"), Path("M12 8h.01")],
            Self::Sun => &[
                Circle("4"),
                Path("M12 2v2"),
                Path("M12 20v2"),
                Path("m4.93 4.93 1.41 1.41"),
                Path("m17.66 17.66 1.41 1.41"),
                Path("M2 12h2"),
                Path("M20 12h2"),
                Path("m6.34 17.66-1.41 1.41"),
                Path("m19.07 4.93-1.41 1.41"),
            ],
            Self::Moon => &[Path("M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z")],
            Self::Monitor => &[
                Path("M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"),
                Path("M8 21h8"),
                Path("M12 17v4"),
            ],
            Self::KeyRound => &[
                Path("M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"),
                Path("M17 7.5a.5.5 0 1 1-1 0 .5.5 0 0 1 1 0z"),
            ],
            Self::Plus => &[Path("M5 12h14"), Path("M12 5v14")],
            Self::Flame => &[Path("M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z")],
            Self::Pencil => &[
                Path("M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"),
                Path("m15 5 4 4"),
            ],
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
            Self::Compass => &[
                Circle("10"),
                Path("m16.24 7.76-1.804 5.411a2 2 0 0 1-1.265 1.265L7.76 16.24l1.804-5.411a2 2 0 0 1 1.265-1.265z"),
            ],
            Self::Package => &[
                Path("M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"),
                Path("M12 22V12"),
                Path("M3.29 7 12 12l8.71-5"),
                Path("m7.5 4.27 9 5.15"),
            ],
        }
    }
}
