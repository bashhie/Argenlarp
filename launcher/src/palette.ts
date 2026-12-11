import type { Config } from './types'

export function accentInk(hex: string): string {
  const channels = [1, 3, 5].map((index) => Number.parseInt(hex.slice(index, index + 2), 16) / 255)
  const luminance = channels.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
  return 0.2126 * luminance[0]! + 0.7152 * luminance[1]! + 0.0722 * luminance[2]! > 0.179
    ? '#000000'
    : '#ffffff'
}
export function applyAppearance(theme: string, scale: number, preferences?: Config['preferences']): void {
  document.documentElement.dataset.theme = theme
  document.documentElement.style.fontSize = `${(14 * scale) / 100}px`
  const root = document.documentElement
  root.dataset.motion = preferences?.motion ?? 'system'
  root.dataset.background = preferences?.background ?? 'ambient'
  root.style.setProperty('--panel-opacity', `${(preferences?.panelOpacity ?? 100) / 100}`)
  if (preferences?.accent && /^#[0-9a-f]{6}$/i.test(preferences.accent)) {
    root.style.setProperty('--accent', preferences.accent)
    root.style.setProperty('--accent-ink', accentInk(preferences.accent))
    root.style.setProperty('--focus', preferences.accent)
  } else {
    for (const key of ['--accent', '--accent-ink', '--focus']) root.style.removeProperty(key)
  }
}
