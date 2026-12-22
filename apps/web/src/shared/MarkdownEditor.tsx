import { useState } from 'react'
import { useEditorState, type Editor } from '@tiptap/react'
import { ArrowsOutSimpleIcon, ArrowsInSimpleIcon } from '@phosphor-icons/react'
import { asSaved, asShown } from './lineEndings'
import { VisualEditor } from './markdown/VisualEditor'
import { markdownEditorTools } from './markdownEditorTools'
import { Button } from '../ui/Button'
import { Textarea } from '../ui/Input'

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
  const [editor, setEditor] = useState<Editor | null>(null)
  return (
    <div
      className={'pref-editor' + (large ? ' expanded' : '')}
      onKeyDown={(e) => {
        if (large && e.key === 'Escape') {
          e.preventDefault()
          expand(false)
        }
      }}
    >
      <div className="pref-tools" role="group" aria-label="Markdown formatting">
        {editor && <Tools editor={editor} />}
        <span className="spacer" />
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
        <VisualEditor label={label} text={value} saved={saved} change={change} className="pref-prose" onEditor={setEditor} />
      )}
    </div>
  )
}

function Tools({ editor }: { editor: Editor }) {
  // Draws the buttons again when the selection moves.
  useEditorState({ editor, selector: ({ transactionNumber }) => transactionNumber })
  const { from, to } = editor.state.selection
  let source = false
  editor.state.doc.nodesBetween(from, to, (node) => void (source ||= node.type.name === 'sourceBlock'))
  return markdownEditorTools(editor, () => editor.chain().focus()).map(([name, Icon, kind, action]) => (
    <Button
      key={name}
      variant="tool"
      title={name}
      aria-label={name}
      aria-pressed={editor.isActive(kind, kind === 'heading' ? { level: Number(name.at(-1)) } : {})}
      disabled={source}
      onMouseDown={(e) => e.preventDefault()}
      onClick={action}
    >
      <Icon size={16} />
    </Button>
  ))
}
