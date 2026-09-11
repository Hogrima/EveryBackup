import { test } from 'node:test'
import assert from 'node:assert/strict'
import { planBackup } from '../src/domain/planner'
import { file, manifest, task } from './helpers'

test('첫 Incremental / Differential은 전체 파일을 담는 Full이다', () => {
  for (const type of ['incremental', 'differential'] as const) {
    const plan = planBackup(task({ type }), [file('a', 'a'), file('b', 'b')])
    assert.equal(plan.type, 'full')
    assert.equal(plan.copy.length, 2)
  }
})
test('Incremental은 직전 성공 스냅샷, Differential은 Full과 비교한다', () => {
  const owner = task()
  const full = manifest(owner, [file('a', 'a'), file('b', 'b')])
  const previous = manifest(owner, [file('a', 'c'), file('b', 'b')], 'incremental')
  const current = [file('a', 'c'), file('b', 'd')]
  assert.deepEqual(
    planBackup(owner, current, previous, full).copy.map((f) => f.key),
    ['b']
  )
  assert.deepEqual(
    planBackup({ ...owner, type: 'differential' }, current, previous, full).copy.map((f) => f.key),
    ['a', 'b']
  )
})
test('삭제 기록도 타입에 맞는 기준점과 비교한다', () => {
  const owner = task()
  const full = manifest(owner, [file('a', 'a'), file('b', 'b')])
  const previous = manifest(owner, [file('a', 'a')], 'incremental')
  assert.deepEqual(planBackup(owner, [], previous, full).deleted, ['a'])
  assert.deepEqual(planBackup({ ...owner, type: 'differential' }, [], previous, full).deleted, [
    'a',
    'b'
  ])
})
test('원본·저장소·필터·압축 설정 변경은 새 Full을 요구한다', () => {
  const owner = task()
  const baseline = manifest(owner, [file('a', 'a')])
  for (const patch of [
    { sources: ['D:\\new'] },
    { destination: 'E:\\new' },
    { excludes: ['*.tmp'] },
    { compression: { format: 'zip' as const, level: 1 } }
  ]) {
    assert.equal(planBackup({ ...owner, ...patch }, [], baseline, baseline).type, 'full')
  }
})
test('주기 Full은 마지막 Full 이후 성공 실행 수를 센다', () => {
  const owner = task({ fullEvery: 3 })
  const baseline = manifest(owner, [])
  assert.equal(planBackup(owner, [], baseline, baseline, false, 1).type, 'incremental')
  assert.equal(planBackup(owner, [], baseline, baseline, false, 2).type, 'full')
  assert.equal(planBackup(owner, [], baseline, baseline, true, 0).type, 'full')
})
test('Dummy는 기준점과 파일을 생성하지 않는다', () => {
  const plan = planBackup(task({ type: 'dummy' }), [file('a', 'a')])
  assert.deepEqual(plan, { type: 'dummy', copy: [], deleted: [], baseline: undefined })
})
test('파일 크기와 시간이 같아도 해시가 바뀌면 복사한다', () => {
  const owner = task()
  const baseline = manifest(owner, [file('a', 'a')])
  assert.equal(planBackup(owner, [file('a', 'b')], baseline, baseline).copy.length, 1)
})
