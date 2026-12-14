use crate::db::{NoteRepository, SyncStatusDto};

/// Future-ready cloud/LAN sync abstraction.
/// Default local-first implementation is `NoopSyncProvider`.
pub trait SyncProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn is_enabled(&self) -> bool;
    fn status(&self, repo: &NoteRepository) -> Result<SyncStatusDto, String>;
}

#[derive(Debug, Default)]
pub struct NoopSyncProvider;

impl SyncProvider for NoopSyncProvider {
    fn name(&self) -> &'static str {
        "noop"
    }

    fn is_enabled(&self) -> bool {
        false
    }

    fn status(&self, repo: &NoteRepository) -> Result<SyncStatusDto, String> {
        let device_id = repo.get_device_id()?;
        let pending_count = repo.count_pending_sync()?;
        let last_sync_cursor = repo.get_last_sync_cursor()?;
        let provider = repo
            .get_sync_provider_name()
            .unwrap_or_else(|_| self.name().to_string());

        Ok(SyncStatusDto {
            enabled: self.is_enabled(),
            provider,
            device_id,
            pending_count,
            last_sync_cursor,
        })
    }
}
