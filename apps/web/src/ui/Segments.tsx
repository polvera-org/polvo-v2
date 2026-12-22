import type { ReactNode } from 'react'
import { Button } from './Button'

/** A few choices side by side, one of them on. */
export function Segments<T extends string>({
  label,
  options,
  value,
  choose,
}: {
  label: string
  options: { value: T; name: string; icon?: ReactNode; count?: number }[]
  value: T
  choose: (value: T) => void
}) {
  return (
    <div className="segments" role="group" aria-label={label}>
      {options.map(({ value: option, name, icon, count }) => (
        <Button
          key={option}
          title={icon ? name : undefined}
          aria-label={count === undefined ? name : `${name}, ${count}`}
          aria-pressed={option === value}
          onClick={() => choose(option)}
        >
          {icon}
          <span>{name}</span>
          {count !== undefined && <small>{count}</small>}
        </Button>
      ))}
    </div>
  )
}
