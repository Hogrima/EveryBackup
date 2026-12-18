/** Read-only product review. Probes intentionally confirm current defects, not correctness. */
import assert from 'node:assert/strict'
import path from 'node:path'
import { writeFile, readFile, readdir, access } from 'node:fs/promises'
import { performance } from 'node:perf_hooks'
import { fixture, run } from '../tests/helpers'
import { executeBackup } from '../src/engine/backup'
import { executeRestore } from '../src/engine/restore'
import { planRestore } from '../src/domain/restore-plan'
import { loadRunManifests } from '../src/main/manifests'
import { StateStore } from '../src/main/store'
import { openDatabase } from '../src/storage/database'
import { nextOccurrence } from '../src/domain/schedule'
import {
  defaultSettings,
  scheduleSchema,
  manifestSchema,
  type BackupRun,
  type BackupTask,
  type Manifest
} from '../src/shared/schema'

type Evidence = { id: string; observation: string; details: unknown }
const evidence: Evidence[] = []
async function createBackup(owner: BackupTask, history: BackupRun[] = []) {
  const record = run(owner)
  const result = await executeBackup(
    { task: owner, run: record, history, settings: defaultSettings, forceFull: false },
    new AbortController().signal,
    () => {}
  )
  const complete: BackupRun = { ...record, ...result, status: 'succeeded' }
  const manifest = manifestSchema.parse(JSON.parse(await readFile(complete.manifestPath!, 'utf8')))
  return { complete, manifest, directory: path.dirname(complete.manifestPath!) }
}
async function probe(id: string, operation: () => Promise<Omit<Evidence, 'id'>>) {
  const result = { id, ...(await operation()) }
  evidence.push(result)
  console.log(JSON.stringify(result))
}

async function main() {
  await probe('S01', async () => {
    const f = await fixture()
    try {
      await writeFile(path.join(f.source, 'document.txt'), 'healthy backup')
      const owner: BackupTask = { ...f.owner, type: 'full' }
      const first = await createBackup(owner)
      const latest = await createBackup(owner, [first.complete])
      await writeFile(first.complete.manifestPath!, '{broken historical manifest')
      let error = ''
      try {
        await loadRunManifests([first.complete, latest.complete], owner.id)
      } catch (caught) {
        error = String(caught)
      }
      assert.ok(error, 'Expected history-wide load to reject a broken unrelated Full')
      const target = path.join(f.root, 'isolated-latest-restore')
      const outcome = await executeRestore(latest.complete.id, {
        targetDirectory: target,
        manifestMap: new Map([
          [latest.complete.id, { manifest: latest.manifest, directory: latest.directory }]
        ])
      })
      assert.equal(
        await readFile(path.join(target, 's000', 'document.txt'), 'utf8'),
        'healthy backup'
      )
      return {
        observation:
          'Unrelated corrupt Full blocks global manifest load; isolated latest Full restores correctly',
        details: { globalLoadError: error, latestAloneVerified: outcome.verified }
      }
    } finally {
      await f.cleanup()
    }
  })

  await probe('S02', async () => {
    const f = await fixture()
    try {
      await writeFile(path.join(f.source, 'document.txt'), 'unchanged source')
      const current = await createBackup(f.owner)
      const target = path.join(f.source, 'new-restore-inside-source')
      const outcome = await executeRestore(current.complete.id, {
        targetDirectory: target,
        manifestMap: new Map([
          [current.complete.id, { manifest: current.manifest, directory: current.directory }]
        ])
      })
      await access(path.join(target, 's000', 'document.txt'))
      return {
        observation: 'Restore creates a new subtree inside the original source folder',
        details: {
          verified: outcome.verified,
          sourceOriginalContent: await readFile(path.join(f.source, 'document.txt'), 'utf8'),
          restoredSubtreeExists: true
        }
      }
    } finally {
      await f.cleanup()
    }
  })

  await probe('S03', async () => {
    const f = await fixture()
    try {
      await writeFile(path.join(f.source, 'document.txt'), 'still on disk')
      const first = await createBackup(f.owner)
      const broken: Manifest = { ...first.manifest, copied: [] }
      await writeFile(first.complete.manifestPath!, JSON.stringify(broken))
      const latest = await createBackup(f.owner, [first.complete])
      let error = ''
      try {
        planRestore(
          latest.complete.id,
          new Map([
            [first.complete.id, broken],
            [latest.complete.id, latest.manifest]
          ])
        )
      } catch (caught) {
        error = String(caught)
      }
      assert.equal(latest.complete.status, 'succeeded')
      assert.equal(latest.complete.effectiveType, 'incremental')
      assert.ok(error, 'The malformed baseline should invalidate the resulting restore chain')
      return {
        observation:
          'Incremental reports success with a semantically invalid Full baseline, then restore planning rejects the new point',
        details: {
          status: latest.complete.status,
          effectiveType: latest.complete.effectiveType,
          copiedFiles: latest.manifest.copied.length,
          restoreError: error
        }
      }
    } finally {
      await f.cleanup()
    }
  })

  await probe('S04', async () => {
    const f = await fixture()
    try {
      await writeFile(path.join(f.source, 'document.txt'), 'committed before finally')
      const owner: BackupTask = {
        ...f.owner,
        events: [
          {
            stage: 'finally',
            kind: 'execute',
            executable: process.execPath,
            args: ['-e', 'process.exit(42)'],
            timeoutMs: 3000,
            onFailure: 'abort'
          }
        ]
      }
      const record = run(owner)
      let error = ''
      try {
        await executeBackup(
          { task: owner, run: record, history: [], settings: defaultSettings, forceFull: false },
          new AbortController().signal,
          () => {}
        )
      } catch (caught) {
        error = String(caught)
      }
      assert.ok(error.includes('42'))
      const ownedRoot = path.join(f.destination, 'EveryBackup', owner.id)
      const committed = (await readdir(ownedRoot)).filter(
        (name) => !name.startsWith('.') && name.endsWith(record.id)
      )
      assert.equal(committed.length, 1)
      await access(path.join(ownedRoot, committed[0], 'manifest.json'))
      await access(path.join(ownedRoot, committed[0], 'data', 's000', 'document.txt'))
      return {
        observation:
          'Finally failure rejects the whole run after a complete backup directory has already been committed',
        details: {
          runRejected: true,
          error,
          committedSets: committed.length,
          resultManifestReturned: false
        }
      }
    } finally {
      await f.cleanup()
    }
  })

  await probe('S05', async () => {
    const after = new Date(2026, 9, 24, 10, 0, 0)
    const legacy = scheduleSchema.parse({ kind: 'interval', minutes: 2880 })
    const actual = new Date(nextOccurrence(legacy, after)!)
    const oldExpected = new Date(+after + 2880 * 60000)
    assert.equal((+actual - +after) / 3600000, 14)
    return {
      observation:
        'Legacy 48-hour interval becomes next local midnight after default time-window parsing',
      details: {
        requestedHours: 48,
        actualHoursUntilNextRun: (+actual - +after) / 3600000,
        previousSemanticsNext: oldExpected.toISOString(),
        actualNext: actual.toISOString()
      }
    }
  })

  await probe('S06', async () => {
    const f = await fixture()
    const store = new StateStore(f.root)
    try {
      await store.init()
      await store.update((state) => {
        state.tasks.push(f.owner)
        for (let i = 0; i < 1000; i++)
          state.runs.push({ ...run(f.owner), status: 'failed', message: 'synthetic history row' })
      })
      const db = openDatabase(f.root)
      const count = () =>
        Number((db.prepare('SELECT total_changes() AS n').get() as { n: number }).n)
      const before = count()
      const started = performance.now()
      await store.update((state) => {
        state.settings.notifications = !state.settings.notifications
      })
      const elapsed = performance.now() - started
      const changed = count() - before
      assert.ok(changed >= 1000)
      return {
        observation: 'One settings change rewrites historical rows as well',
        details: {
          historyRows: 1000,
          sqliteRowChanges: changed,
          updateElapsedMs: Number(elapsed.toFixed(2)),
          timingIsSingleSyntheticSample: true
        }
      }
    } finally {
      store.close()
      await f.cleanup()
    }
  })

  await writeFile(
    path.resolve('.test-data', 'stability-review-2026-10-24.json'),
    JSON.stringify(
      {
        version: '1.0.1',
        reviewedAt: '2026-10-24',
        head: '224abec',
        note: 'Probes confirm present observations; they are not correctness passes.',
        evidence
      },
      null,
      2
    )
  )
}
main().catch((error) => {
  console.error(error)
  process.exitCode = 1
})
