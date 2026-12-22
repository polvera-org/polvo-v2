import { useState } from 'react'
import { ArrowsOutSimpleIcon, ArrowsInSimpleIcon } from '@phosphor-icons/react'
import { asSaved, asShown } from './lineEndings'
import { VisualEditor } from './markdown/VisualEditor'
import { Button } from '../ui/Button'
import { Textarea } from '../ui/Input'
import { menuOpen } from '../ui/menuOpen'

export function MarkdownEditor({
  value,
  change,
  label,
}: {
  value: string
  change: (value: string) => void
  label: string
}) {
  const [saved] = useState(value)
  const [raw, setRaw] = useState(false)
  const [large, expand] = useState(false)
  return (
    <div
      className={'pref-editor' + (large ? ' expanded' : '')}
      onKeyDown={(e) => {
        if (large && e.key === 'Escape' && !menuOpen()) {
          e.preventDefault()
          expand(false)
        }
      }}
    >
      <div className="pref-tools">
        <Button variant="quiet" onClick={() => setRaw(!raw)}>
          {raw ? 'Visual' : 'Markdown'}
        </Button>
        <Button
          variant="tool"
          aria-label={large ? 'Collapse editor' : 'Expand editor'}
          onClick={() => expand(!large)}
        >
          {large ? <ArrowsInSimpleIcon /> : <ArrowsOutSimpleIcon />}
        </Button>
      </div>
      {raw ? (
        <Textarea
          bare
          aria-label={`${label} Markdown`}
          rows={8}
          value={asShown(value)}
          onChange={(e) => change(asSaved(e.target.value, saved))}
        />
      ) : (
        <VisualEditor label={label} text={value} saved={saved} change={change} className="pref-prose" />
      )}
    </div>
  )
}
