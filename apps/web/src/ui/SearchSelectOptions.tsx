import { CheckIcon } from '@phosphor-icons/react'
import type { Choice } from './SearchSelect'

export function SearchSelectOptions<T extends string>({
  id,
  label,
  value,
  visible,
  active,
  checked,
  select,
  setHighlight,
}: {
  id: string
  label: string
  value: T | T[]
  visible: Choice<T>[]
  active: Choice<T> | undefined
  checked: (v: T) => boolean
  select: (option: Choice<T>) => void
  setHighlight: (v: T | undefined) => void
}) {
  return (
    <div
      id={id}
      role="listbox"
      aria-label={label}
      aria-multiselectable={Array.isArray(value) || undefined}
      className="option-list"
    >
      {visible.map((o, i) => (
        <div key={o.value} role="presentation">
          {o.group && visible[i - 1]?.group !== o.group && <div className="option-group">{o.group}</div>}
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
              // The browser also sends this when the list scrolls below a mouse that rests.
              const moved = e.movementX || e.movementY
              if (moved && !o.disabled && e.pointerType === 'mouse') setHighlight(o.value)
            }}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => select(o)}
          >
            {o.icon}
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
  )
}