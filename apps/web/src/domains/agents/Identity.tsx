import { useEffect, useRef, useState } from 'react'
import { CheckIcon, ShapesIcon, UploadSimpleIcon } from '@phosphor-icons/react'
import { Avatar, shapeOf } from '../../shared/Avatar'
import { SILHOUETTE_SHAPES, SILHOUETTE_SHAPE_TABLE } from '../../character/silhouette'
import { colors, type Agent } from '../../shared/model'
import { Actions, Sheet } from '../../shared/Preferences'

function CustomColor({
  initial,
  save,
  close,
}: {
  initial: string
  save: (value: string) => void
  close: () => void
}) {
  const [hex, setHex] = useState(initial)
  const valid = /^#[a-f\d]{6}$/i.test(hex)
  const color = valid ? hex : initial
  const rgb = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16))
  return (
    <Sheet title="Custom color" close={close}>
      <div className="pref-stack">
        <input
          aria-label="Pick a color"
          className="rgb-preview"
          type="color"
          value={color}
          onChange={(e) => setHex(e.target.value)}
        />
        <label>
          Hex
          <input
            value={hex}
            maxLength={7}
            onChange={(e) => setHex(e.target.value)}
            aria-invalid={!valid}
          />
        </label>
        <div className="rgb-values">
          {['Red', 'Green', 'Blue'].map((name, index) => (
            <label key={name}>
              {name}
              <input
                type="number"
                min={0}
                max={255}
                value={rgb[index]}
                onChange={(e) => {
                  rgb[index] = Math.min(255, Math.max(0, Math.round(Number(e.target.value))))
                  setHex('#' + rgb.map((n) => n.toString(16).padStart(2, '0')).join(''))
                }}
              />
            </label>
          ))}
        </div>
        <Actions
          label="Use color"
          disabled={!valid}
          cancel={close}
          onSave={() => save(hex.toLowerCase())}
        />
      </div>
    </Sheet>
  )
}
function Crop({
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
      <div className="pref-stack">
        <canvas className="avatar-crop" ref={canvas} width={256} height={256} />
        <label>
          Zoom
          <input
            type="range"
            min={1}
            max={4}
            step={0.01}
            value={zoom}
            onChange={(e) => setZoom(+e.target.value)}
          />
        </label>
        {(image.width > image.height || zoom > 1) && (
          <label>
            Horizontal position
            <input
              type="range"
              min={-1}
              max={1}
              step={0.01}
              value={x}
              onChange={(e) => setX(+e.target.value)}
            />
          </label>
        )}
        {(image.height > image.width || zoom > 1) && (
          <label>
            Vertical position
            <input
              type="range"
              min={-1}
              max={1}
              step={0.01}
              value={y}
              onChange={(e) => setY(+e.target.value)}
            />
          </label>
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
export function Identity({ agent, patch }: { agent: Agent; patch: (a: Partial<Agent>) => void }) {
  const [sheet, show] = useState<'color' | 'shape' | null>(null),
    [image, setImage] = useState<ImageBitmap>(),
    [error, setError] = useState('')
  const input = useRef<HTMLInputElement>(null)
  useEffect(() => () => image?.close(), [image])
  async function upload(file?: File) {
    if (!file) return
    setError('')
    try {
      if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type) || file.size > 12 * 1024 * 1024)
        throw Error()
      setImage(await createImageBitmap(file))
    } catch {
      setError('Choose a valid PNG, JPEG or WebP up to 12 MB.')
    }
  }
  return (
    <section className="pref-identity">
      <div
        className="avatar-controls"
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault()
          upload(e.dataTransfer.files[0])
        }}
      >
        <Avatar agent={agent} size={116} framed />
        {!agent.avatar && (
          <button type="button" className="quiet" onClick={() => show('shape')}>
            <ShapesIcon size={16} />
            Change shape
          </button>
        )}
        <input
          hidden
          ref={input}
          aria-label="Avatar image"
          type="file"
          accept="image/png,image/jpeg,image/webp"
          onChange={(e) => {
            upload(e.target.files?.[0])
            e.target.value = ''
          }}
        />
        <button className="pref-link" type="button" onClick={() => input.current?.click()}>
          <UploadSimpleIcon />
          {agent.avatar ? 'Change avatar' : 'Upload your avatar'}
        </button>
        {agent.avatar && (
          <button type="button" className="quiet" onClick={() => patch({ avatar: undefined })}>
            Restore character
          </button>
        )}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="pref-stack">
        <label>
          Name
          <input value={agent.name} onChange={(e) => patch({ name: e.target.value })} />
        </label>
        <label>
          Role
          <input value={agent.role} onChange={(e) => patch({ role: e.target.value })} />
        </label>
        {!agent.avatar && (
          <div className="pref-stack">
            <strong>Character color</strong>
            <div className="swatches">
              {colors.map((c) => (
                <button
                  key={c}
                  aria-label={c}
                  type="button"
                  title={c}
                  aria-pressed={agent.color === c}
                  style={{ background: c }}
                  onClick={() => patch({ color: c })}
                >
                  {agent.color === c && <CheckIcon weight="bold" />}
                </button>
              ))}
              <button
                type="button"
                title="Custom color"
                aria-label="Custom color"
                className="rainbow"
                onClick={() => show('color')}
              >
                {!colors.includes(agent.color) && <span style={{ background: agent.color }} />}
              </button>
            </div>
          </div>
        )}
      </div>
      {sheet === 'shape' && (
        <Sheet title="Change shape" close={() => show(null)}>
          <div className="shape-grid">
            {SILHOUETTE_SHAPES.map((shape) => {
              const name = SILHOUETTE_SHAPE_TABLE[shape].name
              return (
                <button
                  type="button"
                  key={shape}
                  aria-pressed={shapeOf(agent) === shape}
                  title={name}
                  aria-label={name}
                  onClick={() => {
                    patch({ shape })
                    show(null)
                  }}
                >
                  <Avatar agent={{ ...agent, shape }} size={44} />
                </button>
              )
            })}
          </div>
        </Sheet>
      )}
      {sheet === 'color' && (
        <CustomColor
          initial={agent.color}
          close={() => show(null)}
          save={(color) => {
            patch({ color })
            show(null)
          }}
        />
      )}
      {image && (
        <Crop
          image={image}
          close={() => setImage(undefined)}
          save={(avatar) => {
            patch({ avatar })
            setImage(undefined)
          }}
        />
      )}
    </section>
  )
}
