import test from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { mkdir, writeFile, access } from 'node:fs/promises'
import { planRetention } from '../src/domain/retention-plan'
import { executeRetention } from '../src/engine/retention'
import type { BackupRun, Manifest } from '../src/shared/schema'
import { fixture, task, run, manifest } from './helpers'
import { randomUUID } from 'node:crypto'

test('보관 플래너: 살아있는 복원 지점의 조상(Ancestor) 체인을 절대 삭제하지 않는다', () => {
  const t = task()

  // F1 -> I1 -> I2 (오래된 체인)
  // F2 -> I3 (최신 체인)
  const rF1: BackupRun = {
    ...run(t),
    id: '00000000-0000-0000-0000-000000000001',
    effectiveType: 'full',
    status: 'succeeded',
    startedAt: '2025-01-01T00:00:00.000Z'
  }
  const rI1: BackupRun = {
    ...run(t),
    id: '00000000-0000-0000-0000-000000000002',
    effectiveType: 'incremental',
    status: 'succeeded',
    startedAt: '2025-01-02T00:00:00.000Z'
  }
  const rI2: BackupRun = {
    ...run(t),
    id: '00000000-0000-0000-0000-000000000003',
    effectiveType: 'incremental',
    status: 'succeeded',
    startedAt: '2025-01-03T00:00:00.000Z'
  }

  const rF2: BackupRun = {
    ...run(t),
    id: '00000000-0000-0000-0000-000000000004',
    effectiveType: 'full',
    status: 'succeeded',
    startedAt: '2025-02-01T00:00:00.000Z'
  }
  const rI3: BackupRun = {
    ...run(t),
    id: '00000000-0000-0000-0000-000000000005',
    effectiveType: 'incremental',
    status: 'succeeded',
    startedAt: '2025-02-02T00:00:00.000Z'
  }

  const mF1: Manifest = {
    ...manifest(t, []),
    runId: rF1.id,
    type: 'full',
    baseFullId: rF1.id,
    parentId: null
  }
  const mI1: Manifest = {
    ...manifest(t, []),
    runId: rI1.id,
    type: 'incremental',
    baseFullId: rF1.id,
    parentId: rF1.id
  }
  const mI2: Manifest = {
    ...manifest(t, []),
    runId: rI2.id,
    type: 'incremental',
    baseFullId: rF1.id,
    parentId: rI1.id
  }

  const mF2: Manifest = {
    ...manifest(t, []),
    runId: rF2.id,
    type: 'full',
    baseFullId: rF2.id,
    parentId: null
  }
  const mI3: Manifest = {
    ...manifest(t, []),
    runId: rI3.id,
    type: 'incremental',
    baseFullId: rF2.id,
    parentId: rF2.id
  }

  const manifestMap = new Map<string, Manifest>([
    [rF1.id, mF1],
    [rI1.id, mI1],
    [rI2.id, mI2],
    [rF2.id, mF2],
    [rI3.id, mI3]
  ])

  // Case 1: keepFullCount = 1, Pin 없음 -> F2, I3 유지되고 F1, I1, I2 삭제 후보
  const plan1 = planRetention([rF1, rI1, rI2, rF2, rI3], manifestMap, {
    keepFullCount: 1,
    keepDays: 0
  })
  assert.deepEqual(plan1.keepRunIds.sort(), [rF2.id, rI3.id].sort())
  assert.deepEqual(plan1.deleteRunIds.sort(), [rF1.id, rI1.id, rI2.id].sort())

  // Case 2: 오래된 체인의 I2가 Pin된 경우 -> I2의 부모인 I1과 F1도 삭제되지 않고 보호되어야 함!
  const plan2 = planRetention([rF1, rI1, rI2, rF2, rI3], manifestMap, {
    keepFullCount: 1,
    keepDays: 0,
    pinnedRunIds: [rI2.id]
  })
  assert.ok(plan2.keepRunIds.includes(rF1.id), 'F1 must be kept as ancestor')
  assert.ok(plan2.keepRunIds.includes(rI1.id), 'I1 must be kept as ancestor')
  assert.ok(plan2.keepRunIds.includes(rI2.id), 'I2 must be kept because it is pinned')
  assert.ok(plan2.protectedAncestors.includes(rF1.id))
  assert.ok(plan2.protectedAncestors.includes(rI1.id))
  assert.equal(plan2.deleteRunIds.length, 0)
})

test('보관 엔진: 실제 파일 시스템에서 격리(Quarantine) 및 삭제 수행 검증', async () => {
  const f = await fixture()
  try {
    const t = f.owner
    const r1: BackupRun = {
      ...run(t),
      id: randomUUID(),
      effectiveType: 'full',
      status: 'succeeded',
      startedAt: '2024-01-01T00:00:00.000Z'
    }
    const r2: BackupRun = {
      ...run(t),
      id: randomUUID(),
      effectiveType: 'full',
      status: 'succeeded',
      startedAt: '2024-02-01T00:00:00.000Z'
    }

    const ownedRoot = path.join(f.destination, 'EveryBackup', t.id)
    const dir1 = path.join(ownedRoot, `2024-01-01_full_${r1.id}`)
    const dir2 = path.join(ownedRoot, `2024-02-01_full_${r2.id}`)
    await mkdir(dir1, { recursive: true })
    await mkdir(dir2, { recursive: true })

    const m1Path = path.join(dir1, 'manifest.json')
    const m2Path = path.join(dir2, 'manifest.json')

    const m1: Manifest = {
      ...manifest(t, []),
      runId: r1.id,
      type: 'full',
      baseFullId: r1.id,
      parentId: null
    }
    const m2: Manifest = {
      ...manifest(t, []),
      runId: r2.id,
      type: 'full',
      baseFullId: r2.id,
      parentId: null
    }
    await writeFile(m1Path, JSON.stringify(m1))
    await writeFile(m2Path, JSON.stringify(m2))

    const manifestMap = new Map<string, Manifest>([
      [r1.id, m1],
      [r2.id, m2]
    ])
    const manifestPaths = new Map<string, string>([
      [r1.id, m1Path],
      [r2.id, m2Path]
    ])

    // keepFullCount = 1 -> r1 is deleted
    const result = await executeRetention([r1, r2], manifestMap, {
      keepFullCount: 1,
      keepDays: 0,
      manifestPaths,
      ownedRoot,
      quarantineOnly: true
    })

    assert.deepEqual(result.quarantinedRunIds, [r1.id])
    // dir1 should be moved to .quarantine
    await assert.rejects(access(dir1))
    await access(path.join(ownedRoot, '.quarantine', path.basename(dir1)))
  } finally {
    await f.cleanup()
  }
})
