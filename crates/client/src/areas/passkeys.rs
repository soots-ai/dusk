//! Passkeys: their texts. The overview and the account show what is in `crate::passkeys`.

use super::Area;

pub const AREA: Area = Area {
    texts: [
        include_str!("../../locales/passkeys/en.json"),
        include_str!("../../locales/passkeys/nl.json"),
    ],
    ..Area::EMPTY
};
