import path from 'node:path'
import { readFile } from 'node:fs/promises'
import { manifestSchema, type BackupRun, type Manifest } from '../shared/schema'
import { assertPlainPath } from '../engine/filesystem'

export async function loadRunManifests(runs: BackupRun[], taskId: string, strict = false) {
  const result = new Map<string, { manifest: Manifest; directory: string }>()
  for (const run of runs) {
    if (
      run.taskId !== taskId ||
      run.status !== 'succeeded' ||
      run.effectiveType === 'dummy' ||
      run.storageState === 'purged'
    )
      continue
    if (!run.manifestPath) {
      if (strict) throw new Error('백업 매니페스트 경로가 없습니다.')
      continue
    }
    try {
      await assertPlainPath(run.manifestPath)
      const manifest = manifestSchema.parse(JSON.parse(await readFile(run.manifestPath, 'utf8')))
      if (
        manifest.runId !== run.id ||
        manifest.taskId !== run.taskId ||
        manifest.type !== run.effectiveType
      )
        throw new Error(`매니페스트 식별자가 일치하지 않습니다: ${run.id}`)
      result.set(run.id, { manifest, directory: path.dirname(run.manifestPath) })
    } catch (error) {
      if (strict || (error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
    }
  }
  return result
}
