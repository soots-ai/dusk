//! Passkeys: the signed in person's number of them, at `/api/passkeys`.

use std::sync::Arc;

use super::{Area, Server};
use crate::{passkeys, refusal::Guard};

pub const AREA: Area = Area {
    routes: |server: &Server| passkeys::router(Guard::shipped(Arc::clone(&server.sign_in))),
    ..Area::EMPTY
};
