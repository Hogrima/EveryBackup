import type {
  AppState,
  BackupTask,
  BackupType,
  Progress,
  RestoreRunsQuery,
  Settings
} from './schema'

export interface RestorePreview {
  runId: string
  taskName: string
  chainLength: number
  totalFiles: number
  totalBytes: number
  chainTypes: string[]
}

export interface RestoreOutcome {
  success: boolean
  totalFiles: number
  totalBytes: number
  targetDirectory: string
  message: string
}

export interface RestoreRunSummary {
  id: string
  taskName: string
  effectiveType: Exclude<BackupType, 'dummy'>
  startedAt: string
  files: number
  bytes: number
  manifestPath: string
}

export interface RestoreRunsPage {
  items: RestoreRunSummary[]
  total: number
  page: number
  pageSize: number
}

export interface DesktopAPI {
  getAppInfo(): Promise<{ version: string; packaged: boolean; electron: string }>
  setPinned(runId: string, pinned: boolean): Promise<AppState>
  previewRetention(
    taskId: string
  ): Promise<{ taskId: string; token: string; keep: string[]; remove: string[] }>
  executeRetention(taskId: string, token: string): Promise<{ message: string; count: number }>
  getState(): Promise<AppState>
  saveTask(task: BackupTask): Promise<AppState>
  deleteTask(id: string): Promise<AppState>
  runTask(id: string, forceFull?: boolean): Promise<void>
  cancelRun(): Promise<void>
  saveSettings(settings: Settings): Promise<AppState>
  choosePath(
    kind: 'source' | 'sourceFile' | 'destination' | 'executable' | 'eventExecutable' | 'restore'
  ): Promise<string | null>
  listRestoreRuns(query: RestoreRunsQuery): Promise<RestoreRunsPage>
  previewRestore(runId: string): Promise<RestorePreview>
  executeRestore(runId: string, targetDirectory: string): Promise<RestoreOutcome>
  onState(callback: (state: AppState) => void): () => void
  onProgress(callback: (progress: Progress | null) => void): () => void
}

declare global {
  interface Window {
    everybackup?: DesktopAPI
  }
}
