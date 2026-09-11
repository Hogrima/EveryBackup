import test from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { access, mkdir, open, readFile, readdir, writeFile } from 'node:fs/promises'
import { fixture, run } from './helpers'
import { executeBackup } from '../src/engine/backup'
import { executeRestore } from '../src/engine/restore'
import { executeEvent } from '../src/engine/events'
import { copyFileStreaming } from '../src/engine/filesystem'
import { planRestore } from '../src/domain/restore-plan'
import {
  manifestSchema,
  defaultSettings,
  type BackupRun,
  type BackupTask,
  type TaskEvent
} from '../src/shared/schema'
import { StateStore } from '../src/main/store'
import { applyRetention, retentionContext } from '../src/main/retention'
import { loadRunManifests } from '../src/main/manifests'
import { commitSettings } from '../src/main/settings'

async function backup(task: BackupTask, history: BackupRun[] = [], settings = defaultSettings) {
  const record = run(task)
  const result = await executeBackup(
    { task, run: record, history, settings, forceFull: false },
    new AbortController().signal,
    () => {}
  )
  const complete: BackupRun = { ...record, ...result, status: 'succeeded' }
  const manifest = complete.manifestPath
    ? manifestSchema.parse(JSON.parse(await readFile(complete.manifestPath, 'utf8')))
    : undefined
  return { complete, manifest }
}

test('설정 저장 실패 시 Windows 자동 실행 의도를 이전 상태로 복구한다', async () => {
  const applied: boolean[] = []
  await assert.rejects(
    commitSettings(
      defaultSettings,
      { ...defaultSettings, launchAtLogin: true },
      (settings) => {
        applied.push(settings.launchAtLogin)
      },
      async () => {
        throw new Error('disk full')
      }
    ),
    /disk full/
  )
  assert.deepEqual(applied, [true, false])
})

for (const format of ['none', 'zip', '7z'] as const)
  test(`${format}: 한글·0바이트·빈 폴더의 실제 백업/복원`, async () => {
    const f = await fixture()
    try {
      await mkdir(path.join(f.source, '비어있는 폴더', '하위'), { recursive: true })
      await writeFile(path.join(f.source, '0바이트.txt'), '')
      await writeFile(path.join(f.source, '한글 😀.txt'), '저장된 파일의 해시를 검증합니다.')
      const owner = { ...f.owner, compression: { format, level: 1 } }
      const { complete, manifest } = await backup(owner)
      const map = new Map([
        [complete.id, { manifest: manifest!, directory: path.dirname(complete.manifestPath!) }]
      ])
      const target = path.join(f.root, 'restored')
      const result = await executeRestore(complete.id, {
        targetDirectory: target,
        manifestMap: map,
        sevenZipPath: defaultSettings.sevenZipPath
      })
      assert.equal(result.verified, true)
      assert.equal(
        await readFile(path.join(target, 's000', '한글 😀.txt'), 'utf8'),
        '저장된 파일의 해시를 검증합니다.'
      )
      assert.equal((await readFile(path.join(target, 's000', '0바이트.txt'))).length, 0)
      assert.deepEqual(await readdir(path.join(target, 's000', '비어있는 폴더', '하위')), [])
    } finally {
      await f.cleanup()
    }
  })

test('고급 필터가 실제 스캔에 반영되고 필터 변경은 새 Full을 만든다', async () => {
  const f = await fixture()
  try {
    await mkdir(path.join(f.source, 'sub'))
    await writeFile(path.join(f.source, 'sub', 'a.txt'), 'small')
    await writeFile(path.join(f.source, 'sub', 'b.log'), 'log')
    const owner: BackupTask = {
      ...f.owner,
      filters: [{ type: 'include', kind: 'glob', pattern: '**/*.txt' }]
    }
    const first = await backup(owner)
    assert.deepEqual(
      first.manifest!.files.map((file) => file.key),
      ['s000/sub/a.txt']
    )
    const second = await backup(
      { ...owner, filters: [{ type: 'include', kind: 'size', minSize: 0, maxSize: 3 }] },
      [first.complete]
    )
    assert.equal(second.complete.effectiveType, 'full')
    assert.deepEqual(
      second.manifest!.files.map((file) => file.key),
      ['s000/sub/b.log']
    )
  } finally {
    await f.cleanup()
  }
})

test('Dummy가 pre/post/finally를 실제 순서대로 실행하고 실패 시 failure/finally를 실행한다', async () => {
  const f = await fixture()
  try {
    const marker = path.join(f.root, 'events.txt')
    const event = (stage: TaskEvent['stage']): TaskEvent => ({
      stage,
      kind: 'execute',
      executable: process.execPath,
      args: [
        '-e',
        `require('node:fs').appendFileSync(${JSON.stringify(marker)}, ${JSON.stringify(stage + '\n')})`
      ],
      timeoutMs: 5000,
      onFailure: 'abort'
    })
    const owner: BackupTask = {
      ...f.owner,
      type: 'dummy',
      sources: [],
      destination: '',
      events: ['pre', 'post', 'failure', 'finally'].map((stage) =>
        event(stage as TaskEvent['stage'])
      )
    }
    await backup(owner)
    assert.equal(await readFile(marker, 'utf8'), 'pre\npost\nfinally\n')
    await writeFile(marker, '')
    await assert.rejects(
      backup({
        ...owner,
        events: [
          { ...event('pre'), args: ['-e', 'process.exit(42)'] },
          event('post'),
          event('failure'),
          event('finally')
        ]
      }),
      /42/
    )
    assert.equal(await readFile(marker, 'utf8'), 'failure\nfinally\n')
    assert.deepEqual(await readdir(f.destination), [])
  } finally {
    await f.cleanup()
  }
})

test('실제 이벤트 타임아웃과 취소는 자식 프로세스 종료 후 반환한다', async () => {
  const action: TaskEvent = {
    stage: 'pre',
    kind: 'execute',
    executable: process.execPath,
    args: ['-e', 'setTimeout(() => {}, 10000)'],
    timeoutMs: 100,
    onFailure: 'abort'
  }
  await assert.rejects(executeEvent(action, new AbortController().signal), /시간 초과/)
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), 100)
  try {
    await assert.rejects(
      executeEvent({ ...action, timeoutMs: 5000, onFailure: 'continue' }, controller.signal),
      /abort/i
    )
  } finally {
    clearTimeout(timer)
  }
})

test('손상된 payload의 복원은 실패하고 사용자 대상 폴더에 결과를 적용하지 않는다', async () => {
  const f = await fixture()
  try {
    await writeFile(path.join(f.source, 'data.txt'), 'original')
    const { complete, manifest } = await backup(f.owner)
    const directory = path.dirname(complete.manifestPath!)
    await writeFile(path.join(directory, 'data', 's000', 'data.txt'), 'tampered')
    const target = path.join(f.root, 'restore-corrupt')
    await assert.rejects(
      executeRestore(complete.id, {
        targetDirectory: target,
        manifestMap: new Map([[complete.id, { manifest: manifest!, directory }]])
      }),
      /검증 실패/
    )
    assert.deepEqual(await readdir(target), [])
    assert.equal(await readFile(path.join(f.source, 'data.txt'), 'utf8'), 'original')
  } finally {
    await f.cleanup()
  }
})

test('대용량 복사 도중 취소해도 기존 파일을 지우거나 부분 파일을 남기지 않는다', async () => {
  const f = await fixture()
  try {
    const source = path.join(f.source, 'large.bin')
    const handle = await open(source, 'wx')
    try {
      await handle.truncate(128 * 1024 * 1024)
    } finally {
      await handle.close()
    }
    const target = path.join(f.destination, 'copy.bin')
    const controller = new AbortController()
    const timer = setTimeout(() => controller.abort(), 10)
    try {
      await assert.rejects(copyFileStreaming(source, target, controller.signal), /abort/i)
    } finally {
      clearTimeout(timer)
    }
    await assert.rejects(access(target))
    await access(source)
  } finally {
    await f.cleanup()
  }
})

test('실제 보관 계획은 Pin 조상을 보존하고 격리 후에도 복원이 가능하다', async () => {
  const f = await fixture()
  const store = new StateStore(f.root)
  try {
    await store.init()
    const owner: BackupTask = {
      ...f.owner,
      type: 'full',
      retention: { enabled: false, keepFullCount: 1, keepDays: 0 }
    }
    await store.update((state) => {
      state.tasks.push(owner)
    })
    const history: BackupRun[] = []
    for (let i = 0; i < 3; i++) {
      await writeFile(path.join(f.source, 'a.txt'), `generation ${i}`)
      const { complete } = await backup(owner, history)
      history.push(complete)
      await store.update((state) => {
        state.runs.push(complete)
      })
      await new Promise((resolve) => setTimeout(resolve, 5))
    }
    await store.update((state) => {
      state.runs[0].pinned = true
    })
    const context = await retentionContext(store, owner.id)
    assert.deepEqual(context.plan.deleteRunIds, [history[1].id])
    const result = await applyRetention(store, owner.id, context.token)
    assert.equal(result.count, 1)
    const quarantined = store.snapshot.runs.find((record) => record.id === history[1].id)!
    assert.equal(quarantined.storageState, 'quarantined')
    const map = await loadRunManifests(store.snapshot.runs, owner.id)
    const target = path.join(f.root, 'restore-quarantined')
    await executeRestore(quarantined.id, { manifestMap: map, targetDirectory: target })
    assert.equal(await readFile(path.join(target, 's000', 'a.txt'), 'utf8'), 'generation 1')
    await access(history[0].manifestPath!)
    await access(history[2].manifestPath!)
  } finally {
    store.close()
    await f.cleanup()
  }
})

test('경로 충돌·장치·ADS·다른 작업 체인은 복원 계획에서 거부한다', async () => {
  const f = await fixture()
  try {
    await writeFile(path.join(f.source, 'a.txt'), 'a')
    const { complete, manifest } = await backup(f.owner)
    for (const key of [
      '../escape.txt',
      's000/CON',
      's000/a.txt:stream',
      's000/trailing.',
      's000/a\\b.txt'
    ]) {
      const altered = { ...manifest!, files: [{ ...manifest!.files[0], key }], copied: [key] }
      assert.throws(() => planRestore(complete.id, new Map([[complete.id, altered]])))
    }
    const duplicate = {
      ...manifest!,
      files: [
        manifest!.files[0],
        { ...manifest!.files[0], key: manifest!.files[0].key.toUpperCase() }
      ]
    }
    assert.throws(() => planRestore(complete.id, new Map([[complete.id, duplicate]])), /중복/)
  } finally {
    await f.cleanup()
  }
})
