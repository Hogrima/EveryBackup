import type { DesktopAPI, RestoreRunsPage } from '../../shared/api'
import {
  defaultSettings,
  taskSchema,
  type AppState,
  type BackupTask,
  type BackupType
} from '../../shared/schema'

export function newTask(type: BackupType = 'incremental'): BackupTask {
  const now = new Date().toISOString()
  return {
    id: crypto.randomUUID(),
    name: '',
    enabled: true,
    group: '',
    type,
    sources: [],
    destination: '',
    recursive: true,
    excludes: ['**/node_modules/**', '**/.git/**', '*.tmp'],
    compression: { format: 'none', level: 5 },
    schedule: { kind: 'daily', time: '21:00' },
    fullEvery: 7,
    dummyMessage: '예약된 Dummy 작업이 실행되었습니다.',
    createdAt: now,
    updatedAt: now
  }
}

export const isPreview = !window.everybackup
const emptyRestoreRunsPage = (page: number, pageSize: number): RestoreRunsPage => ({
  items: [],
  total: 0,
  page,
  pageSize
})
let preview: AppState = {
  version: 1,
  tasks: [
    {
      ...newTask(),
      name: '업무 문서',
      group: '업무',
      sources: ['C:\\Users\\Sample\\Documents'],
      destination: 'D:\\Backups'
    },
    {
      ...newTask('differential'),
      name: '소중한 사진',
      group: '개인',
      sources: ['C:\\Users\\Sample\\Pictures'],
      destination: 'E:\\Backups',
      schedule: { kind: 'weekly', time: '20:00', days: [0] },
      compression: { format: '7z', level: 5 }
    }
  ],
  runs: [],
  settings: defaultSettings,
  nextRuns: {}
}
const subscribers = new Set<(state: AppState) => void>()
const emit = () => {
  for (const callback of subscribers) callback(structuredClone(preview))
  return structuredClone(preview)
}
const unsupported = async (): Promise<never> => {
  throw new Error(
    '이 화면은 브라우저 미리보기입니다. 실제 백업과 폴더 선택은 Electron 앱에서 사용할 수 있습니다.'
  )
}
export const api: DesktopAPI = window.everybackup ?? {
  getAppInfo: async () => ({ version: '1.0.1-preview', packaged: false, electron: '' }),
  setPinned: unsupported,
  previewRetention: unsupported,
  executeRetention: unsupported,
  getState: async () => structuredClone(preview),
  saveTask: async (task) => {
    taskSchema.parse(task)
    preview.tasks = [...preview.tasks.filter((item) => item.id !== task.id), task]
    return emit()
  },
  deleteTask: async (id) => {
    preview.tasks = preview.tasks.filter((task) => task.id !== id)
    return emit()
  },
  runTask: unsupported,
  cancelRun: unsupported,
  choosePath: unsupported,
  listRestoreRuns: async ({ page, pageSize }) => emptyRestoreRunsPage(page, pageSize),
  previewRestore: unsupported,
  executeRestore: unsupported,
  saveSettings: async (settings) => {
    preview.settings = settings
    return emit()
  },
  onState: (callback) => {
    subscribers.add(callback)
    return () => {
      subscribers.delete(callback)
    }
  },
  onProgress: () => () => {}
}
