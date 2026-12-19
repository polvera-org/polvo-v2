import { useId, useLayoutEffect, useRef, useState } from 'react'
import { CaretDownIcon, CheckIcon, MagnifyingGlassIcon } from '@phosphor-icons/react'
import './search-select.css'

export type Choice<T extends string> = {
  value: T
  label: string
  group?: string
  disabled?: boolean
  keywords?: string
  hint?: string
}
type Props<T extends string> = {
  label: string
  value: T | T[]
  options: Choice<T>[]
  change: (value: T) => void
  compact?: boolean
  placeholder?: string
}

export function SearchSelect<T extends string>({
  label,
  value,
  options,
  change,
  compact,
  placeholder,
}: Props<T>) {
  const id = useId()
  const button = useRef<HTMLButtonElement>(null),
    panel = useRef<HTMLDivElement>(null),
    search = useRef<HTMLInputElement>(null)
  const [open, setOpen] = useState(false),
    [query, filter] = useState(''),
    [highlight, setHighlight] = useState<T>()
  const selected = options.find((o) => o.value === value)
  const checked = (v: T) => (Array.isArray(value) ? value.includes(v) : v === value)
  const summary = Array.isArray(value)
    ? options
        .filter((o) => checked(o.value))
        .map((o) => o.label)
        .join(', ')
    : [selected?.label, selected?.group].filter(Boolean).join(' · ')
  const words = query.toLowerCase().trim().split(/\s+/)
  const visible = options.filter((o) => {
    const text = [o.label, o.group, o.keywords].join(' ').toLowerCase()
    return words.every((word) => text.includes(word))
  })
  const enabled = visible.filter((o) => !o.disabled)
  const active = enabled.find((o) => o.value === highlight) ?? enabled[0]
  const index = visible.indexOf(active)
  function show() {
    filter('')
    setHighlight(Array.isArray(value) ? undefined : value)
    setOpen(true)
  }
  function dismiss() {
    setOpen(false)
    button.current?.focus({ preventScroll: true })
  }
  function select(option: Choice<T>) {
    if (option.disabled) return
    if (!Array.isArray(value)) dismiss()
    if (option.value !== value) change(option.value)
  }
  useLayoutEffect(() => {
    if (!open) return
    const menu = panel.current!,
      anchor = button.current!,
      viewport = window.visualViewport
    function position() {
      const box = anchor.getBoundingClientRect(),
        edge = 8
      const top = viewport?.offsetTop ?? 0,
        bottom = top + (viewport?.height ?? innerHeight)
      const width = Math.min(Math.max(box.width, 300), innerWidth - edge * 2)
      const above = box.top - top - 6,
        below = bottom - box.bottom - 6
      const up = below < 300 && above > below
      const height = Math.min(
        352,
        Math.max(0, bottom - top - 2 * edge),
        Math.max(160, up ? above : below) - edge,
      )
      Object.assign(menu.style, {
        width: `${width}px`,
        maxHeight: `${height}px`,
        left: `${Math.max(edge, Math.min(box.left, innerWidth - width - edge))}px`,
        top: up ? 'auto' : `${Math.max(top + edge, Math.min(box.bottom + 6, bottom - height - edge))}px`,
        bottom: up
          ? `${innerHeight - Math.min(bottom - edge, Math.max(box.top - 6, top + height + edge))}px`
          : 'auto',
      })
    }
    // Keep the popup inside its owning dialog or pane, but above clipping ancestors.
    position()
    menu.showPopover()
    search.current?.focus({ preventScroll: true })
    const outside = (e: Event) => {
      if (!menu.contains(e.target as Node) && !anchor.contains(e.target as Node)) setOpen(false)
    }
    const scroll = (e: Event) => {
      if (!menu.contains(e.target as Node)) position()
    }
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('focusin', outside, true)
    window.addEventListener('resize', position)
    document.addEventListener('scroll', scroll, true)
    viewport?.addEventListener('resize', position)
    viewport?.addEventListener('scroll', position)
    return () => {
      menu.hidePopover()
      document.removeEventListener('pointerdown', outside, true)
      document.removeEventListener('focusin', outside, true)
      window.removeEventListener('resize', position)
      document.removeEventListener('scroll', scroll, true)
      viewport?.removeEventListener('resize', position)
      viewport?.removeEventListener('scroll', position)
    }
  }, [open])
  useLayoutEffect(() => {
    if (open) panel.current?.querySelector('[data-highlight=true]')?.scrollIntoView({ block: 'nearest' })
  }, [open, index, query])
  return (
    <>
      <button
        ref={button}
        type="button"
        className="search-trigger"
        aria-label={label}
        title={summary}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        onClick={() => (open ? dismiss() : show())}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault()
            show()
          }
        }}
      >
        <span>{compact ? selected?.label : summary}</span>
        <CaretDownIcon size={compact ? 11 : 14} />
      </button>
      {open && (
        <div ref={panel} popover="manual" className="search-panel">
          <div className="option-search">
            <MagnifyingGlassIcon size={17} />
            <input
              ref={search}
              role="combobox"
              autoComplete="off"
              spellCheck={false}
              aria-autocomplete="list"
              aria-expanded="true"
              aria-controls={id}
              aria-activedescendant={active ? `${id}-${index}` : undefined}
              aria-label={`Search ${label.toLowerCase()}`}
              placeholder={placeholder ?? `Search ${label.toLowerCase()}…`}
              value={query}
              onChange={(e) => {
                filter(e.target.value)
                setHighlight(undefined)
              }}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing) return
                if (e.key === 'Tab') {
                  dismiss()
                  return
                }
                if (!['ArrowDown', 'ArrowUp', 'Enter', 'Escape'].includes(e.key)) return
                e.preventDefault()
                e.stopPropagation()
                if (e.key === 'Escape') dismiss()
                else if (e.key === 'Enter') {
                  if (active) select(active)
                } else if (enabled.length) {
                  const i = enabled.indexOf(active) + (e.key === 'ArrowDown' ? 1 : -1)
                  setHighlight(enabled[(i + enabled.length) % enabled.length].value)
                }
              }}
            />
          </div>
          <div
            id={id}
            role="listbox"
            aria-label={label}
            aria-multiselectable={Array.isArray(value) || undefined}
            className="option-list"
          >
            {visible.map((o, i) => (
              <div key={o.value} role="presentation">
                {o.group && visible[i - 1]?.group !== o.group && (
                  <div className="option-group">{o.group}</div>
                )}
                <button
                  type="button"
                  tabIndex={-1}
                  id={`${id}-${i}`}
                  role="option"
                  aria-label={o.group ? `${o.label} · ${o.group}` : o.label}
                  aria-selected={checked(o.value)}
                  aria-description={o.hint}
                  disabled={o.disabled}
                  data-highlight={active === o}
                  onPointerMove={(e) => {
                    if (!o.disabled && e.pointerType === 'mouse') setHighlight(o.value)
                  }}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => select(o)}
                >
                  <span>{o.label}</span>
                  {o.hint && <small style={{ marginLeft: 'auto' }}>{o.hint}</small>}
                  {checked(o.value) && <CheckIcon weight="bold" size={15} />}
                </button>
              </div>
            ))}
            {!visible.length && (
              <div className="option-empty" role="status">
                No matches
              </div>
            )}
          </div>
        </div>
      )}
    </>
  )
}
