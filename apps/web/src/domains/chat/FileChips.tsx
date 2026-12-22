import { useState } from 'react'
import { FileIcon, ImageIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { PictureDialog } from './PictureDialog'

/** A file of a message. A picture has `src` to show it. */
export type ChipFile = { name: string; src?: string }

/** Pictures the browser shows on its own, like the server serves them. Not SVG: it can run scripts. */
export const isPicture = (name: string) => /\.(png|jpe?g|gif|webp)$/i.test(name)

/** The files of a message: pictures as thumbnails, the rest by name. */
export function FileChips({ files, remove }: { files: ChipFile[]; remove?: (index: number) => void }) {
  // A picture that does not load, such as a removed file, shows as its name.
  const [broken, setBroken] = useState<string[]>([])
  const [shown, show] = useState<number | null>(null)
  const pictures = files.flatMap(({ name, src }) => (src && !broken.includes(src) ? [{ name, src }] : []))
  return (
    <>
      <ul className="pv-chips" aria-label="Attached files">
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
          return (
            <li key={index} title={file.name}>
              <Icon size={14} />
              <span>{file.name}</span>
              {removeButton}
            </li>
          )
        })}
      </ul>
      {shown !== null && <PictureDialog pictures={pictures} index={shown} show={show} />}
    </>
  )
}
