import test from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { writeFile, readFile, rm } from 'node:fs/promises'
import { StateStore } from '../src/main/store'
import { fixture, run } from './helpers'
import { defaultSettings } from '../src/shared/schema'

test('SQLite WAL 저장소 초기화, 읽기, 쓰기 및 재시작 검증', async () => {
  const f = await fixture()
  try {
    const store = new StateStore(f.root)
    await store.init()

    // Default snapshot checks
    assert.equal(store.snapshot.version, 1)
    assert.equal(store.snapshot.tasks.length, 0)
    assert.equal(store.snapshot.runs.length, 0)
    assert.deepEqual(store.snapshot.settings, defaultSettings)

    // Add task and run
    await store.update((s) => {
      s.tasks.push(f.owner)
      s.runs.push(run(f.owner))
      s.nextRuns[f.owner.id] = '2030-01-01T00:00:00.000Z'
    })

    assert.equal(store.snapshot.tasks.length, 1)
    assert.equal(store.snapshot.runs.length, 1)
    assert.equal(store.snapshot.nextRuns[f.owner.id], '2030-01-01T00:00:00.000Z')

    // Test file hash cache
    store.saveFileHash('C:\\test\\file.txt', 1234, 5678, 'a'.repeat(64))
    const cachedHash = store.lookupFileHash('C:\\test\\file.txt', 1234, 5678)
    assert.equal(cachedHash, 'a'.repeat(64))
    assert.equal(store.lookupFileHash('C:\\test\\file.txt', 1234, 9999), null)

    store.close()

    // Reopen and check persistence & running -> interrupted conversion
    const reopened = new StateStore(f.root)
    await reopened.init()
    assert.equal(reopened.snapshot.tasks.length, 1)
    assert.equal(reopened.snapshot.runs.length, 1)
    assert.equal(reopened.snapshot.runs[0].status, 'interrupted')
    assert.equal(reopened.snapshot.nextRuns[f.owner.id], '2030-01-01T00:00:00.000Z')
    reopened.close()
  } finally {
    await f.cleanup()
  }
})

test('기존 state.json 파일이 있을 때 SQLite로 1회 안전 마이그레이션되고 원본 백업이 생성된다', async () => {
  const f = await fixture()
  try {
    const legacyState = {
      version: 1,
      tasks: [f.owner],
      runs: [run(f.owner)],
      nextRuns: { [f.owner.id]: '2030-01-01T00:00:00.000Z' },
      settings: defaultSettings
    }
    const legacyPath = path.join(f.root, 'state.json')
    await writeFile(legacyPath, JSON.stringify(legacyState, null, 2))

    const store = new StateStore(f.root)
    await store.init()

    assert.equal(store.snapshot.tasks.length, 1)
    assert.equal(store.snapshot.tasks[0].id, f.owner.id)
    assert.equal(store.snapshot.runs.length, 1)
    // Legacy running run should be marked interrupted
    assert.equal(store.snapshot.runs[0].status, 'interrupted')

    // Check backup exists
    const bakContent = await readFile(path.join(f.root, 'state.json.bak'), 'utf8')
    assert.equal(JSON.parse(bakContent).tasks[0].id, f.owner.id)

    store.close()
  } finally {
    await f.cleanup()
  }
})

test('복원 목록은 성공한 지점만 검색하고 페이지 단위로 반환한다', async () => {
  const f = await fixture()
  try {
    const store = new StateStore(f.root)
    await store.init()

    const runs = Array.from({ length: 25 }, (_, index) => ({
      ...run(f.owner),
      taskName: index % 2 === 0 ? '문서 백업' : '사진 백업',
      status: 'succeeded' as const,
      effectiveType: 'incremental' as const,
      startedAt: new Date(Date.UTC(2024, 0, 1, 12, index, 0)).toISOString(),
      files: index + 1,
      bytes: (index + 1) * 100,
      manifestPath: `C:\\backups\\run-${index}\\manifest.json`
    }))
    const failed = {
      ...runs[0],
      id: crypto.randomUUID(),
      status: 'failed' as const
    }
    const dummy = {
      ...runs[1],
      id: crypto.randomUUID(),
      effectiveType: 'dummy' as const,
      requestedType: 'dummy' as const
    }

    await store.update((state) => {
      state.tasks.push(f.owner)
      state.runs.push(...runs, failed, dummy)
    })

    const firstPage = store.listRestoreRuns({
      page: 1,
      pageSize: 20,
      query: '문서',
      from: null,
      to: null
    })
    assert.equal(firstPage.total, 13)
    assert.equal(firstPage.items.length, 13)
    assert.equal(firstPage.items[0].taskName, '문서 백업')

    const secondPage = store.listRestoreRuns({
      page: 2,
      pageSize: 10,
      query: '',
      from: '2024-01-01T12:05:00.000Z',
      to: '2024-01-01T12:24:59.999Z'
    })
    assert.equal(secondPage.total, 20)
    assert.equal(secondPage.items.length, 10)
    assert.equal(secondPage.items[0].startedAt, '2024-01-01T12:14:00.000Z')
    assert.equal(secondPage.items[9].startedAt, '2024-01-01T12:05:00.000Z')

    store.close()
  } finally {
    await f.cleanup()
  }
})
