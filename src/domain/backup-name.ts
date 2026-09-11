import type { BackupType } from '../shared/schema'

const typeLabels: Record<Exclude<BackupType, 'dummy'>, string> = {
  full: 'Full',
  incremental: 'Incremental',
  differential: 'Differential'
}

function pad(value: number, length = 2): string {
  return String(value).padStart(length, '0')
}

function safeFileStem(value: string): string {
  const cleaned = value
    .trim()
    .replace(/[<>:"/\\|?*\u0000-\u001F]/g, '_')
    .replace(/[. ]+$/g, '')
  const stem = cleaned || 'EveryBackup'
  const reserved = /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\..*)?$/i.test(stem)
  const bounded = (reserved ? `_${stem}` : stem).slice(0, 160).replace(/[. ]+$/g, '')
  return bounded || 'EveryBackup'
}

export function formatBackupArchiveName(
  taskName: string,
  startedAt: string,
  type: Exclude<BackupType, 'dummy'>,
  format: 'zip' | '7z'
): string {
  const date = new Date(startedAt)
  if (Number.isNaN(date.getTime())) throw new Error('백업 시작 시각이 올바르지 않습니다.')
  const timestamp = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}-${pad(date.getMinutes())}-${pad(date.getSeconds())}`
  return `${safeFileStem(taskName)} ${timestamp} (${typeLabels[type]}).${format}`
}
