import type { BackupRun, Manifest } from '../shared/schema'
import { planRestore } from './restore-plan'

export interface RetentionOptions {
  keepFullCount: number
  keepDays: number
  pinnedRunIds?: string[]
}

export interface RetentionPlan {
  keepRunIds: string[]
  deleteRunIds: string[]
  protectedAncestors: string[]
  explanation: Record<string, string>
}

/**
 * Calculates retention candidates based on reference graph garbage collection.
 * Absolute rule: Any ancestor of an active, pinned, or kept restore point is NEVER deleted.
 */
export function planRetention(
  runs: BackupRun[],
  manifestMap: Map<string, Manifest>,
  options: RetentionOptions,
  now = new Date()
): RetentionPlan {
  const { keepFullCount = 3, keepDays = 0, pinnedRunIds = [] } = options
  const pinnedSet = new Set(pinnedRunIds)
  const explanation: Record<string, string> = {}

  // 1. Identify successful data runs
  const validRuns = runs
    .filter((r) => r.status === 'succeeded' && r.effectiveType !== 'dummy')
    .sort((a, b) => a.startedAt.localeCompare(b.startedAt))
  if (new Set(validRuns.map((run) => run.taskId)).size > 1)
    throw new Error('보관 계획은 작업별로 실행해야 합니다.')
  // Never infer absence of dependencies from an incomplete or corrupt graph.
  for (const run of validRuns) {
    const manifest = manifestMap.get(run.id)
    if (
      !manifest ||
      manifest.runId !== run.id ||
      manifest.taskId !== run.taskId ||
      manifest.type !== run.effectiveType
    )
      throw new Error(`보관 체인의 매니페스트가 누락되었거나 일치하지 않습니다: ${run.id}`)
    planRestore(run.id, manifestMap)
  }

  // Group Full runs (latest first)
  const fullRuns = validRuns.filter((r) => r.effectiveType === 'full').reverse()
  const keptFullIds = new Set(fullRuns.slice(0, Math.max(1, keepFullCount)).map((r) => r.id))

  const keepCandidates = new Set<string>()

  for (const run of validRuns) {
    if (pinnedSet.has(run.id)) {
      keepCandidates.add(run.id)
      explanation[run.id] = '고정(Pin)된 백업 지점'
      continue
    }

    if (keptFullIds.has(run.id)) {
      keepCandidates.add(run.id)
      explanation[run.id] = '최근 Full 백업 세대 보관 규칙'
      continue
    }

    // Days rule
    if (keepDays > 0) {
      const runTime = new Date(run.startedAt).getTime()
      const diffDays = (now.getTime() - runTime) / (1000 * 60 * 60 * 24)
      if (diffDays <= keepDays) {
        keepCandidates.add(run.id)
        explanation[run.id] = `최근 ${keepDays}일 이내 백업 보관 규칙`
        continue
      }
    }

    // Runs associated with kept Full (children of kept full)
    const manifest = manifestMap.get(run.id)
    if (manifest && keptFullIds.has(manifest.baseFullId)) {
      keepCandidates.add(run.id)
      explanation[run.id] = '보관 중인 Full에 종속된 증분/차등 백업'
      continue
    }
  }

  // 2. Protect all ancestors of every kept run
  const protectedAncestors = new Set<string>()
  const finalKeepSet = new Set<string>(keepCandidates)

  for (const keptId of keepCandidates) {
    let curr = manifestMap.get(keptId)
    while (curr && curr.parentId) {
      const parentId = curr.parentId
      if (!finalKeepSet.has(parentId)) {
        finalKeepSet.add(parentId)
        protectedAncestors.add(parentId)
        explanation[parentId] = `유지 대상 백업(${curr.runId})의 필수 조상 노드`
      }
      curr = manifestMap.get(parentId)
    }
  }

  // 3. Compute delete set
  const deleteRunIds: string[] = []
  for (const run of validRuns) {
    if (!finalKeepSet.has(run.id)) {
      deleteRunIds.push(run.id)
      explanation[run.id] = '보관 기한 만료 및 조상 의존성 없음'
    }
  }

  return {
    keepRunIds: Array.from(finalKeepSet),
    deleteRunIds,
    protectedAncestors: Array.from(protectedAncestors),
    explanation
  }
}
