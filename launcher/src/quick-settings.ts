// Quick controls share the existing config/INI model; no separate preset store.

import { escapeHtml as e } from './state.ts'
import type { AppState, Values } from './types'

export const presetValues = (nvidia: boolean): Values => ({
  upscaler: nvidia ? 'dlss' : 'fsr',
  upscaler_mode: 'quality',
  frame_generation: '2x',
  frame_generator: nvidia ? 'dlss' : 'fsr',
  ...(nvidia ? { reflex: 'on' } : {}),
})
function segments(
  s: AppState,
  key: string,
  current: string,
  choices: [string, string][],
  launch = false,
): string {
  return `<div class="segments" role="group" aria-label="${e(key)}">${choices
    .map(([value, label]) => {
      const unavailable =
        (value === 'dlss' && s.hardware && !s.hardware.adapters.some((a) => a.vendorId === 0x10de)) ||
        (key === 'frame_generation' &&
          ['3x', '4x', '5x', '6x'].includes(value) &&
          ['fsr', 'ditto'].includes(s.snapshot?.values.frame_generator ?? ''))
      return `<button type="button" data-quick="${e(key)}" data-value="${e(value)}" data-store="${launch ? 'launch' : 'graphics'}" aria-pressed="${value === current}"${unavailable ? ' title="Unavailable for the detected GPU or selected frame-generation backend"' : ''}${s.process.active || s.busy || unavailable || (!launch && !s.snapshot) ? ' disabled' : ''}>${e(label)}</button>`
    })
    .join('')}</div>`
}
export function quickSettings(s: AppState): string {
  const value = (key: string) => s.snapshot?.values[key] ?? 'default'
  const select = (key: string, label: string): string => {
    const def = s.boot.definitions.find((d) => d.key === key)!
    return `<select aria-label="${label}" data-quick-select="${key}"${s.process.active || s.busy || !s.snapshot ? ' disabled' : ''}>${[['default', key === 'resolution' ? 'Auto (runtime)' : 'Auto'], ...def.choices.map((c) => [c, c])].map(([v, l]) => `<option value="${e(v)}"${value(key) === v ? ' selected' : ''}>${e(l)}</option>`).join('')}</select>`
  }
  const row = (label: string, description: string, controls: string) =>
    `<div class="quick-row"><div><strong>${label}</strong><small>${description}</small></div><div class="quick-controls">${controls}</div></div>`
  return `<section class="card quick-settings"><div class="section-heading"><div><h2>Quick settings</h2><p>Save automatically and apply when the game starts.</p></div><button class="quiet" data-page="Graphics">All settings →</button></div>
  ${row(
    'Console profile',
    'Which console the game sees.',
    segments(
      s,
      'console',
      s.config.launch.console,
      [
        ['default', 'Auto'],
        ['series-s', 'Series S'],
        ['series-x', 'Series X'],
      ],
      true,
    ),
  )}
  ${row('Resolution', 'Size of the game output.', select('resolution', 'Quick resolution'))}
  ${row('Texture quality', 'Uses the runtime’s texture-detail setting. Other quality fields are under All settings.', select('texture_detail', 'Quick texture quality'))}
  ${row(
    'Upscaler',
    'Reconstructs the picture from a lower render resolution.',
    segments(s, 'upscaler', value('upscaler'), [
      ['default', 'Auto'],
      ['off', 'Off'],
      ['dlss', 'DLSS'],
      ['fsr', 'FSR'],
      ['xess', 'XeSS'],
    ]) + select('upscaler_mode', 'Quick upscaler mode'),
  )}
  ${row(
    'Frame generation',
    'Inserts generated frames between rendered ones.',
    segments(s, 'frame_generation', value('frame_generation'), [
      ['default', 'Auto'],
      ['off', 'Off'],
      ['2x', '2×'],
      ['3x', '3×'],
      ['4x', '4×'],
    ]) +
      segments(s, 'frame_generator', value('frame_generator'), [
        ['default', 'Auto'],
        ['dlss', 'DLSS'],
        ['fsr', 'FSR'],
        ['xess', 'XeSS'],
      ]),
  )}
  ${row(
    'FPS cap',
    'Highest frame rate the title aims for.',
    segments(s, 'frame_rate', value('frame_rate'), [
      ['default', 'Auto'],
      ['30', '30'],
      ['40', '40'],
      ['60', '60'],
    ]),
  )}
   <div class="quick-row"><div><strong>External MFG-Unlocker</strong><small>Unavailable in this non-invasive integration. Use native supported hardware frame generation.</small></div><div class="quick-controls"><select aria-label="Quick MFG" data-quick-compat="useMfgUnlocker"${s.process.active || s.busy ? ' disabled' : ''}>${[
     ['default', 'Auto (runtime)'],
     ['0', 'Off'],
     ['1', 'On'],
   ]
     .map(
       ([v, l]) =>
         `<option value="${v}"${(s.config.compatibility.useMfgUnlocker ?? 'default') === v ? ' selected' : ''}>${l}</option>`,
     )
     .join('')}</select><button class="quiet" data-page="Runtimes">Manage runtimes →</button></div></div>
   <div class="row" style="margin-top:1rem"><button data-action="preset-rtx"${s.process.active || s.busy || !s.snapshot ? ' disabled' : ''}>Save DLSS + FG 2× preset</button><button data-action="preset-fsr"${s.process.active || s.busy || !s.snapshot ? ' disabled' : ''}>Save FSR + FG 2× preset</button></div><p class="muted">Library, GPU and driver support determine availability. Review command explains incompatible selections.</p></section>`
}
