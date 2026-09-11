import { test } from 'node:test'
import assert from 'node:assert/strict'
import { nextOccurrence } from '../src/domain/schedule'
import { scheduleSchema } from '../src/shared/schema'
const after = new Date(2026, 8, 11, 12, 0)
test('수동과 만료된 한 번 스케줄은 다음 실행이 없다', () => {
  assert.equal(nextOccurrence({ kind: 'manual' }, after), null)
  assert.equal(nextOccurrence({ kind: 'once', at: after.toISOString() }, after), null)
})
test('간격·매일·매주 스케줄의 다음 시각을 계산한다', () => {
  assert.equal(
    nextOccurrence({ kind: 'interval', minutes: 30 }, after),
    new Date(+after + 1800000).toISOString()
  )
  assert.equal(
    nextOccurrence({ kind: 'daily', time: '12:00' }, after),
    new Date(2026, 8, 12, 12).toISOString()
  )
  assert.equal(
    nextOccurrence({ kind: 'weekly', time: '09:00', days: [1] }, after),
    new Date(2026, 8, 14, 9).toISOString()
  )
})
test('31일이 없는 달을 건너뛴다', () => {
  assert.equal(
    nextOccurrence({ kind: 'monthly', day: 31, time: '09:00' }, after),
    new Date(2026, 9, 31, 9).toISOString()
  )
})
test('매년 2월 29일은 다음 윤년으로 넘어간다', () => {
  assert.equal(
    nextOccurrence({ kind: 'yearly', month: 2, day: 29, time: '09:00' }, after),
    new Date(2028, 1, 29, 9).toISOString()
  )
})
test('존재하지 않는 연간 날짜는 설정 단계에서 거부한다', () => {
  assert.equal(
    scheduleSchema.safeParse({ kind: 'yearly', month: 2, day: 30, time: '09:00' }).success,
    false
  )
  assert.equal(
    scheduleSchema.safeParse({ kind: 'yearly', month: 2, day: 29, time: '09:00' }).success,
    true
  )
})
