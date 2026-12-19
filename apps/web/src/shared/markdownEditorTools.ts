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
} from '@phosphor-icons/react'
import type { Editor } from '@tiptap/react'

export function markdownEditorTools(editor: Editor, run: () => ReturnType<Editor['chain']>) {
  return [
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
}