import type { RefObject } from 'react'
import { MagnifyingGlassIcon } from '@phosphor-icons/react'
import type { Choice } from './SearchSelect'
import { Input } from './Input'
import { SearchSelectOptions } from './SearchSelectOptions'
import { searchSelectComboboxKeyDown } from './searchSelectComboboxKeyDown'

type SearchSelectPanelProps<T extends string> = {
  id: string
  panel: RefObject<HTMLDivElement | null>
  search: RefObject<HTMLInputElement | null>
  label: string
  placeholder?: string
  query: string
  filter: (q: string) => void
  setHighlight: (v: T | undefined) => void
  visible: Choice<T>[]
  enabled: Choice<T>[]
  active: Choice<T> | undefined
  index: number
  checked: (v: T) => boolean
  select: (option: Choice<T>) => void
  dismiss: () => void
  value: T | T[]
}

export function SearchSelectPanel<T extends string>(props: SearchSelectPanelProps<T>) {
  const { id, panel, search, label, placeholder, query, filter, setHighlight, visible, enabled, active, index, checked, select, dismiss, value } =
    props
  return (
    <div ref={panel} popover="manual" className="search-panel">
      <div className="option-search">
        <MagnifyingGlassIcon size={17} />
        <Input
          bare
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
          onKeyDown={(e) =>
            searchSelectComboboxKeyDown(e, { dismiss, active, select, enabled, setHighlight })
          }
        />
      </div>
      <SearchSelectOptions
        id={id}
        label={label}
        value={value}
        visible={visible}
        active={active}
        checked={checked}
        select={select}
        setHighlight={setHighlight}
      />
    </div>
  )
}