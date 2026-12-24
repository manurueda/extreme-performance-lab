//! The tables, and how an old database becomes a new one.

use crate::Error;
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};
use std::path::Path;
use std::time::{Duration, Instant};

/// Each one makes the next version from the one before. What is here never changes: whoever needs another table adds a
/// step at the end.
const STEPS: [&str; 1] = ["
    CREATE TABLE runs (
        run_id     TEXT PRIMARY KEY NOT NULL,
        dataset    TEXT NOT NULL,
        experiment TEXT,
        arm        TEXT NOT NULL,
        task       TEXT,
        block      INTEGER NOT NULL,
        place      INTEGER NOT NULL,
        started_us INTEGER NOT NULL,
        outcome    TEXT NOT NULL,
        valid      INTEGER NOT NULL,
        claude     TEXT,
        record     TEXT NOT NULL,
        raw        TEXT NOT NULL,
        broken     INTEGER NOT NULL,
        notes      TEXT NOT NULL,
        marks      TEXT NOT NULL
    ) STRICT;
    CREATE INDEX runs_by_experiment ON runs (dataset, experiment, arm, task);
    CREATE INDEX runs_by_time ON runs (dataset, started_us);

    CREATE TABLE metrics (
        run_id TEXT NOT NULL REFERENCES runs ON DELETE CASCADE,
        name   TEXT NOT NULL,
        state  TEXT NOT NULL CHECK (state IN ('known', 'estimated', 'unknown')),
        value  REAL CHECK ((value IS NULL) = (state = 'unknown')),
        words  TEXT CHECK ((words IS NULL) = (state = 'known')),
        PRIMARY KEY (run_id, name)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX metrics_by_name ON metrics (name);

    CREATE TABLE events (
        run_id     TEXT NOT NULL REFERENCES runs ON DELETE CASCADE,
        n          INTEGER NOT NULL,
        mono_ns    INTEGER NOT NULL,
        source     TEXT NOT NULL,
        kind       TEXT NOT NULL,
        session_id TEXT,
        agent_id   TEXT,
        line       TEXT NOT NULL,
        PRIMARY KEY (run_id, n)
    ) STRICT, WITHOUT ROWID;

    CREATE TABLE measures (
        run_id TEXT NOT NULL REFERENCES runs ON DELETE CASCADE,
        n      INTEGER NOT NULL,
        probe  TEXT NOT NULL,
        line   TEXT NOT NULL,
        PRIMARY KEY (run_id, n)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX measures_by_probe ON measures (probe);

    CREATE TABLE experiments (
        id    TEXT PRIMARY KEY NOT NULL,
        file  TEXT NOT NULL,
        body  TEXT NOT NULL
    ) STRICT;
"];

/// How long we wait for somebody who is writing. Importing the events of a whole day takes seconds.
const PATIENCE: Duration = Duration::from_secs(60);

/// Opens the database and brings it to the last version.
pub fn open(path: &Path) -> Result<Connection, Error> {
    let said = |source| Error::Database { path: path.to_owned(), source };
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let mut db = Connection::open_with_flags(path, flags).map_err(said)?;
    db.busy_timeout(PATIENCE).map_err(said)?;
    write_ahead(&db).map_err(said)?;
    // The files are the truth, so the last import may be lost if the power goes. It never breaks the database.
    db.pragma_update(None, "synchronous", "NORMAL").map_err(said)?;
    db.pragma_update(None, "foreign_keys", true).map_err(said)?;

    let known = STEPS.len() as i64;
    let version = |db: &Connection| db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0));
    if version(&db).map_err(said)? < known {
        // Only one does it, and the others find it done.
        let change = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(said)?;
        let from = usize::try_from(version(&change).map_err(said)?).unwrap_or(0);
        for step in STEPS.iter().skip(from) {
            change.execute_batch(step).map_err(said)?;
        }
        if from < STEPS.len() {
            change.pragma_update(None, "user_version", known).map_err(said)?;
        }
        change.commit().map_err(said)?;
    }
    match version(&db).map_err(said)? {
        found if found > known => Err(Error::Newer { path: path.to_owned(), found, known }),
        _ => Ok(db),
    }
}

/// Readers and a writer at the same time. SQLite does not wait by itself when several change this at once.
fn write_ahead(db: &Connection) -> rusqlite::Result<()> {
    let start = Instant::now();
    loop {
        match db.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0)) {
            Err(problem)
                if start.elapsed() < PATIENCE
                    && matches!(
                        problem.sqlite_error_code(),
                        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
                    ) =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            other => return other.map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_of_tomorrow_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let path = std::fs::canonicalize(folder.path()).unwrap().join("lab.db");
        std::fs::write(&path, "").unwrap();
        open(&path).unwrap().pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(open(&path), Err(Error::Newer { found: 99, .. })));
    }

    #[test]
    fn many_can_make_it_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = std::fs::canonicalize(folder.path()).unwrap().join("lab.db");
        std::fs::write(&path, "").unwrap();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let db = open(&path).unwrap();
                    let mode: String = db.pragma_query_value(None, "journal_mode", |row| row.get(0)).unwrap();
                    assert_eq!(mode, "wal");
                });
            }
        });
    }
}
