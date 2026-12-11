// Independent WAAPI/CSS behavior adaptations informed by inspected React Bits
// AnimatedContent, FadeContent, GlareHover, GradientText and ShinyText. See ATTRIBUTION.md.
// No React Bits source, GSAP, React, canvas or continuous render loop is bundled.
export const easeOut = 'cubic-bezier(0.23, 1, 0.32, 1)'
export function reducedMotion(): boolean {
  return (
    document.documentElement.dataset.motion !== 'system' ||
    matchMedia('(prefers-reduced-motion: reduce)').matches
  )
}
export function enterPage(host: HTMLElement, keyboard = false): void {
  if (keyboard || document.hidden || document.documentElement.dataset.motion === 'off') return
  host.getAnimations({ subtree: true }).forEach((animation) => {
    animation.cancel()
  })
  const reduced = reducedMotion()
  const heading = host.querySelector<HTMLElement>('.page-heading, .hero')
  const targets = [
    heading,
    ...host.querySelectorAll<HTMLElement>(
      ':scope > .stack > .card, :scope > .stack > .grid, :scope > .stack > .launch-layout',
    ),
  ]
    .filter((target): target is HTMLElement => Boolean(target))
    .slice(0, 4)
  for (const [index, target] of targets.entries()) {
    target.animate(
      reduced
        ? [{ opacity: 0.7 }, { opacity: 1 }]
        : [
            { opacity: 0, transform: 'translateY(8px)' },
            { opacity: 1, transform: 'translateY(0)' },
          ],
      { duration: reduced ? 120 : 220, delay: reduced ? 0 : index * 30, easing: easeOut },
    )
  }
  const art = host.querySelector<HTMLElement>('.launch-art')
  if (art && !reduced)
    art.animate(
      [
        { transform: 'translateX(8px)', opacity: 0.5 },
        { transform: 'translateX(0)', opacity: 1 },
      ],
      { duration: 260, easing: easeOut },
    )
}
export function dialogMotion(dialog: HTMLDialogElement): void {
  if (document.documentElement.dataset.motion === 'off') return
  dialog.animate(
    reducedMotion()
      ? [{ opacity: 0.7 }, { opacity: 1 }]
      : [
          { opacity: 0, transform: 'scale(0.97)' },
          { opacity: 1, transform: 'scale(1)' },
        ],
    { duration: 180, easing: easeOut },
  )
}
export function settleHiddenAnimations(): void {
  document.documentElement.dataset.hidden = String(document.hidden)
  if (document.hidden)
    document.getAnimations().forEach((animation) => {
      if (animation.effect?.getTiming().iterations !== Infinity) animation.finish()
    })
}
document.addEventListener('visibilitychange', settleHiddenAnimations)
window.addEventListener(
  'pagehide',
  () => document.removeEventListener('visibilitychange', settleHiddenAnimations),
  { once: true },
)
