import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  Menu,
  nativeImage,
  net,
  Notification,
  protocol,
  Tray
} from 'electron'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { z } from 'zod'
import { readFile } from 'node:fs/promises'
import {
  taskSchema,
  settingsSchema,
  manifestSchema,
  restoreRunsQuerySchema,
  type BackupRun,
  type Manifest
} from '../shared/schema'
import { StateStore } from './store'
import { Coordinator } from './coordinator'
import { nextOccurrence } from '../domain/schedule'
import { isWithin } from '../engine/filesystem'
import { planRestore } from '../domain/restore-plan'
import { loadRunManifests } from './manifests'
import { retentionContext, applyRetention, reconcileQuarantine } from './retention'
import { mkdirSync } from 'node:fs'
import { commitSettings } from './settings'

protocol.registerSchemesAsPrivileged([
  { scheme: 'everybackup', privileges: { standard: true, secure: true, supportFetchAPI: true } }
])
app.setName('EveryBackup')
// Explicit process-local integration profile; never touches the user's normal profile/autorun.
const testProfile = process.env.EVERYBACKUP_TEST_PROFILE
if (testProfile) {
  if (!path.isAbsolute(testProfile) || !testProfile.split(path.sep).includes('.test-data'))
    throw new Error('검증 프로필은 .test-data 안의 절대 경로여야 합니다.')
  mkdirSync(testProfile, { recursive: true })
  app.setPath('userData', testProfile)
  const session = path.join(testProfile, 'session')
  mkdirSync(session, { recursive: true })
  app.setPath('sessionData', session)
}
let window: BrowserWindow | null = null
let tray: Tray | null = null
let coordinator: Coordinator | undefined
let quitting = false
let shutdownStarted = false
const developmentUrl = app.isPackaged ? undefined : process.env.ELECTRON_RENDERER_URL
const rendererUrl = new URL(developmentUrl || 'everybackup://app/index.html').href

if (!app.requestSingleInstanceLock()) app.quit()
else {
  app.on('second-instance', (_event, args) => {
    if (args.includes('--hidden')) return
    window?.show()
    window?.focus()
  })
  app
    .whenReady()
    .then(async () => {
      app.setAppUserModelId('kr.everybackup.desktop')
      const store = new StateStore(path.join(app.getPath('userData'), 'data'))
      await store.init()
      await reconcileQuarantine(store)
      coordinator = new Coordinator(store)
      const rendererRoot = path.join(__dirname, '../renderer')
      protocol.handle('everybackup', (request) => {
        const url = new URL(request.url)
        const file = path.resolve(rendererRoot, `.${decodeURIComponent(url.pathname)}`)
        if (url.hostname !== 'app' || !isWithin(rendererRoot, file))
          return new Response('Forbidden', { status: 403 })
        return net.fetch(pathToFileURL(file).href)
      })
      const iconPath = app.isPackaged
        ? path.join(process.resourcesPath, 'icon.png')
        : path.join(__dirname, '../../resources/icon.png')
      window = new BrowserWindow({
        title: '에브리백업',
        width: 1380,
        height: 900,
        minWidth: 1050,
        minHeight: 720,
        backgroundColor: '#f5f7fa',
        icon: iconPath,
        show: !(store.snapshot.settings.startMinimized || process.argv.includes('--hidden')),
        webPreferences: {
          preload: path.join(__dirname, '../preload/index.js'),
          contextIsolation: true,
          sandbox: true,
          nodeIntegration: false
        }
      })
      Menu.setApplicationMenu(null)
      window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
      window.webContents.on('will-navigate', (event) => event.preventDefault())
      window.webContents.session.setPermissionRequestHandler(
        (_webContents, _permission, callback) => callback(false)
      )
      window.on('close', (event) => {
        if (!quitting && store.snapshot.settings.closeToTray) {
          event.preventDefault()
          window?.hide()
        } else if (!quitting) {
          event.preventDefault()
          app.quit()
        }
      })
      tray = new Tray(nativeImage.createFromPath(iconPath))
      tray.setToolTip('에브리백업 · 백업 스케줄 실행 중')
      tray.setContextMenu(
        Menu.buildFromTemplate([
          { label: '에브리백업 열기', click: () => window?.show() },
          { type: 'separator' },
          { label: '종료', click: () => app.quit() }
        ])
      )
      tray.on('double-click', () => window?.show())

      const handle = (channel: string, handler: (...args: unknown[]) => unknown) => {
        ipcMain.handle(channel, (event, ...args) => {
          if (
            event.sender !== window?.webContents ||
            event.senderFrame !== window.webContents.mainFrame ||
            event.senderFrame.url.split('#')[0] !== rendererUrl
          )
            throw new Error('허용되지 않은 IPC 요청입니다.')
          return handler(...args)
        })
      }
      const assertIdle = () => {
        if (coordinator!.isBusy) throw new Error('백업 완료 후 설정을 변경하세요.')
      }
      handle('state:get', () => store.snapshot)
      handle('app:info', () => ({
        version: app.getVersion(),
        packaged: app.isPackaged,
        electron: process.versions.electron
      }))
      handle('runs:pin', async (idValue, pinnedValue) => {
        assertIdle()
        const id = z.uuid().parse(idValue)
        const pinned = z.boolean().parse(pinnedValue)
        await store.update((state) => {
          const run = state.runs.find((item) => item.id === id)
          if (!run || run.status !== 'succeeded' || run.effectiveType === 'dummy')
            throw new Error('고정할 백업을 찾을 수 없습니다.')
          run.pinned = pinned
        })
        coordinator!.publish()
        return store.snapshot
      })
      handle('retention:preview', async (idValue) => {
        const id = z.uuid().parse(idValue)
        return coordinator!.exclusive(async () => {
          const context = await retentionContext(store, id)
          return {
            taskId: id,
            token: context.token,
            keep: context.plan.keepRunIds,
            remove: context.plan.deleteRunIds
          }
        })
      })
      handle('retention:execute', async (idValue, tokenValue) => {
        const id = z.uuid().parse(idValue)
        const token = z
          .string()
          .regex(/^[a-f0-9]{64}$/)
          .parse(tokenValue)
        return coordinator!.exclusive(async () => {
          const result = await applyRetention(store, id, token)
          coordinator!.publish()
          return result
        })
      })
      handle('tasks:save', async (value) => {
        assertIdle()
        const task = taskSchema.parse(value)
        const now = new Date().toISOString()
        await store.update((state) => {
          const index = state.tasks.findIndex((item) => item.id === task.id)
          const old = state.tasks[index]
          if (
            task.schedule.kind === 'once' &&
            +new Date(task.schedule.at) <= Date.now() &&
            (!old || JSON.stringify(old.schedule) !== JSON.stringify(task.schedule))
          ) {
            throw new Error('한 번 실행 스케줄은 미래 일시를 지정하세요.')
          }
          const next = { ...task, createdAt: old?.createdAt ?? now, updatedAt: now }
          if (index < 0) state.tasks.push(next)
          else state.tasks[index] = next
          if (
            !old ||
            old.enabled !== task.enabled ||
            JSON.stringify(old.schedule) !== JSON.stringify(task.schedule)
          ) {
            state.nextRuns[task.id] = task.enabled
              ? nextOccurrence(task.schedule, new Date())
              : null
          }
        })
        coordinator!.publish()
        return store.snapshot
      })
      handle('tasks:delete', async (value) => {
        assertIdle()
        const id = z.uuid().parse(value)
        await store.update((state) => {
          state.tasks = state.tasks.filter((task) => task.id !== id)
          delete state.nextRuns[id]
        })
        coordinator!.publish()
        return store.snapshot
      })
      handle('tasks:run', (id, forceFull) =>
        coordinator!.run(z.uuid().parse(id), z.boolean().parse(forceFull ?? false))
      )
      handle('runs:cancel', () => coordinator!.cancel())
      handle('settings:save', async (value) => {
        assertIdle()
        const settings = settingsSchema.parse(value)
        if (!app.isPackaged && settings.launchAtLogin)
          throw new Error('자동 실행 등록은 설치된 앱에서 사용할 수 있습니다.')
        await commitSettings(
          store.snapshot.settings,
          settings,
          (desired) => {
            if (process.platform === 'win32' && app.isPackaged && !testProfile)
              app.setLoginItemSettings({
                openAtLogin: desired.launchAtLogin,
                path: process.execPath,
                args: desired.startMinimized ? ['--hidden'] : []
              })
          },
          (desired) =>
            store.update((state) => {
              state.settings = desired
            })
        )
        coordinator!.publish()
        return store.snapshot
      })
      handle('dialog:path', async (value) => {
        const kind = z
          .enum(['source', 'sourceFile', 'destination', 'executable', 'eventExecutable', 'restore'])
          .parse(value)
        const result = await dialog.showOpenDialog(window!, {
          title:
            kind === 'executable'
              ? '7z.exe 선택'
              : kind === 'eventExecutable'
                ? '이벤트 실행 파일 선택'
                : kind === 'sourceFile'
                  ? '백업 원본 파일 선택'
                  : kind === 'source'
                    ? '백업 원본 폴더 선택'
                    : kind === 'destination'
                      ? '백업 저장 폴더 선택'
                      : '복원 대상 폴더 선택',
          properties: ['executable', 'eventExecutable', 'sourceFile'].includes(kind)
            ? ['openFile']
            : ['openDirectory', 'createDirectory'],
          ...(kind === 'executable' ? { filters: [{ name: '7-Zip', extensions: ['exe'] }] } : {})
        })
        return result.canceled ? null : result.filePaths[0]
      })

      handle('restore:list', (value) => {
        const query = restoreRunsQuerySchema.parse(value)
        return store.listRestoreRuns(query)
      })

      handle('restore:preview', async (runIdValue) => {
        const runId = z.uuid().parse(runIdValue)
        const run = store.snapshot.runs.find((r) => r.id === runId)
        if (!run) throw new Error('백업 실행 기록을 찾을 수 없습니다.')
        const manifestMap = await loadRunManifests(store.snapshot.runs, run.taskId)
        const manifestsOnly = new Map<string, Manifest>()
        for (const [id, item] of manifestMap.entries()) manifestsOnly.set(id, item.manifest)
        const plan = planRestore(runId, manifestsOnly)
        return {
          runId,
          taskName: run.taskName,
          chainLength: plan.chain.length,
          totalFiles: plan.totalFiles,
          totalBytes: plan.totalBytes,
          chainTypes: plan.chain.map((m) => m.type)
        }
      })

      handle('restore:execute', async (runIdValue, targetDirectoryValue) => {
        assertIdle()
        const runId = z.uuid().parse(runIdValue)
        const targetDirectory = z.string().min(1).parse(targetDirectoryValue)
        const result = await coordinator!.restore(runId, targetDirectory)
        return {
          success: true,
          totalFiles: result.totalFiles,
          totalBytes: result.totalBytes,
          targetDirectory: result.targetDirectory,
          message: result.message
        }
      })
      coordinator.on('state', (state) => window?.webContents.send('state:changed', state))
      coordinator.on('progress', (progress) => window?.webContents.send('run:progress', progress))
      coordinator.on('complete', (run: BackupRun) => {
        if (store.snapshot.settings.notifications && Notification.isSupported()) {
          new Notification({
            title: `${run.taskName} · ${run.status === 'succeeded' ? '완료' : '확인 필요'}`,
            body: run.message
          }).show()
        }
      })
      coordinator.on('fault', (message) => {
        void dialog.showMessageBox({ type: 'error', title: '에브리백업', message })
      })
      await window.loadURL(rendererUrl)
      coordinator.start()
    })
    .catch((error) => {
      dialog.showErrorBox('에브리백업 시작 실패', String(error))
      quitting = true
      app.quit()
    })
  app.on('before-quit', (event) => {
    if (quitting) return
    event.preventDefault()
    if (shutdownStarted) return
    shutdownStarted = true
    void (coordinator?.stop() ?? Promise.resolve()).finally(() => {
      quitting = true
      tray?.destroy()
      app.quit()
    })
  })
}
