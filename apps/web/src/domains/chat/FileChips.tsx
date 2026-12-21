import { FileIcon, ImageIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'

/** The files of a message, by name. */
export function FileChips({ names, remove }: { names: string[]; remove?: (index: number) => void }) {
  return (
    <ul className="pv-chips" aria-label="Attached files">
      {names.map((name, index) => {
        const Icon = /\.(png|jpe?g|gif|webp|svg|heic|avif)$/i.test(name) ? ImageIcon : FileIcon
        return (
          <li key={index} title={name}>
            <Icon size={14} />
            <span>{name}</span>
            {remove && (
              <Button aria-label={`Remove ${name}`} onClick={() => remove(index)}>
                <XIcon size={12} />
              </Button>
            )}
          </li>
        )
      })}
    </ul>
  )
}
