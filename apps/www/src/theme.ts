/*
 * Light or dark. The page follows the system until the visitor picks one with the toggle; the
 * pick is kept in this browser and applied before first paint (the inline script that
 * vite.config.ts writes into each page reads the same key).
 */
export const THEME_KEY = 'polvo-www-theme'

export function toggleTheme(): void {
  const root = document.documentElement
  const now = root.dataset.theme ?? (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
  const next = now === 'dark' ? 'light' : 'dark'
  root.dataset.theme = next
  try {
    localStorage.setItem(THEME_KEY, next)
  } catch {
    // private mode: the choice lasts for this page only
  }
}
