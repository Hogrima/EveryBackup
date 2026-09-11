import type { DatabaseSync } from 'node:sqlite'
import {
  defaultSettings,
  taskSchema,
  runSchema,
  settingsSchema,
  type AppState,
  type BackupRun,
  type BackupTask,
  type Settings
} from '../shared/schema'
import type { RestoreRunsPage, RestoreRunSummary } from '../shared/api'
import type { RestoreRunsQuery } from '../shared/schema'
import { openDatabase, closeDatabase } from './database'
import { migrateJsonStateToSqlite } from './migration'

export class StateRepository {
  private db!: DatabaseSync
  private writes: Promise<void> = Promise.resolve()

  constructor(private readonly directory: string) {}

  async init(): Promise<void> {
    this.db = openDatabase(this.directory)
    migrateJsonStateToSqlite(this.directory, this.db)

    // Ensure global settings exist
    const settingRow = this.db.prepare("SELECT json FROM settings WHERE key = 'global'").get() as
      | { json: string }
      | undefined
    if (!settingRow) {
      this.db
        .prepare("INSERT INTO settings (key, json) VALUES ('global', ?)")
        .run(JSON.stringify(defaultSettings))
    }

    // Reconcile interrupted runs on startup
    const interruptedNow = new Date().toISOString()
    const runningRows = this.db
      .prepare("SELECT id, json FROM runs WHERE status = 'running'")
      .all() as { id: string; json: string }[]

    if (runningRows.length > 0) {
      const updateStmt = this.db.prepare(
        "UPDATE runs SET status = 'interrupted', finished_at = ?, json = ? WHERE id = ?"
      )
      this.db.exec('BEGIN TRANSACTION;')
      try {
        for (const row of runningRows) {
          const run = runSchema.parse(JSON.parse(row.json))
          run.status = 'interrupted'
          run.finishedAt = interruptedNow
          run.message = '이전 실행이 중단되었습니다. 임시 세트는 성공 기준점에 포함되지 않습니다.'
          updateStmt.run(interruptedNow, JSON.stringify(run), row.id)
        }
        this.db.exec('COMMIT;')
      } catch (err) {
        this.db.exec('ROLLBACK;')
        throw err
      }
    }
  }

  get snapshot(): AppState {
    const taskRows = this.db
      .prepare('SELECT json FROM tasks ORDER BY group_name ASC, name ASC')
      .all() as { json: string }[]
    const tasks: BackupTask[] = taskRows.map((r) => taskSchema.parse(JSON.parse(r.json)))

    const runRows = this.db.prepare('SELECT json FROM runs ORDER BY started_at ASC').all() as {
      json: string
    }[]
    const runs: BackupRun[] = runRows.map((r) => runSchema.parse(JSON.parse(r.json)))

    const nextRows = this.db.prepare('SELECT task_id, next_run_at FROM next_runs').all() as {
      task_id: string
      next_run_at: string | null
    }[]
    const nextRuns: Record<string, string | null> = {}
    for (const r of nextRows) {
      nextRuns[r.task_id] = r.next_run_at
    }

    const settingRow = this.db.prepare("SELECT json FROM settings WHERE key = 'global'").get() as
      | { json: string }
      | undefined
    const settings: Settings = settingRow
      ? settingsSchema.parse(JSON.parse(settingRow.json))
      : { ...defaultSettings }

    return {
      version: 1,
      tasks,
      runs,
      nextRuns,
      settings
    }
  }

  update(mutate: (state: AppState) => void): Promise<void> {
    const operation = this.writes.then(async () => {
      const current = this.snapshot
      mutate(current)

      this.db.exec('BEGIN TRANSACTION;')
      try {
        // Upsert tasks
        const existingTaskIds = new Set(
          (this.db.prepare('SELECT id FROM tasks').all() as { id: string }[]).map((r) => r.id)
        )
        const currentTaskIds = new Set(current.tasks.map((t) => t.id))

        const deleteTask = this.db.prepare('DELETE FROM tasks WHERE id = ?')
        for (const oldId of existingTaskIds) {
          if (!currentTaskIds.has(oldId)) {
            deleteTask.run(oldId)
          }
        }

        const upsertTask = this.db.prepare(`
          INSERT INTO tasks (id, name, enabled, group_name, backup_type, json, updated_at)
          VALUES (?, ?, ?, ?, ?, ?, ?)
          ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            enabled = excluded.enabled,
            group_name = excluded.group_name,
            backup_type = excluded.backup_type,
            json = excluded.json,
            updated_at = excluded.updated_at
        `)
        for (const task of current.tasks) {
          taskSchema.parse(task)
          upsertTask.run(
            task.id,
            task.name,
            task.enabled ? 1 : 0,
            task.group,
            task.type,
            JSON.stringify(task),
            task.updatedAt
          )
        }

        // Upsert runs
        const upsertRun = this.db.prepare(`
          INSERT INTO runs (id, task_id, status, started_at, finished_at, json)
          VALUES (?, ?, ?, ?, ?, ?)
          ON CONFLICT(id) DO UPDATE SET
            status = excluded.status,
            finished_at = excluded.finished_at,
            json = excluded.json
        `)
        for (const run of current.runs) {
          runSchema.parse(run)
          upsertRun.run(
            run.id,
            run.taskId,
            run.status,
            run.startedAt,
            run.finishedAt ?? null,
            JSON.stringify(run)
          )
        }

        // Sync next_runs
        const deleteNextRuns = this.db.prepare('DELETE FROM next_runs')
        deleteNextRuns.run()
        const insertNextRun = this.db.prepare(
          'INSERT INTO next_runs (task_id, next_run_at) VALUES (?, ?)'
        )
        for (const [taskId, nextAt] of Object.entries(current.nextRuns)) {
          if (currentTaskIds.has(taskId)) {
            insertNextRun.run(taskId, nextAt)
          }
        }

        // Save settings
        const saveSetting = this.db.prepare(
          'INSERT OR REPLACE INTO settings (key, json) VALUES (?, ?)'
        )
        saveSetting.run('global', JSON.stringify(current.settings))

        this.db.exec('COMMIT;')
      } catch (err) {
        this.db.exec('ROLLBACK;')
        throw err
      }
    })

    this.writes = operation.catch(() => {})
    return operation
  }

  lookupFileHash(filePath: string, size: number, mtimeMs: number): string | null {
    const row = this.db
      .prepare('SELECT sha256 FROM file_cache WHERE path = ? AND size = ? AND mtime_ms = ?')
      .get(filePath, size, mtimeMs) as { sha256: string } | undefined
    return row?.sha256 ?? null
  }

  saveFileHash(filePath: string, size: number, mtimeMs: number, sha256: string): void {
    this.db
      .prepare(
        `INSERT INTO file_cache (path, size, mtime_ms, sha256, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(path) DO UPDATE SET
           size = excluded.size,
           mtime_ms = excluded.mtime_ms,
           sha256 = excluded.sha256,
           updated_at = excluded.updated_at`
      )
      .run(filePath, size, mtimeMs, sha256, new Date().toISOString())
  }

  listRestoreRuns(query: RestoreRunsQuery): RestoreRunsPage {
    const clauses = [
      "status = 'succeeded'",
      "json_extract(json, '$.effectiveType') <> 'dummy'",
      "json_extract(json, '$.manifestPath') IS NOT NULL",
      "json_extract(json, '$.manifestPath') <> ''"
    ]
    const params: (string | number)[] = []

    if (query.from) {
      clauses.push('started_at >= ?')
      params.push(query.from)
    }
    if (query.to) {
      clauses.push('started_at <= ?')
      params.push(query.to)
    }
    if (query.query) {
      const search = query.query.toLowerCase()
      clauses.push(`
        (instr(lower(COALESCE(json_extract(json, '$.taskName'), '')), ?) > 0
         OR instr(lower(COALESCE(json_extract(json, '$.effectiveType'), '')), ?) > 0
         OR instr(lower(started_at), ?) > 0)
      `)
      params.push(search, search, search)
    }

    const where = clauses.join(' AND ')
    const countRow = this.db
      .prepare(`SELECT COUNT(*) AS total FROM runs WHERE ${where}`)
      .get(...params) as { total: number }
    const offset = (query.page - 1) * query.pageSize
    const rows = this.db
      .prepare(
        `SELECT json FROM runs
         WHERE ${where}
         ORDER BY started_at DESC, id DESC
         LIMIT ? OFFSET ?`
      )
      .all(...params, query.pageSize, offset) as { json: string }[]

    const items: RestoreRunSummary[] = []
    for (const row of rows) {
      const run = runSchema.parse(JSON.parse(row.json))
      if (run.effectiveType === 'dummy' || !run.manifestPath || run.status !== 'succeeded') {
        continue
      }
      items.push({
        id: run.id,
        taskName: run.taskName,
        effectiveType: run.effectiveType,
        startedAt: run.startedAt,
        files: run.files,
        bytes: run.bytes,
        manifestPath: run.manifestPath
      })
    }

    return {
      items,
      total: Number(countRow.total),
      page: query.page,
      pageSize: query.pageSize
    }
  }

  close(): void {
    closeDatabase(this.directory)
  }
}
