import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import type { ServiceHost } from '../../domain/ports'

const execFileAsync = promisify(execFile)

export const EVERYBACKUP_SERVICE_NAME = 'EveryBackupService'
export const EVERYBACKUP_PIPE_NAME = '\\\\.\\pipe\\EveryBackupServicePipe'

/**
 * Windows Service Controller adapter.
 * Manages headless background service execution for pre-login backups.
 */
export class WindowsServiceManager implements ServiceHost {
  constructor(private readonly serviceName = EVERYBACKUP_SERVICE_NAME) {}

  async status(): Promise<'not-installed' | 'stopped' | 'running'> {
    if (process.platform !== 'win32') {
      return 'not-installed'
    }

    try {
      const { stdout } = await execFileAsync('sc.exe', ['query', this.serviceName], {
        windowsHide: true
      })
      if (stdout.includes('RUNNING')) return 'running'
      if (stdout.includes('STOPPED')) return 'stopped'
      return 'stopped'
    } catch (err: any) {
      // 1060 = The specified service does not exist as an installed service.
      if (String(err).includes('1060') || (err.code && err.code === 1060)) {
        return 'not-installed'
      }
      return 'not-installed'
    }
  }

  async install(binPath?: string): Promise<void> {
    if (process.platform !== 'win32') {
      throw new Error('Windows 서비스는 Windows 환경에서만 설치할 수 있습니다.')
    }
    const current = await this.status()
    if (current !== 'not-installed') {
      throw new Error('서비스가 이미 설치되어 있습니다.')
    }
    if (!binPath) {
      throw new Error('서비스 실행 파일 경로를 지정해야 합니다.')
    }

    await execFileAsync(
      'sc.exe',
      [
        'create',
        this.serviceName,
        `binPath= "${binPath}"`,
        'start= auto',
        'DisplayName= "EveryBackup Service"'
      ],
      { windowsHide: true }
    )
  }

  async start(): Promise<void> {
    if (process.platform !== 'win32') throw new Error('Windows 전용 기능입니다.')
    await execFileAsync('sc.exe', ['start', this.serviceName], { windowsHide: true })
  }

  async stop(): Promise<void> {
    if (process.platform !== 'win32') throw new Error('Windows 전용 기능입니다.')
    await execFileAsync('sc.exe', ['stop', this.serviceName], { windowsHide: true })
  }

  async uninstall(): Promise<void> {
    if (process.platform !== 'win32') throw new Error('Windows 전용 기능입니다.')
    const current = await this.status()
    if (current === 'not-installed') return

    if (current === 'running') {
      await this.stop().catch(() => {})
    }

    await execFileAsync('sc.exe', ['delete', this.serviceName], { windowsHide: true })
  }
}
