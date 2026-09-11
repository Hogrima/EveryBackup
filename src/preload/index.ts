import { contextBridge, ipcRenderer } from 'electron'
import type { DesktopAPI } from '../shared/api'

const api: DesktopAPI = {
  getAppInfo: () => ipcRenderer.invoke('app:info'),
  setPinned: (runId, pinned) => ipcRenderer.invoke('runs:pin', runId, pinned),
  previewRetention: (taskId) => ipcRenderer.invoke('retention:preview', taskId),
  executeRetention: (taskId, token) => ipcRenderer.invoke('retention:execute', taskId, token),
  getState: () => ipcRenderer.invoke('state:get'),
  saveTask: (task) => ipcRenderer.invoke('tasks:save', task),
  deleteTask: (id) => ipcRenderer.invoke('tasks:delete', id),
  runTask: (id, forceFull = false) => ipcRenderer.invoke('tasks:run', id, forceFull),
  cancelRun: () => ipcRenderer.invoke('runs:cancel'),
  saveSettings: (settings) => ipcRenderer.invoke('settings:save', settings),
  choosePath: (kind) => ipcRenderer.invoke('dialog:path', kind),
  listRestoreRuns: (query) => ipcRenderer.invoke('restore:list', query),
  previewRestore: (runId) => ipcRenderer.invoke('restore:preview', runId),
  executeRestore: (runId, targetDirectory) =>
    ipcRenderer.invoke('restore:execute', runId, targetDirectory),
  onState: (callback) => {
    const listener = (_event: Electron.IpcRendererEvent, state: Parameters<typeof callback>[0]) =>
      callback(state)
    ipcRenderer.on('state:changed', listener)
    return () => {
      ipcRenderer.removeListener('state:changed', listener)
    }
  },
  onProgress: (callback) => {
    const listener = (
      _event: Electron.IpcRendererEvent,
      progress: Parameters<typeof callback>[0]
    ) => callback(progress)
    ipcRenderer.on('run:progress', listener)
    return () => {
      ipcRenderer.removeListener('run:progress', listener)
    }
  }
}
contextBridge.exposeInMainWorld('everybackup', api)
