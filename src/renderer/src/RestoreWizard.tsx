import { useState } from 'react'
import type { AppState, BackupRun } from '../../shared/schema'
import type { RestoreOutcome, RestorePreview } from '../../shared/api'
import { api, isPreview } from './api'
import { bytes, date, Empty, Icon, TypeBadge } from './components'

interface RestoreWizardProps {
  state: AppState
  busy: boolean
  onError: (msg: string) => void
}

export function RestoreWizard({ state, busy, onError }: RestoreWizardProps) {
  const [selectedRunId, setSelectedRunId] = useState<string>('')
  const [preview, setPreview] = useState<RestorePreview | null>(null)
  const [loadingPreview, setLoadingPreview] = useState(false)
  const [targetDir, setTargetDir] = useState('')
  const [restoring, setRestoring] = useState(false)
  const [outcome, setOutcome] = useState<RestoreOutcome | null>(null)

  const successfulRuns = state.runs
    .filter((r) => r.status === 'succeeded' && r.effectiveType !== 'dummy' && r.manifestPath)
    .reverse()

  async function handleSelectRun(runId: string) {
    setSelectedRunId(runId)
    setOutcome(null)
    setPreview(null)
    setLoadingPreview(true)
    try {
      if (isPreview) {
        setPreview({
          runId,
          taskName: '미리보기 백업',
          chainLength: 2,
          totalFiles: 15,
          totalBytes: 1024 * 1024 * 5,
          chainTypes: ['full', 'incremental']
        })
      } else {
        const p = await api.previewRestore(runId)
        setPreview(p)
      }
    } catch (err) {
      onError(`복원 정보 분석 실패: ${String(err)}`)
      setPreview(null)
    } finally {
      setLoadingPreview(false)
    }
  }

  async function handleBrowseTarget() {
    try {
      const selected = await api.choosePath('restore')
      if (selected) {
        setTargetDir(selected)
      }
    } catch (err) {
      onError(String(err))
    }
  }

  async function handleExecuteRestore() {
    if (!selectedRunId || !targetDir) {
      onError('복원할 백업 지점과 대상 폴더를 모두 지정해 주세요.')
      return
    }
    setRestoring(true)
    setOutcome(null)
    try {
      const res = await api.executeRestore(selectedRunId, targetDir)
      setOutcome(res)
    } catch (err) {
      onError(`복원 실행 실패: ${String(err)}`)
    } finally {
      setRestoring(false)
    }
  }

  return (
    <div className="restore-wizard-layout">
      <section className="panel padded">
        <div className="panel-heading flush">
          <h2>복원 마법사</h2>
          <span className="badge green">SHA-256 무결성 검증 복원</span>
        </div>
        <p className="muted">
          복원하고자 하는 백업 지점을 선택하면, 부모 Full 백업부터의 체인을 자동으로 역추적하여
          안전한 새 폴더로 원형 복원합니다.
        </p>

        {successfulRuns.length === 0 ? (
          <Empty icon="history" title="복원 가능한 백업 기록이 없습니다">
            먼저 백업 작업을 실행하여 성공한 복원 지점을 생성해 주세요.
          </Empty>
        ) : (
          <div className="restore-steps">
            {/* Step 1: 복원 지점 선택 */}
            <div className="restore-step">
              <label className="step-label">
                <strong>1단계: 복원할 백업 시점 선택</strong>
              </label>
              <div className="table-scroll max-height-300">
                <table className="task-table selectable">
                  <thead>
                    <tr>
                      <th>선택</th>
                      <th>작업 이름</th>
                      <th>타입</th>
                      <th>백업 일시</th>
                      <th>파일 / 크기</th>
                    </tr>
                  </thead>
                  <tbody>
                    {successfulRuns.map((run) => (
                      <tr
                        key={run.id}
                        className={selectedRunId === run.id ? 'selected-row' : ''}
                        onClick={() => handleSelectRun(run.id)}
                      >
                        <td>
                          <input
                            type="radio"
                            name="selectedRun"
                            checked={selectedRunId === run.id}
                            onChange={() => handleSelectRun(run.id)}
                          />
                        </td>
                        <td>
                          <strong>{run.taskName}</strong>
                        </td>
                        <td>
                          <TypeBadge type={run.effectiveType} />
                        </td>
                        <td>{date(run.startedAt)}</td>
                        <td>
                          {run.files}개 ({bytes(run.bytes)})
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>

            {/* Step 2: 체인 미리보기 */}
            {loadingPreview && <p className="muted">복원 체인 분석 중…</p>}
            {preview && (
              <div className="restore-step preview-card">
                <label className="step-label">
                  <strong>2단계: 복원 체인 구성</strong>
                </label>
                <div className="chain-visual">
                  <div className="chain-badges">
                    {preview.chainTypes.map((t, idx) => (
                      <span key={idx} className="chain-node">
                        <TypeBadge type={t as any} />
                        {idx < preview.chainTypes.length - 1 && (
                          <span className="chain-arrow">→</span>
                        )}
                      </span>
                    ))}
                  </div>
                  <div className="chain-summary">
                    <span>
                      연계 백업 세트: <strong>{preview.chainLength}단계</strong>
                    </span>
                    <span> · </span>
                    <span>
                      최종 복원 파일: <strong>{preview.totalFiles}개</strong> (
                      {bytes(preview.totalBytes)})
                    </span>
                  </div>
                </div>
              </div>
            )}

            {/* Step 3: 대상 경로 및 실행 */}
            {selectedRunId && (
              <div className="restore-step">
                <label className="step-label" htmlFor="restore-target-path">
                  <strong>3단계: 복원 폴더 지정</strong>
                </label>
                <div className="input-action">
                  <input
                    id="restore-target-path"
                    placeholder="파일을 복원할 안전한 새 폴더 경로를 지정하세요"
                    value={targetDir}
                    onChange={(e) => setTargetDir(e.target.value)}
                  />
                  <button
                    className="button"
                    disabled={busy || restoring}
                    onClick={handleBrowseTarget}
                  >
                    폴더 선택
                  </button>
                </div>
                <p className="hint">
                  빈 폴더 또는 새 폴더를 지정하세요. 기존 파일이 있거나 원본·백업 저장소와 겹치는
                  폴더는 거부합니다.
                </p>

                <div className="restore-action-row">
                  <button
                    className="button primary"
                    disabled={busy || restoring || !targetDir}
                    onClick={handleExecuteRestore}
                  >
                    {restoring ? '복원 및 검증 진행 중…' : '복원 시작'}
                  </button>
                </div>
              </div>
            )}

            {/* 결과 보고서 */}
            {outcome && (
              <div className="restore-step outcome-card">
                <div className="outcome-header">
                  <Icon name="check" size={24} />
                  <h3>복원 성공!</h3>
                </div>
                <p>{outcome.message}</p>
                <div className="outcome-details">
                  <div>
                    복원 폴더: <code>{outcome.targetDirectory}</code>
                  </div>
                  <div>
                    복원 파일: <strong>{outcome.totalFiles}개</strong> ({bytes(outcome.totalBytes)})
                  </div>
                </div>
              </div>
            )}
          </div>
        )}
      </section>

      {/* 안내 카드 */}
      <section className="panel padded">
        <h2>복원 체인 작동 원리 및 안전 규칙</h2>
        <div className="restore-grid">
          {[
            [
              'Full',
              '해당 Full 단독 복원',
              '기초 Full 백업 세트로부터 전체 파일 스냅샷을 안전하게 복원합니다.'
            ],
            [
              'Incremental',
              'Full + 부모 체인 누적 적용',
              '직전 성공 데이터 백업(parentId)을 거슬러 올라가며 순방향으로 누적 적용하고 삭제된 파일(tombstone)을 정리합니다.'
            ],
            [
              'Differential',
              'Full + 선택 차등 세트 적용',
              '마지막 성공 Full 위에 선택한 차등 백업 세트를 즉시 덧씌워 초고속 복원합니다.'
            ]
          ].map(([name, chain, detail]) => (
            <div className="info-card" key={name}>
              <Icon name="restore" size={22} />
              <h4>{name}</h4>
              <strong>{chain}</strong>
              <p>{detail}</p>
            </div>
          ))}
        </div>
      </section>
    </div>
  )
}
