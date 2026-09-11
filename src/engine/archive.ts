import path from 'node:path'
import { stat, lstat, readdir } from 'node:fs/promises'
import { spawn } from 'node:child_process'
import { assertRelativeKey } from '../domain/safe-path'
import { assertPlainPath } from './filesystem'
import type { Manifest } from '../shared/schema'

async function run(
  executable: string,
  args: string[],
  cwd: string,
  signal: AbortSignal
): Promise<string> {
  return new Promise<string>((resolve, reject) => {
    const child = spawn(executable, args, { cwd, shell: false, windowsHide: true, signal })
    let output = ''
    const capture = (chunk: string) => {
      output += chunk
      if (output.length > 64 * 1024 * 1024) {
        child.kill()
        reject(new Error('7-Zip 출력이 안전 한도를 초과했습니다.'))
      }
    }
    child.stdout.setEncoding('utf8').on('data', capture)
    child.stderr.setEncoding('utf8').on('data', capture)
    child.on('error', reject)
    // Exit 1 is a warning (possibly skipped files); a backup must fail closed.
    child.on('close', (code) =>
      code === 0
        ? resolve(output)
        : reject(new Error(`7-Zip 종료 코드 ${code}: ${output.slice(-4000)}`))
    )
  })
}
export async function createArchive(
  executable: string,
  directory: string,
  format: 'zip' | '7z',
  level: number,
  signal: AbortSignal,
  archiveName = `payload.${format}`
): Promise<void> {
  if (!path.isAbsolute(executable) || path.basename(executable).toLowerCase() !== '7z.exe') {
    throw new Error('설정에서 설치된 7-Zip의 7z.exe 절대 경로를 지정하세요.')
  }
  if (!(await stat(executable)).isFile()) throw new Error('7z.exe를 찾을 수 없습니다.')
  if (
    path.basename(archiveName) !== archiveName ||
    !archiveName.toLowerCase().endsWith(`.${format}`)
  )
    throw new Error('압축 파일명이 올바르지 않습니다.')
  const archive = archiveName
  await run(
    executable,
    ['a', `-t${format}`, `-mx=${level}`, '-y', '-bb0', archive, 'data', 'manifest.json'],
    directory,
    signal
  )
  await run(executable, ['t', '-y', archive], directory, signal)
}

export async function extractArchive(
  executable: string,
  archivePath: string,
  outputDirectory: string,
  signal: AbortSignal,
  manifest?: Manifest
): Promise<void> {
  if (!path.isAbsolute(executable) || path.basename(executable).toLowerCase() !== '7z.exe') {
    throw new Error('설정에서 설치된 7-Zip의 7z.exe 절대 경로를 지정하세요.')
  }
  if (!(await stat(executable)).isFile()) throw new Error('7z.exe를 찾을 수 없습니다.')
  const listing = await run(
    executable,
    ['l', '-slt', '-ba', '-sccUTF-8', '--', archivePath],
    path.dirname(archivePath),
    signal
  )
  const seen = new Set<string>()
  const copied = new Set(manifest?.copied)
  const expected = manifest
    ? new Map(manifest.files.filter((f) => copied.has(f.key)).map((f) => [`data/${f.key}`, f.size]))
    : undefined
  for (const record of listing.trim().split(/\r?\n\s*\r?\n/)) {
    const fields = new Map(
      record.split(/\r?\n/).map((line) => {
        const split = line.indexOf(' = ')
        if (split < 0) throw new Error('해석할 수 없는 압축 엔트리입니다.')
        return [line.slice(0, split), line.slice(split + 3)]
      })
    )
    const entry = (fields.get('Path') ?? '').replace(/\\/g, '/')
    assertRelativeKey(entry)
    if (seen.has(entry.toLowerCase())) throw new Error('압축 엔트리 경로가 중복됩니다.')
    seen.add(entry.toLowerCase())
    if (
      fields.has('Symbolic Link') ||
      fields.has('Hard Link') ||
      fields.has('Reparse') ||
      /(?:^|\s)l[rwxs-]{3}/.test(fields.get('Mode') ?? '') ||
      /(?:^|\s)l[rwxs-]{3}/.test(fields.get('Attributes') ?? '')
    )
      throw new Error('압축 파일의 링크는 허용되지 않습니다.')
    const directory = fields.get('Folder') === '+' || /^D/.test(fields.get('Attributes') ?? '')
    if (entry !== 'manifest.json' && entry !== 'data' && !entry.startsWith('data/'))
      throw new Error(`압축 파일에 백업 외의 경로가 있습니다: ${entry}`)
    if (
      expected &&
      !directory &&
      entry !== 'manifest.json' &&
      (!expected.has(entry) || Number(fields.get('Size')) !== expected.get(entry))
    )
      throw new Error(`압축 엔트리와 매니페스트가 일치하지 않습니다: ${entry}`)
  }
  if (expected && [...expected.keys()].some((entry) => !seen.has(entry.toLowerCase())))
    throw new Error('압축 파일에 필요한 payload가 누락되었습니다.')
  await assertPlainPath(outputDirectory)
  if ((await readdir(outputDirectory)).length)
    throw new Error('압축은 빈 격리 폴더에만 해제할 수 있습니다.')
  await run(
    executable,
    ['x', `-o${outputDirectory}`, '-y', '-bb0', '--', archivePath],
    path.dirname(archivePath),
    signal
  )
  async function inspect(directory: string): Promise<void> {
    await assertPlainPath(directory)
    for (const name of await readdir(directory)) {
      const file = path.join(directory, name)
      const info = await lstat(file)
      if (info.isSymbolicLink()) throw new Error('추출된 파일에 링크가 있습니다.')
      if (info.isDirectory()) await inspect(file)
      else if (!info.isFile() || info.nlink > 1)
        throw new Error('추출된 파일 종류가 잘못되었습니다.')
    }
  }
  await inspect(outputDirectory)
}
