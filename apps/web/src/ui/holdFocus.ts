/** Puts the focus on an element that does not take it by itself. */
export function holdFocus(element: HTMLElement) {
  // Only for now: with a tabindex, Tab would no longer reach a chat that scrolls.
  element.tabIndex = -1
  element.addEventListener('blur', () => element.removeAttribute('tabindex'), { once: true })
  element.focus({ preventScroll: true })
}
