import { useState } from 'react'
import { EditorContent, useEditor } from '@tiptap/react'
import StarterKit from '@tiptap/starter-kit'
import { Markdown } from '@tiptap/markdown'
import {
  TextBIcon,
  TextItalicIcon,
  TextHOneIcon,
  TextHTwoIcon,
  ListBulletsIcon,
  ListNumbersIcon,
  CodeIcon,
  LinkIcon,
  QuotesIcon,
  ArrowsOutSimpleIcon,
  ArrowsInSimpleIcon,
} from '@phosphor-icons/react'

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
    onUpdate: ({ editor }) => change(editor.getMarkdown()),
    shouldRerenderOnTransaction: true,
  })
  if (!editor) return null
  const run = () => editor.chain().focus()
  const tools = [
    ['Bold', TextBIcon, 'bold', () => run().toggleBold().run()],
    ['Italic', TextItalicIcon, 'italic', () => run().toggleItalic().run()],
    ['Heading 1', TextHOneIcon, 'heading', () => run().toggleHeading({ level: 1 }).run()],
    ['Heading 2', TextHTwoIcon, 'heading', () => run().toggleHeading({ level: 2 }).run()],
    ['Bullet list', ListBulletsIcon, 'bulletList', () => run().toggleBulletList().run()],
    ['Numbered list', ListNumbersIcon, 'orderedList', () => run().toggleOrderedList().run()],
    ['Quote', QuotesIcon, 'blockquote', () => run().toggleBlockquote().run()],
    ['Code', CodeIcon, 'code', () => run().toggleCode().run()],
    [
      'Link',
      LinkIcon,
      'link',
      () => {
        const href = window.prompt(
          'Link URL (clear to remove)',
          editor.getAttributes('link').href ?? 'https://',
        )
        if (href !== null) {
          const chain = run().extendMarkRange('link')
          if (!href) chain.unsetLink().run()
          else if (/^(https?:\/\/|mailto:)/i.test(href)) chain.setLink({ href }).run()
        }
      },
    ],
  ] as const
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
            <button
              key={name}
              className="tool"
              type="button"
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
            </button>
          ))}
        <span className="spacer" />
        <button
          type="button"
          className="quiet"
          onClick={() => {
            if (raw) editor.commands.setContent(value, { contentType: 'markdown', emitUpdate: false })
            setRaw(!raw)
          }}
        >
          {raw ? 'Visual' : 'Markdown'}
        </button>
        <button
          className="tool"
          type="button"
          aria-label={large ? 'Collapse editor' : 'Expand editor'}
          onClick={() => expand(!large)}
        >
          {large ? <ArrowsInSimpleIcon /> : <ArrowsOutSimpleIcon />}
        </button>
      </div>
      {raw ? (
        <textarea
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
