import test from 'node:test'
import assert from 'node:assert/strict'
import path from 'node:path'
import { writeFile, readdir, access } from 'node:fs/promises'
import { fixture } from './helpers'
import { defaultSettings } from '../src/shared/schema'
import { extractArchive } from '../src/engine/archive'

// A tiny STORE-only ZIP fixture writer lets the test preserve deliberately unsafe names.
function zipFixture(name: string, value: string, unixMode = 0o100644): Buffer {
  const filename = Buffer.from(name, 'utf8')
  const data = Buffer.from(value, 'utf8')
  let crc = 0xffffffff
  for (const byte of data) {
    crc ^= byte
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0)
  }
  crc = (crc ^ 0xffffffff) >>> 0
  const local = Buffer.alloc(30)
  local.writeUInt32LE(0x04034b50)
  local.writeUInt16LE(20, 4)
  local.writeUInt16LE(0x800, 6)
  local.writeUInt32LE(crc, 14)
  local.writeUInt32LE(data.length, 18)
  local.writeUInt32LE(data.length, 22)
  local.writeUInt16LE(filename.length, 26)
  const central = Buffer.alloc(46)
  central.writeUInt32LE(0x02014b50)
  central.writeUInt16LE(0x0314, 4)
  central.writeUInt16LE(20, 6)
  central.writeUInt16LE(0x800, 8)
  central.writeUInt32LE(crc, 16)
  central.writeUInt32LE(data.length, 20)
  central.writeUInt32LE(data.length, 24)
  central.writeUInt16LE(filename.length, 28)
  central.writeUInt32LE((unixMode << 16) >>> 0, 38)
  const end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(1, 8)
  end.writeUInt16LE(1, 10)
  end.writeUInt32LE(central.length + filename.length, 12)
  end.writeUInt32LE(local.length + filename.length + data.length, 16)
  return Buffer.concat([local, filename, data, central, filename, end])
}

for (const [name, mode] of [
  ['../escaped.txt', 0o100644],
  ['data/s000/link', 0o120777]
] as const)
  test(`압축 해제 전에 위험한 ZIP 엔트리를 거부한다: ${name}`, async () => {
    const f = await fixture()
    try {
      const archive = path.join(f.root, 'unsafe.zip')
      await writeFile(archive, zipFixture(name, '../escaped.txt', mode))
      await assert.rejects(
        extractArchive(
          defaultSettings.sevenZipPath,
          archive,
          f.destination,
          new AbortController().signal
        ),
        /상대 경로|링크/
      )
      assert.deepEqual(await readdir(f.destination), [])
      await assert.rejects(access(path.join(f.root, 'escaped.txt')))
    } finally {
      await f.cleanup()
    }
  })
