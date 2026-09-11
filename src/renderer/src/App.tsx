import { useEffect, useRef, useState } from 'react'
import type { AppState, BackupTask, BackupType, Progress, Settings } from '../../shared/schema'
import { api, isPreview, newTask } from './api'
import {
  bytes,
  date,
  Empty,
  Icon,
  progressStyle,
  scheduleLabel,
  Switch,
  TypeBadge,
  types
} from './components'
import { TaskEditor } from './TaskEditor'
import { RestoreWizard } from './RestoreWizard'
import { RetentionPanel } from './RetentionPanel'

type Page =
  | 'dashboard'
  | 'tasks'
  | 'schedule'
  | 'history'
  | 'restore'
  | 'retention'
  | 'settings'
  | 'roadmap'
const pages: { id: Page; name: string; icon: string }[] = [
  { id: 'dashboard', name: '대시보드', icon: 'grid' },
  { id: 'tasks', name: '백업 작업', icon: 'folder' },
  { id: 'schedule', name: '스케줄', icon: 'clock' },
  { id: 'history', name: '실행 기록', icon: 'history' },
  { id: 'restore', name: '복원', icon: 'restore' },
  { id: 'retention', name: '보관 및 고정', icon: 'shield' }
]
const statusLabels = {
  running: '진행 중',
  succeeded: '완료',
  failed: '실패',
  cancelled: '취소',
  interrupted: '중단됨'
}

export function App() {
  const [state, setState] = useState<AppState | null>(null)
  const [page, setPage] = useState<Page>('dashboard')
  const [editor, setEditor] = useState<BackupTask | null>(null)
  const [progress, setProgress] = useState<Progress | null>(null)
  const [search, setSearch] = useState('')
  const [filter, setFilter] = useState('all')
  const [message, setMessage] = useState('')
  const [helpOpen, setHelpOpen] = useState(false)
  useEffect(() => {
    const offState = api.onState(setState)
    const offProgress = api.onProgress(setProgress)
    void api
      .getState()
      .then(setState)
      .catch((error) => setMessage(String(error)))
    return () => {
      offState()
      offProgress()
    }
  }, [])
  async function action(operation: () => Promise<unknown>) {
    setMessage('')
    try {
      await operation()
    } catch (error) {
      setMessage(String(error).replace('Error: ', ''))
    }
  }
  if (!state)
    return (
      <div className="loading">
        <Icon name="shield" size={40} />
        <h2>에브리백업</h2>
        <p>{message || '백업 작업을 불러오고 있습니다…'}</p>
      </div>
    )
  const busy = !!progress || state.runs.some((run) => run.status === 'running')
  const tasks = state.tasks.filter(
    (task) =>
      (!search || `${task.name} ${task.group}`.toLowerCase().includes(search.toLowerCase())) &&
      (filter === 'all' || task.type === filter)
  )
  const completed = state.runs.filter(
    (run) => run.status === 'succeeded' && run.effectiveType !== 'dummy'
  )
  const latest = state.runs.at(-1)
  const scheduled = state.tasks
    .filter((task) => task.enabled && state.nextRuns[task.id])
    .sort((a, b) => state.nextRuns[a.id]!.localeCompare(state.nextRuns[b.id]!))
  const title = [
    ...pages,
    { id: 'settings', name: '설정' },
    { id: 'roadmap', name: '기능 안내' }
  ].find((item) => item.id === page)?.name
  const taskTable = (
    <>
      <div className="table-toolbar">
        <div className="search">
          <Icon name="search" size={17} />
          <input
            aria-label="작업 검색"
            placeholder="작업 이름이나 그룹 검색"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        </div>
        <select
          aria-label="백업 타입 필터"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        >
          <option value="all">모든 백업 타입</option>
          {Object.keys(types).map((type) => (
            <option key={type}>{type}</option>
          ))}
        </select>
      </div>
      {tasks.length ? (
        <div className="table-scroll">
          <table className="task-table">
            <thead>
              <tr>
                <th>작업 이름</th>
                <th>백업 타입</th>
                <th>스케줄</th>
                <th>최근 실행</th>
                <th>활성</th>
                <th className="align-right">작업</th>
              </tr>
            </thead>
            <tbody>
              {tasks.map((task) => {
                const recent = state.runs.findLast((run) => run.taskId === task.id)
                return (
                  <tr key={task.id}>
                    <td>
                      <button
                        className="task-name"
                        disabled={busy}
                        onClick={() => setEditor(structuredClone(task))}
                      >
                        <span className={`folder-icon ${types[task.type].color}`}>
                          <Icon name={task.type === 'dummy' ? 'code' : 'folder'} />
                        </span>
                        <span>
                          <strong>{task.name}</strong>
                          <small>
                            {task.group || '그룹 없음'} ·{' '}
                            {task.compression.format === 'none'
                              ? '파일 그대로'
                              : task.compression.format.toUpperCase()}
                          </small>
                        </span>
                      </button>
                    </td>
                    <td>
                      <TypeBadge type={task.type} />
                    </td>
                    <td>
                      <span className="schedule-cell">
                        <Icon name="clock" size={14} />
                        {scheduleLabel(task.schedule)}
                      </span>
                    </td>
                    <td>
                      {recent ? (
                        <span className={`run-status ${recent.status}`}>
                          {statusLabels[recent.status]}
                        </span>
                      ) : (
                        <span className="muted">실행 전</span>
                      )}
                    </td>
                    <td>
                      <Switch
                        disabled={busy}
                        label={`${task.name} 활성화`}
                        value={task.enabled}
                        onChange={(enabled) =>
                          void action(() => api.saveTask({ ...task, enabled }))
                        }
                      />
                    </td>
                    <td>
                      <div className="row-actions">
                        <button
                          className="icon-button"
                          disabled={busy}
                          title="지금 백업"
                          aria-label={`${task.name} 지금 백업`}
                          onClick={() => void action(() => api.runTask(task.id))}
                        >
                          <Icon name="play" size={17} />
                        </button>
                        <button
                          className="icon-button"
                          disabled={busy}
                          title="작업 편집"
                          aria-label={`${task.name} 편집`}
                          onClick={() => setEditor(structuredClone(task))}
                        >
                          <Icon name="edit" size={16} />
                        </button>
                      </div>
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      ) : (
        <Empty title={state.tasks.length ? '검색 결과가 없습니다' : '첫 번째 백업을 만들어 보세요'}>
          {state.tasks.length
            ? '다른 이름이나 백업 타입으로 찾아보세요.'
            : '원본 폴더와 저장 위치를 선택하면 소중한 파일을 정기적으로 보관할 수 있습니다.'}
        </Empty>
      )}
    </>
  )
  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark">
            <Icon name="layers" size={24} />
          </span>
          <div>
            <strong>에브리백업</strong>
            <small>EVERYBACKUP</small>
          </div>
        </div>
        <div className="workspace-label">내 백업 공간</div>
        <nav aria-label="주 메뉴">
          {pages.map((item) => (
            <button
              key={item.id}
              className={page === item.id ? 'nav-item active' : 'nav-item'}
              onClick={() => setPage(item.id)}
            >
              <Icon name={item.icon} size={19} />
              {item.name}
              {item.id === 'tasks' && <span className="nav-count">{state.tasks.length}</span>}
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="local-card">
            <span className="local-icon">
              <Icon name="shield" size={21} />
            </span>
            <strong>내 PC 안에서, 안전하게</strong>
            <p>
              나의 파일은 나의 저장소에.
              <br />
              클라우드 없이 보관하세요.
            </p>
            <span>
              <i />
              로컬 백업
            </span>
          </div>
          <button
            className={`nav-item ${page === 'settings' ? 'active' : ''}`}
            onClick={() => setPage('settings')}
          >
            <Icon name="settings" size={19} />
            설정
          </button>
          <button
            className={`nav-item ${page === 'roadmap' ? 'active' : ''}`}
            onClick={() => setPage('roadmap')}
          >
            <Icon name="code" size={19} />
            기능 안내
          </button>
          <div className="version">
            v1.0.1 <span>RELEASE</span>
          </div>
        </div>
      </aside>
      <div className="main-shell">
        <header className="topbar">
          <div className="breadcrumb">
            내 백업 공간 <span>/</span>
            <strong>{title}</strong>
          </div>
          <div className="topbar-actions">
            <div className="engine-status">
              <i className={busy ? 'working' : ''} />
              {isPreview ? '화면 미리보기' : busy ? '작업 실행 중' : '백업 엔진 대기 중'}
              <span className="topbar-divider" />
              <Icon name="drive" size={17} />
              <span>이 PC</span>
            </div>
            <button
              type="button"
              className="help-button"
              title="도움말 및 사용법"
              aria-label="도움말 및 사용법"
              onClick={() => setHelpOpen(true)}
            >
              ?
            </button>
          </div>
        </header>
        <main>
          {isPreview && (
            <div className="preview-banner">
              브라우저 미리보기 · 예시 작업이며 파일 복사와 자동 실행은 작동하지 않습니다.
            </div>
          )}
          <div className="page-heading">
            <div>
              <span className="eyebrow">
                {page === 'dashboard' ? 'YOUR FILES, WELL KEPT.' : 'EVERYBACKUP WORKSPACE'}
              </span>
              <h1>{page === 'dashboard' ? '오늘도, 안심하고 작업하세요.' : title}</h1>
              <p>
                {page === 'dashboard'
                  ? '소중한 파일을 지키는 백업, 한눈에 확인하세요.'
                  : page === 'tasks'
                    ? '파일마다 알맞은 백업 방법과 일정을 설정하세요.'
                    : page === 'schedule'
                      ? '이 PC에서 실행될 다음 백업 일정을 확인하세요.'
                      : page === 'history'
                        ? '실행 결과와 검증된 백업 세트를 확인하세요.'
                        : page === 'settings'
                          ? '에브리백업의 실행 방식과 도구를 관리하세요.'
                          : page === 'restore'
                            ? '백업 시점을 선택하고 새 폴더로 복원하세요.'
                            : page === 'retention'
                              ? '백업 보관 기간과 고정 여부를 관리하세요.'
                              : '제공하는 기능과 사용 조건을 확인하세요.'}
              </p>
            </div>
            {['dashboard', 'tasks'].includes(page) && (
              <button
                className="button primary"
                disabled={busy}
                onClick={() => setEditor(newTask())}
              >
                <Icon name="plus" size={18} />새 백업 작업
              </button>
            )}
          </div>
          {message && (
            <div className="error alert" role="alert">
              <span>{message}</span>
              <button
                className="icon-button"
                aria-label="오류 메시지 닫기"
                onClick={() => setMessage('')}
              >
                <Icon name="close" size={16} />
              </button>
            </div>
          )}
          {busy && (
            <div className="running-panel">
              <div className="running-title">
                <span>
                  <Icon name="bolt" /> {progress?.phase || '백업 준비 중'}
                </span>
                <button className="button small" onClick={() => void action(() => api.cancelRun())}>
                  백업 취소
                </button>
              </div>
              <div className="progress-track">
                <span
                  style={progressStyle(
                    progress?.total ? (progress.files / progress.total) * 100 : 0
                  )}
                />
              </div>
              <small>
                {progress?.files ?? 0} / {progress?.total ?? 0} 파일 · {bytes(progress?.bytes ?? 0)}
              </small>
            </div>
          )}
          {page === 'dashboard' && (
            <>
              <div className="stats-grid">
                <div className="stat-card">
                  <div className="stat-top">
                    전체 백업 작업
                    <span className="stat-icon blue">
                      <Icon name="folder" />
                    </span>
                  </div>
                  <div className="stat-value">
                    {state.tasks.length}
                    <small>개</small>
                  </div>
                  <div className="stat-foot">
                    <span className="green-text">
                      {state.tasks.filter((task) => task.enabled).length}개 활성
                    </span>
                    <span>등록된 작업</span>
                  </div>
                </div>
                <div className="stat-card">
                  <div className="stat-top">
                    검증 완료한 백업
                    <span className="stat-icon green">
                      <Icon name="shield" />
                    </span>
                  </div>
                  <div className="stat-value">
                    {completed.length}
                    <small>회</small>
                  </div>
                  <div className="stat-foot">SHA-256 파일 무결성 검증</div>
                </div>
                <div className="stat-card">
                  <div className="stat-top">
                    백업한 데이터
                    <span className="stat-icon purple">
                      <Icon name="drive" />
                    </span>
                  </div>
                  <div className="stat-value">
                    {bytes(completed.reduce((sum, run) => sum + run.bytes, 0))}
                  </div>
                  <div className="stat-foot">누적 복사량 · 압축 전 기준</div>
                </div>
                <div className="stat-card">
                  <div className="stat-top">
                    다음 예약 백업
                    <span className="stat-icon amber">
                      <Icon name="clock" />
                    </span>
                  </div>
                  <div className="stat-value compact">
                    {scheduled[0] ? date(state.nextRuns[scheduled[0].id]) : '예정 없음'}
                  </div>
                  <div className="stat-foot">
                    {scheduled[0]?.name || '백업 작업에서 스케줄을 설정하세요'}
                  </div>
                </div>
              </div>
              <div className="dashboard-columns">
                <div className="dashboard-primary">
                  <section className="panel">
                    <div className="panel-heading">
                      <h2>
                        내 백업 작업 <span>{state.tasks.length}</span>
                      </h2>
                      <button className="text-button" onClick={() => setPage('tasks')}>
                        전체 보기
                        <Icon name="arrow" size={15} />
                      </button>
                    </div>
                    {taskTable}
                    <div className="panel-note">
                      <Icon name="shield" size={15} />
                      백업은 실행별 새 폴더에 저장됩니다. 원본 파일은 그대로 유지됩니다.
                    </div>
                  </section>
                  <section className="recent-panel">
                    <div className="recent-icon">
                      <Icon name="history" size={23} />
                    </div>
                    <div>
                      <h3>
                        {latest ? `최근 실행 · ${latest.taskName}` : '아직 실행된 백업이 없습니다'}
                      </h3>
                      <p>
                        {latest
                          ? `${date(latest.startedAt)} · ${statusLabels[latest.status]} · ${latest.message}`
                          : '첫 백업이 완료되면 실행 결과가 여기에 표시됩니다.'}
                      </p>
                    </div>
                    <button
                      className="icon-button"
                      title="실행 기록 보기"
                      onClick={() => setPage('history')}
                    >
                      <Icon name="arrow" />
                    </button>
                  </section>
                </div>
                <aside className="guide-card">
                  <span className="eyebrow">BACKUP GUIDE</span>
                  <h2>
                    내게 맞는
                    <br />
                    백업을 선택하세요.
                  </h2>
                  <p className="guide-intro">
                    보관할 파일과 사용 패턴에 따라
                    <br />네 가지 방법을 준비했습니다.
                  </p>
                  {Object.entries(types).map(([type, info]) => (
                    <button
                      key={type}
                      className="guide-type"
                      disabled={busy}
                      onClick={() => setEditor(newTask(type as BackupType))}
                    >
                      <span className={`type-icon ${info.color}`}>
                        <Icon name={info.icon} size={18} />
                      </span>
                      <div>
                        <strong>
                          {info.title}
                          <small>{info.subtitle}</small>
                        </strong>
                        <p>{info.description}</p>
                      </div>
                    </button>
                  ))}
                  <div className="guide-bottom">
                    <Icon name="check" size={16} />
                    증분·차등의 첫 백업은 자동 Full
                  </div>
                </aside>
              </div>
              <div className="quiet-footer">
                <Icon name="shield" size={15} />
                파일은 로컬에, 안심은 일상에.<span>에브리백업</span>
              </div>
            </>
          )}
          {page === 'tasks' && (
            <>
              <section className="panel">{taskTable}</section>
              {state.tasks.length > 0 && (
                <section className="panel task-management">
                  <h2>작업 관리</h2>
                  <p className="muted">
                    Full 강제 실행은 기존 기준점에 문제가 있을 때 새 백업 체인을 시작합니다.
                  </p>
                  {state.tasks.map((task) => (
                    <div className="setting-row" key={task.id}>
                      <strong>{task.name}</strong>
                      <div className="button-group">
                        <button
                          disabled={busy || task.type === 'dummy'}
                          className="button small"
                          onClick={() => void action(() => api.runTask(task.id, true))}
                        >
                          Full 실행
                        </button>
                        <button
                          disabled={busy}
                          className="button small"
                          onClick={() =>
                            setEditor({
                              ...structuredClone(task),
                              id: crypto.randomUUID(),
                              name: `${task.name} 복사`
                            })
                          }
                        >
                          복제
                        </button>
                        <button
                          disabled={busy}
                          className="button small danger"
                          onClick={() => {
                            if (
                              window.confirm(
                                `“${task.name}” 작업 설정을 삭제할까요? 백업 파일과 실행 이력은 보존됩니다.`
                              )
                            )
                              void action(() => api.deleteTask(task.id))
                          }}
                        >
                          삭제
                        </button>
                      </div>
                    </div>
                  ))}
                </section>
              )}
            </>
          )}
          {page === 'schedule' && (
            <section className="panel padded">
              <div className="panel-heading flush">
                <h2>다가오는 백업</h2>
                <span className="badge neutral">
                  시스템 시간대 · {Intl.DateTimeFormat().resolvedOptions().timeZone}
                </span>
              </div>
              {scheduled.length ? (
                scheduled.map((task) => (
                  <div className="schedule-item" key={task.id}>
                    <span className="type-icon blue">
                      <Icon name="clock" />
                    </span>
                    <div>
                      <strong>{task.name}</strong>
                      <p>{scheduleLabel(task.schedule)}</p>
                    </div>
                    <TypeBadge type={task.type} />
                    <time>{date(state.nextRuns[task.id])}</time>
                  </div>
                ))
              ) : (
                <Empty icon="clock" title="등록된 다음 일정이 없습니다">
                  활성화된 작업의 스케줄을 설정해 주세요.
                </Empty>
              )}
              <div className="notice">
                앱 종료·로그아웃·절전 중에는 실행하지 않습니다. 재실행 후 놓친 예약은 작업별 한
                번으로 합칩니다. 로그인 전 실행은 향후 Windows 서비스가 담당합니다.
              </div>
            </section>
          )}
          {page === 'history' && (
            <section className="panel">
              <div className="panel-heading">
                <h2>
                  실행 기록 <span>{state.runs.length}</span>
                </h2>
              </div>
              {state.runs.length ? (
                <div className="table-scroll">
                  <table>
                    <thead>
                      <tr>
                        <th>작업 / 실행 시간</th>
                        <th>실제 타입</th>
                        <th>결과</th>
                        <th>파일 / 크기</th>
                        <th>상세</th>
                      </tr>
                    </thead>
                    <tbody>
                      {[...state.runs].reverse().map((run) => (
                        <tr key={run.id}>
                          <td>
                            <strong>{run.taskName}</strong>
                            <small className="block muted">{date(run.startedAt)}</small>
                          </td>
                          <td>
                            <TypeBadge type={run.effectiveType} />
                          </td>
                          <td>
                            <span className={`run-status ${run.status}`}>
                              {statusLabels[run.status]}
                            </span>
                          </td>
                          <td>
                            {run.files}개<small className="block muted">{bytes(run.bytes)}</small>
                          </td>
                          <td className="history-detail">
                            {run.message}
                            {run.manifestPath && (
                              <small className="block path-text">{run.manifestPath}</small>
                            )}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <Empty icon="history" title="백업 기록을 기다리고 있습니다">
                  작업의 실행 버튼을 눌러 첫 백업을 시작해 보세요.
                </Empty>
              )}
            </section>
          )}
          {page === 'restore' && <RestoreWizard state={state} busy={busy} onError={setMessage} />}
          {page === 'retention' && (
            <RetentionPanel state={state} busy={busy} onError={setMessage} />
          )}
          {page === 'settings' && (
            <SettingsPanel initial={state.settings} busy={busy} onError={setMessage} />
          )}
          {page === 'roadmap' && <Roadmap />}
        </main>
      </div>
      {helpOpen && <HelpDialog onClose={() => setHelpOpen(false)} />}
      {editor && (
        <TaskEditor
          initial={editor}
          onClose={() => setEditor(null)}
          onSaved={() => setEditor(null)}
        />
      )}
    </div>
  )
}

function HelpDialog({ onClose }: { onClose: () => void }) {
  const dialogRef = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    dialogRef.current?.showModal()
  }, [])
  return (
    <dialog ref={dialogRef} className="help-dialog" onCancel={onClose} aria-labelledby="help-title">
      <header className="help-dialog-header">
        <div>
          <span className="eyebrow">HELP &amp; HOW TO USE</span>
          <h2 id="help-title">도움말 / 사용법</h2>
        </div>
        <button type="button" className="icon-button" aria-label="도움말 닫기" onClick={onClose}>
          <Icon name="close" />
        </button>
      </header>
      <div className="help-dialog-body">
        <section>
          <h3>빠른 시작</h3>
          <ol>
            <li>백업 작업에서 원본 파일·폴더와 독립된 저장 위치를 지정합니다.</li>
            <li>Full, Incremental, Differential 중 백업 방식을 선택합니다.</li>
            <li>스케줄을 설정하고 작업을 활성화한 뒤 저장합니다.</li>
            <li>복원에서는 성공한 백업 시점을 검색해 새 폴더로 복원합니다.</li>
          </ol>
        </section>
        <section>
          <h3>알아두기</h3>
          <ul>
            <li>예약 백업은 앱 또는 트레이가 실행 중일 때 동작합니다.</li>
            <li>ZIP·7z 압축에는 별도 설치된 7-Zip의 7z.exe가 필요합니다.</li>
            <li>격리는 파일을 보존하는 기능이며 디스크에서 영구 삭제하지 않습니다.</li>
          </ul>
        </section>
        <div className="help-dialog-meta">
          <span>
            제작자: <strong>Hogrima</strong>
          </span>
          <span>EveryBackup 1.0.1</span>
        </div>
      </div>
      <footer className="help-dialog-footer">
        <button type="button" className="button primary" onClick={onClose}>
          확인
        </button>
      </footer>
    </dialog>
  )
}

function SettingsPanel({
  initial,
  busy,
  onError
}: {
  initial: Settings
  busy: boolean
  onError: (error: string) => void
}) {
  const [settings, setSettings] = useState(initial)
  const [saved, setSaved] = useState(false)
  const update = (patch: Partial<Settings>) => {
    setSaved(false)
    setSettings((value) => ({ ...value, ...patch }))
  }
  return (
    <div className="settings-layout">
      <section className="panel padded">
        <h2>앱 실행 및 알림</h2>
        {(
          [
            [
              'launchAtLogin',
              'Windows 로그인 시 자동 실행',
              '설치된 앱에서 시작 프로그램으로 등록합니다.'
            ],
            [
              'startMinimized',
              '트레이에서 시작',
              '백그라운드로 시작하고 예약된 백업을 기다립니다.'
            ],
            [
              'closeToTray',
              '창을 닫아도 트레이에 유지',
              '창을 닫은 후에도 예약 백업을 실행합니다.'
            ],
            ['notifications', '백업 결과 알림', '작업이 끝나면 Windows 알림을 표시합니다.']
          ] as const
        ).map(([key, title, description]) => (
          <div className="setting-row" key={key}>
            <div>
              <strong>{title}</strong>
              <p>{description}</p>
            </div>
            <Switch
              disabled={busy}
              label={title}
              value={settings[key]}
              onChange={(value) => update({ [key]: value })}
            />
          </div>
        ))}
        <h2 className="settings-section-title">압축 도구</h2>
        <div className="field">
          <label htmlFor="sevenzip">7-Zip 실행 파일</label>
          <div className="input-action">
            <input
              id="sevenzip"
              value={settings.sevenZipPath}
              onChange={(event) => update({ sevenZipPath: event.target.value })}
            />
            <button
              disabled={busy}
              className="button"
              onClick={() => {
                void api
                  .choosePath('executable')
                  .then((value) => {
                    if (value) update({ sevenZipPath: value })
                  })
                  .catch((error) => onError(String(error)))
              }}
            >
              찾아보기
            </button>
          </div>
          <p className="hint">
            현재는 별도 설치된 7z.exe를 사용합니다. 암호화와 실행 파일 동봉은 후속 개발 항목입니다.
          </p>
        </div>
        <div className="settings-save">
          <span className="green-text" role="status">
            {saved ? '설정이 저장되었습니다.' : ''}
          </span>
          <button
            disabled={busy}
            className="button primary"
            onClick={() => {
              void api
                .saveSettings(settings)
                .then(() => setSaved(true))
                .catch((error) => onError(String(error)))
            }}
          >
            설정 저장
          </button>
        </div>
      </section>
      <section className="settings-note">
        <Icon name="drive" size={30} />
        <h3>로컬 애플리케이션 모드</h3>
        <p>현재 백업 엔진은 앱과 함께 실행됩니다. 창을 닫을 때는 트레이 유지를 켜 두세요.</p>
        <hr />
        <h4>Windows 서비스</h4>
        <span className="badge neutral">후속 구현</span>
        <p>로그인 전 자동 백업, 별도 서비스 계정, VSS는 서비스 호스트를 연결한 뒤 제공됩니다.</p>
      </section>
    </div>
  )
}
function Roadmap() {
  const rows = [
    ['기본 구조', 'Electron · React · TypeScript / 보안 IPC / Worker 격리', '구현'],
    ['작업 관리', '생성·수정·복제·활성화·삭제 / 정규화 모델', '구현'],
    ['핵심 백업', 'Full · Incremental · Differential / SHA-256 무결성 검증', '구현'],
    ['Dummy', '파일 작업 없는 정기 점검 / 이벤트 알림', '구현'],
    ['스케줄', '수동·한 번·간격·매일·매주·매월·매년 / 놓친 예약 병합', '구현'],
    ['압축', 'ZIP·7z / 외부 7z.exe 연동 / 아카이브 무결성 t 검사', '구현'],
    ['저장소 계층', 'SQLite WAL / JSON v1 이전 / 삭제한 작업의 이력 보존', '구현'],
    ['복원 마법사', '체인 역추적 순방향 복원 / Zip Slip 차단 / 무결성 검증', '구현'],
    ['보관 정책', 'Full 세대 수·보관 기간 / 참조 그래프 조상(Ancestor) 보호 GC / 격리', '구현'],
    ['Windows 서비스 & VSS', '로그인 전 백업 및 잠긴 파일의 스냅샷', '미지원'],
    ['원격 전송·암호화', 'FTP/FTPS/SFTP, 다중 저장소, 백업 파일 암호화', '미지원'],
    ['고급 필터', '포함·제외 / 정규식 / 파일 크기 / 수정 일자 복합 필터', '구현'],
    [
      '이벤트 파이프라인',
      'pre·post·failure·finally / 프로세스·서비스 제어 / shell 없는 실행',
      '구현'
    ],
    ['Windows 배포', '트레이 상주 / 로그인 자동 실행 / NSIS 64비트 설치 패키지', '구현']
  ]
  return (
    <section className="panel">
      <div className="panel-heading">
        <h2>에브리백업 1.0 기능 현황</h2>
        <span className="badge green">1.0 정식 릴리스</span>
      </div>
      <table>
        <thead>
          <tr>
            <th>영역</th>
            <th>범위</th>
            <th>상태</th>
          </tr>
        </thead>
        <tbody>
          {rows.map(([area, detail, status]) => (
            <tr key={area}>
              <td>
                <strong>{area}</strong>
              </td>
              <td>{detail}</td>
              <td>
                <span className={`badge ${status === '미지원' ? 'neutral' : 'green'}`}>
                  {status}
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="panel-note">
        로컬 파일 백업 1.0입니다. 예약 백업은 로그인한 상태에서 앱 또는 트레이가 실행 중일 때
        동작합니다.
      </div>
    </section>
  )
}
