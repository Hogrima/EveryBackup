import { useState } from 'react'
import type { AppState } from '../../shared/schema'
import type { DesktopAPI } from '../../shared/api'
import { api, isPreview } from './api'
import { date, TypeBadge, Empty } from './components'

export function RetentionPanel({
  state,
  busy,
  onError
}: {
  state: AppState
  busy: boolean
  onError: (message: string) => void
}) {
  const [taskId, setTaskId] = useState('')
  const [plan, setPlan] = useState<Awaited<ReturnType<DesktopAPI['previewRetention']>> | null>(null)
  const [working, setWorking] = useState(false)
  const [message, setMessage] = useState('')
  const tasks = state.tasks.filter((task) => task.type !== 'dummy')
  const runs = state.runs
    .filter(
      (run) => run.taskId === taskId && run.status === 'succeeded' && run.effectiveType !== 'dummy'
    )
    .toReversed()
  async function perform(action: () => Promise<void>) {
    setWorking(true)
    setMessage('')
    try {
      await action()
    } catch (error) {
      onError(String(error))
      setPlan(null)
    } finally {
      setWorking(false)
    }
  }
  return (
    <section className="panel padded">
      <h2>보관 및 고정</h2>
      <p className="muted">
        작업의 Full 세대 수·기간 규칙으로 만료된 세트를 확인합니다. 고정된 백업과 복원에 필요한
        조상은 함께 보호됩니다. 격리된 세트도 복원할 수 있습니다.
      </p>
      <div className="retention-actions">
        <select
          aria-label="보관할 작업"
          value={taskId}
          disabled={busy || working}
          onChange={(e) => {
            setTaskId(e.target.value)
            setPlan(null)
            setMessage('')
          }}
        >
          <option value="">작업 선택</option>
          {tasks.map((task) => (
            <option key={task.id} value={task.id}>
              {task.name}
            </option>
          ))}
        </select>
        <button
          className="button"
          disabled={!taskId || busy || working || isPreview}
          onClick={() =>
            void perform(async () => {
              setPlan(await api.previewRetention(taskId))
            })
          }
        >
          정리 계획 확인
        </button>
        <button
          className="button primary"
          disabled={!plan?.remove.length || busy || working || isPreview}
          onClick={() =>
            void perform(async () => {
              const result = await api.executeRetention(taskId, plan!.token)
              setMessage(result.message)
              setPlan(null)
            })
          }
        >
          표시된 {plan?.remove.length ?? 0}개 세트 격리
        </button>
      </div>
      {plan && (
        <p role="status">
          보존 {plan.keep.length}개 · 격리 대상 {plan.remove.length}개. 파일은 영구 삭제되지
          않습니다.
        </p>
      )}
      {message && (
        <p role="status" className="notice">
          {message}
        </p>
      )}
      {runs.length ? (
        <div className="table-scroll">
          <table className="task-table">
            <thead>
              <tr>
                <th>백업 시점</th>
                <th>타입</th>
                <th>상태 / 계획</th>
                <th>고정</th>
              </tr>
            </thead>
            <tbody>
              {runs.map((run) => (
                <tr key={run.id}>
                  <td>{date(run.startedAt)}</td>
                  <td>
                    <TypeBadge type={run.effectiveType} />
                  </td>
                  <td>
                    {run.storageState === 'quarantined'
                      ? '격리 보관 · 복원 가능'
                      : plan?.remove.includes(run.id)
                        ? '격리 예정'
                        : run.pinned
                          ? '고정 보존'
                          : '보관 중'}
                  </td>
                  <td>
                    <button
                      className="button"
                      disabled={busy || working || isPreview}
                      onClick={() =>
                        void perform(async () => {
                          await api.setPinned(run.id, !run.pinned)
                          setPlan(null)
                        })
                      }
                    >
                      {run.pinned ? '고정 해제' : '고정'}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <Empty icon="history" title="보관할 백업을 선택하세요">
          성공한 파일 백업의 보관 상태를 관리할 수 있습니다.
        </Empty>
      )}
    </section>
  )
}
