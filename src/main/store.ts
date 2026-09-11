import type { RestoreRunsPage } from '../shared/api'
import type { AppState, RestoreRunsQuery } from '../shared/schema'
import { StateRepository } from '../storage/repository'

/**
 * SQLite WAL repository-backed Store.
 * Provides full backwards-compatibility with the initial StateStore interface.
 */
export class StateStore {
  private repository: StateRepository

  constructor(private readonly directory: string) {
    this.repository = new StateRepository(this.directory)
  }

  get snapshot(): AppState {
    return this.repository.snapshot
  }

  async init(): Promise<void> {
    await this.repository.init()
  }

  update(mutate: (state: AppState) => void): Promise<void> {
    return this.repository.update(mutate)
  }

  lookupFileHash(filePath: string, size: number, mtimeMs: number): string | null {
    return this.repository.lookupFileHash(filePath, size, mtimeMs)
  }

  saveFileHash(filePath: string, size: number, mtimeMs: number, sha256: string): void {
    this.repository.saveFileHash(filePath, size, mtimeMs, sha256)
  }

  listRestoreRuns(query: RestoreRunsQuery): RestoreRunsPage {
    return this.repository.listRestoreRuns(query)
  }

  close(): void {
    this.repository.close()
  }
}
