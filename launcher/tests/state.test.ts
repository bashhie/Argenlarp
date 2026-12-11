import assert from 'node:assert/strict'
import test from 'node:test'
import { appendLogs, bytes, escapeHtml } from '../src/state.ts'

test('untrusted runtime output and paths are escaped as text', () => {
  assert.equal(escapeHtml('<img onerror="evil">&'), '&lt;img onerror=&quot;evil&quot;&gt;&amp;')
  assert.equal(escapeHtml('C:\\Juegos\\Córdoba & sol'), 'C:\\Juegos\\Córdoba &amp; sol')
})
test('logs remain bounded by line count and bytes without inventing metrics', () => {
  const s = { logs: [], lastMetric: undefined } as Parameters<typeof appendLogs>[0]
  appendLogs(
    s,
    Array.from({ length: 1200 }, () => ({ source: 'stdout', text: 'x'.repeat(4096) })),
  )
  assert.ok(s.logs.length <= 1000)
  assert.ok(s.logs.reduce((n, l) => n + l.text.length, 0) <= 1024 * 1024)
  assert.equal(s.lastMetric, undefined)
  appendLogs(s, [{ source: 'stderr', text: 'programs 4 translated of 8' }])
  assert.equal(s.lastMetric?.text, 'programs 4 translated of 8')
})
test('hardware quantities distinguish zero and unavailable', () => {
  assert.equal(bytes(null), 'Unavailable')
  assert.equal(bytes(0), '0 B')
  assert.equal(bytes(8 * 1024 ** 3), '8.0 GiB')
})
