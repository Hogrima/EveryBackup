import path from 'node:path'
import { spawn } from 'node:child_process'

/** Fixed scripts only. Payload is sent through stdin, never shell arguments. */
export async function powershellJson<T>(
  script: string,
  payload: unknown,
  signal?: AbortSignal
): Promise<T> {
  if (process.platform !== 'win32') throw new Error('Windows 전용 기능입니다.')
  const code = `$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $request=([Console]::In.ReadToEnd() | ConvertFrom-Json); & { ${script} } | ConvertTo-Json -Compress -Depth 20`
  return new Promise((resolve, reject) => {
    const child = spawn(
      path.join(
        process.env.SystemRoot || 'C:\\Windows',
        'System32',
        'WindowsPowerShell',
        'v1.0',
        'powershell.exe'
      ),
      [
        '-NoLogo',
        '-NoProfile',
        '-NonInteractive',
        '-EncodedCommand',
        Buffer.from(code, 'utf16le').toString('base64')
      ],
      { windowsHide: true, shell: false, signal }
    )
    const output: Buffer[] = []
    let size = 0
    let timeout = false
    const timer = setTimeout(() => {
      timeout = true
      child.kill()
    }, 30000)
    child.stdout.on('data', (chunk: Buffer) => {
      size += chunk.length
      if (size > 4 * 1024 * 1024) child.kill()
      else output.push(chunk)
    })
    child.stderr.resume() // Do not expose plaintext payload through PowerShell diagnostics.
    child.stdin.on('error', () => {})
    child.on('error', (error) => {
      clearTimeout(timer)
      reject(error)
    })
    child.on('close', (exitCode) => {
      clearTimeout(timer)
      if (timeout || exitCode !== 0 || size > 4 * 1024 * 1024) {
        reject(new Error('Windows 보안 도우미 실행에 실패했습니다. 계정과 권한을 확인하세요.'))
        return
      }
      try {
        resolve(
          JSON.parse(
            Buffer.concat(output)
              .toString('utf8')
              .replace(/^\uFEFF/, '')
              .trim()
          ) as T
        )
      } catch {
        reject(new Error('Windows 보안 도우미 응답이 잘못되었습니다.'))
      }
    })
    child.stdin.end(JSON.stringify(payload))
  })
}
