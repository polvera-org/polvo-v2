import { useEffect, useMemo, useState } from 'react'
import { Fragment, jsx, jsxs } from 'react/jsx-runtime'
import { toJsxRuntime } from 'hast-util-to-jsx-runtime'
import './code.css'

type Highlighter = typeof import('./highlight')
let loaded: Highlighter | undefined

/** Code in colour. The text shows at once, and the colours come when the highlighter has loaded. */
export function Code({ text, language }: { text: string; language?: string }) {
  const [highlighter, setHighlighter] = useState(loaded)
  useEffect(() => {
    if (!language || highlighter) return
    let current = true
    import('./highlight')
      .then((module) => {
        loaded = module
        if (current) setHighlighter(module)
      })
      // Without the highlighter the text stays plain.
      .catch(() => {})
    return () => {
      current = false
    }
  }, [language, highlighter])
  const coloured = useMemo(() => {
    const tree = language && highlighter?.highlight(text, language)
    return tree ? toJsxRuntime(tree, { Fragment, jsx, jsxs }) : text
  }, [text, language, highlighter])
  return <code>{coloured}</code>
}
