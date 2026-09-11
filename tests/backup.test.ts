import { test } from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import {
  mkdir,
  mkdtemp,
  readFile,
  writeFile,
  rm,
  readdir,
  copyFile,
  access
} from 'node:fs/promises'
import { executeBackup } from '../src/engine/backup'
import {
  defaultSettings,
  manifestSchema,
  type BackupRun,
  type BackupTask
} from '../src/shared/schema'
import { isWithin, validatePaths } from '../src/engine/filesystem'
import { StateStore } from '../src/main/store'
import { formatBackupArchiveName } from '../src/domain/backup-name'
import { run, task, fixture } from './helpers'

async function execute(
  owner: BackupTask,
  history: BackupRun[],
  forceFull = false,
  sevenZipPath = ''
) {
  const record = run(owner)
  const result = await executeBackup(
    {
      task: owner,
      run: record,
      history,
      forceFull,
      settings: { ...defaultSettings, sevenZipPath }
    },
    new AbortController().signal,
    () => {}
  )
  Object.assign(record, result, { status: 'succeeded' })
  history.push(record)
  return result.manifestPath
    ? manifestSchema.parse(JSON.parse(await readFile(result.manifestPath, 'utf8')))
    : undefined
}
test('실제 파일 Full → 증분 → 차등 체인, 삭제·재생성 및 원본 보존', async () => {
  const f = await fixture()
  try {
    const history: BackupRun[] = []
    await writeFile(path.join(f.source, '문서.txt'), '원본 내용')
    await writeFile(path.join(f.source, 'b.txt'), 'b')
    const full = (await execute(f.owner, history))!
    assert.equal(full.type, 'full')
    assert.equal(full.copied.length, 2)
    await writeFile(path.join(f.source, '문서.txt'), '수정 내용')
    const inc = (await execute(f.owner, history))!
    assert.equal(inc.type, 'incremental')
    assert.deepEqual(inc.copied, ['s000/문서.txt'])
    assert.equal(inc.parentId, full.runId)
    await rm(path.join(f.source, 'b.txt'))
    const diff = (await execute({ ...f.owner, type: 'differential' }, history))!
    assert.equal(diff.parentId, full.runId)
    assert.equal(diff.baseFullId, full.runId)
    assert.deepEqual(diff.copied, ['s000/문서.txt'])
    assert.deepEqual(diff.deleted, ['s000/b.txt'])
    await writeFile(path.join(f.source, 'b.txt'), 'b')
    const afterDiff = (await execute(f.owner, history))!
    assert.equal(afterDiff.parentId, diff.runId)
    assert.deepEqual(afterDiff.copied, ['s000/b.txt'])
    const fullData = path.join(path.dirname(history[0].manifestPath!), 'data', 's000', '문서.txt')
    assert.equal(await readFile(fullData, 'utf8'), '원본 내용')
    assert.equal(await readFile(path.join(f.source, '문서.txt'), 'utf8'), '수정 내용')
  } finally {
    await f.cleanup()
  }
})
test('압축 파일명은 작업명·로컬 시각·백업 타입 형식을 따른다', () => {
  const startedAt = new Date(2024, 0, 1, 12, 0, 9).toISOString()
  assert.equal(
    formatBackupArchiveName('문서: 업무', startedAt, 'incremental', 'zip'),
    '문서_ 업무 2024-01-01 12-00-09 (Incremental).zip'
  )
})
test('변경 없는 증분도 복원 가능한 빈 delta 매니페스트를 남긴다', async () => {
  const f = await fixture()
  try {
    await writeFile(path.join(f.source, 'a.txt'), 'a')
    const history: BackupRun[] = []
    await execute(f.owner, history)
    const second = (await execute(f.owner, history))!
    assert.equal(second.files.length, 1)
    assert.equal(second.copied.length, 0)
  } finally {
    await f.cleanup()
  }
})
test('실패한 실행은 기준점에서 제외한다', async () => {
  const f = await fixture()
  try {
    await writeFile(path.join(f.source, 'a'), 'a')
    const history: BackupRun[] = []
    const first = (await execute(f.owner, history))!
    history.push({
      ...run(f.owner),
      status: 'failed',
      manifestPath: path.join(f.root, 'nonexistent.json')
    })
    assert.equal((await execute(f.owner, history))!.parentId, first.runId)
  } finally {
    await f.cleanup()
  }
})
test('이전 매니페스트 유실은 실패하며 강제 Full로 재시작할 수 있다', async () => {
  const f = await fixture()
  try {
    await writeFile(path.join(f.source, 'a'), 'a')
    const history: BackupRun[] = []
    await execute(f.owner, history)
    await rm(history[0].manifestPath!)
    await assert.rejects(() => execute(f.owner, history))
    assert.equal((await execute(f.owner, history, true))!.type, 'full')
  } finally {
    await f.cleanup()
  }
})
test('원본 안의 저장소와 중복 원본을 거부한다', async () => {
  const f = await fixture()
  try {
    const nested = path.join(f.source, 'backup')
    await mkdir(nested)
    await assert.rejects(validatePaths({ ...f.owner, destination: nested }), /포함/)
    await assert.rejects(validatePaths({ ...f.owner, sources: [f.source, f.source] }), /중복/)
    assert.equal(isWithin('C:\\backup', 'C:\\backup-other'), false)
  } finally {
    await f.cleanup()
  }
})
test('미리 취소된 실행은 성공 세트를 만들지 않는다', async () => {
  const f = await fixture()
  try {
    const controller = new AbortController()
    controller.abort()
    await assert.rejects(
      executeBackup(
        {
          task: f.owner,
          run: run(f.owner),
          history: [],
          settings: defaultSettings,
          forceFull: false
        },
        controller.signal,
        () => {}
      )
    )
    assert.deepEqual(await readdir(f.destination), [])
  } finally {
    await f.cleanup()
  }
})
test('Dummy는 경로가 없어도 실행되고 파일을 생성하지 않는다', async () => {
  const owner = task({ type: 'dummy' })
  const history: BackupRun[] = []
  assert.equal(await execute(owner, history), undefined)
  assert.equal(history[0].message, '예약 이벤트')
  assert.equal(history[0].files, 0)
})
test('glob 제외 필터가 원본 파일을 제외한다', async () => {
  const f = await fixture()
  try {
    await writeFile(path.join(f.source, 'a.tmp'), 'a')
    await writeFile(path.join(f.source, 'b.txt'), 'b')
    assert.deepEqual((await execute({ ...f.owner, excludes: ['*.tmp'] }, []))!.copied, [
      's000/b.txt'
    ])
  } finally {
    await f.cleanup()
  }
})
for (const format of ['zip', '7z'] as const) {
  test(
    `${format} 실제 압축 생성 및 7-Zip 무결성 검사`,
    { skip: process.platform !== 'win32' },
    async () => {
      const f = await fixture()
      try {
        // Build-tool dependency binaries are used only inside this disposable test fixture.
        const executable = path.join(f.root, '7z.exe')
        await copyFile(
          path.resolve('node_modules/electron-winstaller/vendor/7z-x64.exe'),
          executable
        )
        await copyFile(
          path.resolve('node_modules/electron-winstaller/vendor/7z-x64.dll'),
          path.join(f.root, '7z.dll')
        )
        await writeFile(path.join(f.source, '한글.txt'), '압축 파일 검증')
        const history: BackupRun[] = []
        const result = (await execute(
          { ...f.owner, compression: { format, level: 1 } },
          history,
          false,
          executable
        ))!
        assert.equal(result.format, format)
        const directory = path.dirname(history[0].manifestPath!)
        assert.match(
          result.archiveName ?? '',
          new RegExp(
            `^테스트 백업 \\d{4}-\\d{2}-\\d{2} \\d{2}-\\d{2}-\\d{2} \\(Full\\)\\.${format}$`
          )
        )
        const archiveName = result.archiveName ?? `payload.${format}`
        await access(path.join(directory, archiveName))
        await assert.rejects(access(path.join(directory, 'data')))
        const extracted = path.join(f.root, 'extracted')
        await mkdir(extracted)
        await promisify(execFile)(
          executable,
          ['x', path.join(directory, archiveName), `-o${extracted}`, '-y'],
          { windowsHide: true }
        )
        assert.equal(
          await readFile(path.join(extracted, 'data', 's000', '한글.txt'), 'utf8'),
          '압축 파일 검증'
        )
        assert.equal(
          manifestSchema.parse(
            JSON.parse(await readFile(path.join(extracted, 'manifest.json'), 'utf8'))
          ).runId,
          result.runId
        )
        const empty = (await execute(
          { ...f.owner, compression: { format, level: 1 } },
          history,
          false,
          executable
        ))!
        assert.equal(empty.type, 'incremental')
        assert.equal(empty.copied.length, 0)
      } finally {
        await f.cleanup()
      }
    }
  )
}
test('설정 저장은 직렬화되고 실행 중 기록은 재시작 시 interrupted가 된다', async () => {
  const f = await fixture()
  try {
    const store = new StateStore(f.root)
    await store.init()
    await Promise.all([
      store.update((s) => {
        s.tasks.push(f.owner)
      }),
      store.update((s) => {
        s.runs.push(run(f.owner))
      })
    ])
    const reopened = new StateStore(f.root)
    await reopened.init()
    assert.equal(reopened.snapshot.tasks.length, 1)
    assert.equal(reopened.snapshot.runs[0].status, 'interrupted')
    await writeFile(path.join(f.root, 'state.json'), 'broken json')
    // SQLite is now authoritative; corrupt stale JSON must not block an existing profile.
    const current = new StateStore(f.root)
    await current.init()
    assert.equal(current.snapshot.tasks.length, 1)
    const fresh = path.join(f.root, 'fresh-profile')
    await mkdir(fresh)
    await writeFile(path.join(fresh, 'state.json'), 'broken json')
    await assert.rejects(new StateStore(fresh).init(), /손상/)
    assert.equal(await readFile(path.join(f.root, 'state.json'), 'utf8'), 'broken json')
  } finally {
    await f.cleanup()
  }
})
