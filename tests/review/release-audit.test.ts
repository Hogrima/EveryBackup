/** Independent release review. No production code changes. Run separately from the author's 34 tests. */
import test from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { access, mkdir, readFile, readdir, symlink, writeFile } from 'node:fs/promises'
import { createHash } from 'node:crypto'
import { fixture, task, run, manifest } from '../helpers'
import { executeBackup } from '../../src/engine/backup'
import { executeRestore } from '../../src/engine/restore'
import { executeRetention } from '../../src/engine/retention'
import { isWithin } from '../../src/engine/filesystem'
import { planRetention } from '../../src/domain/retention-plan'
import { StateStore } from '../../src/main/store'
import {
  defaultSettings,
  manifestSchema,
  type BackupRun,
  type Manifest
} from '../../src/shared/schema'
import { WindowsVssProvider } from '../../src/platform/windows/vss'
import { SecureSecretStore } from '../../src/platform/windows/secrets'

async function exists(file: string): Promise<boolean> {
  return access(file).then(
    () => true,
    () => false
  )
}
async function backedUpFixture() {
  const f = await fixture()
  await writeFile(path.join(f.source, 'audit.txt'), 'independent release audit')
  const record = run(f.owner)
  const result = await executeBackup(
    { task: f.owner, run: record, history: [], settings: defaultSettings, forceFull: false },
    new AbortController().signal,
    () => {}
  )
  const m = manifestSchema.parse(JSON.parse(await readFile(result.manifestPath!, 'utf8')))
  return {
    ...f,
    record: { ...record, ...result, status: 'succeeded' as const },
    m,
    manifestMap: new Map([
      [m.runId, { manifest: m, directory: path.dirname(result.manifestPath!) }]
    ])
  }
}

test('CONTROL: 새 빈 폴더의 정상 복원은 내용과 SHA-256이 일치한다', async () => {
  const f = await backedUpFixture()
  try {
    const target = path.join(f.root, 'new-restore')
    const result = await executeRestore(f.m.runId, {
      targetDirectory: target,
      manifestMap: f.manifestMap
    })
    const content = await readFile(path.join(target, 's000', 'audit.txt'))
    assert.equal(result.verified, true)
    assert.equal(createHash('sha256').update(content).digest('hex'), f.m.files[0].sha256)
  } finally {
    await f.cleanup()
  }
})

test('R01: 기존 복원 파일 충돌은 catch 가능한 오류여야 하며 프로세스를 죽이면 안 된다', async () => {
  const f = await fixture()
  try {
    const source = path.join(f.source, 'large.bin')
    const target = path.join(f.destination, 'existing.bin')
    await writeFile(source, Buffer.alloc(1024 * 1024, 7))
    await writeFile(target, 'KEEP EXISTING FILE')
    const child = spawnSync(
      process.execPath,
      ['--import', 'tsx', path.resolve('tests/review/copy-collision.child.ts'), source, target],
      { encoding: 'utf8', windowsHide: true, timeout: 5000 }
    )
    assert.equal(await readFile(target, 'utf8'), 'KEEP EXISTING FILE')
    assert.equal(
      child.status,
      0,
      `복사 함수 호출자의 try/catch를 우회한 프로세스 종료:\n${child.stderr}`
    )
    assert.match(child.stdout, /CAUGHT:/)
  } finally {
    await f.cleanup()
  }
})

test(
  'R02: 복원 대상의 정션을 통해 지정 루트 밖에 파일을 쓰면 안 된다',
  { skip: process.platform !== 'win32' },
  async () => {
    const f = await backedUpFixture()
    try {
      const target = path.join(f.root, 'restore-root')
      const outside = path.join(f.root, 'outside-restore-root')
      // Both the nominal target and the simulated outside directory are disposable test-owned paths.
      assert.ok(isWithin(f.root, target) && isWithin(f.root, outside))
      await mkdir(target)
      await mkdir(outside)
      await symlink(outside, path.join(target, 's000'), 'junction')
      let failure: unknown
      try {
        await executeRestore(f.m.runId, { targetDirectory: target, manifestMap: f.manifestMap })
      } catch (error) {
        failure = error
      }
      assert.equal(
        await exists(path.join(outside, 'audit.txt')),
        false,
        '지정 복원 루트 밖에 audit.txt가 생성됐다'
      )
      assert.ok(failure, '정션 대상은 쓰기 전에 거부해야 한다')
    } finally {
      await f.cleanup()
    }
  }
)

test('R03: 실행 이력이 있는 작업을 삭제해도 이력은 남고 설정 삭제는 성공해야 한다', async () => {
  const f = await fixture()
  const store = new StateStore(path.join(f.root, 'profile'))
  try {
    await store.init()
    const record: BackupRun = { ...run(f.owner), status: 'succeeded', effectiveType: 'full' }
    await store.update((state) => {
      state.tasks.push(f.owner)
      state.runs.push(record)
    })
    await assert.doesNotReject(
      store.update((state) => {
        state.tasks = []
        delete state.nextRuns[f.owner.id]
      })
    )
    assert.equal(store.snapshot.tasks.length, 0)
    assert.equal(store.snapshot.runs.length, 1)
  } finally {
    store.close()
    await f.cleanup()
  }
})

test('R04: 0.1에서 삭제된 작업의 보존 이력이 있는 JSON도 마이그레이션해야 한다', async () => {
  const f = await fixture()
  const profile = path.join(f.root, 'legacy-profile')
  const store = new StateStore(profile)
  try {
    await mkdir(profile)
    const legacy = {
      version: 1,
      tasks: [],
      runs: [{ ...run(f.owner), status: 'succeeded', effectiveType: 'full' }],
      nextRuns: {},
      settings: defaultSettings
    }
    await writeFile(path.join(profile, 'state.json'), JSON.stringify(legacy))
    await assert.doesNotReject(store.init())
    assert.equal(store.snapshot.runs.length, 1)
  } finally {
    store.close()
    await f.cleanup()
  }
})

test('R05: 보관 삭제는 임의 manifestPath가 가리킨 비백업 폴더를 지우면 안 된다', async () => {
  const f = await fixture()
  try {
    const victim = path.join(f.root, 'test-owned-non-backup-data')
    assert.ok(isWithin(f.root, victim) && victim !== f.root && !isWithin(f.destination, victim))
    await mkdir(victim)
    const sentinel = path.join(victim, 'keep.txt')
    await writeFile(sentinel, 'test-owned sentinel')
    const old: BackupRun = {
      ...run(f.owner),
      effectiveType: 'full',
      status: 'succeeded',
      startedAt: '2024-01-01T00:00:00.000Z'
    }
    const recent: BackupRun = {
      ...run(f.owner),
      effectiveType: 'full',
      status: 'succeeded',
      startedAt: '2026-01-01T00:00:00.000Z'
    }
    const mOld = { ...manifest(f.owner, []), runId: old.id, baseFullId: old.id }
    const mRecent = { ...manifest(f.owner, []), runId: recent.id, baseFullId: recent.id }
    let failure: unknown
    try {
      await executeRetention(
        [old, recent],
        new Map([
          [old.id, mOld],
          [recent.id, mRecent]
        ]),
        {
          keepFullCount: 1,
          keepDays: 0,
          manifestPaths: new Map([[old.id, path.join(victim, 'does-not-exist.json')]])
        }
      )
    } catch (error) {
      failure = error
    }
    assert.equal(
      await exists(sentinel),
      true,
      '존재하지 않는 manifest 경로만으로 비백업 폴더가 영구 삭제됐다'
    )
    assert.ok(failure, '소유권·매니페스트 불일치를 거부해야 한다')
  } finally {
    await f.cleanup()
  }
})

test('R06: pinned 체인의 중간 매니페스트가 누락돼도 Full을 삭제 후보로 내면 안 된다', () => {
  const t = task()
  const old: BackupRun = {
    ...run(t),
    effectiveType: 'full',
    status: 'succeeded',
    startedAt: '2024-01-01T00:00:00.000Z'
  }
  const middle: BackupRun = {
    ...run(t),
    effectiveType: 'incremental',
    status: 'succeeded',
    startedAt: '2024-01-02T00:00:00.000Z'
  }
  const pinned: BackupRun = {
    ...run(t),
    effectiveType: 'incremental',
    status: 'succeeded',
    startedAt: '2024-01-03T00:00:00.000Z'
  }
  const recent: BackupRun = {
    ...run(t),
    effectiveType: 'full',
    status: 'succeeded',
    startedAt: '2026-01-01T00:00:00.000Z'
  }
  const map = new Map<string, Manifest>([
    [old.id, { ...manifest(t, []), runId: old.id, baseFullId: old.id }],
    [
      pinned.id,
      {
        ...manifest(t, [], 'incremental'),
        runId: pinned.id,
        baseFullId: old.id,
        parentId: middle.id
      }
    ],
    [recent.id, { ...manifest(t, []), runId: recent.id, baseFullId: recent.id }]
  ])
  // Rejecting an incomplete graph is also safe; silently selecting its ancestor for deletion is not.
  try {
    const plan = planRetention([old, middle, pinned, recent], map, {
      keepFullCount: 1,
      keepDays: 0,
      pinnedRunIds: [pinned.id]
    })
    assert.equal(
      plan.deleteRunIds.includes(old.id),
      false,
      '고정된 증분이 참조하는 Full이 삭제 후보에 들어갔다'
    )
  } catch (error) {
    if (error instanceof assert.AssertionError) throw error
  }
})

test('R07: VSS 미지원 로컬 빌드는 live 경로를 스냅샷으로 반환하지 않고 명확히 거부한다', async () => {
  // Only probe readiness is stubbed. No system VSS snapshot or service mutation is performed.
  class ReadyProvider extends WindowsVssProvider {
    override async isSupported() {
      return true
    }
  }
  const provider = new ReadyProvider()
  const roots = ['C:\\audit-source']
  // Release scope explicitly excludes a native VSS requester. This checks false-success
  // removal, NOT VSS feature completion; documentation must preserve that distinction.
  assert.equal(await new WindowsVssProvider().isSupported(), false)
  await assert.rejects(provider.create(roots), /VSS.*지원하지 않습니다/)
})

test('R08: 자격 증명 참조는 저장소를 다시 열어도 사용할 수 있어야 한다', async () => {
  const f = await fixture()
  try {
    const directory = path.join(f.root, 'vault')
    const first = new SecureSecretStore(directory)
    const reference = await first.put('test credential; not a real password')
    const reopened = new SecureSecretStore(directory)
    assert.equal(await reopened.get(reference), 'test credential; not a real password')
  } finally {
    await f.cleanup()
  }
})

test('R09: 스냅샷에 없는 파일이 남은 복원 대상을 검증 완료로 보고하면 안 된다', async () => {
  const f = await backedUpFixture()
  try {
    const target = path.join(f.root, 'nonempty-restore')
    await mkdir(path.join(target, 's000'), { recursive: true })
    await writeFile(path.join(target, 's000', 'not-in-snapshot.txt'), 'stale content')
    let result
    try {
      result = await executeRestore(f.m.runId, {
        targetDirectory: target,
        manifestMap: f.manifestMap
      })
    } catch {
      return
    }
    assert.equal(result.verified, true)
    assert.deepEqual(
      await readdir(path.join(target, 's000')),
      ['audit.txt'],
      '전체 스냅샷과 다른 파일 집합에 verified=true'
    )
  } finally {
    await f.cleanup()
  }
})
