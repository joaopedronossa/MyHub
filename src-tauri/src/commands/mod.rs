pub mod backup;
pub mod calendar;
pub mod focus;
pub mod games;
pub mod media;
pub mod notes;
pub mod notifications;
pub mod quick_capture;
pub mod spotify;
pub mod system;
pub mod tasks;
pub mod turso;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Entity {
    Tasks,
    Notes,
    Focus,
    Calendar,
    Media,
    Games,
    Spotify,
}

#[derive(Clone, Serialize)]
struct DataChanged {
    entity: Entity,
}

pub(crate) fn changed(app: &AppHandle, entity: Entity) {
    // A gravação já terminou. Não induzir a uma segunda tentativa se apenas o aviso falhar.
    if let Err(error) = app.emit("myhub://data-changed", DataChanged { entity }) {
        tracing::warn!(%error, "Não foi possível avisar sobre a atualização");
    }
}

pub(crate) fn changed_all(app: &AppHandle) {
    for entity in [
        Entity::Tasks,
        Entity::Notes,
        Entity::Calendar,
        Entity::Focus,
        Entity::Media,
        Entity::Games,
        Entity::Spotify,
    ] {
        changed(app, entity);
    }
}
