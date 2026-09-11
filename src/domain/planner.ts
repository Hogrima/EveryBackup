import { createHash } from 'node:crypto'
import type { BackupTask, BackupType, FileEntry, Manifest } from '../shared/schema'

export interface BackupPlan {
  type: BackupType
  copy: FileEntry[]
  deleted: string[]
  baseline: Manifest | undefined
}

export function taskFingerprint(task: BackupTask): string {
  return createHash('sha256')
    .update(
      JSON.stringify({
        sources: task.sources,
        destination: task.destination,
        excludes: task.excludes,
        recursive: task.recursive,
        compression: task.compression,
        ...(task.filters?.length ? { filters: task.filters } : {})
      })
    )
    .digest('hex')
}

export function planBackup(
  task: BackupTask,
  current: FileEntry[],
  previous?: Manifest,
  full?: Manifest,
  forceFull = false,
  runsSinceFull = 0
): BackupPlan {
  if (task.type === 'dummy')
    return { type: 'dummy' as const, copy: [], deleted: [], baseline: undefined }
  const fingerprint = taskFingerprint(task)
  const compatible = previous?.fingerprint === fingerprint && full?.fingerprint === fingerprint
  const periodic = task.fullEvery > 0 && runsSinceFull >= task.fullEvery - 1
  const type = forceFull || task.type === 'full' || !compatible || periodic ? 'full' : task.type
  const baseline = type === 'full' ? undefined : type === 'differential' ? full : previous
  const old = new Map(baseline?.files.map((file) => [file.key, file]))
  const keys = new Set(current.map((file) => file.key))
  return {
    type,
    copy: current.filter(
      (file) =>
        old.get(file.key)?.sha256 !== file.sha256 || old.get(file.key)?.mtimeMs !== file.mtimeMs
    ),
    deleted: [...old.keys()].filter((key) => !keys.has(key)),
    baseline
  }
}
