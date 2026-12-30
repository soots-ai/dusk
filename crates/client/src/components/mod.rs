//! The component library. The contract every component follows is in `docs/components.md`.

// No screen uses these yet: only the gallery and the tests build them.
#[cfg(any(feature = "gallery", test))]
pub mod badge;
#[cfg(any(feature = "gallery", test))]
pub mod banner;
#[cfg(any(feature = "gallery", test))]
pub mod button;
#[cfg(any(feature = "gallery", test))]
pub mod card;
pub mod nav_link;
#[cfg(any(feature = "gallery", test))]
pub mod table;
#[cfg(any(feature = "gallery", test))]
pub mod text_field;
#[cfg(any(feature = "gallery", test))]
pub mod toast;
