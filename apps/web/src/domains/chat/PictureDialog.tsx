import { CaretLeftIcon, CaretRightIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { Dialog } from '../../ui/Dialog'
import './pictureDialog.css'

export type Picture = { name: string; src: string }

/** One picture, large. With more than one, buttons and the arrow keys go round them. */
export function PictureDialog({
  pictures,
  index,
  show,
}: {
  pictures: Picture[]
  index: number
  show: (index: number | null) => void
}) {
  const picture = pictures[index]
  const many = pictures.length > 1
  // Pictures that fail to load leave the list, also while one is open.
  if (!picture) return null
  const { name, src } = picture
  const step = (by: number) => show((index + by + pictures.length) % pictures.length)
  return (
    <Dialog
      className="pv-picture"
      close={() => show(null)}
      aria-label={name}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft') step(-1)
        if (e.key === 'ArrowRight') step(1)
      }}
    >
      <Button className="pv-picture-close" aria-label="Close" onClick={() => show(null)}>
        <XIcon size={16} />
      </Button>
      <img src={src} alt={name} />
      <div className="pv-picture-name">
        <span>{name}</span>
        {many && (
          <small>
            {index + 1} of {pictures.length}
          </small>
        )}
      </div>
      {many && (
        <>
          <Button className="pv-picture-step" data-step="previous" aria-label="Previous picture" onClick={() => step(-1)}>
            <CaretLeftIcon size={18} />
          </Button>
          <Button className="pv-picture-step" data-step="next" aria-label="Next picture" onClick={() => step(1)}>
            <CaretRightIcon size={18} />
          </Button>
        </>
      )}
    </Dialog>
  )
}
