import { useState, type ReactNode } from 'react'
import { FileIcon, ImageIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { PictureDialog } from './PictureDialog'

/** A picture has `src` to show it. Another file can have a `note` on it, its own `icon`, and `open` for a click. */
export type ChipFile = { name: string; src?: string; note?: string; icon?: ReactNode; open?: () => void }

/** Pictures the browser shows on its own, like the server serves them. Not SVG: it can run scripts. */
export const isPicture = (name: string) => /\.(png|jpe?g|gif|webp)$/i.test(name)

/** The files of a message or a task: pictures as thumbnails, the rest by name. */
export function FileChips({
  files,
  remove,
  label = 'Attached files',
}: {
  files: ChipFile[]
  remove?: (index: number) => void
  label?: string
}) {
  // A picture that does not load, such as a removed file, shows as its name.
  const [broken, setBroken] = useState<string[]>([])
  const [shown, show] = useState<number | null>(null)
  const pictures = files.flatMap(({ name, src }) => (src && !broken.includes(src) ? [{ name, src }] : []))
  return (
    <>
      <ul className="pv-chips" aria-label={label}>
        {files.map((file, index) => {
          const removeButton = remove && (
            <Button aria-label={`Remove ${file.name}`} onClick={() => remove(index)}>
              <XIcon size={12} />
            </Button>
          )
          const src = file.src
          if (src && !broken.includes(src)) {
            return (
              <li key={index} className="pv-thumb" title={file.name}>
                <Button
                  aria-label={`Open ${file.name}`}
                  onClick={() => show(pictures.findIndex((picture) => picture.src === src))}
                >
                  <img src={src} alt={file.name} onError={() => setBroken((gone) => [...gone, src])} />
                </Button>
                {removeButton}
              </li>
            )
          }
          const Icon = /\.(png|jpe?g|gif|webp|svg|heic|avif)$/i.test(file.name) ? ImageIcon : FileIcon
          const chip = (
            <>
              {file.icon ?? <Icon size={14} />}
              <span>{file.name}</span>
              {file.note && <small>{file.note}</small>}
            </>
          )
          return (
            <li key={index} title={file.name}>
              {file.open ? (
                <Button className="pv-chip" onClick={file.open}>
                  {chip}
                </Button>
              ) : (
                chip
              )}
              {removeButton}
            </li>
          )
        })}
      </ul>
      {shown !== null && <PictureDialog pictures={pictures} index={shown} show={show} />}
    </>
  )
}
