import test from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { writeFile, readFile, mkdir, copyFile } from 'node:fs/promises'
import { executeBackup } from '../src/engine/backup'
import { executeRestore } from '../src/engine/restore'
import { planRestore } from '../src/domain/restore-plan'
import { manifestSchema, type BackupRun, type Manifest } from '../src/shared/schema'
import { fixture, run } from './helpers'

test('F -> I -> D -> I 혼합 체인의 실제 파일 복원 및 SHA-256 무결성 검증', async () => {
  const f = await fixture()
  try {
    const history: BackupRun[] = []

    // 1. Full backup: file1.txt, file2.txt
    await writeFile(path.join(f.source, 'file1.txt'), 'Hello 1')
    await writeFile(path.join(f.source, 'file2.txt'), 'Hello 2')
    const r1 = run({ ...f.owner, type: 'full' })
    const res1 = await executeBackup(
      {
        task: { ...f.owner, type: 'full' },
        run: r1,
        history,
        settings: {
          launchAtLogin: false,
          startMinimized: false,
          closeToTray: true,
          notifications: false,
          sevenZipPath: ''
        },
        forceFull: false
      },
      new AbortController().signal,
      () => {}
    )
    history.push({ ...r1, ...res1, status: 'succeeded' })

    // 2. Incremental backup: file2 modified, file3 added
    await writeFile(path.join(f.source, 'file2.txt'), 'Hello 2 modified in I1')
    await writeFile(path.join(f.source, 'file3.txt'), 'Hello 3')
    const r2 = run({ ...f.owner, type: 'incremental' })
    const res2 = await executeBackup(
      {
        task: { ...f.owner, type: 'incremental' },
        run: r2,
        history,
        settings: {
          launchAtLogin: false,
          startMinimized: false,
          closeToTray: true,
          notifications: false,
          sevenZipPath: ''
        },
        forceFull: false
      },
      new AbortController().signal,
      () => {}
    )
    history.push({ ...r2, ...res2, status: 'succeeded' })

    // 3. Differential backup (base is Full r1): file1 modified, file4 added
    await writeFile(path.join(f.source, 'file1.txt'), 'Hello 1 modified in D1')
    await writeFile(path.join(f.source, 'file4.txt'), 'Hello 4')
    const r3 = run({ ...f.owner, type: 'differential' })
    const res3 = await executeBackup(
      {
        task: { ...f.owner, type: 'differential' },
        run: r3,
        history,
        settings: {
          launchAtLogin: false,
          startMinimized: false,
          closeToTray: true,
          notifications: false,
          sevenZipPath: ''
        },
        forceFull: false
      },
      new AbortController().signal,
      () => {}
    )
    history.push({ ...r3, ...res3, status: 'succeeded' })

    // 4. Incremental backup after Differential (parent is D1): file4 modified
    await writeFile(path.join(f.source, 'file4.txt'), 'Hello 4 modified in I2')
    const r4 = run({ ...f.owner, type: 'incremental' })
    const res4 = await executeBackup(
      {
        task: { ...f.owner, type: 'incremental' },
        run: r4,
        history,
        settings: {
          launchAtLogin: false,
          startMinimized: false,
          closeToTray: true,
          notifications: false,
          sevenZipPath: ''
        },
        forceFull: false
      },
      new AbortController().signal,
      () => {}
    )
    history.push({ ...r4, ...res4, status: 'succeeded' })

    // Build manifestMap from history
    const manifestMap = new Map<string, { manifest: Manifest; directory: string }>()
    for (const h of history) {
      const dir = path.dirname(h.manifestPath!)
      const raw = await readFile(h.manifestPath!, 'utf8')
      manifestMap.set(h.id, { manifest: manifestSchema.parse(JSON.parse(raw)), directory: dir })
    }

    // Verify Restore Plan for r4 (F1 -> D1 -> I2, I1 is skipped because D1's parent is F1)
    const manifestsOnly = new Map<string, Manifest>()
    for (const [id, m] of manifestMap.entries()) manifestsOnly.set(id, m.manifest)
    const plan = planRestore(r4.id, manifestsOnly)

    assert.deepEqual(
      plan.chain.map((m) => m.runId),
      [r1.id, r3.id, r4.id]
    )

    // Execute actual restore to an isolated restore directory
    const restoreDir = path.join(f.root, 'restored')
    const restoreResult = await executeRestore(r4.id, {
      targetDirectory: restoreDir,
      manifestMap
    })

    assert.equal(restoreResult.verified, true)
    assert.equal(restoreResult.totalFiles, 4)

    // Check content of restored files
    const content1 = await readFile(path.join(restoreDir, 's000', 'file1.txt'), 'utf8')
    assert.equal(content1, 'Hello 1 modified in D1')

    const content2 = await readFile(path.join(restoreDir, 's000', 'file2.txt'), 'utf8')
    assert.equal(content2, 'Hello 2 modified in I1')

    const content3 = await readFile(path.join(restoreDir, 's000', 'file3.txt'), 'utf8')
    assert.equal(content3, 'Hello 3')

    const content4 = await readFile(path.join(restoreDir, 's000', 'file4.txt'), 'utf8')
    assert.equal(content4, 'Hello 4 modified in I2')
  } finally {
    await f.cleanup()
  }
})

test('순환 참조 체인이 있는 매니페스트는 복원 계획 시 오류를 발생시킨다', () => {
  const m1: Manifest = {
    version: 1,
    runId: '11111111-1111-1111-1111-111111111111',
    taskId: '99999999-9999-9999-9999-999999999999',
    type: 'incremental',
    fingerprint: 'fp',
    createdAt: new Date().toISOString(),
    baseFullId: '11111111-1111-1111-1111-111111111111',
    parentId: '22222222-2222-2222-2222-222222222222',
    files: [],
    copied: [],
    deleted: [],
    format: 'none'
  }
  const m2: Manifest = {
    ...m1,
    runId: '22222222-2222-2222-2222-222222222222',
    parentId: '11111111-1111-1111-1111-111111111111'
  }
  const map = new Map<string, Manifest>([
    [m1.runId, m1],
    [m2.runId, m2]
  ])
  assert.throws(() => planRestore(m1.runId, map), /순환/)
})
