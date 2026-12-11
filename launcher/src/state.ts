import type { AppState, LogLine } from './types'
export function escapeHtml(value: unknown): string {
  return String(value ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!,
  )
}
export function bytes(value: number | null | undefined): string {
  if (value == null) return 'Unavailable'
  if (value >= 1024 ** 3) return `${(value / 1024 ** 3).toFixed(1)} GiB`
  if (value >= 1024 ** 2) return `${(value / 1024 ** 2).toFixed(1)} MiB`
  return `${value.toLocaleString()} B`
}
export function appendLogs(state: Pick<AppState, 'logs' | 'lastMetric'>, lines: LogLine[]): void {
  for (const line of lines) {
    const at = new Date().toLocaleTimeString()
    const text = line.text.slice(0, 8192)
    state.logs.push({ ...line, text, at })
    // A last-reported log line, never an invented live sample or accumulated estimate.
    if (/\bfps\b|\bprograms .*translated|\bpipelines.*(?:ready|compiled|pending)/i.test(text))
      state.lastMetric = { text, at }
  }
  let size = state.logs.reduce((n, l) => n + l.text.length, 0)
  while (state.logs.length > 1000 || size > 1024 * 1024) size -= state.logs.shift()!.text.length
}
