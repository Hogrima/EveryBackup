import path from 'node:path'
import { mkdir, readFile, lstat, realpath, rename, rm, open } from 'node:fs/promises'
import { planBackup, taskFingerprint } from '../domain/planner'
import {
  manifestSchema,
  type BackupRun,
  type BackupTask,
  type Manifest,
  type Progress,
  type Settings,
  type DirectoryEntry
} from '../shared/schema'
import {
  checkCancelled,
  checkDiskSpace,
  copyFileStreaming,
  assertPlainPath,
  writeDurableJson,
  isWithin,
  scanFiles,
  validatePaths
} from './filesystem'
import { createArchive } from './archive'
import { executeEvent } from './events'
import { formatBackupArchiveName } from '../domain/backup-name'

export interface BackupInput {
  task: BackupTask
  run: BackupRun
  history: BackupRun[]
  settings: Settings
  forceFull: boolean
}
export interface BackupResult {
  effectiveType: BackupRun['effectiveType']
  files: number
  bytes: number
  message: string
  manifestPath?: string
}

async function loadManifest(run: BackupRun | undefined): Promise<Manifest | undefined> {
  if (!run) return undefined
  if (!run.manifestPath) throw new Error('이전 백업의 매니페스트 경로가 없습니다.')
  const manifest = manifestSchema.parse(JSON.parse(await readFile(run.manifestPath, 'utf8')))
  if (manifest.runId !== run.id || manifest.taskId !== run.taskId)
    throw new Error('이전 백업의 식별자가 일치하지 않습니다.')
  return manifest
}

export async function executeBackup(
  input: BackupInput,
  signal: AbortSignal,
  progress: (value: Progress) => void
): Promise<BackupResult> {
  const notes: string[] = []
  const stage = async (name: 'pre' | 'post' | 'failure' | 'finally', stageSignal: AbortSignal) => {
    for (const [index, event] of (input.task.events ?? []).entries()) {
      if (event.stage !== name) continue
      progress({
        taskId: input.task.id,
        phase: `이벤트 ${name} · ${index + 1}`,
        files: 0,
        total: 0,
        bytes: 0
      })
      const result = await executeEvent(event, stageSignal)
      if (!result.success) notes.push(`${name} 이벤트 ${index + 1}: ${result.message}`)
    }
  }
  let result: BackupResult | undefined
  let failure: unknown
  try {
    await stage('pre', signal)
    result = await executeFiles(input, signal, progress, () => stage('post', signal))
  } catch (error) {
    failure = error
    try {
      await stage('failure', new AbortController().signal)
    } catch (cleanupError) {
      failure = new Error(`${String(error)} · 실패 이벤트: ${String(cleanupError)}`)
    }
  } finally {
    try {
      await stage('finally', new AbortController().signal)
    } catch (cleanupError) {
      failure = new Error(
        `${failure ? `${String(failure)} · ` : ''}마무리 이벤트: ${String(cleanupError)}`
      )
    }
  }
  if (failure) throw failure
  return {
    ...result!,
    message: `${result!.message}${notes.length ? ` · 이벤트 경고: ${notes.join(' / ')}` : ''}`
  }
}

async function executeFiles(
  input: BackupInput,
  signal: AbortSignal,
  progress: (value: Progress) => void,
  beforeCommit: () => Promise<void>
): Promise<BackupResult> {
  const { task, run, settings } = input
  if (task.type === 'dummy') {
    checkCancelled(signal)
    await beforeCommit()
    return {
      effectiveType: 'dummy',
      files: 0,
      bytes: 0,
      message: task.dummyMessage || 'Dummy 실행 완료 · 파일 작업 없음'
    }
  }
  progress({ taskId: task.id, phase: '원본 검사 및 해시 계산', files: 0, total: 0, bytes: 0 })
  const roots = await validatePaths(task)
  const history = input.history.filter(
    (item) =>
      item.taskId === task.id &&
      item.status === 'succeeded' &&
      item.effectiveType !== 'dummy' &&
      (!item.storageState || item.storageState === 'active')
  )
  const previousRun = history.at(-1)
  const fullRun = history.findLast((item) => item.effectiveType === 'full')
  // A user-forced Full can rebuild a lost baseline without depending on old manifests.
  const previous =
    input.forceFull || task.type === 'full' ? undefined : await loadManifest(previousRun)
  const full = input.forceFull || task.type === 'full' ? undefined : await loadManifest(fullRun)
  const directories: DirectoryEntry[] = []
  const current = await scanFiles(task, roots.sources, signal, undefined, directories)
  const runsSinceFull = fullRun ? history.length - 1 - history.indexOf(fullRun) : 0
  const plan = planBackup(task, current, previous, full, input.forceFull, runsSinceFull)
  if (plan.type === 'dummy') throw new Error('Invalid backup plan')
  const totalRequiredBytes = plan.copy.reduce((acc, file) => acc + file.size, 0)
  await checkDiskSpace(roots.destination, totalRequiredBytes)

  const ownedRoot = path.join(roots.destination, 'EveryBackup', task.id)
  const parentRoot = path.join(roots.destination, 'EveryBackup')
  if (await lstat(parentRoot).catch(() => null)) await assertPlainPath(parentRoot)
  if (await lstat(ownedRoot).catch(() => null)) await assertPlainPath(ownedRoot)
  await mkdir(ownedRoot, { recursive: true })
  await assertPlainPath(ownedRoot)
  if (!isWithin(roots.destination, await realpath(ownedRoot)))
    throw new Error('저장 경로가 링크를 통해 외부로 연결되어 있습니다.')
  const staging = path.join(ownedRoot, `.staging-${run.id}`)
  const final = path.join(
    ownedRoot,
    `${run.startedAt.replace(/[:.]/g, '-')}_${plan.type}_${run.id}`
  )
  const archiveName =
    task.compression.format === 'none'
      ? undefined
      : formatBackupArchiveName(task.name, run.startedAt, plan.type, task.compression.format)
  await mkdir(staging) // Exclusive new UUID directory. Existing staging is never reused.
  const data = path.join(staging, 'data')
  await mkdir(data)
  try {
    let bytes = 0
    let copied = 0
    try {
      for (const file of plan.copy) {
        checkCancelled(signal)
        const target = path.join(data, ...file.key.split('/'))
        if (!isWithin(data, target)) throw new Error('백업 경로가 허용 범위를 벗어났습니다.')
        if (
          (await lstat(file.source)).isSymbolicLink() ||
          (await realpath(file.source)) !== file.source
        ) {
          throw new Error(`검사 이후 원본 경로가 변경되었습니다: ${file.source}`)
        }
        await mkdir(path.dirname(target), { recursive: true })
        const { bytesCopied, sha256: targetSha256 } = await copyFileStreaming(
          file.source,
          target,
          signal
        )
        if (targetSha256 !== file.sha256) throw new Error(`복사 검증 실패: ${file.source}`)
        bytes += bytesCopied
        progress({
          taskId: task.id,
          phase: '파일 복사 및 검증',
          files: ++copied,
          total: plan.copy.length,
          bytes
        })
      }
    } catch (copyErr) {
      try {
        await assertPlainPath(staging)
        if (path.dirname(staging) !== ownedRoot || path.basename(staging) !== `.staging-${run.id}`)
          throw new Error('임시 경로 소유권 검증 실패')
        await rm(staging, { recursive: true, force: true })
      } catch {}
      throw copyErr
    }
    const manifest: Manifest = {
      version: 1,
      runId: run.id,
      taskId: task.id,
      type: plan.type,
      fingerprint: taskFingerprint(task),
      createdAt: run.startedAt,
      baseFullId: plan.type === 'full' ? run.id : full!.runId,
      parentId: plan.baseline?.runId ?? null,
      files: current,
      directories,
      copied: plan.copy.map((file) => file.key),
      deleted: plan.deleted,
      format: task.compression.format,
      ...(archiveName ? { archiveName } : {})
    }
    await writeDurableJson(path.join(staging, 'manifest.json'), manifest)
    if (task.compression.format !== 'none') {
      progress({
        taskId: task.id,
        phase: `${task.compression.format.toUpperCase()} 압축 및 검사`,
        files: copied,
        total: copied,
        bytes
      })
      await createArchive(
        settings.sevenZipPath,
        staging,
        task.compression.format,
        task.compression.level,
        signal,
        archiveName
      )
      const archiveHandle = await open(path.join(staging, archiveName!), 'r+')
      try {
        await archiveHandle.sync()
      } finally {
        await archiveHandle.close()
      }
      // Only the new staging payload owned by this run is removed, never a source or old backup.
      if (!isWithin(staging, data) || (await lstat(data)).isSymbolicLink())
        throw new Error('임시 경로 검증 실패')
      await rm(data, { recursive: true })
    }
    await beforeCommit()
    checkCancelled(signal)
    await assertPlainPath(staging)
    await rename(staging, final)
    return {
      effectiveType: plan.type,
      files: copied,
      bytes,
      manifestPath: path.join(final, 'manifest.json'),
      message: `${copied}개 파일 검증 완료${plan.deleted.length ? ` · 삭제 기록 ${plan.deleted.length}개` : ''}${plan.type !== task.type ? ' · Full 기준점 생성' : ''}`
    }
  } finally {
    if (await lstat(staging).catch(() => null)) {
      await assertPlainPath(staging)
      if (path.dirname(staging) === ownedRoot && path.basename(staging) === `.staging-${run.id}`)
        await rm(staging, { recursive: true, force: true })
    }
  }
}
