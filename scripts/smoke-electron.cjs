const { app } = require('electron')
const { mkdirSync, mkdtempSync, writeFileSync, readFileSync } = require('node:fs')
const path = require('node:path')
const assert = require('node:assert/strict')
const { randomUUID } = require('node:crypto')
const root = path.resolve(__dirname, '..')
const fixtures = path.join(root, '.test-data')
mkdirSync(fixtures, { recursive: true })
const fixture = mkdtempSync(path.join(fixtures, 'electron-'))
const source = path.join(fixture, 'source')
const destination = path.join(fixture, 'destination')
mkdirSync(source)
mkdirSync(destination)
writeFileSync(path.join(source, '전자문서.txt'), 'Electron IPC → Worker → 검증된 파일')
app.setPath('userData', path.join(fixture, 'profile'))
process.argv.push('--hidden')
const timeout = setTimeout(() => {
  console.error('Electron smoke test timed out')
  app.exit(1)
}, 45000)
app.on('browser-window-created', (_event, window) => {
  window.webContents.on('console-message', (_event, details) => {
    if (details.level === 'error') console.error(details.message)
  })
  window.webContents.once('did-finish-load', async () => {
    try {
      const js = (source) => window.webContents.executeJavaScript(source)
      assert.equal(await js('typeof window.everybackup.getState'), 'function')
      assert.equal(await js('typeof window.require'), 'undefined')
      const now = new Date().toISOString()
      const task = {
        id: randomUUID(),
        name: '문서 백업 · 통합 테스트',
        group: '검증',
        enabled: false,
        type: 'incremental',
        sources: [source],
        destination,
        recursive: true,
        excludes: [],
        compression: { format: 'none', level: 5 },
        schedule: { kind: 'manual' },
        fullEvery: 0,
        dummyMessage: '',
        createdAt: now,
        updatedAt: now
      }
      await js(`window.everybackup.saveTask(${JSON.stringify(task)})`)
      await js(`window.everybackup.runTask(${JSON.stringify(task.id)})`)
      let state
      do {
        await new Promise((resolve) => setTimeout(resolve, 100))
        state = await js('window.everybackup.getState()')
      } while (state.runs.some((run) => run.status === 'running'))
      assert.equal(state.runs.at(-1).status, 'succeeded', state.runs.at(-1).message)
      assert.equal(state.runs.at(-1).effectiveType, 'full')
      const manifest = JSON.parse(readFileSync(state.runs.at(-1).manifestPath, 'utf8'))
      assert.equal(manifest.copied.length, 1)
      assert.equal(
        readFileSync(
          path.join(path.dirname(state.runs.at(-1).manifestPath), 'data', 's000', '전자문서.txt'),
          'utf8'
        ),
        'Electron IPC → Worker → 검증된 파일'
      )
      const dummy = {
        ...task,
        id: randomUUID(),
        name: 'Dummy 검증',
        type: 'dummy',
        sources: [],
        destination: '',
        dummyMessage: '이벤트 실행 확인'
      }
      await js(`window.everybackup.saveTask(${JSON.stringify(dummy)})`)
      await js(`window.everybackup.runTask(${JSON.stringify(dummy.id)})`)
      do {
        await new Promise((resolve) => setTimeout(resolve, 100))
        state = await js('window.everybackup.getState()')
      } while (state.runs.some((run) => run.status === 'running'))
      assert.equal(state.runs.at(-1).message, '이벤트 실행 확인')
      const scheduled = {
        ...dummy,
        id: randomUUID(),
        name: '예약 실행 검증',
        enabled: true,
        schedule: { kind: 'once', at: new Date(Date.now() + 1000).toISOString() },
        dummyMessage: '스케줄 실행 확인'
      }
      await js(`window.everybackup.saveTask(${JSON.stringify(scheduled)})`)
      do {
        await new Promise((resolve) => setTimeout(resolve, 200))
        state = await js('window.everybackup.getState()')
      } while (!state.runs.some((run) => run.taskId === scheduled.id && run.status !== 'running'))
      assert.equal(state.runs.at(-1).status, 'succeeded')
      assert.equal(state.runs.at(-1).message, '스케줄 실행 확인')
      assert.equal(state.nextRuns[scheduled.id], null)
      const title = await js('document.querySelector("h1")?.textContent')
      assert.equal(title, '오늘도, 안심하고 작업하세요.')
      await js(
        'Array.from(document.querySelectorAll("button")).find(b => b.textContent.includes("새 백업 작업")).click()'
      )
      assert.equal(await js('document.querySelector("dialog")?.open'), true)
      await js('document.querySelector("dialog button[aria-label=닫기]").click()')
      window.show()
      await new Promise((resolve) => setTimeout(resolve, 350))
      const image = await window.webContents.capturePage()
      const screenshots = path.join(root, 'docs', 'screenshots')
      mkdirSync(screenshots, { recursive: true })
      writeFileSync(path.join(screenshots, 'desktop-smoke.png'), image.toPNG())
      console.log(
        'PASS: Electron sandbox/preload IPC, persisted tasks, Worker Full backup, Dummy, scheduled once execution, task editor, screenshot'
      )
      clearTimeout(timeout)
      app.quit()
    } catch (error) {
      console.error(error)
      clearTimeout(timeout)
      app.exit(1)
    }
  })
})
require(path.join(root, 'out/main/index.js'))
