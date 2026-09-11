import path from 'node:path'
import { createHash } from 'node:crypto'
import { access } from 'node:fs/promises'
import { planRetention } from '../domain/retention-plan'
import { executeRetention } from '../engine/retention'
import type { StateStore } from './store'
import { loadRunManifests } from './manifests'

export async function retentionContext(store: StateStore, taskId: string) {
  const state = store.snapshot
  const task = state.tasks.find((item) => item.id === taskId)
  if (!task || task.type === 'dummy') throw new Error('파일 백업 작업을 선택하세요.')
  const runs = state.runs.filter(
    (run) => run.taskId === taskId && (!run.storageState || run.storageState === 'active')
  )
  const loaded = await loadRunManifests(runs, taskId, true)
  const manifests = new Map([...loaded].map(([id, item]) => [id, item.manifest]))
  const options = {
    keepFullCount: task.retention?.keepFullCount ?? 3,
    keepDays: task.retention?.keepDays ?? 0,
    pinnedRunIds: runs.filter((run) => run.pinned).map((run) => run.id),
    manifestPaths: new Map(
      [...loaded].map(([id, item]) => [id, path.join(item.directory, 'manifest.json')])
    ),
    ownedRoot: path.join(task.destination, 'EveryBackup', task.id),
    quarantineOnly: true
  }
  const plan = planRetention(runs, manifests, options)
  const token = createHash('sha256')
    .update(JSON.stringify({ task, runs, manifests: [...manifests], plan }))
    .digest('hex')
  return { task, runs, manifests, options, plan, token }
}

export async function applyRetention(store: StateStore, taskId: string, expectedToken?: string) {
  const context = await retentionContext(store, taskId)
  if (expectedToken && expectedToken !== context.token)
    throw new Error('보관 계획이 변경되었습니다. 다시 미리보기 하세요.')
  if (!context.plan.deleteRunIds.length) return { message: '정리할 백업이 없습니다.', count: 0 }
  try {
    const result = await executeRetention(context.runs, context.manifests, context.options)
    return {
      message: `${result.quarantinedRunIds.length}개 세트를 격리했습니다. 파일은 보존되며 복원할 수 있습니다.`,
      count: result.quarantinedRunIds.length
    }
  } finally {
    // Handles partial quarantine as well as a fully completed plan.
    await reconcileQuarantine(store)
  }
}

export async function reconcileQuarantine(store: StateStore): Promise<void> {
  const updates = new Map<string, string>()
  for (const run of store.snapshot.runs) {
    if (run.status !== 'succeeded' || !run.manifestPath || run.storageState === 'purged') continue
    const directory = path.dirname(run.manifestPath)
    const root = path.dirname(directory)
    if (path.basename(root) !== run.taskId || path.basename(path.dirname(root)) !== 'EveryBackup')
      continue
    if (
      await access(run.manifestPath).then(
        () => true,
        () => false
      )
    )
      continue
    const quarantined = path.join(root, '.quarantine', path.basename(directory), 'manifest.json')
    if (
      await access(quarantined).then(
        () => true,
        () => false
      )
    )
      updates.set(run.id, quarantined)
  }
  if (updates.size)
    await store.update((state) => {
      for (const run of state.runs)
        if (updates.has(run.id)) {
          run.manifestPath = updates.get(run.id)!
          run.storageState = 'quarantined'
        }
    })
}
