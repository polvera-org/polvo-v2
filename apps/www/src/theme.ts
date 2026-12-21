/*
 * Light or dark. The page follows the system until the visitor picks one with the toggle; the
 * pick is kept in this browser (the same key the inline script in each .html reads before
 * first paint).
 */
import { useEffect, useState } from 'react'

export type Theme = 'light' | 'dark'
export const THEME_KEY = 'polvo-www-theme'

const DARK = '(prefers-color-scheme: dark)'

function forced(): Theme | null {
  const value = document.documentElement.dataset.theme
  return value === 'light' || value === 'dark' ? value : null
}

export function useTheme(): [Theme, () => void] {
  const [theme, setTheme] = useState<Theme>(() => forced() ?? (window.matchMedia(DARK).matches ? 'dark' : 'light'))
  useEffect(() => {
    const query = window.matchMedia(DARK)
    const follow = () => {
      if (!forced()) setTheme(query.matches ? 'dark' : 'light')
    }
    query.addEventListener('change', follow)
    return () => query.removeEventListener('change', follow)
  }, [])
  const toggle = () => {
    const next: Theme = theme === 'dark' ? 'light' : 'dark'
    document.documentElement.dataset.theme = next
    try {
      localStorage.setItem(THEME_KEY, next)
    } catch {
      // private mode: the choice lasts for this page only
    }
    setTheme(next)
  }
  return [theme, toggle]
}
