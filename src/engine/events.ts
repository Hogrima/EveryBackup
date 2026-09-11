import path from 'node:path'
import { spawn } from 'node:child_process'
import type { EventAction } from '../domain/ports'

export interface EventExecutionResult {
  action: EventAction
  success: boolean
  exitCode?: number
  durationMs: number
  message: string
}

export async function executeEvent(
  action: EventAction,
  signal: AbortSignal
): Promise<EventExecutionResult> {
  signal.throwIfAborted()
  const started = Date.now()
  let executable = action.executable ?? ''
  let args = action.args ?? []
  if (action.kind === 'service-start' || action.kind === 'service-stop') {
    if (process.platform !== 'win32' || !args[0])
      throw new Error('Windows 서비스 이름이 필요합니다.')
    executable = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'sc.exe')
    args = [action.kind === 'service-start' ? 'start' : 'stop', args[0]]
  } else if (action.kind !== 'execute') {
    throw new Error(`지원하지 않는 이벤트입니다: ${action.kind}`)
  }
  if (!path.isAbsolute(executable)) throw new Error('이벤트 실행 파일은 절대 경로여야 합니다.')
  const timeout = action.timeoutMs || 30000
  return new Promise((resolve, reject) => {
    let timedOut = false
    let spawnError: Error | undefined
    const child = spawn(executable, args, { shell: false, windowsHide: true, stdio: 'ignore' })
    const terminate = () => {
      if (process.platform === 'win32' && child.pid) {
        const killer = spawn(
          path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'taskkill.exe'),
          ['/PID', String(child.pid), '/T', '/F'],
          { shell: false, windowsHide: true, stdio: 'ignore' }
        )
        killer.on('error', () => child.kill())
        killer.on('close', (code) => {
          if (code !== 0) child.kill()
        })
      } else child.kill('SIGKILL')
    }
    const timer = setTimeout(() => {
      timedOut = true
      terminate()
    }, timeout)
    signal.addEventListener('abort', terminate, { once: true })
    // Covers cancellation between the preflight check and listener registration.
    if (signal.aborted) terminate()
    child.on('error', (error) => {
      spawnError = error
    })
    child.on('close', (code) => {
      clearTimeout(timer)
      signal.removeEventListener('abort', terminate)
      if (signal.aborted) {
        reject(signal.reason)
        return
      }
      const success = !timedOut && !spawnError && code === 0
      const message = timedOut
        ? `이벤트 실행 시간 초과 (${timeout}ms)`
        : spawnError
          ? `이벤트 실행 오류: ${spawnError.message}`
          : success
            ? '성공'
            : `이벤트 종료 코드: ${code}`
      if (!success && action.onFailure === 'abort')
        reject(new Error(`이벤트 실행 실패로 백업 중단: ${message}`))
      else
        resolve({
          action,
          success,
          exitCode: code ?? -1,
          durationMs: Date.now() - started,
          message
        })
    })
  })
}
