import { useState } from "react"
import { Actions, Sheet } from "../../shared/Preferences"

export function CustomColor({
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
