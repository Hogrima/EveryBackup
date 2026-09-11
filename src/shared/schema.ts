import { z } from 'zod'

export const backupTypeSchema = z.enum(['full', 'incremental', 'differential', 'dummy'])
export type BackupType = z.infer<typeof backupTypeSchema>
const clockTime = z.string().regex(/^([01]\d|2[0-3]):[0-5]\d$/)
export const scheduleSchema = z
  .discriminatedUnion('kind', [
    z.object({ kind: z.literal('manual') }),
    z.object({ kind: z.literal('once'), at: z.iso.datetime({ offset: true }) }),
    z.object({
      kind: z.literal('interval'),
      minutes: z.number().int().min(1).max(525600),
      // Defaults keep interval schedules saved by 1.0 compatible with the new time window.
      startTime: clockTime.default('00:00'),
      endTime: clockTime.default('23:59')
    }),
    z.object({ kind: z.literal('daily'), time: clockTime }),
    z.object({
      kind: z.literal('weekly'),
      time: clockTime,
      days: z.array(z.number().int().min(0).max(6)).min(1)
    }),
    z.object({ kind: z.literal('monthly'), time: clockTime, day: z.number().int().min(1).max(31) }),
    z.object({
      kind: z.literal('yearly'),
      time: clockTime,
      month: z.number().int().min(1).max(12),
      day: z.number().int().min(1).max(31)
    })
  ])
  .superRefine((schedule, ctx) => {
    if (schedule.kind === 'interval') {
      const toMinutes = (value: string) => {
        const [hours, minutes] = value.split(':').map(Number)
        return hours * 60 + minutes
      }
      if (toMinutes(schedule.startTime) >= toMinutes(schedule.endTime)) {
        ctx.addIssue({
          code: 'custom',
          path: ['endTime'],
          message: '간격 실행 시간대의 종료 시각은 시작 시각보다 늦어야 합니다.'
        })
      }
    }
    if (schedule.kind === 'yearly') {
      const valid = new Date(2000, schedule.month - 1, schedule.day)
      if (valid.getMonth() + 1 !== schedule.month)
        ctx.addIssue({ code: 'custom', message: '존재하지 않는 월/일입니다.' })
    }
  })
export type Schedule = z.infer<typeof scheduleSchema>
export const filterRuleSchema = z
  .object({
    type: z.enum(['include', 'exclude']),
    kind: z.enum(['glob', 'regex', 'size', 'date']),
    pattern: z.string().max(256).optional(),
    minSize: z.number().int().nonnegative().optional(),
    maxSize: z.number().int().nonnegative().optional(),
    minDate: z.iso.datetime({ offset: true }).optional(),
    maxDate: z.iso.datetime({ offset: true }).optional()
  })
  .superRefine((rule, ctx) => {
    if ((rule.kind === 'glob' || rule.kind === 'regex') && !rule.pattern)
      ctx.addIssue({ code: 'custom', message: '필터 패턴이 필요합니다.' })
    if (rule.kind === 'regex') {
      try {
        new RegExp(rule.pattern!)
      } catch {
        ctx.addIssue({ code: 'custom', message: '정규식이 잘못되었습니다.' })
      }
    }
    if (rule.minSize !== undefined && rule.maxSize !== undefined && rule.minSize > rule.maxSize)
      ctx.addIssue({ code: 'custom', message: '최소 크기가 최대 크기보다 큽니다.' })
    if (rule.minDate && rule.maxDate && rule.minDate > rule.maxDate)
      ctx.addIssue({ code: 'custom', message: '날짜 범위가 잘못되었습니다.' })
  })
export type FilterRule = z.infer<typeof filterRuleSchema>
export const eventActionSchema = z
  .object({
    stage: z.enum(['pre', 'post', 'failure', 'finally']),
    kind: z.enum(['execute', 'service-start', 'service-stop']),
    executable: z.string().max(32767).optional(),
    args: z.array(z.string().max(8192)).max(100).optional(),
    timeoutMs: z.number().int().min(100).max(3600000),
    onFailure: z.enum(['abort', 'continue'])
  })
  .superRefine((action, ctx) => {
    if (action.kind === 'execute' && !action.executable?.trim())
      ctx.addIssue({ code: 'custom', message: '이벤트 실행 파일을 지정하세요.' })
    if (action.kind !== 'execute' && !action.args?.[0]?.trim())
      ctx.addIssue({ code: 'custom', message: '제어할 서비스 이름을 지정하세요.' })
  })
export type TaskEvent = z.infer<typeof eventActionSchema>
export const retentionSchema = z.object({
  enabled: z.boolean(),
  keepFullCount: z.number().int().min(1).max(10000),
  keepDays: z.number().int().min(0).max(36500)
})
export const taskSchema = z
  .object({
    id: z.uuid(),
    name: z.string().trim().min(1).max(100),
    enabled: z.boolean(),
    group: z.string().max(80),
    type: backupTypeSchema,
    sources: z.array(z.string().trim().min(1).max(32767)).max(64),
    destination: z.string().trim().max(32767),
    recursive: z.boolean(),
    excludes: z.array(z.string().min(1).max(256)).max(100),
    filters: z.array(filterRuleSchema).max(100).optional(),
    events: z.array(eventActionSchema).max(20).optional(),
    retention: retentionSchema.optional(),
    compression: z.object({
      format: z.enum(['none', 'zip', '7z']),
      level: z.number().int().min(0).max(9)
    }),
    schedule: scheduleSchema,
    fullEvery: z.number().int().min(0).max(10000),
    dummyMessage: z.string().max(500),
    createdAt: z.iso.datetime(),
    updatedAt: z.iso.datetime()
  })
  .superRefine((task, ctx) => {
    if (task.type !== 'dummy' && (!task.sources.length || !task.destination)) {
      ctx.addIssue({ code: 'custom', message: '원본과 저장 위치를 지정해 주세요.' })
    }
  })
export type BackupTask = z.infer<typeof taskSchema>
export const settingsSchema = z.object({
  launchAtLogin: z.boolean(),
  startMinimized: z.boolean(),
  closeToTray: z.boolean(),
  notifications: z.boolean(),
  sevenZipPath: z.string().max(32767)
})
export type Settings = z.infer<typeof settingsSchema>
export const defaultSettings: Settings = {
  launchAtLogin: false,
  startMinimized: false,
  closeToTray: true,
  notifications: true,
  sevenZipPath: 'C:\\Program Files\\7-Zip\\7z.exe'
}
export const runSchema = z.object({
  id: z.uuid(),
  taskId: z.uuid(),
  taskName: z.string(),
  requestedType: backupTypeSchema,
  effectiveType: backupTypeSchema,
  status: z.enum(['running', 'succeeded', 'failed', 'cancelled', 'interrupted']),
  startedAt: z.iso.datetime(),
  finishedAt: z.iso.datetime().optional(),
  files: z.number(),
  bytes: z.number(),
  message: z.string(),
  manifestPath: z.string().optional(),
  pinned: z.boolean().optional(),
  storageState: z.enum(['active', 'quarantined', 'purged']).optional()
})
export type BackupRun = z.infer<typeof runSchema>
export const stateSchema = z.object({
  version: z.literal(1),
  tasks: z.array(taskSchema),
  settings: settingsSchema,
  runs: z.array(runSchema),
  nextRuns: z.record(z.string(), z.string().nullable())
})
export type AppState = z.infer<typeof stateSchema>
export const restoreRunsQuerySchema = z
  .object({
    page: z.number().int().min(1).max(100000),
    pageSize: z.number().int().min(1).max(100),
    query: z.string().trim().max(200),
    from: z.iso.datetime({ offset: true }).nullable(),
    to: z.iso.datetime({ offset: true }).nullable()
  })
  .superRefine((value, ctx) => {
    if (value.from && value.to && value.from > value.to) {
      ctx.addIssue({
        code: 'custom',
        path: ['to'],
        message: '복원 시점 검색 종료일은 시작일보다 빠를 수 없습니다.'
      })
    }
  })
export type RestoreRunsQuery = z.infer<typeof restoreRunsQuerySchema>
export const fileEntrySchema = z.object({
  key: z.string(),
  source: z.string(),
  relativePath: z.string(),
  size: z.number(),
  mtimeMs: z.number(),
  sha256: z.string().regex(/^[a-f0-9]{64}$/)
})
export type FileEntry = z.infer<typeof fileEntrySchema>
export const directoryEntrySchema = z.object({ key: z.string(), mtimeMs: z.number().finite() })
export type DirectoryEntry = z.infer<typeof directoryEntrySchema>
export const manifestSchema = z.object({
  version: z.literal(1),
  runId: z.uuid(),
  taskId: z.uuid(),
  type: z.enum(['full', 'incremental', 'differential']),
  fingerprint: z.string(),
  createdAt: z.iso.datetime(),
  baseFullId: z.uuid(),
  parentId: z.uuid().nullable(),
  files: z.array(fileEntrySchema),
  directories: z.array(directoryEntrySchema).optional(),
  copied: z.array(z.string()),
  deleted: z.array(z.string()),
  format: z.enum(['none', 'zip', '7z']),
  // Optional so manifests written before 1.0.1 continue to restore from payload.*.
  archiveName: z
    .string()
    .min(1)
    .max(255)
    .regex(/^[^\\/:*?"<>|\u0000-\u001F]+$/)
    .refine((value) => value !== '.' && value !== '..')
    .optional()
})
export type Manifest = z.infer<typeof manifestSchema>
export interface Progress {
  taskId: string
  phase: string
  files: number
  total: number
  bytes: number
}
