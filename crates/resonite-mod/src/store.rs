use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, params};

use crate::error::{Error, Result};
use crate::models::Mod;

/// Machine-level persistence for installed mods.
///
/// This is deliberately independent from Resonitex's per-account chat SQLite
/// database: mod files belong to one computer, not to a Resonite account.
pub struct ModStore {
    conn: Mutex<Connection>,
}

fn configure_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA cache_size = -512;
         PRAGMA mmap_size = 0;",
    )?;
    Ok(())
}

impl ModStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        configure_connection(&conn)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn init_schema(&self) -> Result<()> {
        self.lock().execute_batch(
            "CREATE TABLE IF NOT EXISTS installed_mods (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                installed_version TEXT NOT NULL,
                data TEXT NOT NULL
            );",
        )?;
        Ok(())
    }

    /// Load every stored installed mod, including mods whose manifest entry
    /// later disappeared.
    pub fn load_all(&self) -> Result<HashMap<String, Mod>> {
        let conn = self.lock();
        let mut statement = conn.prepare("SELECT data FROM installed_mods")?;
        let rows = statement.query_map([], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;
        let mut mods = HashMap::new();
        for row in rows {
            let data = row?;
            let rmod: Mod = serde_json::from_str(&data)?;
            mods.insert(rmod.id.clone(), rmod);
        }
        Ok(mods)
    }

    pub fn load_installed(&self) -> Result<HashMap<String, Mod>> {
        let mut mods = self.load_all()?;
        mods.retain(|_, rmod| rmod.installed_version.is_some());
        Ok(mods)
    }

    pub fn get(&self, id: &str) -> Result<Option<Mod>> {
        let conn = self.lock();
        let mut statement = conn.prepare("SELECT data FROM installed_mods WHERE id = ?1")?;
        let mut rows = statement.query(params![id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let data: String = row.get(0)?;
        Ok(Some(serde_json::from_str(&data)?))
    }

    /// Store an installed mod. Callers must set `installed_version`.
    pub fn save(&self, rmod: &Mod) -> Result<()> {
        let conn = self.lock();
        upsert_mod(&conn, rmod)
    }

    /// Apply a batch of upserts and deletes in one transaction.
    pub fn apply_changes(&self, upserts: &[Mod], deletes: &[String]) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        for rmod in upserts {
            upsert_mod(&tx, rmod)?;
        }
        for id in deletes {
            tx.execute("DELETE FROM installed_mods WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.lock()
            .execute("DELETE FROM installed_mods WHERE id = ?1", params![id])?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn total_changes(&self) -> u64 {
        self.lock().total_changes()
    }
}

fn upsert_mod(conn: &Connection, rmod: &Mod) -> Result<()> {
    let Some(installed_version) = rmod.installed_version.as_ref() else {
        return Err(Error::NotInstalled(rmod.id.clone()));
    };
    let data = serde_json::to_string(rmod)?;
    conn.execute(
        "INSERT INTO installed_mods (id, name, installed_version, data)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           installed_version = excluded.installed_version,
           data = excluded.data",
        params![rmod.id, rmod.name, installed_version.to_string(), data],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ModVersion;
    use semver::Version;

    fn installed_mod() -> Mod {
        let semver = Version::parse("1.0.0").unwrap();
        let version = ModVersion {
            semver: semver.clone(),
            ..Default::default()
        };
        let mut rmod = Mod {
            id: "com.example.mod".into(),
            name: "Example".into(),
            installed_version: Some(semver.clone()),
            ..Default::default()
        };
        rmod.versions.insert(semver, version);
        rmod
    }

    #[test]
    fn open_sets_bounded_sqlite_pragmas() {
        let root = std::env::temp_dir().join(format!(
            "resonite-mod-pragma-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("mods.sqlite");
        let store = ModStore::open(&path).unwrap();
        {
            let conn = store.lock();
            let cache_size: i64 = conn
                .query_row("PRAGMA cache_size", [], |row| row.get(0))
                .unwrap();
            let mmap_size: i64 = conn
                .query_row("PRAGMA mmap_size", [], |row| row.get(0))
                .unwrap();
            assert_eq!(cache_size, -512);
            assert_eq!(mmap_size, 0);
        }
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn stores_and_removes_installed_mods() {
        let store = ModStore::open_in_memory().unwrap();
        let rmod = installed_mod();
        store.save(&rmod).unwrap();
        assert_eq!(store.load_all().unwrap().len(), 1);
        let loaded = store.get(&rmod.id).unwrap().unwrap();
        assert_eq!(loaded.installed_version.unwrap().to_string(), "1.0.0");
        store.remove(&rmod.id).unwrap();
        assert!(store.load_all().unwrap().is_empty());
    }

    #[test]
    fn refuses_to_store_a_mod_without_installed_version() {
        let store = ModStore::open_in_memory().unwrap();
        let rmod = Mod {
            id: "x".into(),
            name: "X".into(),
            ..Default::default()
        };
        assert!(store.save(&rmod).is_err());
    }

    #[test]
    fn apply_changes_commits_upserts_and_deletes_together() {
        let store = ModStore::open_in_memory().unwrap();
        let removed = installed_mod();
        store.save(&removed).unwrap();
        let mut upserted = installed_mod();
        upserted.id = "com.example.second".into();
        upserted.name = "Second".into();
        store
            .apply_changes(&[upserted.clone()], &[removed.id.clone()])
            .unwrap();
        assert!(store.get(&removed.id).unwrap().is_none());
        let loaded = store.get(&upserted.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Second");
    }

    #[test]
    fn apply_changes_rolls_back_when_an_item_is_invalid() {
        let store = ModStore::open_in_memory().unwrap();
        let existing = installed_mod();
        store.save(&existing).unwrap();
        let mut valid = installed_mod();
        valid.name = "Changed".into();
        let invalid = Mod {
            id: "com.example.invalid".into(),
            name: "Invalid".into(),
            ..Default::default()
        };
        let error = store.apply_changes(&[valid, invalid], &[existing.id.clone()]);
        assert!(error.is_err());
        let loaded = store.get(&existing.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Example");
    }
}
