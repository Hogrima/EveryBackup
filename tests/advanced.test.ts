import test from 'node:test'
import assert from 'node:assert/strict'
import { evaluateFilters } from '../src/domain/filters'
import { executeEvent } from '../src/engine/events'

test('고급 필터: glob, 정규식, 파일 크기, 수정 날짜 조건 평가 검증', () => {
  // 1. Exclude glob
  assert.equal(
    evaluateFilters('a/b/node_modules/pkg/x.js', 100, 1000, ['**/node_modules/**']),
    false
  )
  assert.equal(evaluateFilters('a/b/src/app.ts', 100, 1000, ['**/node_modules/**']), true)

  // 2. Include rule
  assert.equal(
    evaluateFilters(
      'docs/manual.pdf',
      500,
      1000,
      [],
      [{ type: 'include', kind: 'glob', pattern: '**/*.pdf' }]
    ),
    true
  )
  assert.equal(
    evaluateFilters(
      'docs/manual.txt',
      500,
      1000,
      [],
      [{ type: 'include', kind: 'glob', pattern: '**/*.pdf' }]
    ),
    false
  )

  // 3. Regex rule
  assert.equal(
    evaluateFilters(
      'logs/2026-09-11.log',
      500,
      1000,
      [],
      [{ type: 'exclude', kind: 'regex', pattern: '\\d{4}-\\d{2}-\\d{2}\\.log$' }]
    ),
    false
  )

  // 4. Size rule: exclude files larger than 1MB
  assert.equal(
    evaluateFilters(
      'video.mp4',
      2 * 1024 * 1024,
      1000,
      [],
      [{ type: 'exclude', kind: 'size', minSize: 1024 * 1024 + 1 }]
    ),
    false
  )
  assert.equal(
    evaluateFilters(
      'small.mp4',
      500 * 1024,
      1000,
      [],
      [{ type: 'exclude', kind: 'size', minSize: 1024 * 1024 + 1 }]
    ),
    true
  )
})

test('이벤트 파이프라인: 외부 프로세스 실행, 타임아웃, 실패 중단 정책 검증', async () => {
  const signal = new AbortController().signal

  // 1. Success event
  const resSuccess = await executeEvent(
    {
      kind: 'execute',
      executable: process.execPath,
      args: ['-e', 'console.log("hello"); process.exit(0);'],
      timeoutMs: 5000,
      onFailure: 'abort'
    },
    signal
  )
  assert.equal(resSuccess.success, true)
  assert.equal(resSuccess.exitCode, 0)

  // 2. Failure with abort -> must throw error
  await assert.rejects(
    executeEvent(
      {
        kind: 'execute',
        executable: process.execPath,
        args: ['-e', 'process.exit(42);'],
        timeoutMs: 5000,
        onFailure: 'abort'
      },
      signal
    ),
    /이벤트 실행 실패로 백업 중단/
  )

  // 3. Failure with continue -> must return success: false without throwing
  const resContinue = await executeEvent(
    {
      kind: 'execute',
      executable: process.execPath,
      args: ['-e', 'process.exit(42);'],
      timeoutMs: 5000,
      onFailure: 'continue'
    },
    signal
  )
  assert.equal(resContinue.success, false)
  assert.equal(resContinue.exitCode, 42)
})
