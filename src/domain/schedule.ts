import type { Schedule } from '../shared/schema'

/** Device local time. Missing month-days are skipped; a DST gap moves forward with JS Date. */
export function nextOccurrence(schedule: Schedule, after: Date): string | null {
  if (schedule.kind === 'manual') return null
  if (schedule.kind === 'once')
    return +new Date(schedule.at) > +after ? new Date(schedule.at).toISOString() : null
  if (schedule.kind === 'interval') return new Date(+after + schedule.minutes * 60000).toISOString()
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
