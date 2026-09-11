import { DatabaseSync } from 'node:sqlite'
import path from 'node:path'
import { mkdirSync } from 'node:fs'

export interface DatabaseOptions {
  directory: string
  filename?: string
}

const openDatabases = new Map<string, DatabaseSync>()

export function openDatabase(directory: string, filename = 'everybackup.db'): DatabaseSync {
  const normalized = path.resolve(directory)
  const existing = openDatabases.get(normalized)
  if (existing) {
    return existing
  }

  mkdirSync(directory, { recursive: true })
  const dbPath = path.join(directory, filename)
  const db = new DatabaseSync(dbPath)

  db.exec('PRAGMA journal_mode = WAL;')
  db.exec('PRAGMA synchronous = FULL;')
  db.exec('PRAGMA foreign_keys = ON;')

  initializeSchema(db)
  openDatabases.set(normalized, db)
  return db
}

export function closeDatabase(directory: string): void {
  const normalized = path.resolve(directory)
  for (const [dir, db] of openDatabases.entries()) {
    if (dir === normalized || dir.startsWith(normalized + path.sep)) {
      try {
        db.close()
      } catch {}
      openDatabases.delete(dir)
    }
  }
}

export function closeAllDatabases(): void {
  for (const db of openDatabases.values()) {
    try {
      db.close()
    } catch {}
  }
  openDatabases.clear()
}

export function initializeSchema(db: DatabaseSync): void {
  db.exec(`
    CREATE TABLE IF NOT EXISTS schema_migrations (
      version INTEGER PRIMARY KEY,
      applied_at TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS tasks (
      id TEXT PRIMARY KEY,
      name TEXT NOT NULL,
      enabled INTEGER NOT NULL,
      group_name TEXT NOT NULL,
      backup_type TEXT NOT NULL,
      json TEXT NOT NULL,
      updated_at TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS runs (
      id TEXT PRIMARY KEY,
      task_id TEXT NOT NULL,
      status TEXT NOT NULL,
      started_at TEXT NOT NULL,
      finished_at TEXT,
      json TEXT NOT NULL,
      FOREIGN KEY (task_id) REFERENCES tasks(id) ON DELETE CASCADE
    );

    CREATE INDEX IF NOT EXISTS idx_runs_task_started ON runs(task_id, started_at);
    CREATE INDEX IF NOT EXISTS idx_runs_status ON runs(status);

    CREATE TABLE IF NOT EXISTS next_runs (
      task_id TEXT PRIMARY KEY,
      next_run_at TEXT,
      FOREIGN KEY (task_id) REFERENCES tasks(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS settings (
      key TEXT PRIMARY KEY,
      json TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS file_cache (
      path TEXT PRIMARY KEY,
      size INTEGER NOT NULL,
      mtime_ms REAL NOT NULL,
      sha256 TEXT NOT NULL,
      updated_at TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS retention_pins (
      run_id TEXT PRIMARY KEY,
      reason TEXT,
      pinned_at TEXT NOT NULL
    );
  `)

  const migration = db.prepare('SELECT version FROM schema_migrations WHERE version = 1').get()
  if (!migration) {
    db.prepare('INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?)').run(
      new Date().toISOString()
    )
  }
  // History belongs to the backup set, not to the editable task definition.
  // Rebuild v1's cascading FK without discarding historical runs.
  if (!db.prepare('SELECT version FROM schema_migrations WHERE version = 2').get()) {
    db.exec('BEGIN IMMEDIATE;')
    try {
      db.exec(`
        CREATE TABLE runs_v2 (
          id TEXT PRIMARY KEY, task_id TEXT NOT NULL, status TEXT NOT NULL,
          started_at TEXT NOT NULL, finished_at TEXT, json TEXT NOT NULL
        );
        INSERT INTO runs_v2 SELECT id, task_id, status, started_at, finished_at, json FROM runs;
        DROP TABLE runs;
        ALTER TABLE runs_v2 RENAME TO runs;
        CREATE INDEX idx_runs_task_started ON runs(task_id, started_at);
        CREATE INDEX idx_runs_status ON runs(status);
      `)
      db.prepare('INSERT INTO schema_migrations (version, applied_at) VALUES (2, ?)').run(
        new Date().toISOString()
      )
      db.exec('COMMIT;')
    } catch (error) {
      db.exec('ROLLBACK;')
      throw error
    }
  }
}
