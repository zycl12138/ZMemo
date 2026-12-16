use std::sync::Mutex;

use crate::db::{DrawerStateDto, NoteRepository};
use crate::sync::{NoopSyncProvider, SyncProvider};

pub struct AppState {
    pub repo: NoteRepository,
    pub sync_provider: Box<dyn SyncProvider>,
    pub drawer_state: Mutex<DrawerStateDto>,
}

impl AppState {
    pub fn new(repo: NoteRepository, initial_dock_side: String) -> Self {
        let dock_side = if initial_dock_side == "left" {
            "left".to_string()
        } else {
            "right".to_string()
        };

        Self {
            repo,
            sync_provider: Box::new(NoopSyncProvider),
            drawer_state: Mutex::new(DrawerStateDto {
                collapsed: false,
                pinned: false,
                docked: true,
                dock_side,
                sleeping: false,
            }),
        }
    }
}
