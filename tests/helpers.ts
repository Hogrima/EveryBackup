import { randomUUID } from 'node:crypto'
import path from 'node:path'
import assert from 'node:assert/strict'
import { mkdir, mkdtemp, rm } from 'node:fs/promises'
import type { BackupRun, BackupTask, FileEntry, Manifest } from '../src/shared/schema'
import { taskFingerprint } from '../src/domain/planner'
import { isWithin } from '../src/engine/filesystem'
import { closeDatabase } from '../src/storage/database'

export function task(patch: Partial<BackupTask> = {}): BackupTask {
  const now = new Date().toISOString()
  return {
    id: randomUUID(),
    name: '테스트 백업',
    enabled: true,
    group: '',
    type: 'incremental',
    sources: [],
    destination: '',
    recursive: true,
    excludes: [],
    compression: { format: 'none', level: 1 },
    schedule: { kind: 'manual' },
    fullEvery: 0,
    dummyMessage: '예약 이벤트',
    createdAt: now,
    updatedAt: now,
    ...patch
  }
}

export function file(key: string, value: string): FileEntry {
  return {
    key,
    source: `C:\\source\\${key}`,
    relativePath: key,
    size: value.length,
    mtimeMs: 1,
    sha256: value.repeat(64).slice(0, 64)
  }
}

export function manifest(
  owner: BackupTask,
  files: FileEntry[],
  type: Manifest['type'] = 'full'
): Manifest {
  const id = randomUUID()
  return {
    version: 1,
    runId: id,
    taskId: owner.id,
    type,
    fingerprint: taskFingerprint(owner),
    createdAt: new Date().toISOString(),
    baseFullId: id,
    parentId: null,
    files,
    copied: files.map((item) => item.key),
    deleted: [],
    format: 'none'
  }
}

export function run(owner: BackupTask): BackupRun {
  return {
    id: randomUUID(),
    taskId: owner.id,
    taskName: owner.name,
    requestedType: owner.type,
    effectiveType: owner.type,
    status: 'running',
    startedAt: new Date().toISOString(),
    files: 0,
    bytes: 0,
    message: ''
  }
}

export async function fixture() {
  const sandbox = path.resolve('.test-data')
  await mkdir(sandbox, { recursive: true })
  const root = await mkdtemp(path.join(sandbox, 'backup-'))
  const source = path.join(root, 'source')
  const destination = path.join(root, 'destination')
  await mkdir(source, { recursive: true })
  await mkdir(destination, { recursive: true })
  return {
    root,
    source,
    destination,
    owner: task({ sources: [source], destination }),
    cleanup: async () => {
      assert.ok(isWithin(sandbox, root) && root !== sandbox)
      closeDatabase(root)
      // Small pause if Windows hasn't fully released file handle
      await new Promise((r) => setTimeout(r, 10))
      await rm(root, { recursive: true, force: true })
    }
  }
}
