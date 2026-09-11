import path from 'node:path'
import { randomUUID } from 'node:crypto'
import { mkdir, readFile, unlink, open } from 'node:fs/promises'
import type { SecretStore } from '../../domain/ports'
import { powershellJson } from './powershell'
import { assertPlainPath } from '../../engine/filesystem'

/** Persistent CurrentUser DPAPI vault. The host profile directory must belong to the user. */
export class SecureSecretStore implements SecretStore {
  constructor(private readonly directory: string) {
    if (!path.isAbsolute(directory)) throw new Error('자격 증명 저장소는 절대 경로여야 합니다.')
  }
  private file(reference: string) {
    if (!/^sec_[0-9a-f-]{36}$/.test(reference)) throw new Error('자격 증명 참조가 잘못되었습니다.')
    return path.join(this.directory, `${reference}.dpapi`)
  }
  async put(secret: string): Promise<string> {
    if (!secret || Buffer.byteLength(secret, 'utf8') > 65536)
      throw new Error('자격 증명 길이가 잘못되었습니다.')
    await mkdir(this.directory, { recursive: true })
    await assertPlainPath(this.directory)
    const protectedBlob = await powershellJson<string>(
      `
      Add-Type -AssemblyName System.Security
      $bytes=[Text.Encoding]::UTF8.GetBytes([string]$request.value)
      $encrypted=[Security.Cryptography.ProtectedData]::Protect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)
      [Convert]::ToBase64String($encrypted)
    `,
      { value: secret }
    )
    const reference = `sec_${randomUUID()}`
    const file = await open(this.file(reference), 'wx', 0o600)
    try {
      await file.writeFile(protectedBlob, 'utf8')
      await file.sync()
    } finally {
      await file.close()
    }
    return reference
  }
  async get(reference: string): Promise<string> {
    let blob: string
    try {
      await assertPlainPath(this.file(reference))
      blob = await readFile(this.file(reference), 'utf8')
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT')
        throw new Error('자격 증명 참조를 찾을 수 없습니다.')
      throw error
    }
    return powershellJson<string>(
      `
      Add-Type -AssemblyName System.Security
      $bytes=[Convert]::FromBase64String([string]$request.value)
      [Text.Encoding]::UTF8.GetString([Security.Cryptography.ProtectedData]::Unprotect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser))
    `,
      { value: blob }
    )
  }
  async remove(reference: string): Promise<void> {
    await assertPlainPath(this.directory)
    await unlink(this.file(reference)).catch((error) => {
      if (error.code !== 'ENOENT') throw error
    })
  }
}
