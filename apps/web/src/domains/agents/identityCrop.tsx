import { useEffect, useRef, useState } from "react"
import { Actions, Sheet } from "../../shared/Preferences"
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function Crop({
  image,
  save,
  close,
}: {
  image: ImageBitmap
  save: (data: string) => void
  close: () => void
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const [zoom, setZoom] = useState(1),
    [x, setX] = useState(0),
    [y, setY] = useState(0)
  useEffect(() => {
    const context = canvas.current!.getContext('2d')!
    const side = Math.min(image.width, image.height) / zoom
    context.clearRect(0, 0, 256, 256)
    context.imageSmoothingQuality = 'high'
    context.drawImage(
      image,
      ((image.width - side) * (1 + x)) / 2,
      ((image.height - side) * (1 + y)) / 2,
      side,
      side,
      0,
      0,
      256,
      256,
    )
  }, [image, x, y, zoom])
  return (
    <Sheet title="Adjust avatar" close={close}>
      <div className="stack">
        <canvas className="avatar-crop" ref={canvas} width={256} height={256} />
        <Field label="Zoom">
          <Input
            type="range"
            min={1}
            max={4}
            step={0.01}
            value={zoom}
            onChange={(e) => setZoom(+e.target.value)}
          />
        </Field>
        {(image.width > image.height || zoom > 1) && (
          <Field label="Horizontal position">
            <Input
              type="range"
              min={-1}
              max={1}
              step={0.01}
              value={x}
              onChange={(e) => setX(+e.target.value)}
            />
          </Field>
        )}
        {(image.height > image.width || zoom > 1) && (
          <Field label="Vertical position">
            <Input
              type="range"
              min={-1}
              max={1}
              step={0.01}
              value={y}
              onChange={(e) => setY(+e.target.value)}
            />
          </Field>
        )}
        <p>Saved as a 256 × 256 image in this browser.</p>
        <Actions
          cancel={close}
          label="Use avatar"
          onSave={() => save(canvas.current!.toDataURL('image/webp', 0.82))}
        />
      </div>
    </Sheet>
  )
}
