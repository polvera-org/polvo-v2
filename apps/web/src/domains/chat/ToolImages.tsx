import { useEffect, useState } from 'react'
import type { ToolRecord } from '../../api/types'
import { Button } from '../../ui/Button'
import { PictureDialog } from './PictureDialog'
import { fileName, pathOf } from './toolWords'

/** The pictures that tool calls returned, side by side at one height. */
export function ToolImages({ tools, src }: { tools: ToolRecord[]; src: (name: string) => string }) {
  // A picture whose file is gone, such as after restoring a backup, is left out.
  const [broken, setBroken] = useState<string[]>([])
  const [shown, show] = useState<number | null>(null)
  // One that failed because the network was away gets another try.
  useEffect(() => {
    const retry = () => setBroken([])
    window.addEventListener('online', retry)
    return () => window.removeEventListener('online', retry)
  }, [])
  const pictures = tools
    .flatMap((tool) =>
      (tool.images ?? []).map(({ name, width, height }) => ({
        name: fileName(pathOf(tool)) || 'Picture',
        src: src(name),
        width,
        height,
      })),
    )
    .filter((picture) => !broken.includes(picture.src))
  if (!pictures.length) return null
  return (
    <>
      <ul className="pv-tool-images" aria-label="Pictures the agent looked at">
        {pictures.map(({ name, src, width, height }, index) => (
          <li key={index}>
            <Button aria-label={`Open ${name}`} title={name} onClick={() => show(index)}>
              <img
                src={src}
                alt={name}
                width={width}
                height={height}
                loading="lazy"
                onError={() => setBroken((gone) => [...gone, src])}
              />
            </Button>
          </li>
        ))}
      </ul>
      {shown !== null && <PictureDialog pictures={pictures} index={shown} show={show} />}
    </>
  )
}
