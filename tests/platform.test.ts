import test from 'node:test'
import assert from 'node:assert/strict'
import { WindowsVssProvider } from '../src/platform/windows/vss'
import { WindowsServiceManager } from '../src/platform/windows/service'
import { SecureSecretStore } from '../src/platform/windows/secrets'
import { fixture } from './helpers'
import path from 'node:path'
import { readFile } from 'node:fs/promises'

test('보안 자격 증명 저장소: 평문 노출 없이 암호화 및 복호화 무결성 검증', async () => {
  const f = await fixture()
  try {
    const directory = path.join(f.root, 'secrets')
    const store = new SecureSecretStore(directory)
    const secretText = 'SuperSecretBackupPassword123!@#'

    const ref = await store.put(secretText)
    assert.ok(ref.startsWith('sec_'))
    assert.notEqual(ref, secretText)

    const retrieved = await store.get(ref)
    assert.equal(retrieved, secretText)
    assert.equal(await new SecureSecretStore(directory).get(ref), secretText)
    assert.equal(
      (await readFile(path.join(directory, `${ref}.dpapi`), 'utf8')).includes(secretText),
      false
    )

    await store.remove(ref)
    await assert.rejects(store.get(ref), /찾을 수 없습니다/)
  } finally {
    await f.cleanup()
  }
})

test('Windows 서비스 매니저: 서비스 상태 조회 인터페이스 검증', async () => {
  const serviceManager = new WindowsServiceManager('NonExistentTestService')
  const status = await serviceManager.status()
  assert.ok(['not-installed', 'stopped', 'running'].includes(status))
})

test('VSS 스냅샷 프로바이더: 지원 여부 조회 및 안전 인터페이스 검증', async () => {
  const vss = new WindowsVssProvider()
  const supported = await vss.isSupported()
  assert.equal(typeof supported, 'boolean')
})
