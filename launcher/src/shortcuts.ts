import type { Values } from './types'

export function shortcutChord(
  event: Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>,
): string | null {
  if (event.metaKey || (!event.ctrlKey && !event.altKey)) return null
  const key = event.code.replace(/^(Key|Digit)/, '')
  if (!/^([A-Z0-9]|Enter|Comma|Period|Space|Home|End)$/.test(key)) return null
  return [event.ctrlKey ? 'Ctrl' : '', event.altKey ? 'Alt' : '', event.shiftKey ? 'Shift' : '', key]
    .filter(Boolean)
    .join('+')
}
export function shortcutConflict(shortcuts: Values, action: string, chord: string): string | undefined {
  return chord
    ? Object.entries(shortcuts).find(([key, value]) => key !== action && value === chord)?.[0]
    : undefined
}
export function isEditing(target: EventTarget | null): boolean {
  return (
    target instanceof Element && Boolean(target.closest('input, select, textarea, [contenteditable="true"]'))
  )
}
