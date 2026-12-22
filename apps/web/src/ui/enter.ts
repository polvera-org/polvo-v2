/**
 * A `ref` for something that opens in place: it fades in once, when it appears. A CSS animation would play
 * again each time the page that holds it is shown.
 */
export function fadeIn(el: HTMLElement | null) {
  if (!el) return
  const style = getComputedStyle(el)
  el.animate(
    { opacity: [0, 1] },
    {
      duration: parseFloat(style.getPropertyValue('--pop-time')) * 1000,
      easing: style.getPropertyValue('--ease'),
    },
  )
}
