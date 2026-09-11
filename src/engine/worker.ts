import { parentPort, workerData } from 'node:worker_threads'
import { executeBackup, type BackupInput } from './backup'
import { executeRestore } from './restore'

const controller = new AbortController()
parentPort?.on('message', (message) => {
  if (message === 'cancel') controller.abort()
})
const operation =
  workerData.kind === 'restore'
    ? executeRestore(workerData.runId, {
        ...workerData.options,
        signal: controller.signal,
        onProgress: (phase: string, files: number, total: number) =>
          parentPort?.postMessage({
            kind: 'progress',
            progress: { taskId: workerData.taskId, phase, files, total, bytes: 0 }
          })
      })
    : executeBackup(workerData as BackupInput, controller.signal, (progress) =>
        parentPort?.postMessage({ kind: 'progress', progress })
      )
operation
  .then((result) => parentPort?.postMessage({ kind: 'result', result }))
  .catch((error) =>
    parentPort?.postMessage({
      kind: 'error',
      cancelled: controller.signal.aborted,
      message: error instanceof Error ? error.message : String(error)
    })
  )
  .finally(() => parentPort?.close())
