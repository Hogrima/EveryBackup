import { Worker } from 'node:worker_threads'
import { randomUUID } from 'node:crypto'
import path from 'node:path'
import { EventEmitter } from 'node:events'
import { nextOccurrence } from '../domain/schedule'
import type { BackupRun, Progress } from '../shared/schema'
import type { BackupResult } from '../engine/backup'
import { StateStore } from './store'
import type { RestoreResult } from '../engine/restore'
import { loadRunManifests } from './manifests'
import { applyRetention } from './retention'

export class Coordinator extends EventEmitter {
  private worker?: Worker
  private busy = false
  private timer?: ReturnType<typeof setInterval>
  private pending: Promise<void> = Promise.resolve()
  private operationAbort?: AbortController
  private stopping = false
  private faulted = false
  constructor(readonly store: StateStore) {
    super()
  }
  get isBusy(): boolean {
    return this.busy
  }
  publish(): void {
    this.emit('state', this.store.snapshot)
  }
  start(): void {
    this.timer = setInterval(() => {
      void this.tick().catch((error) => this.emit('fault', String(error)))
    }, 15000)
    void this.tick().catch((error) => this.emit('fault', String(error)))
  }
  private async tick(): Promise<void> {
    if (this.busy || this.stopping || this.faulted) return
    const state = this.store.snapshot
    const due = state.tasks
      .filter(
        (task) =>
          task.enabled &&
          state.nextRuns[task.id] &&
          +new Date(state.nextRuns[task.id]!) <= Date.now()
      )
      .sort((a, b) => state.nextRuns[a.id]!.localeCompare(state.nextRuns[b.id]!))[0]
    if (due) await this.run(due.id, false, true)
  }
  async run(id: string, forceFull = false, scheduled = false): Promise<void> {
    if (this.busy || this.stopping || this.faulted)
      throw new Error('다른 작업이 실행 중이거나 실행기가 중지되었습니다.')
    const task = this.store.snapshot.tasks.find((item) => item.id === id)
    if (!task) throw new Error('작업을 찾을 수 없습니다.')
    this.busy = true
    try {
      const run: BackupRun = {
        id: randomUUID(),
        taskId: id,
        taskName: task.name,
        requestedType: task.type,
        effectiveType: task.type,
        status: 'running',
        startedAt: new Date().toISOString(),
        files: 0,
        bytes: 0,
        message: '백업 준비 중'
      }
      await this.store.update((state) => {
        state.runs.push(run)
        // Persist a coalesced occurrence before launching. A crash records interrupted, not success.
        if (scheduled) state.nextRuns[id] = nextOccurrence(task.schedule, new Date())
      })
      this.publish()
      let settled = false
      let finish!: () => void
      this.pending = new Promise((resolve) => {
        finish = resolve
      })
      const complete = async (patch: Partial<BackupRun>) => {
        if (settled) return
        settled = true
        try {
          await this.store.update((state) => {
            const record = state.runs.find((item) => item.id === run.id)!
            Object.assign(record, patch, { finishedAt: new Date().toISOString() })
          })
          if (patch.status === 'succeeded' && task.retention?.enabled && task.type !== 'dummy') {
            try {
              const retained = await applyRetention(this.store, task.id)
              if (retained.count)
                await this.store.update((state) => {
                  const record = state.runs.find((item) => item.id === run.id)!
                  record.message += ` · ${retained.message}`
                })
            } catch (error) {
              await this.store.update((state) => {
                state.runs.find((item) => item.id === run.id)!.message +=
                  ` · 보관 정리 중단: ${String(error)}`
              })
            }
          }
          this.publish()
          this.emit(
            'complete',
            this.store.snapshot.runs.find((item) => item.id === run.id)
          )
        } catch (error) {
          this.faulted = true
          this.emit('fault', `실행 결과 저장 실패: ${String(error)}`)
        } finally {
          this.busy = false
          this.worker = undefined
          this.emit('progress', null)
          finish()
        }
      }
      try {
        this.worker = new Worker(path.join(__dirname, 'worker.js'), {
          workerData: {
            task,
            run,
            history: this.store.snapshot.runs,
            settings: this.store.snapshot.settings,
            forceFull
          }
        })
        this.worker.on(
          'message',
          (message: {
            kind: string
            progress?: Progress
            result?: BackupResult
            cancelled?: boolean
            message?: string
          }) => {
            if (message.kind === 'progress') this.emit('progress', message.progress)
            else if (message.kind === 'result')
              void complete({ ...message.result!, status: 'succeeded' })
            else if (message.kind === 'error')
              void complete({
                status: message.cancelled ? 'cancelled' : 'failed',
                message: message.message || '백업 오류'
              })
          }
        )
        this.worker.on('error', (error) => {
          void complete({ status: 'failed', message: error.message })
        })
        this.worker.on('exit', (code) => {
          if (!settled)
            void complete({
              status: 'failed',
              message: `백업 엔진이 예기치 않게 종료되었습니다 (${code}).`
            })
        })
      } catch (error) {
        await complete({ status: 'failed', message: String(error) })
      }
    } catch (error) {
      this.busy = false
      throw error
    }
  }
  cancel(): void {
    this.operationAbort?.abort()
    this.worker?.postMessage('cancel')
  }
  async exclusive<T>(operation: (signal: AbortSignal) => Promise<T>): Promise<T> {
    if (this.busy || this.stopping || this.faulted)
      throw new Error('다른 작업이 실행 중이거나 실행기가 중지되었습니다.')
    this.busy = true
    const controller = new AbortController()
    this.operationAbort = controller
    this.emit('progress', { taskId: '', phase: '작업 준비', files: 0, total: 0, bytes: 0 })
    const execution = (async () => {
      try {
        return await operation(controller.signal)
      } finally {
        this.busy = false
        this.operationAbort = undefined
        this.worker = undefined
        this.emit('progress', null)
      }
    })()
    this.pending = execution.then(
      () => {},
      () => {}
    )
    return execution
  }
  async restore(runId: string, targetDirectory: string): Promise<RestoreResult> {
    return this.exclusive(async (signal) => {
      const run = this.store.snapshot.runs.find((item) => item.id === runId)
      if (!run || run.status !== 'succeeded')
        throw new Error('복원할 성공 백업을 찾을 수 없습니다.')
      const manifestMap = await loadRunManifests(this.store.snapshot.runs, run.taskId)
      signal.throwIfAborted()
      return new Promise<RestoreResult>((resolve, reject) => {
        let finished = false
        this.worker = new Worker(path.join(__dirname, 'worker.js'), {
          workerData: {
            kind: 'restore',
            runId,
            taskId: run.taskId,
            options: {
              targetDirectory,
              manifestMap,
              sevenZipPath: this.store.snapshot.settings.sevenZipPath
            }
          }
        })
        this.worker.on('message', (message) => {
          if (message.kind === 'progress') this.emit('progress', message.progress)
          else if (message.kind === 'result') {
            finished = true
            resolve(message.result)
          } else if (message.kind === 'error') {
            finished = true
            reject(new Error(message.message))
          }
        })
        this.worker.on('error', reject)
        this.worker.on('exit', (code) => {
          if (!finished) reject(new Error(`복원 엔진 종료 (${code})`))
        })
      })
    })
  }
  async stop(): Promise<void> {
    this.stopping = true
    clearInterval(this.timer)
    this.cancel()
    await this.pending
  }
}
