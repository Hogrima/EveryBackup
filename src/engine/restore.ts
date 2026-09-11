import path from 'node:path'
import { mkdir, rm, lstat, readdir, rename, utimes } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import type { Manifest } from '../shared/schema'
import { planRestore, type RestorePlan } from '../domain/restore-plan'
import {
  checkCancelled,
  copyFileStreaming,
  isWithin,
  assertPlainPath,
  checkDiskSpace
} from './filesystem'
import { extractArchive } from './archive'

export interface RestoreOptions {
  targetDirectory: string
  manifestMap: Map<string, { manifest: Manifest; directory: string }>
  sevenZipPath?: string
  signal?: AbortSignal
  onProgress?: (phase: string, current: number, total: number) => void
}

export interface RestoreResult {
  runId: string
  totalFiles: number
  totalBytes: number
  targetDirectory: string
  verified: boolean
  message: string
}

export async function executeRestore(
  targetRunId: string,
  options: RestoreOptions
): Promise<RestoreResult> {
  const {
    targetDirectory,
    manifestMap,
    sevenZipPath,
    signal = new AbortController().signal,
    onProgress
  } = options
  checkCancelled(signal)

  if (!path.isAbsolute(targetDirectory)) {
    throw new Error('복원 대상 경로는 절대 경로여야 합니다.')
  }

  const manifestsOnly = new Map<string, Manifest>()
  for (const [id, item] of manifestMap.entries()) {
    manifestsOnly.set(id, item.manifest)
  }

  const plan: RestorePlan = planRestore(targetRunId, manifestsOnly)

  // Validate ancestors BEFORE mkdir can follow an existing junction.
  let ancestor = path.resolve(targetDirectory)
  while (
    !(await lstat(ancestor).catch((error) => {
      if (error.code === 'ENOENT') return null
      throw error
    }))
  )
    ancestor = path.dirname(ancestor)
  await assertPlainPath(ancestor)
  for (const source of manifestMap.values()) {
    if (isWithin(source.directory, targetDirectory) || isWithin(targetDirectory, source.directory))
      throw new Error('백업 저장소와 겹치는 폴더에는 복원할 수 없습니다.')
    for (const file of source.manifest.files) {
      if (isWithin(file.source, targetDirectory) || isWithin(targetDirectory, file.source))
        throw new Error('원본 경로와 겹치는 폴더에는 복원할 수 없습니다.')
    }
  }
  await mkdir(targetDirectory, { recursive: true })
  await assertPlainPath(targetDirectory)
  if ((await readdir(targetDirectory)).length)
    throw new Error('복원 대상은 빈 폴더여야 합니다. 새 폴더를 선택해 주세요.')
  await checkDiskSpace(targetDirectory, plan.totalBytes * 2)

  onProgress?.('복원 준비', 0, plan.totalFiles)

  // Temporary staging extraction cache for compressed runs in this restore session
  const extractedRuns = new Map<string, string>()
  const tempExtractBase = path.join(targetDirectory, `.restore-staging-${randomUUID()}`)
  const outputRoot = path.join(tempExtractBase, 'result')
  await mkdir(outputRoot, { recursive: true })

  try {
    // 1. Extract any archives needed by the chain
    const neededRuns = new Set(plan.filesToRestore.map((f) => f.sourceRunId))
    for (const runId of neededRuns) {
      checkCancelled(signal)
      const source = manifestMap.get(runId)
      if (!source) throw new Error(`백업 실행 폴더를 찾을 수 없습니다: ${runId}`)
      await assertPlainPath(source.directory)

      if (source.manifest.format !== 'none') {
        if (!sevenZipPath) {
          throw new Error('압축 백업 복원을 위해 설정에서 7-Zip 경로가 지정되어야 합니다.')
        }
        const extractDir = path.join(tempExtractBase, 'archives', runId)
        await mkdir(extractDir, { recursive: true })
        const archiveName = source.manifest.archiveName ?? `payload.${source.manifest.format}`
        if (
          path.basename(archiveName) !== archiveName ||
          !archiveName.toLowerCase().endsWith(`.${source.manifest.format}`)
        )
          throw new Error('백업 매니페스트의 압축 파일명이 올바르지 않습니다.')
        const archiveFile = path.join(source.directory, archiveName)
        await assertPlainPath(archiveFile)
        onProgress?.(
          `${source.manifest.format.toUpperCase()} 백업 세트 해제 중`,
          0,
          plan.totalFiles
        )
        await extractArchive(sevenZipPath, archiveFile, extractDir, signal, source.manifest)
        extractedRuns.set(runId, path.join(extractDir, 'data'))
      } else {
        extractedRuns.set(runId, path.join(source.directory, 'data'))
      }
    }

    // 2. Copy files in accordance with the restore plan
    let restoredBytes = 0
    let restoredFiles = 0

    for (const item of plan.filesToRestore) {
      checkCancelled(signal)
      const dataRoot = extractedRuns.get(item.sourceRunId)!
      const sourceFilePath = path.join(dataRoot, ...item.file.key.split('/'))

      // Security check: Zip Slip and path traversal prevention
      if (!isWithin(dataRoot, sourceFilePath)) {
        throw new Error(`백업 데이터 경로가 허용 범위를 벗어났습니다: ${item.file.key}`)
      }

      const destinationFilePath = path.join(outputRoot, ...item.file.key.split('/'))
      if (!isWithin(outputRoot, destinationFilePath)) {
        throw new Error(`복원 대상 경로가 허용 범위를 벗어났습니다: ${destinationFilePath}`)
      }

      await mkdir(path.dirname(destinationFilePath), { recursive: true })
      await assertPlainPath(sourceFilePath)
      await assertPlainPath(path.dirname(destinationFilePath))

      const { bytesCopied, sha256 } = await copyFileStreaming(
        sourceFilePath,
        destinationFilePath,
        signal
      )

      if (sha256 !== item.file.sha256 || bytesCopied !== item.file.size) {
        throw new Error(`복원 파일 무결성(SHA-256) 검증 실패: ${item.file.key}`)
      }

      restoredBytes += bytesCopied
      restoredFiles++
      onProgress?.('파일 복원 및 무결성 검증', restoredFiles, plan.totalFiles)
    }

    for (const directory of (plan.chain.at(-1)!.directories ?? []).toSorted(
      (a, b) => b.key.length - a.key.length
    )) {
      checkCancelled(signal)
      const target = path.join(outputRoot, ...directory.key.split('/'))
      if (!isWithin(outputRoot, target)) throw new Error('복원 폴더 경계 오류')
      await mkdir(target, { recursive: true })
      await assertPlainPath(target)
      await utimes(target, new Date(directory.mtimeMs), new Date(directory.mtimeMs))
    }
    checkCancelled(signal)
    await assertPlainPath(targetDirectory)
    const entries = await readdir(targetDirectory)
    if (entries.length !== 1 || entries[0] !== path.basename(tempExtractBase))
      throw new Error('복원 중 대상 폴더가 변경되었습니다. 결과를 적용하지 않습니다.')
    for (const entry of await readdir(outputRoot)) {
      await rename(path.join(outputRoot, entry), path.join(targetDirectory, entry))
    }
    return {
      runId: targetRunId,
      totalFiles: restoredFiles,
      totalBytes: restoredBytes,
      targetDirectory,
      verified: true,
      message: `${restoredFiles}개 파일 복원 및 SHA-256 무결성 검증 완료`
    }
  } finally {
    // Clean up temporary extraction directory if it was created
    try {
      if (await lstat(tempExtractBase).catch(() => null)) {
        await assertPlainPath(tempExtractBase)
        if (!isWithin(targetDirectory, tempExtractBase) || tempExtractBase === targetDirectory)
          throw new Error('임시 복원 경로가 잘못되었습니다.')
        await rm(tempExtractBase, { recursive: true, force: true })
      }
    } catch {}
  }
}
