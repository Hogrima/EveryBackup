import path from 'node:path'
import { rm, lstat, rename, mkdir, readFile } from 'node:fs/promises'
import { manifestSchema, type BackupRun, type Manifest } from '../shared/schema'
import { planRetention, type RetentionOptions, type RetentionPlan } from '../domain/retention-plan'
import { isWithin, assertPlainPath } from './filesystem'

export interface RetentionExecutionOptions extends RetentionOptions {
  quarantineOnly?: boolean
  manifestPaths: Map<string, string> // runId -> manifest.json absolute path
  ownedRoot?: string // Trusted destination/EveryBackup/taskId from the persisted task.
}

export interface RetentionExecutionResult {
  plan: RetentionPlan
  purgedRunIds: string[]
  quarantinedRunIds: string[]
  freedBytes: number
  message: string
}

export async function executeRetention(
  runs: BackupRun[],
  manifestMap: Map<string, Manifest>,
  options: RetentionExecutionOptions
): Promise<RetentionExecutionResult> {
  const plan = planRetention(runs, manifestMap, options)
  if (!options.ownedRoot || !path.isAbsolute(options.ownedRoot))
    throw new Error('보관 삭제에는 작업의 신뢰 가능한 저장소 경로가 필요합니다.')
  const ownedRoot = path.resolve(options.ownedRoot)
  await assertPlainPath(ownedRoot)
  const candidates: { runId: string; backupDir: string; bytes: number }[] = []
  // Validate the WHOLE plan before changing even one set.
  for (const runId of plan.deleteRunIds) {
    const manifestPath = options.manifestPaths.get(runId)
    const run = runs.find((item) => item.id === runId)
    if (!manifestPath || !run || path.basename(manifestPath) !== 'manifest.json')
      throw new Error('삭제 후보의 매니페스트가 누락되었습니다.')
    const backupDir = path.dirname(manifestPath)
    if (
      path.dirname(backupDir) !== ownedRoot ||
      !isWithin(ownedRoot, backupDir) ||
      path.basename(ownedRoot) !== run.taskId ||
      path.basename(path.dirname(ownedRoot)) !== 'EveryBackup' ||
      !path.basename(backupDir).endsWith(`_${run.effectiveType}_${runId}`)
    )
      throw new Error('삭제 후보가 작업 소유 백업 세트 경계를 벗어났습니다.')
    await assertPlainPath(manifestPath)
    const disk = manifestSchema.parse(JSON.parse(await readFile(manifestPath, 'utf8')))
    if (
      disk.runId !== runId ||
      disk.taskId !== run.taskId ||
      JSON.stringify(disk) !== JSON.stringify(manifestMap.get(runId))
    )
      throw new Error('삭제 후보의 실제 매니페스트가 계획과 다릅니다.')
    candidates.push({ runId, backupDir, bytes: run.bytes })
  }
  const purgedRunIds: string[] = []
  const quarantinedRunIds: string[] = []
  let freedBytes = 0

  for (const { runId, backupDir, bytes } of candidates) {
    await assertPlainPath(backupDir)
    if (options.quarantineOnly !== false) {
      const quarantineDir = path.join(ownedRoot, '.quarantine')
      const existing = await lstat(quarantineDir).catch((error) => {
        if (error.code === 'ENOENT') return null
        throw error
      })
      if (existing?.isSymbolicLink()) throw new Error('격리 경로에 정션을 사용할 수 없습니다.')
      await mkdir(quarantineDir, { recursive: true })
      await assertPlainPath(quarantineDir)
      const targetQuarantine = path.join(quarantineDir, path.basename(backupDir))
      if (await lstat(targetQuarantine).catch(() => null))
        throw new Error('이미 격리된 세트가 존재합니다.')
      await rename(backupDir, targetQuarantine)
      quarantinedRunIds.push(runId)
    } else {
      if (isWithin(ownedRoot, backupDir) && backupDir !== ownedRoot) {
        await rm(backupDir, { recursive: true, force: true })
        purgedRunIds.push(runId)
        freedBytes += bytes
      }
    }
  }

  const message =
    purgedRunIds.length > 0
      ? `${purgedRunIds.length}개 만료 백업 세트 정리 완료`
      : quarantinedRunIds.length > 0
        ? `${quarantinedRunIds.length}개 만료 백업 세트 격리 완료`
        : '정리할 만료 백업 세트가 없습니다.'

  return {
    plan,
    purgedRunIds,
    quarantinedRunIds,
    freedBytes,
    message
  }
}
