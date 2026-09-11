import { existsSync, readFileSync, copyFileSync } from 'node:fs'
import path from 'node:path'
import type { DatabaseSync } from 'node:sqlite'
import { stateSchema, type AppState } from '../shared/schema'

export interface MigrationResult {
  migrated: boolean
  taskCount: number
  runCount: number
  backupPath?: string
}

export function migrateJsonStateToSqlite(directory: string, db: DatabaseSync): MigrationResult {
  const jsonPath = path.join(directory, 'state.json')
  if (!existsSync(jsonPath)) {
    return { migrated: false, taskCount: 0, runCount: 0 }
  }

  // Once SQLite owns the profile, an old/changed legacy file must never reset it.
  const taskCount = Number((db.prepare('SELECT COUNT(*) AS n FROM tasks').get() as { n: number }).n)
  const runCount = Number((db.prepare('SELECT COUNT(*) AS n FROM runs').get() as { n: number }).n)
  if (
    taskCount ||
    runCount ||
    db.prepare("SELECT key FROM settings WHERE key IN ('global', 'legacy_json_imported')").get()
  )
    return { migrated: false, taskCount, runCount }

  let state: AppState
  try {
    const raw = readFileSync(jsonPath, 'utf8')
    state = stateSchema.parse(JSON.parse(raw))
  } catch (error) {
    throw new Error(
      '설정 파일이 손상되었거나 지원하지 않는 버전입니다. 원본 파일을 보존하고 복구하세요.',
      { cause: error }
    )
  }

  const backupPath = path.join(directory, 'state.json.bak')
  if (!existsSync(backupPath)) copyFileSync(jsonPath, backupPath)

  const insertTask = db.prepare(`
    INSERT INTO tasks (id, name, enabled, group_name, backup_type, json, updated_at)
    VALUES (?, ?, ?, ?, ?, ?, ?)
  `)

  const insertRun = db.prepare(`
    INSERT INTO runs (id, task_id, status, started_at, finished_at, json)
    VALUES (?, ?, ?, ?, ?, ?)
  `)

  const insertNextRun = db.prepare(`
    INSERT OR REPLACE INTO next_runs (task_id, next_run_at)
    VALUES (?, ?)
  `)

  const insertSetting = db.prepare(`
    INSERT OR REPLACE INTO settings (key, json)
    VALUES (?, ?)
  `)

  db.exec('BEGIN TRANSACTION;')
  try {
    for (const task of state.tasks) {
      insertTask.run(
        task.id,
        task.name,
        task.enabled ? 1 : 0,
        task.group,
        task.type,
        JSON.stringify(task),
        task.updatedAt
      )
    }

    for (const run of state.runs) {
      insertRun.run(
        run.id,
        run.taskId,
        run.status,
        run.startedAt,
        run.finishedAt ?? null,
        JSON.stringify(run)
      )
    }

    for (const [taskId, nextAt] of Object.entries(state.nextRuns)) {
      if (state.tasks.some((task) => task.id === taskId)) insertNextRun.run(taskId, nextAt)
    }

    insertSetting.run('global', JSON.stringify(state.settings))
    insertSetting.run('legacy_json_imported', JSON.stringify(new Date().toISOString()))

    db.exec('COMMIT;')
  } catch (err) {
    db.exec('ROLLBACK;')
    throw err
  }

  return {
    migrated: true,
    taskCount: state.tasks.length,
    runCount: state.runs.length,
    backupPath
  }
}
