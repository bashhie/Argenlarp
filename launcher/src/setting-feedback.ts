// Feedback confirms persistence, never a speculative input or failed write.
const animations = new WeakMap<HTMLElement, Animation>()
export function feedbackKeyframes(reduced: boolean): Keyframe[] {
  return reduced
    ? [{ opacity: 0.6 }, { opacity: 1 }]
    : [
        { opacity: 0, transform: 'scale(0.97)' },
        { opacity: 1, transform: 'scale(1)' },
      ]
}
export function settingFeedback(row: HTMLElement, text: string, success = false): void {
  const feedback = row.querySelector<HTMLElement>('.setting-feedback')!
  animations.get(row)?.cancel()
  feedback.textContent = text
  row.dataset.saveState = success ? 'saved' : 'pending'
  row.dataset.animation = 'idle'
  if (!success) return
  if (document.documentElement.dataset.motion === 'off') return
  const reduced =
    document.documentElement.dataset.motion === 'reduced' ||
    matchMedia('(prefers-reduced-motion: reduce)').matches
  const animation = feedback.animate(feedbackKeyframes(reduced), {
    duration: 160,
    easing: 'cubic-bezier(0.23, 1, 0.32, 1)',
  })
  animations.set(row, animation)
  row.dataset.animation = 'running'
  void animation.finished
    .catch(() => {})
    .finally(() => {
      if (animations.get(row) === animation) {
        row.dataset.animation = 'idle'
        animations.delete(row)
      }
    })
}
