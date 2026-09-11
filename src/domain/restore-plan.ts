import type { FileEntry, Manifest } from '../shared/schema'
import { assertUniqueKeys, assertRelativeKey } from './safe-path'

export interface RestoreFileSource {
  file: FileEntry
  sourceRunId: string
  sourceManifest: Manifest
  archiveFormat: 'none' | 'zip' | '7z'
  archivePathRelative?: string
}

export interface RestorePlan {
  targetRunId: string
  chain: Manifest[]
  filesToRestore: RestoreFileSource[]
  totalFiles: number
  totalBytes: number
  deletedCount: number
}

/**
 * Validates a chain of manifests, ordering them from oldest root Full to target.
 * Resolves which backup run contains each file in the final snapshot.
 */
export function planRestore(targetRunId: string, manifestMap: Map<string, Manifest>): RestorePlan {
  const targetManifest = manifestMap.get(targetRunId)
  if (!targetManifest) {
    throw new Error(`복원 대상 매니페스트를 찾을 수 없습니다: ${targetRunId}`)
  }

  // 1. Trace back through parentId to the base Full
  const chainReversed: Manifest[] = []
  const visited = new Set<string>()
  let current: Manifest | undefined = targetManifest

  while (current) {
    if (visited.has(current.runId)) {
      throw new Error(`매니페스트 체인에 순환 참조가 발견되었습니다: ${current.runId}`)
    }
    visited.add(current.runId)
    if (
      current.taskId !== targetManifest.taskId ||
      current.baseFullId !== targetManifest.baseFullId ||
      current.fingerprint !== targetManifest.fingerprint
    )
      throw new Error('서로 다른 작업·Full·설정의 복원 체인이 연결되어 있습니다.')
    assertUniqueKeys(current.files.map((file) => file.key))
    const directoryKeys = (current.directories ?? []).map((directory) => directory.key)
    // Directories may be ancestors of one another, but cannot collide with files.
    const seenDirectories = new Set<string>()
    const fileKeys = new Set(current.files.map((file) => file.key.toLowerCase()))
    for (const directory of directoryKeys) {
      assertRelativeKey(directory)
      if (seenDirectories.has(directory.toLowerCase())) throw new Error('중복 폴더 경로입니다.')
      seenDirectories.add(directory.toLowerCase())
      const parts = directory.toLowerCase().split('/')
      for (let length = 1; length <= parts.length; length++)
        if (fileKeys.has(parts.slice(0, length).join('/')))
          throw new Error('파일·폴더 경로가 충돌합니다.')
    }
    assertUniqueKeys(current.copied)
    assertUniqueKeys(current.deleted)
    const snapshotKeys = new Set(current.files.map((file) => file.key))
    if (
      current.copied.some((key) => !snapshotKeys.has(key)) ||
      current.deleted.some((key) => snapshotKeys.has(key))
    )
      throw new Error('매니페스트의 복사·삭제 목록이 스냅샷과 일치하지 않습니다.')
    for (const file of current.files) {
      assertRelativeKey(file.key)
      if (!Number.isSafeInteger(file.size) || file.size < 0)
        throw new Error('파일 크기가 잘못되었습니다.')
    }
    chainReversed.push(current)

    if (current.type === 'full') {
      if (
        current.parentId !== null ||
        current.baseFullId !== current.runId ||
        current.copied.length !== current.files.length
      )
        throw new Error('Full 매니페스트의 기준점·파일 목록이 잘못되었습니다.')
      break
    }

    if (!current.parentId) {
      throw new Error(`비-Full 매니페스트(${current.runId})의 부모 ID가 누락되었습니다.`)
    }

    const parent = manifestMap.get(current.parentId)
    if (!parent) {
      throw new Error(`복원 체인의 부모 매니페스트를 찾을 수 없습니다: ${current.parentId}`)
    }
    if (parent.runId !== current.parentId)
      throw new Error('부모 매니페스트 ID가 일치하지 않습니다.')
    if (current.type === 'differential' && parent.type !== 'full')
      throw new Error('Differential의 부모는 Full이어야 합니다.')
    current = parent
  }

  // Oldest first: [Full, ..., target]
  const chain = chainReversed.reverse()
  if (chain[0].type !== 'full') {
    throw new Error('복원 체인의 시작점은 Full 백업이어야 합니다.')
  }

  // 2. Map files to the latest run where they were copied
  // The final file set matches targetManifest.files
  const targetFileKeys = new Map<string, FileEntry>()
  for (const f of targetManifest.files) {
    targetFileKeys.set(f.key, f)
  }

  // Build a reverse index from file key to which manifest copied it
  // Process chain forward so later copies overwrite earlier ones
  const fileSourceMap = new Map<string, { file: FileEntry; manifest: Manifest }>()

  for (const manifest of chain) {
    for (const deleted of manifest.deleted) fileSourceMap.delete(deleted)
    const copiedSet = new Set(manifest.copied)
    for (const f of manifest.files) {
      if (copiedSet.has(f.key) && targetFileKeys.has(f.key)) {
        fileSourceMap.set(f.key, { file: f, manifest })
      }
    }
  }

  const filesToRestore: RestoreFileSource[] = []
  let totalBytes = 0

  for (const [key, targetFile] of targetFileKeys.entries()) {
    const sourceInfo = fileSourceMap.get(key)
    if (!sourceInfo) {
      throw new Error(`복원에 필요한 파일 데이터를 찾을 수 없습니다: ${key}`)
    }
    if (sourceInfo.file.sha256 !== targetFile.sha256 || sourceInfo.file.size !== targetFile.size)
      throw new Error(`스냅샷과 payload 정보가 일치하지 않습니다: ${key}`)
    filesToRestore.push({
      file: targetFile,
      sourceRunId: sourceInfo.manifest.runId,
      sourceManifest: sourceInfo.manifest,
      archiveFormat: sourceInfo.manifest.format
    })
    totalBytes += targetFile.size
  }

  return {
    targetRunId,
    chain,
    filesToRestore: filesToRestore.sort((a, b) => a.file.key.localeCompare(b.file.key)),
    totalFiles: filesToRestore.length,
    totalBytes,
    deletedCount: targetManifest.deleted.length
  }
}
