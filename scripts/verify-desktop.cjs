const { spawn } = require('node:child_process')
const fs = require('node:fs/promises')
const path = require('node:path')
const net = require('node:net')
const assert = require('node:assert/strict')
const { randomUUID } = require('node:crypto')
const root = path.resolve(__dirname, '..')
const packaged = process.argv.includes('--packaged')
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
async function main() {
  const base = path.join(root, '.test-data')
  await fs.mkdir(base, { recursive: true })
  const fixture = await fs.mkdtemp(path.join(base, packaged ? 'packaged-' : 'desktop-'))
  const source = path.join(fixture, 'source')
  const destination = path.join(fixture, 'destination')
  await fs.mkdir(source)
  await fs.mkdir(destination)
  const server = net.createServer()
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
  const port = server.address().port
  await new Promise((resolve) => server.close(resolve))
  const env = { ...process.env, EVERYBACKUP_TEST_PROFILE: path.join(fixture, 'profile') }
  delete env.ELECTRON_RUN_AS_NODE
  delete env.ELECTRON_RENDERER_URL
  const executable = packaged
    ? path.join(root, 'release', 'win-unpacked', 'EveryBackup.exe')
    : require('electron')
  const args = [
    ...(packaged ? [] : [root]),
    '--hidden',
    `--remote-debugging-port=${port}`,
    '--remote-debugging-address=127.0.0.1'
  ]
  const child = spawn(executable, args, {
    env,
    windowsHide: true,
    stdio: ['ignore', 'pipe', 'pipe']
  })
  let logs = ''
  let exited = false
  const completion = new Promise((resolve, reject) => {
    child.on('error', reject)
    child.on('exit', (code) => {
      exited = true
      resolve(code)
    })
  })
  child.stdout.on('data', (data) => {
    logs = (logs + data.toString()).slice(-20000)
  })
  child.stderr.on('data', (data) => {
    logs = (logs + data.toString()).slice(-20000)
  })
  let socket
  const checks = []
  let application
  try {
    let page
    for (let i = 0; i < 100; i++) {
      if (exited) throw new Error(`Application exited early: ${logs}`)
      try {
        const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
        page = pages.find((item) => item.type === 'page' && item.url.startsWith('everybackup://'))
        if (page) break
      } catch {}
      await pause(100)
    }
    if (!page) throw new Error(`Renderer did not start: ${logs}`)
    socket = new WebSocket(page.webSocketDebuggerUrl)
    await new Promise((resolve, reject) => {
      socket.addEventListener('open', resolve, { once: true })
      socket.addEventListener('error', reject, { once: true })
    })
    let id = 0
    const waiting = new Map()
    socket.addEventListener('message', (event) => {
      const response = JSON.parse(event.data)
      if (waiting.has(response.id)) {
        const { resolve, reject, timer } = waiting.get(response.id)
        waiting.delete(response.id)
        clearTimeout(timer)
        if (response.error) reject(new Error(JSON.stringify(response.error)))
        else resolve(response.result)
      }
    })
    const send = (method, params = {}) =>
      new Promise((resolve, reject) => {
        const key = ++id
        const timer = setTimeout(() => {
          waiting.delete(key)
          reject(new Error(`CDP timeout: ${method}`))
        }, 30000)
        waiting.set(key, { resolve, reject, timer })
        socket.send(JSON.stringify({ id: key, method, params }))
      })
    const js = async (expression) => {
      const result = await send('Runtime.evaluate', {
        expression,
        awaitPromise: true,
        returnByValue: true
      })
      if (result.exceptionDetails)
        throw new Error(
          result.exceptionDetails.exception?.description || result.exceptionDetails.text
        )
      return result.result.value
    }
    for (let i = 0; i < 100; i++) {
      if (await js('typeof window.everybackup?.getState === "function"')) break
      await pause(100)
    }
    await js(
      'window.__testProgress = null; window.everybackup.onProgress(p => { window.__testProgress = p })'
    )
    application = await js('window.everybackup.getAppInfo()')
    assert.equal(application.packaged, packaged)
    assert.equal(application.version, '1.0.0')
    assert.equal(await js('typeof window.require'), 'undefined')
    checks.push('version, actual packaged status, sandbox preload IPC')
    const state = () => js('window.everybackup.getState()')
    const initial = await state()
    assert.equal(initial.tasks.length, 0)
    await js(
      `window.everybackup.saveSettings(${JSON.stringify({ ...initial.settings, closeToTray: false, notifications: false })})`
    )
    const invoke = (name, ...values) =>
      js(`window.everybackup.${name}(${values.map((value) => JSON.stringify(value)).join(',')})`)
    const waitIdle = async (taskId) => {
      for (let i = 0; i < 300; i++) {
        const current = await state()
        const run = current.runs.findLast((item) => item.taskId === taskId)
        if (run && run.status !== 'running' && !(await js('!!window.__testProgress'))) {
          assert.equal(run.status, 'succeeded', run.message)
          return run
        }
        await pause(100)
      }
      throw new Error('Operation did not finish')
    }
    await fs.writeFile(path.join(source, '전자문서.txt'), 'Full content')
    await fs.mkdir(path.join(source, '빈 폴더'))
    const now = new Date().toISOString()
    const task = {
      id: randomUUID(),
      name: '문서 백업 · 1.0 검증',
      group: '검증',
      enabled: false,
      type: 'incremental',
      sources: [source],
      destination,
      recursive: true,
      excludes: [],
      compression: { format: 'none', level: 1 },
      schedule: { kind: 'manual' },
      fullEvery: 0,
      dummyMessage: '',
      createdAt: now,
      updatedAt: now,
      retention: { enabled: false, keepFullCount: 1, keepDays: 0 }
    }
    await invoke('saveTask', task)
    await invoke('runTask', task.id)
    const full = await waitIdle(task.id)
    assert.equal(full.effectiveType, 'full')
    await fs.writeFile(path.join(source, '전자문서.txt'), 'Incremental content')
    await invoke('runTask', task.id)
    const increment = await waitIdle(task.id)
    assert.equal(increment.effectiveType, 'incremental')
    task.type = 'differential'
    await invoke('saveTask', task)
    await fs.writeFile(path.join(source, '전자문서.txt'), 'Differential content')
    await invoke('runTask', task.id)
    const differential = await waitIdle(task.id)
    assert.equal(differential.effectiveType, 'differential')
    const restore = path.join(fixture, 'restore')
    await invoke('previewRestore', differential.id)
    await invoke('executeRestore', differential.id, restore)
    assert.equal(
      await fs.readFile(path.join(restore, 's000', '전자문서.txt'), 'utf8'),
      'Differential content'
    )
    assert.deepEqual(await fs.readdir(path.join(restore, 's000', '빈 폴더')), [])
    await assert.rejects(invoke('executeRestore', differential.id, restore), /빈 폴더/)
    checks.push(
      'Full/Incremental/Differential, Worker restore, empty directories, collision rejection'
    )
    for (const format of ['zip', '7z']) {
      const compressed = {
        ...task,
        id: randomUUID(),
        name: `${format} 검증`,
        compression: { format, level: 1 }
      }
      await invoke('saveTask', compressed)
      await invoke('runTask', compressed.id)
      const record = await waitIdle(compressed.id)
      const target = path.join(fixture, `restore-${format}`)
      await invoke('executeRestore', record.id, target)
      assert.equal(
        await fs.readFile(path.join(target, 's000', '전자문서.txt'), 'utf8'),
        'Differential content'
      )
    }
    checks.push('ZIP and 7z backup/restore through packaged IPC/Worker')
    await invoke('setPinned', full.id, true)
    task.type = 'full'
    await invoke('saveTask', task)
    await invoke('runTask', task.id)
    await waitIdle(task.id)
    const plan = await invoke('previewRetention', task.id)
    assert.equal(plan.remove.includes(full.id), false)
    assert.ok(plan.remove.includes(differential.id))
    await invoke('executeRetention', task.id, plan.token)
    const quarantined = (await state()).runs.find((record) => record.id === differential.id)
    assert.equal(quarantined.storageState, 'quarantined')
    await invoke('executeRestore', differential.id, path.join(fixture, 'restore-quarantined'))
    checks.push('Pin, retention preview, quarantine and subsequent restore')
    const oldLatest = (await state()).runs.findLast((record) => record.taskId === task.id)
    task.retention.enabled = true
    await invoke('saveTask', task)
    await invoke('runTask', task.id)
    await waitIdle(task.id)
    assert.equal(
      (await state()).runs.find((record) => record.id === oldLatest.id).storageState,
      'quarantined'
    )
    assert.equal((await state()).runs.find((record) => record.id === full.id).pinned, true)
    checks.push('automatic quarantine after successful Full, pinned Full preserved')
    const marker = path.join(fixture, 'dummy-event.txt')
    const dummy = {
      ...task,
      id: randomUUID(),
      name: 'Dummy 예약',
      type: 'dummy',
      sources: [],
      destination: '',
      enabled: true,
      schedule: { kind: 'once', at: new Date(Date.now() + 1000).toISOString() },
      dummyMessage: '예약 이벤트 완료',
      events: [
        {
          stage: 'pre',
          kind: 'execute',
          executable: process.execPath,
          args: ['-e', `require('node:fs').writeFileSync(${JSON.stringify(marker)}, 'event-ran')`],
          timeoutMs: 5000,
          onFailure: 'abort'
        }
      ]
    }
    await invoke('saveTask', dummy)
    await waitIdle(dummy.id)
    assert.equal(await fs.readFile(marker, 'utf8'), 'event-ran')
    assert.equal((await state()).nextRuns[dummy.id], null)
    checks.push('once scheduling and real Dummy event')
    await invoke('deleteTask', task.id)
    assert.ok((await state()).runs.some((record) => record.id === full.id))
    await invoke('executeRestore', full.id, path.join(fixture, 'restore-deleted-task'))
    checks.push('delete task preserves historical restore')
    await js(
      'Array.from(document.querySelectorAll("button")).find(b => b.textContent.includes("새 백업 작업")).click()'
    )
    assert.equal(await js('document.querySelector("dialog")?.open'), true)
    await js('Array.from(document.querySelectorAll(".editor-tabs button")).at(-1).click()')
    assert.ok((await js('document.querySelector("dialog").textContent')).includes('작업 이벤트'))
    const shot = await send('Page.captureScreenshot', { format: 'png' })
    await fs.writeFile(path.join(fixture, 'advanced-options.png'), Buffer.from(shot.data, 'base64'))
    await js('document.querySelector("dialog button[aria-label=닫기]").click()')
    await js(
      'Array.from(document.querySelectorAll("button")).find(b => b.textContent.trim() === "보관 및 고정").click()'
    )
    const screenshot = await send('Page.captureScreenshot', { format: 'png' })
    await fs.writeFile(path.join(fixture, 'desktop.png'), Buffer.from(screenshot.data, 'base64'))
    checks.push('React editor, advanced options and retention page')
    await fs.writeFile(
      path.join(fixture, 'result.json'),
      JSON.stringify(
        {
          status: 'passed',
          application,
          checks,
          fixture,
          executable,
          timestamp: new Date().toISOString()
        },
        null,
        2
      )
    )
    await fs.mkdir(path.join(root, 'docs', 'screenshots'), { recursive: true })
    await fs.copyFile(
      path.join(fixture, 'desktop.png'),
      path.join(root, 'docs', 'screenshots', packaged ? 'packaged-1.0.png' : 'desktop-1.0.png')
    )
    console.log(
      JSON.stringify(
        { status: 'passed', application, checks, evidence: path.join(fixture, 'result.json') },
        null,
        2
      )
    )
    // closeToTray was disabled only in the isolated profile; this is a graceful app shutdown.
    await send('Target.closeTarget', { targetId: page.id }).catch(() => {})
    const exit = await Promise.race([completion, pause(10000).then(() => 'timeout')])
    assert.equal(exit, 0, `Graceful shutdown failed: ${exit}`)
  } catch (error) {
    await fs.writeFile(
      path.join(fixture, 'result.json'),
      JSON.stringify({ status: 'failed', application, checks, error: String(error), logs }, null, 2)
    )
    console.error(`Evidence: ${path.join(fixture, 'result.json')}`)
    throw error
  } finally {
    socket?.close()
    if (!exited) child.kill()
    await fs.writeFile(path.join(fixture, 'runtime.log'), logs)
  }
}
main().catch((error) => {
  console.error(error)
  process.exitCode = 1
})
