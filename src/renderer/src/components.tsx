import type { CSSProperties, ReactNode } from 'react'
import type { BackupType, Schedule } from '../../shared/schema'

export function Icon({ name, size = 20 }: { name: string; size?: number }) {
  const paths: Record<string, ReactNode> = {
    grid: (
      <>
        <rect x="3" y="3" width="7" height="7" rx="1.5" />
        <rect x="14" y="3" width="7" height="7" rx="1.5" />
        <rect x="3" y="14" width="7" height="7" rx="1.5" />
        <rect x="14" y="14" width="7" height="7" rx="1.5" />
      </>
    ),
    folder: <path d="M3 7a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9H3Z" />,
    clock: (
      <>
        <circle cx="12" cy="12" r="9" />
        <path d="M12 7v5l3 2" />
      </>
    ),
    history: (
      <>
        <path d="M3 11a9 9 0 1 1 2 7M3 4v7h7M12 7v5l3 2" />
      </>
    ),
    restore: (
      <>
        <path d="M4 10a8 8 0 1 1 1 8M4 4v6h6M12 8v8m-3-3 3 3 3-3" />
      </>
    ),
    settings: (
      <>
        <path d="M4 6h16M4 12h16M4 18h16" />
        <circle cx="9" cy="6" r="2" />
        <circle cx="16" cy="12" r="2" />
        <circle cx="8" cy="18" r="2" />
      </>
    ),
    shield: (
      <>
        <path d="m12 3 8 3v6c0 5-8 9-8 9s-8-4-8-9V6Z" />
        <path d="m8 12 3 3 5-6" />
      </>
    ),
    plus: <path d="M12 5v14M5 12h14" />,
    play: <path d="m8 5 11 7-11 7Z" />,
    search: (
      <>
        <circle cx="10" cy="10" r="6" />
        <path d="m15 15 5 5" />
      </>
    ),
    arrow: <path d="M4 12h16m-6-6 6 6-6 6" />,
    check: <path d="m5 12 4 4L19 6" />,
    close: <path d="m6 6 12 12M6 18 18 6" />,
    drive: (
      <>
        <path d="m5 4-3 12v4h20v-4L19 4Z" />
        <path d="M2 16h20M17 18h2" />
      </>
    ),
    layers: (
      <>
        <path d="m12 3 10 5-10 5L2 8Zm-10 9 10 5 10-5M2 17l10 5 10-5" />
      </>
    ),
    code: (
      <>
        <path d="m8 6-6 6 6 6m8-12 6 6-6 6m-3-14-2 16" />
      </>
    ),
    bolt: <path d="m13 2-9 12h7l-1 8 10-13h-7Z" />,
    edit: (
      <>
        <path d="m15 4 5 5-11 11H4v-5ZM13 6l5 5" />
      </>
    )
  }
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {paths[name] ?? paths.folder}
    </svg>
  )
}
export const types: Record<
  BackupType,
  { title: string; subtitle: string; color: string; icon: string; description: string }
> = {
  full: {
    title: 'Full',
    subtitle: '전체 백업',
    color: 'blue',
    icon: 'layers',
    description: '선택한 모든 파일을 매번 새롭게 보관합니다.'
  },
  incremental: {
    title: 'Incremental',
    subtitle: '증분 백업',
    color: 'green',
    icon: 'bolt',
    description: '직전 성공 백업 이후 바뀐 파일만 보관합니다.'
  },
  differential: {
    title: 'Differential',
    subtitle: '차등 백업',
    color: 'amber',
    icon: 'folder',
    description: '마지막 Full 이후 바뀐 파일을 모아 보관합니다.'
  },
  dummy: {
    title: 'Dummy',
    subtitle: '이벤트 전용',
    color: 'purple',
    icon: 'code',
    description: '파일 복사 없이 예약된 작업을 실행합니다.'
  }
}
export function TypeBadge({ type }: { type: BackupType }) {
  return <span className={`badge ${types[type].color}`}>{types[type].title}</span>
}
export function bytes(value: number) {
  if (!value) return '0 B'
  const exponent = Math.min(Math.floor(Math.log(value) / Math.log(1024)), 4)
  return `${(value / 1024 ** exponent).toFixed(exponent ? 1 : 0)} ${['B', 'KB', 'MB', 'GB', 'TB'][exponent]}`
}
export function date(value?: string | null) {
  return value
    ? new Date(value).toLocaleString('ko-KR', {
        month: 'short',
        day: 'numeric',
        hour: '2-digit',
        minute: '2-digit'
      })
    : '예정 없음'
}
export function scheduleLabel(schedule: Schedule): string {
  switch (schedule.kind) {
    case 'manual':
      return '수동 실행'
    case 'once':
      return `한 번 · ${date(schedule.at)}`
    case 'interval':
      return `${schedule.startTime}~${schedule.endTime} · ${schedule.minutes}분마다`
    case 'daily':
      return `매일 ${schedule.time}`
    case 'weekly':
      return `매주 ${schedule.days.map((day) => '일월화수목금토'[day]).join('·')} ${schedule.time}`
    case 'monthly':
      return `매월 ${schedule.day}일 ${schedule.time}`
    case 'yearly':
      return `매년 ${schedule.month}/${schedule.day} ${schedule.time}`
  }
}
export function Empty({
  icon = 'folder',
  title,
  children
}: {
  icon?: string
  title: string
  children: ReactNode
}) {
  return (
    <div className="empty">
      <div className="empty-icon">
        <Icon name={icon} size={30} />
      </div>
      <h3>{title}</h3>
      <p>{children}</p>
    </div>
  )
}
export function Switch({
  value,
  onChange,
  label,
  disabled = false
}: {
  value: boolean
  onChange: (value: boolean) => void
  label: string
  disabled?: boolean
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={value}
      aria-label={label}
      disabled={disabled}
      className={`switch ${value ? 'on' : ''}`}
      onClick={() => onChange(!value)}
    >
      <span />
    </button>
  )
}
export const progressStyle = (value: number): CSSProperties => ({ width: `${value}%` })
