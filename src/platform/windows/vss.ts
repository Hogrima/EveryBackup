import type { SnapshotProvider } from '../../domain/ports'

export interface VssSnapshotResult {
  snapshotId?: string
  volumeMap: Map<string, string>
  translatedRoots: string[]
  dispose(): Promise<void>
}

/** 1.0 application mode has no native VSS requester. Fail closed; never return live roots as a snapshot. */
export class WindowsVssProvider implements SnapshotProvider {
  async isSupported(): Promise<boolean> {
    return false
  }
  async create(_roots: string[]): Promise<VssSnapshotResult> {
    throw new Error(
      '이 로컬 1.0.1 빌드는 VSS 스냅샷을 지원하지 않습니다. 잠긴 파일은 백업을 실패 처리합니다.'
    )
  }
}
