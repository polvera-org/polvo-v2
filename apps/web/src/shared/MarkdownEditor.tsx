import { useState } from 'react'
import { EditorContent, useEditor } from '@tiptap/react'
import StarterKit from '@tiptap/starter-kit'
import { Markdown } from '@tiptap/markdown'
import { ArrowsOutSimpleIcon, ArrowsInSimpleIcon } from '@phosphor-icons/react'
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
  const [raw, setRaw] = useState(false),
    [large, expand] = useState(false)
  const editor = useEditor({
    extensions: [StarterKit.configure({ link: { openOnClick: false }, underline: false }), Markdown],
    content: value,
    contentType: 'markdown',
    editorProps: {
      attributes: {
        'aria-label': label,
        role: 'textbox',
        'aria-multiline': 'true',
        class: 'pref-prose',
      },
    },
    onUpdate: ({ editor: e }) => change(e.getMarkdown()),
    shouldRerenderOnTransaction: true,
  })
  if (!editor) return null
  const run = () => editor.chain().focus()
  const tools = markdownEditorTools(editor, run)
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
        {!raw &&
          tools.map(([name, Icon, kind, action]) => (
            <Button
              key={name}
              variant="tool"
              title={name}
              aria-label={name}
              aria-pressed={editor.isActive(
                kind,
                kind === 'heading' ? { level: Number(name.at(-1)) } : {},
              )}
              onMouseDown={(e) => e.preventDefault()}
              onClick={action}
            >
              <Icon size={16} />
            </Button>
          ))}
        <span className="spacer" />
        <Button
          variant="quiet"
          onClick={() => {
            if (raw) editor.commands.setContent(value, { contentType: 'markdown', emitUpdate: false })
            setRaw(!raw)
          }}
        >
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
          value={value}
          onChange={(e) => change(e.target.value)}
        />
      ) : (
        <EditorContent editor={editor} />
      )}
    </div>
  )
}