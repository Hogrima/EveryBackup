import type { Settings } from '../shared/schema'

/** Roll the external login setting back if persistence fails; report rollback failures too. */
export async function commitSettings(
  previous: Settings,
  next: Settings,
  applyLogin: (settings: Settings) => void,
  persist: (settings: Settings) => Promise<void>
): Promise<void> {
  try {
    applyLogin(next)
    await persist(next)
  } catch (error) {
    try {
      applyLogin(previous)
    } catch (rollbackError) {
      throw new Error(
        `설정 저장 실패: ${String(error)} · 자동 실행 복구 실패: ${String(rollbackError)}`
      )
    }
    throw error
  }
}
