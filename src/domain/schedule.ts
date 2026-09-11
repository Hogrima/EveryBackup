import type { Schedule } from '../shared/schema'

/** Device local time. Missing month-days are skipped; a DST gap moves forward with JS Date. */
export function nextOccurrence(schedule: Schedule, after: Date): string | null {
  if (schedule.kind === 'manual') return null
  if (schedule.kind === 'once')
    return +new Date(schedule.at) > +after ? new Date(schedule.at).toISOString() : null
  if (schedule.kind === 'interval') return nextIntervalOccurrence(schedule, after)
  const [hours, minutes] = schedule.time.split(':').map(Number)
  // Includes leap-day schedules; invalid calendar dates are skipped rather than clamped.
  for (let offset = 0; offset < 366 * 8; offset++) {
    const date = new Date(
      after.getFullYear(),
      after.getMonth(),
      after.getDate() + offset,
      hours,
      minutes
    )
    if (+date <= +after) continue
    if (schedule.kind === 'weekly' && !schedule.days.includes(date.getDay())) continue
    if (schedule.kind === 'monthly' && date.getDate() !== schedule.day) continue
    if (
      schedule.kind === 'yearly' &&
      (date.getMonth() + 1 !== schedule.month || date.getDate() !== schedule.day)
    )
      continue
    return date.toISOString()
  }
  return null
}

function nextIntervalOccurrence(
  schedule: Extract<Schedule, { kind: 'interval' }>,
  after: Date
): string | null {
  const [startHours, startMinutes] = schedule.startTime.split(':').map(Number)
  const [endHours, endMinutes] = schedule.endTime.split(':').map(Number)
  const start = startHours * 60 + startMinutes
  const end = endHours * 60 + endMinutes
  const afterClock =
    after.getHours() * 60 +
    after.getMinutes() +
    after.getSeconds() / 60 +
    after.getMilliseconds() / 60000

  // Slots are anchored to the window start, not to the time at which the app happens to start.
  for (let offset = 0; offset < 366 * 8; offset++) {
    const day = new Date(after.getFullYear(), after.getMonth(), after.getDate() + offset)
    const firstIndex =
      offset === 0 && afterClock >= start
        ? Math.floor((afterClock - start) / schedule.minutes) + 1
        : 0
    const candidateClock = start + firstIndex * schedule.minutes
    if (candidateClock > end) continue
    const candidate = new Date(
      day.getFullYear(),
      day.getMonth(),
      day.getDate(),
      Math.floor(candidateClock / 60),
      candidateClock % 60
    )
    if (+candidate > +after) return candidate.toISOString()
  }
  return null
}
