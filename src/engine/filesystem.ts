import path from 'node:path'
import { createReadStream } from 'node:fs'
import { lstat, realpath, readdir, open, unlink, statfs, writeFile } from 'node:fs/promises'
import { createHash, randomUUID } from 'node:crypto'
import type { BackupTask, FileEntry, DirectoryEntry } from '../shared/schema'
import { evaluateFilters } from '../domain/filters'
import { assertUniqueKeys } from '../domain/safe-path'

export interface HashCache {
  get(path: string, size: number, mtimeMs: number): string | null
  set(path: string, size: number, mtimeMs: number, sha256: string): void
}

export function isWithin(root: string, candidate: string): boolean {
  const relative = path.relative(root, candidate)
  return (
    relative === '' ||
    (!relative.startsWith(`..${path.sep}`) && relative !== '..' && !path.isAbsolute(relative))
  )
}

export function checkCancelled(signal: AbortSignal): void {
  signal.throwIfAborted()
}

export async function hashFile(file: string, signal: AbortSignal): Promise<string> {
  const hash = createHash('sha256')
  const stream = createReadStream(file, { signal })
  for await (const chunk of stream) hash.update(chunk)
  return hash.digest('hex')
}

export async function checkDiskSpace(destination: string, requiredBytes: number): Promise<void> {
  try {
    const stats = await statfs(destination)
    const available = BigInt(stats.bavail) * BigInt(stats.bsize)
    // 10MB safety margin
    const needed = BigInt(requiredBytes) + BigInt(10 * 1024 * 1024)
    if (available < needed) {
      throw new Error(
        `저장 공간이 부족합니다. (필요: ${Math.ceil(Number(needed) / 1024 / 1024)}MB, 가용: ${Math.floor(Number(available) / 1024 / 1024)}MB)`
      )
    }
  } catch (error) {
    if ((error as Error).message.includes('저장 공간이 부족합니다')) throw error
    // If statfs is not supported on certain UNC or mounted paths, continue
  }
}

export async function validatePaths(
  task: BackupTask
): Promise<{ sources: string[]; destination: string }> {
  if (
    !path.isAbsolute(task.destination) ||
    task.sources.some((source) => !path.isAbsolute(source))
  ) {
    throw new Error('원본과 저장 위치는 절대 경로여야 합니다.')
  }
  const destination = await realpath(task.destination)
  if (!(await lstat(destination)).isDirectory())
    throw new Error('저장 위치는 기존 폴더여야 합니다.')

  // Probe write permissions on destination
  const probeFile = path.join(destination, `.write-probe-${randomUUID()}.tmp`)
  try {
    await writeFile(probeFile, 'probe', { flag: 'wx' })
    await unlink(probeFile)
  } catch (err) {
    throw new Error(`저장 위치에 쓰기 권한이 없습니다: ${destination} (${String(err)})`)
  }

  const sources: string[] = []
  for (const source of task.sources) {
    if ((await lstat(source)).isSymbolicLink())
      throw new Error('원본의 심볼릭 링크·정션은 아직 지원하지 않습니다.')
    const resolved = await realpath(source)
    if (isWithin(resolved, destination) || isWithin(destination, resolved)) {
      throw new Error('원본과 저장 위치가 같거나 서로 포함되어 있습니다. 독립된 폴더를 선택하세요.')
    }
    if (sources.some((existing) => isWithin(existing, resolved) || isWithin(resolved, existing))) {
      throw new Error('원본 목록에 중복되거나 서로 포함된 경로가 있습니다.')
    }
    sources.push(resolved)
  }
  return { sources, destination }
}

export async function copyFileStreaming(
  source: string,
  target: string,
  signal: AbortSignal
): Promise<{ bytesCopied: number; sha256: string }> {
  checkCancelled(signal)
  let bytesCopied = 0
  const input = await open(source, 'r')
  let output: Awaited<ReturnType<typeof open>> | undefined
  let owned: Awaited<ReturnType<typeof lstat>> | undefined
  try {
    const before = await input.stat()
    if (!before.isFile()) throw new Error('일반 파일만 복사할 수 있습니다.')
    // Opening exclusively must succeed before this invocation owns any target file.
    output = await open(target, 'wx+')
    owned = await output.stat()
    const inputHash = createHash('sha256')
    const buffer = Buffer.allocUnsafe(1024 * 1024)
    while (true) {
      checkCancelled(signal)
      const { bytesRead } = await input.read(buffer, 0, buffer.length, bytesCopied)
      if (!bytesRead) break
      inputHash.update(buffer.subarray(0, bytesRead))
      let offset = 0
      while (offset < bytesRead) {
        checkCancelled(signal)
        const written = await output.write(buffer, offset, bytesRead - offset, bytesCopied + offset)
        if (!written.bytesWritten) throw new Error('파일 쓰기가 진행되지 않았습니다.')
        offset += written.bytesWritten
      }
      bytesCopied += bytesRead
    }
    const after = await input.stat()
    if (
      before.size !== after.size ||
      before.mtimeMs !== after.mtimeMs ||
      before.ctimeMs !== after.ctimeMs
    )
      throw new Error(`복사 중 원본이 변경되었습니다: ${source}`)
    await output.sync()
    // Verify stored bytes through the same owned handle, rather than hashing only the input.
    const storedHash = createHash('sha256')
    let verifiedBytes = 0
    while (true) {
      checkCancelled(signal)
      const { bytesRead } = await output.read(buffer, 0, buffer.length, verifiedBytes)
      if (!bytesRead) break
      storedHash.update(buffer.subarray(0, bytesRead))
      verifiedBytes += bytesRead
    }
    const sha256 = storedHash.digest('hex')
    if (verifiedBytes !== bytesCopied || sha256 !== inputHash.digest('hex'))
      throw new Error(`저장된 파일 검증 실패: ${target}`)
    await output.utimes(before.atime, before.mtime)
    await output.sync()
    checkCancelled(signal)
    return { bytesCopied, sha256 }
  } catch (err) {
    await output?.close().catch(() => {})
    output = undefined
    if (owned) {
      const current = await lstat(target).catch(() => null)
      if (
        current &&
        !current.isSymbolicLink() &&
        current.ino === owned.ino &&
        current.dev === owned.dev
      )
        await unlink(target).catch(() => {})
    }
    throw err
  } finally {
    await input.close()
    await output?.close()
  }
}

/** Reject existing links in every path component, including a linked ancestor of the root. */
export async function assertPlainPath(candidate: string): Promise<void> {
  if (!path.isAbsolute(candidate)) throw new Error('절대 경로가 필요합니다.')
  const absolute = path.resolve(candidate)
  const root = path.parse(absolute).root
  let current = root
  for (const part of absolute.slice(root.length).split(path.sep).filter(Boolean)) {
    current = path.join(current, part)
    const info = await lstat(current)
    if (info.isSymbolicLink()) throw new Error(`링크·정션 경로는 허용되지 않습니다: ${current}`)
  }
  const canonical = await realpath(absolute)
  if (path.relative(canonical, absolute) !== '')
    throw new Error(`실제 경로가 일치하지 않습니다: ${candidate}`)
}

export async function writeDurableJson(file: string, value: unknown): Promise<void> {
  const handle = await open(file, 'wx')
  try {
    await handle.writeFile(JSON.stringify(value, null, 2), 'utf8')
    await handle.sync()
  } finally {
    await handle.close()
  }
}

export async function scanFiles(
  task: BackupTask,
  roots: string[],
  signal: AbortSignal,
  cache?: HashCache,
  directories?: DirectoryEntry[]
): Promise<FileEntry[]> {
  const result: FileEntry[] = []
  for (const [index, root] of roots.entries()) {
    const rootStat = await lstat(root)
    async function walk(source: string, relative: string): Promise<void> {
      checkCancelled(signal)
      if (relative && !evaluateFilters(relative, 0, 0, task.excludes)) return
      const before = await lstat(source)
      if (before.isSymbolicLink())
        throw new Error(`심볼릭 링크·정션을 제외 필터로 지정해 주세요: ${source}`)
      if (before.isDirectory()) {
        directories?.push({
          key: `s${String(index).padStart(3, '0')}${relative ? `/${relative}` : ''}`,
          mtimeMs: before.mtimeMs
        })
        const children = await readdir(source, { withFileTypes: true })
        for (const child of children) {
          if (child.isDirectory() && !task.recursive) continue
          await walk(
            path.join(source, child.name),
            relative ? `${relative}/${child.name}` : child.name
          )
        }
      } else if (before.isFile()) {
        if (!evaluateFilters(relative, before.size, before.mtimeMs, task.excludes, task.filters))
          return
        let sha256 = cache?.get(source, before.size, before.mtimeMs) ?? null
        if (!sha256) {
          sha256 = await hashFile(source, signal)
          cache?.set(source, before.size, before.mtimeMs, sha256)
        }
        const after = await lstat(source)
        if (
          before.size !== after.size ||
          before.mtimeMs !== after.mtimeMs ||
          before.ctimeMs !== after.ctimeMs ||
          before.ino !== after.ino
        )
          throw new Error(`검사 중 원본이 변경되었습니다: ${source}`)
        result.push({
          key: `s${String(index).padStart(3, '0')}/${relative}`,
          source,
          relativePath: relative,
          size: after.size,
          mtimeMs: after.mtimeMs,
          sha256
        })
      } else throw new Error(`지원하지 않는 파일 종류입니다: ${source}`)
    }
    await walk(root, rootStat.isDirectory() ? '' : path.basename(root))
  }
  assertUniqueKeys(result.map((file) => file.key))
  return result.sort((a, b) => a.key.localeCompare(b.key))
}
