import { useEffect, useRef, useState, type FormEvent } from 'react'
import { taskSchema, type BackupTask, type BackupType, type Schedule } from '../../shared/schema'
import { api } from './api'
import { Icon, Switch, types } from './components'
import { TaskAdvancedOptions } from './TaskAdvancedOptions'

const tabs = ['기본 설정', '원본과 저장 위치', '스케줄', '압축 및 고급']
export function TaskEditor({
  initial,
  onClose,
  onSaved
}: {
  initial: BackupTask
  onClose: () => void
  onSaved: () => void
}) {
  const [task, setTask] = useState(initial)
  const [tab, setTab] = useState(0)
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const dialogRef = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    dialogRef.current?.showModal()
  }, [])
  const update = (patch: Partial<BackupTask>) => setTask((current) => ({ ...current, ...patch }))
  async function choose(kind: 'source' | 'sourceFile' | 'destination') {
    try {
      const selected = await api.choosePath(kind)
      if (selected)
        update(
          kind !== 'destination'
            ? { sources: [...task.sources, selected] }
            : { destination: selected }
        )
    } catch (err) {
      setError(String(err))
    }
  }
  async function submit(event: FormEvent) {
    event.preventDefault()
    setError('')
    const result = taskSchema.safeParse(task)
    if (!result.success) {
      setError(result.error.issues.map((issue) => issue.message).join(' · '))
      return
    }
    if (
      task.schedule.kind === 'once' &&
      +new Date(task.schedule.at) <= Date.now() &&
      JSON.stringify(initial.schedule) !== JSON.stringify(task.schedule)
    ) {
      setError('한 번 실행 스케줄은 미래 일시를 지정하세요.')
      return
    }
    setSaving(true)
    try {
      await api.saveTask(result.data)
      onSaved()
    } catch (err) {
      setError(String(err))
    } finally {
      setSaving(false)
    }
  }
  const changeSchedule = (kind: Schedule['kind']) => {
    const time = '21:00'
    const values: Record<Schedule['kind'], Schedule> = {
      manual: { kind: 'manual' },
      daily: { kind: 'daily', time },
      weekly: { kind: 'weekly', time, days: [1] },
      interval: { kind: 'interval', minutes: 60, startTime: '09:00', endTime: '18:00' },
      monthly: { kind: 'monthly', time, day: 1 },
      yearly: { kind: 'yearly', time, month: 1, day: 1 },
      once: { kind: 'once', at: new Date(Date.now() + 3600000).toISOString() }
    }
    update({ schedule: values[kind] })
  }
  return (
    <dialog ref={dialogRef} className="editor" onCancel={onClose} aria-labelledby="editor-title">
      <form onSubmit={submit}>
        <header className="editor-heading">
          <div>
            <span className="eyebrow">BACKUP TASK</span>
            <h2 id="editor-title">{initial.name ? '백업 작업 편집' : '새 백업 작업'}</h2>
          </div>
          <button type="button" className="icon-button" aria-label="닫기" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="editor-tabs">
          {tabs.map((name, index) => (
            <button
              type="button"
              key={name}
              className={tab === index ? 'active' : ''}
              onClick={() => setTab(index)}
            >
              <span>{index + 1}</span>
              {name}
            </button>
          ))}
        </div>
        <div className="editor-body">
          {tab === 0 && (
            <>
              <div className="field">
                <label htmlFor="task-name">작업 이름</label>
                <input
                  autoFocus
                  id="task-name"
                  placeholder="예: 매일 업무 문서 백업"
                  value={task.name}
                  onChange={(event) => update({ name: event.target.value })}
                />
              </div>
              <div className="field">
                <label htmlFor="task-group">
                  그룹 <small>선택</small>
                </label>
                <input
                  id="task-group"
                  placeholder="개인, 업무, 프로젝트…"
                  value={task.group}
                  onChange={(event) => update({ group: event.target.value })}
                />
              </div>
              <label className="field-label">백업 타입</label>
              <div className="type-options">
                {Object.entries(types).map(([key, info]) => (
                  <button
                    type="button"
                    key={key}
                    className={`type-option ${task.type === key ? 'selected' : ''}`}
                    onClick={() => update({ type: key as BackupType })}
                  >
                    <span className={`type-icon ${info.color}`}>
                      <Icon name={info.icon} />
                    </span>
                    <strong>
                      {info.title}
                      <small>{info.subtitle}</small>
                    </strong>
                    <p>{info.description}</p>
                    {task.type === key && (
                      <span className="selected-check">
                        <Icon name="check" size={14} />
                      </span>
                    )}
                  </button>
                ))}
              </div>
              <div className="setting-row">
                <div>
                  <strong>작업 활성화</strong>
                  <p>설정한 스케줄에 따라 자동으로 실행합니다.</p>
                </div>
                <Switch
                  label="작업 활성화"
                  value={task.enabled}
                  onChange={(enabled) => update({ enabled })}
                />
              </div>
              {task.type === 'dummy' && (
                <div className="field">
                  <label htmlFor="dummy-message">실행 기록 메시지</label>
                  <input
                    id="dummy-message"
                    value={task.dummyMessage}
                    onChange={(event) => update({ dummyMessage: event.target.value })}
                  />
                  <p className="hint">
                    Dummy는 파일을 복사하지 않고, 고급 설정의 이벤트를 실행한 뒤 이력과 알림을
                    남깁니다.
                  </p>
                </div>
              )}
            </>
          )}
          {tab === 1 && (
            <>
              {task.type === 'dummy' ? (
                <div className="notice">Dummy는 원본과 저장 위치를 사용하지 않습니다.</div>
              ) : (
                <>
                  <div className="field">
                    <label htmlFor="sources">원본 파일 / 폴더</label>
                    <textarea
                      id="sources"
                      rows={4}
                      placeholder={'C:\\Users\\사용자\\Documents\nC:\\Projects'}
                      value={task.sources.join('\n')}
                      onChange={(event) => update({ sources: event.target.value.split('\n') })}
                    />
                    <div className="field-bottom">
                      <small>절대 경로를 한 줄에 하나씩 입력하세요. 빈 줄은 제거해 주세요.</small>
                      <button
                        type="button"
                        className="button small"
                        onClick={() => void choose('sourceFile')}
                      >
                        파일 추가
                      </button>
                      <button
                        type="button"
                        className="button small"
                        onClick={() => void choose('source')}
                      >
                        <Icon name="plus" size={15} />
                        폴더 추가
                      </button>
                    </div>
                  </div>
                  <div className="path-connector">
                    <span />
                    <Icon name="arrow" size={18} />
                    <span />
                  </div>
                  <div className="field">
                    <label htmlFor="destination">백업 저장 위치</label>
                    <div className="input-action">
                      <input
                        id="destination"
                        placeholder="D:\Backups"
                        value={task.destination}
                        onChange={(event) => update({ destination: event.target.value })}
                      />
                      <button
                        type="button"
                        className="button"
                        onClick={() => void choose('destination')}
                      >
                        찾아보기
                      </button>
                    </div>
                    <p className="hint">
                      기존 폴더를 선택하세요. 그 안에 EveryBackup / 작업 ID / 실행별 폴더가
                      생성됩니다.
                    </p>
                  </div>
                  <div className="setting-row">
                    <div>
                      <strong>하위 폴더 포함</strong>
                      <p>원본 폴더의 하위 디렉터리까지 백업합니다.</p>
                    </div>
                    <Switch
                      label="하위 폴더 포함"
                      value={task.recursive}
                      onChange={(recursive) => update({ recursive })}
                    />
                  </div>
                  <div className="notice">
                    <Icon name="shield" />
                    원본은 수정하지 않습니다. 이전 백업도 덮어쓰지 않습니다.
                  </div>
                </>
              )}
            </>
          )}
          {tab === 2 && (
            <>
              <div className="field">
                <label htmlFor="schedule-kind">실행 주기</label>
                <select
                  id="schedule-kind"
                  value={task.schedule.kind}
                  onChange={(event) => changeSchedule(event.target.value as Schedule['kind'])}
                >
                  {[
                    ['manual', '수동'],
                    ['once', '한 번'],
                    ['interval', '지정 간격'],
                    ['daily', '매일'],
                    ['weekly', '매주'],
                    ['monthly', '매월'],
                    ['yearly', '매년']
                  ].map(([value, label]) => (
                    <option value={value} key={value}>
                      {label}
                    </option>
                  ))}
                </select>
              </div>
              {'time' in task.schedule && (
                <div className="field">
                  <label htmlFor="schedule-time">실행 시간</label>
                  <input
                    id="schedule-time"
                    type="time"
                    value={task.schedule.time}
                    onChange={(event) =>
                      update({
                        schedule: { ...task.schedule, time: event.target.value } as Schedule
                      })
                    }
                  />
                </div>
              )}
              {task.schedule.kind === 'interval' && (
                <>
                  <div className="schedule-range">
                    <div className="field">
                      <label htmlFor="interval-start">시작 시간</label>
                      <input
                        id="interval-start"
                        type="time"
                        value={task.schedule.startTime}
                        onChange={(event) =>
                          update({
                            schedule: {
                              ...task.schedule,
                              startTime: event.target.value
                            } as Extract<Schedule, { kind: 'interval' }>
                          })
                        }
                      />
                    </div>
                    <div className="field">
                      <label htmlFor="interval-end">종료 시간</label>
                      <input
                        id="interval-end"
                        type="time"
                        value={task.schedule.endTime}
                        onChange={(event) =>
                          update({
                            schedule: {
                              ...task.schedule,
                              endTime: event.target.value
                            } as Extract<Schedule, { kind: 'interval' }>
                          })
                        }
                      />
                    </div>
                  </div>
                  <div className="field">
                    <label htmlFor="interval">간격 (분)</label>
                    <input
                      id="interval"
                      type="number"
                      min="1"
                      max="525600"
                      value={task.schedule.minutes}
                      onChange={(event) =>
                        update({
                          schedule: {
                            ...task.schedule,
                            minutes: Number(event.target.value)
                          } as Extract<Schedule, { kind: 'interval' }>
                        })
                      }
                    />
                    <p className="hint">
                      지정한 시작 시각부터 간격대로 실행하며 종료 시각까지 포함합니다. 예:
                      09:00~18:00, 60분 간격.
                    </p>
                  </div>
                </>
              )}
              {task.schedule.kind === 'weekly' && (
                <div className="field">
                  <label>실행 요일</label>
                  <div className="weekdays">
                    {Array.from('일월화수목금토').map((day, index) => {
                      const schedule = task.schedule as Extract<Schedule, { kind: 'weekly' }>
                      return (
                        <button
                          type="button"
                          key={day}
                          aria-pressed={schedule.days.includes(index)}
                          className={schedule.days.includes(index) ? 'selected' : ''}
                          onClick={() =>
                            update({
                              schedule: {
                                ...schedule,
                                days: schedule.days.includes(index)
                                  ? schedule.days.filter((value) => value !== index)
                                  : [...schedule.days, index]
                              }
                            })
                          }
                        >
                          {day}
                        </button>
                      )
                    })}
                  </div>
                </div>
              )}
              {task.schedule.kind === 'yearly' && (
                <div className="field">
                  <label htmlFor="month">월</label>
                  <input
                    id="month"
                    type="number"
                    min="1"
                    max="12"
                    value={task.schedule.month}
                    onChange={(event) =>
                      update({
                        schedule: {
                          ...task.schedule,
                          month: Number(event.target.value)
                        } as Schedule
                      })
                    }
                  />
                </div>
              )}
              {'day' in task.schedule && (
                <div className="field">
                  <label htmlFor="day">일</label>
                  <input
                    id="day"
                    type="number"
                    min="1"
                    max="31"
                    value={task.schedule.day}
                    onChange={(event) =>
                      update({
                        schedule: { ...task.schedule, day: Number(event.target.value) } as Schedule
                      })
                    }
                  />
                  <p className="hint">해당 날짜가 없는 달은 건너뜁니다.</p>
                </div>
              )}
              {task.schedule.kind === 'once' && (
                <div className="field">
                  <label htmlFor="once">실행 일시 (시간대 포함 ISO 형식)</label>
                  <input
                    id="once"
                    value={task.schedule.at}
                    onChange={(event) =>
                      update({ schedule: { kind: 'once', at: event.target.value } })
                    }
                  />
                  <p className="hint">예: 2026-12-01T21:00:00+09:00 · 미래 일시를 입력하세요.</p>
                </div>
              )}
              <div className="notice">
                <Icon name="clock" />
                <div>
                  이 PC의 시간대를 사용합니다.
                  <br />
                  앱이 트레이에서 실행 중일 때 예약 백업이 작동합니다. 놓친 예약은 앱 재시작 시 한
                  번 실행합니다.
                </div>
              </div>
            </>
          )}
          {tab === 3 && (
            <>
              <div className="field">
                <label htmlFor="compression">압축 형식</label>
                <select
                  id="compression"
                  disabled={task.type === 'dummy'}
                  value={task.compression.format}
                  onChange={(event) =>
                    update({
                      compression: {
                        ...task.compression,
                        format: event.target.value as 'none' | 'zip' | '7z'
                      }
                    })
                  }
                >
                  <option value="none">압축 안 함 · 파일 그대로 보관</option>
                  <option value="zip">ZIP · 호환성이 높은 압축</option>
                  <option value="7z">7z · 높은 압축률</option>
                </select>
                <p className="hint">
                  ZIP·7z는 PC에 설치된 7-Zip을 사용합니다. 설정에서 7z.exe 경로를 지정하세요.
                </p>
              </div>
              {task.compression.format !== 'none' && (
                <div className="field">
                  <label htmlFor="level">압축 수준 · {task.compression.level}</label>
                  <input
                    id="level"
                    type="range"
                    min="0"
                    max="9"
                    value={task.compression.level}
                    onChange={(event) =>
                      update({
                        compression: { ...task.compression, level: Number(event.target.value) }
                      })
                    }
                  />
                  <div className="field-bottom">
                    <small>빠르게</small>
                    <small>작게</small>
                  </div>
                </div>
              )}
              <div className="field">
                <label htmlFor="full-every">Full 생성 주기</label>
                <div className="input-action">
                  <input
                    id="full-every"
                    type="number"
                    min="0"
                    max="10000"
                    value={task.fullEvery}
                    onChange={(event) => update({ fullEvery: Number(event.target.value) })}
                  />
                  <span>회마다</span>
                </div>
                <p className="hint">
                  첫 실행은 Full입니다. 7이면 Full 이후 7회째 실행을 다시 Full로 만듭니다. 실패는
                  세지 않습니다. 0은 주기 전환을 끕니다.
                </p>
              </div>
              <div className="field">
                <label htmlFor="excludes">제외 패턴</label>
                <textarea
                  id="excludes"
                  rows={4}
                  value={task.excludes.join('\n')}
                  onChange={(event) =>
                    update({ excludes: event.target.value.split('\n').filter(Boolean) })
                  }
                />
                <p className="hint">
                  한 줄에 하나. **/node_modules/**, *.tmp 등 glob 패턴을 지원합니다.
                </p>
              </div>
              <TaskAdvancedOptions task={task} update={update} onError={setError} />
            </>
          )}
          {error && (
            <div role="alert" className="error">
              {error}
            </div>
          )}
        </div>
        <footer className="editor-footer">
          <span>{tab + 1} / 4</span>
          <div>
            <button className="button" type="button" onClick={onClose}>
              취소
            </button>
            {tab < 3 ? (
              <button className="button primary" type="button" onClick={() => setTab(tab + 1)}>
                다음
                <Icon name="arrow" size={16} />
              </button>
            ) : (
              <button disabled={saving} className="button primary" type="submit">
                {saving ? '저장 중…' : '작업 저장'}
              </button>
            )}
          </div>
        </footer>
      </form>
    </dialog>
  )
}
