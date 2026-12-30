//! The component library. The contract every component follows is in `docs/components.md`.

// No screen uses a button yet: only the gallery and the tests build it.
#[cfg(any(feature = "gallery", test))]
pub mod button;
pub mod nav_link;
