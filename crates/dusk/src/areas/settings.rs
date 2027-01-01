//! Settings: what a section holds, under `/api/settings`.

use std::sync::Arc;

use super::{Area, Server};
use crate::{refusal::Guard, settings};

pub const AREA: Area = Area {
    routes: |server: &Server| settings::router(Guard::shipped(Arc::clone(&server.sign_in))),
    ..Area::EMPTY
};
