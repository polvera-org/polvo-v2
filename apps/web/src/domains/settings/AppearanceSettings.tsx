import {
  CheckIcon,
  MoonIcon,
  MonitorIcon,
  SidebarSimpleIcon,
  SquaresFourIcon,
  SunIcon,
} from '@phosphor-icons/react'
import type { LayoutMode } from '../../api'
import type { Theme } from './Settings'
import { Button } from '../../ui/Button'

const layouts = [
  {
    mode: 'technical',
    name: 'Technical',
    detail: 'Chats in the middle, files on the right',
    icon: <SidebarSimpleIcon size={26} mirrored />,
  },
  {
    mode: 'friendly',
    name: 'Friendly',
    detail: 'No files panel, with pages for Skills and Projects',
    icon: <SquaresFourIcon size={26} />,
  },
] as const

export function AppearanceSettings({
  theme,
  changeTheme,
  layout,
  changeLayout,
}: {
  theme: Theme
  changeTheme: (v: Theme) => void
  layout: LayoutMode
  changeLayout: (v: LayoutMode) => void
}) {
  return (
    <>
      <h3>Theme</h3>
      <p>For this device.</p>
      <div className="theme-grid">
        {(['light', 'dark', 'system'] as const).map((v, i) => {
          const Icon = [SunIcon, MoonIcon, MonitorIcon][i]
          return (
            <Button
              key={v}
              className={theme === v ? 'chosen' : ''}
              aria-pressed={theme === v}
              onClick={() => changeTheme(v)}
            >
              <Icon size={26} />
              {v}
              {theme === v && <CheckIcon />}
            </Button>
          )
        })}
      </div>
      <h3>Layout</h3>
      <p>For all your devices.</p>
      <div className="theme-grid layouts">
        {layouts.map(({ mode, name, detail, icon }) => (
          <Button
            key={mode}
            className={layout === mode ? 'chosen' : ''}
            aria-pressed={layout === mode}
            onClick={() => changeLayout(mode)}
          >
            {icon}
            <span>
              {name}
              {layout === mode && <CheckIcon />}
            </span>
            <small>{detail}</small>
          </Button>
        ))}
      </div>
    </>
  )
}
