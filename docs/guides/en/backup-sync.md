# Backup & Sync

> Export and restore project backups and understand the boundaries of git team sync.

## Backup, restore and team sync

### 16.1 Backup and restore

- Settings → Data & Backup exports the current project JSON (endpoints / environments / Mock / examples / test cases + global settings snapshot and global variables / params) through a directory picker.
- Restoring creates a **brand-new project** with all IDs remapped and never overwrites existing data; global settings are merged only for missing keys.
- The data directory also contains `snapshots/` (pre-upgrade snapshots, 5 kept), `logs/` and `exports/`; the data directory can be changed in Settings (restart required; `MIYO_DATA_DIR` takes precedence).

### 16.2 Team sync

- **Git remotes** are implemented: configure a git repository for a team, then push / pull project snapshots; credentials are redacted before push, and pulls show a diff and archive a local backup (`sync/backups/`).
- **S3 and database remotes are still planned** and have no usable entry in the UI; they are not presented as available.
- Sync is an explicit snapshot action; local SQLite remains the single source of truth.

---

## Related guides and next steps

[Troubleshooting](../../en/TROUBLESHOOTING.md) · [Plugin Management](plugin-management.md)
