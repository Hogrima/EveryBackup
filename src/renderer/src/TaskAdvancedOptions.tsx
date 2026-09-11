import type { BackupTask, FilterRule, TaskEvent } from '../../shared/schema'
import { api } from './api'

export function TaskAdvancedOptions({
  task,
  update,
  onError
}: {
  task: BackupTask
  update: (patch: Partial<BackupTask>) => void
  onError: (message: string) => void
}) {
  const filters = task.filters ?? []
  const events = task.events ?? []
  const retention = task.retention ?? { enabled: false, keepFullCount: 3, keepDays: 0 }
  const filter = (index: number, patch: Partial<FilterRule>) =>
    update({ filters: filters.map((rule, i) => (i === index ? { ...rule, ...patch } : rule)) })
  const event = (index: number, patch: Partial<TaskEvent>) =>
    update({ events: events.map((rule, i) => (i === index ? { ...rule, ...patch } : rule)) })
  return (
    <>
      <fieldset className="advanced-group" disabled={task.type === 'dummy'}>
        <legend>보관 정책</legend>
        <label className="check-row">
          <input
            type="checkbox"
            checked={retention.enabled}
            onChange={(e) => update({ retention: { ...retention, enabled: e.target.checked } })}
          />{' '}
          성공 후 만료 세트를 자동 격리
        </label>
        <div className="advanced-row">
          <label>
            최소 Full 세대 수
            <input
              type="number"
              min="1"
              max="10000"
              value={retention.keepFullCount}
              onChange={(e) =>
                update({ retention: { ...retention, keepFullCount: Number(e.target.value) } })
              }
            />
          </label>
          <label>
            추가 보관 기간 (일)
            <input
              type="number"
              min="0"
              max="36500"
              value={retention.keepDays}
              onChange={(e) =>
                update({ retention: { ...retention, keepDays: Number(e.target.value) } })
              }
            />
          </label>
        </div>
        <p className="hint">
          최신 Full 세대와 고정된 백업에 필요한 체인을 보존합니다. 만료 세트는 격리 폴더로 이동하며
          영구 삭제하지 않습니다. 공간을 확보하려면 격리 목록을 확인한 후 별도로 정리하세요.
        </p>
      </fieldset>
      <fieldset className="advanced-group" disabled={task.type === 'dummy'}>
        <legend>고급 파일 필터</legend>
        <p className="hint">
          포함 규칙이 있으면 하나 이상에 일치해야 합니다. 제외 규칙이 우선합니다. 크기와 날짜는
          입력한 범위 안의 파일에 일치합니다.
        </p>
        {filters.map((rule, i) => (
          <div className="advanced-card" key={i}>
            <div className="advanced-row">
              <select
                aria-label={`필터 ${i + 1} 동작`}
                value={rule.type}
                onChange={(e) => filter(i, { type: e.target.value as FilterRule['type'] })}
              >
                <option value="include">포함</option>
                <option value="exclude">제외</option>
              </select>
              <select
                aria-label={`필터 ${i + 1} 조건`}
                value={rule.kind}
                onChange={(e) => filter(i, { kind: e.target.value as FilterRule['kind'] })}
              >
                <option value="glob">파일 패턴</option>
                <option value="regex">정규식</option>
                <option value="size">파일 크기</option>
                <option value="date">수정 날짜</option>
              </select>
              <button
                type="button"
                className="button"
                onClick={() => update({ filters: filters.filter((_, n) => n !== i) })}
              >
                삭제
              </button>
            </div>
            {(rule.kind === 'glob' || rule.kind === 'regex') && (
              <input
                aria-label={`필터 ${i + 1} 패턴`}
                placeholder="예: **/*.pdf"
                value={rule.pattern ?? ''}
                onChange={(e) => filter(i, { pattern: e.target.value })}
              />
            )}
            {rule.kind === 'size' && (
              <div className="advanced-row">
                <label>
                  최소 바이트
                  <input
                    type="number"
                    min="0"
                    value={rule.minSize ?? ''}
                    onChange={(e) =>
                      filter(i, { minSize: e.target.value ? Number(e.target.value) : undefined })
                    }
                  />
                </label>
                <label>
                  최대 바이트
                  <input
                    type="number"
                    min="0"
                    value={rule.maxSize ?? ''}
                    onChange={(e) =>
                      filter(i, { maxSize: e.target.value ? Number(e.target.value) : undefined })
                    }
                  />
                </label>
              </div>
            )}
            {rule.kind === 'date' && (
              <div className="advanced-row">
                <label>
                  시작 날짜
                  <input
                    type="date"
                    value={rule.minDate?.slice(0, 10) ?? ''}
                    onChange={(e) =>
                      filter(i, {
                        minDate: e.target.value ? `${e.target.value}T00:00:00.000Z` : undefined
                      })
                    }
                  />
                </label>
                <label>
                  종료 날짜
                  <input
                    type="date"
                    value={rule.maxDate?.slice(0, 10) ?? ''}
                    onChange={(e) =>
                      filter(i, {
                        maxDate: e.target.value ? `${e.target.value}T23:59:59.999Z` : undefined
                      })
                    }
                  />
                </label>
              </div>
            )}
          </div>
        ))}
        <button
          type="button"
          className="button"
          onClick={() =>
            update({ filters: [...filters, { type: 'include', kind: 'glob', pattern: '**/*' }] })
          }
        >
          필터 추가
        </button>
      </fieldset>
      <fieldset className="advanced-group">
        <legend>작업 이벤트</legend>
        <p className="hint">
          표시된 순서로 실행합니다. Dummy에서도 동일하게 실행됩니다. 인자는 한 줄에 하나씩
          입력하세요. 실패 시 중단을 선택하면 백업을 성공으로 처리하지 않습니다.
        </p>
        {events.map((rule, i) => (
          <div className="advanced-card" key={i}>
            <div className="advanced-row">
              <select
                aria-label={`이벤트 ${i + 1} 시점`}
                value={rule.stage}
                onChange={(e) => event(i, { stage: e.target.value as TaskEvent['stage'] })}
              >
                <option value="pre">실행 전</option>
                <option value="post">성공 후</option>
                <option value="failure">실패 시</option>
                <option value="finally">항상 마무리</option>
              </select>
              <select
                aria-label={`이벤트 ${i + 1} 종류`}
                value={rule.kind}
                onChange={(e) => event(i, { kind: e.target.value as TaskEvent['kind'] })}
              >
                <option value="execute">프로그램 실행</option>
                <option value="service-start">서비스 시작</option>
                <option value="service-stop">서비스 중지</option>
              </select>
              <button
                type="button"
                className="button"
                onClick={() => update({ events: events.filter((_, n) => n !== i) })}
              >
                삭제
              </button>
            </div>
            {rule.kind === 'execute' ? (
              <>
                <div className="input-action">
                  <input
                    aria-label={`이벤트 ${i + 1} 실행 파일`}
                    placeholder="실행 파일 절대 경로"
                    value={rule.executable ?? ''}
                    onChange={(e) => event(i, { executable: e.target.value })}
                  />
                  <button
                    type="button"
                    className="button"
                    onClick={() => {
                      void api
                        .choosePath('eventExecutable')
                        .then((selected) => {
                          if (selected) event(i, { executable: selected })
                        })
                        .catch((error) => onError(String(error)))
                    }}
                  >
                    찾기
                  </button>
                </div>
                <textarea
                  aria-label={`이벤트 ${i + 1} 인자`}
                  placeholder="인자 한 줄에 하나"
                  rows={3}
                  value={(rule.args ?? []).join('\n')}
                  onChange={(e) =>
                    event(i, { args: e.target.value ? e.target.value.split('\n') : [] })
                  }
                />
              </>
            ) : (
              <input
                aria-label={`이벤트 ${i + 1} 서비스 이름`}
                placeholder="Windows 서비스 이름"
                value={rule.args?.[0] ?? ''}
                onChange={(e) => event(i, { args: [e.target.value] })}
              />
            )}
            <div className="advanced-row">
              <label>
                제한 시간 (초)
                <input
                  type="number"
                  min="1"
                  max="3600"
                  value={rule.timeoutMs / 1000}
                  onChange={(e) => event(i, { timeoutMs: Number(e.target.value) * 1000 })}
                />
              </label>
              <label>
                실패 시
                <select
                  value={rule.onFailure}
                  onChange={(e) =>
                    event(i, { onFailure: e.target.value as TaskEvent['onFailure'] })
                  }
                >
                  <option value="abort">백업 중단</option>
                  <option value="continue">경고를 남기고 계속</option>
                </select>
              </label>
            </div>
          </div>
        ))}
        <button
          type="button"
          className="button"
          onClick={() =>
            update({
              events: [
                ...events,
                {
                  stage: 'pre',
                  kind: 'execute',
                  executable: '',
                  args: [],
                  timeoutMs: 30000,
                  onFailure: 'abort'
                }
              ]
            })
          }
        >
          이벤트 추가
        </button>
      </fieldset>
    </>
  )
}
