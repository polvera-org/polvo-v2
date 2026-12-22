import { useId, useRef, useState, type ReactNode } from 'react'
import { CaretDownIcon } from '@phosphor-icons/react'
import './search-select.css'
import { SearchSelectPanel } from './SearchSelectPanel'
import { useSearchSelectPopover } from './useSearchSelectPopover'

export type Choice<T extends string> = {
  value: T
  label: string
  icon?: ReactNode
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
  /** An extra choice made from what was typed, such as an id that no option lists. */
  typed?: (query: string) => Choice<T> | undefined
}

export function SearchSelect<T extends string>({
  label,
  value,
  options,
  change,
  compact,
  placeholder,
  typed,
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
  const matches = options
    .filter((o) => {
      const text = [o.label, o.group, o.keywords].join(' ').toLowerCase()
      return words.every((word) => text.includes(word))
    })
    // Nobody scrolls through more, and a project can have thousands of files.
    .slice(0, 500)
  const extra = query.trim() ? typed?.(query.trim()) : undefined
  const visible = extra ? [...matches, extra] : matches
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
  useSearchSelectPopover(open, button, panel, search, setOpen, index, query)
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
        <span>{(compact ? selected?.label : summary) || label}</span>
        <CaretDownIcon size={compact ? 11 : 14} />
      </button>
      {open && (
        <SearchSelectPanel
          id={id}
          panel={panel}
          search={search}
          label={label}
          placeholder={placeholder}
          query={query}
          filter={filter}
          setHighlight={setHighlight}
          visible={visible}
          enabled={enabled}
          active={active}
          index={index}
          checked={checked}
          select={select}
          dismiss={dismiss}
          value={value}
        />
      )}
    </>
  )
}