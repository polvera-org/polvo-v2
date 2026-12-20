import { CheckIcon, MoonIcon, MonitorIcon, SunIcon } from '@phosphor-icons/react'
import type { Theme } from './Settings'
import { Button } from '../../ui/Button'

export function AppearanceSettings({ theme, changeTheme }: { theme: Theme; changeTheme: (v: Theme) => void }) {
  return (
    <>
      <p>Choose how Polvo looks on this device.</p>
      <div className="theme-grid">
        {(['light', 'dark', 'system'] as const).map((v, i) => {
          const Icon = [SunIcon, MoonIcon, MonitorIcon][i]
          return (
            <Button key={v} className={theme === v ? 'chosen' : ''} onClick={() => changeTheme(v)}>
              <Icon size={26} />
              {v}
              {theme === v && <CheckIcon />}
            </Button>
          )
        })}
      </div>
    </>
  )
}