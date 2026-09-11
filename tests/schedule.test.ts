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
    nextOccurrence({ kind: 'interval', minutes: 30, startTime: '00:00', endTime: '23:59' }, after),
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
test('지정 간격은 시작·종료 시간대 안에서 시작 시각 기준으로 반복한다', () => {
  const schedule = { kind: 'interval' as const, minutes: 60, startTime: '09:00', endTime: '18:00' }
  assert.equal(
    nextOccurrence(schedule, new Date(2026, 8, 11, 8, 30)),
    new Date(2026, 8, 11, 9).toISOString()
  )
  assert.equal(
    nextOccurrence(schedule, new Date(2026, 8, 11, 9, 30)),
    new Date(2026, 8, 11, 10).toISOString()
  )
  assert.equal(
    nextOccurrence(schedule, new Date(2026, 8, 11, 18)),
    new Date(2026, 8, 12, 9).toISOString()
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
  assert.equal(
    scheduleSchema.safeParse({
      kind: 'interval',
      minutes: 30,
      startTime: '18:00',
      endTime: '09:00'
    }).success,
    false
  )
  const legacy = scheduleSchema.parse({ kind: 'interval', minutes: 30 })
  if (legacy.kind !== 'interval') throw new Error('interval 스케줄 파싱 결과가 아닙니다.')
  assert.deepEqual(
    { startTime: legacy.startTime, endTime: legacy.endTime },
    { startTime: '00:00', endTime: '23:59' }
  )
})
