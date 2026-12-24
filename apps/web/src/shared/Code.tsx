import { useEffect, useMemo, useState } from 'react'
import { Fragment, jsx, jsxs } from 'react/jsx-runtime'
import { toJsxRuntime } from 'hast-util-to-jsx-runtime'
import { cutLines, type CodeNode } from './codeLines'
import './code.css'

type Highlighter = typeof import('./highlight')
let loaded: Highlighter | undefined

/**
 * Code in colour. The text shows at once, and the colours come when the highlighter has loaded. With `hang`,
 * a line that wraps goes on to the right of its own start, so its rest does not look like a line of its own.
 */
export function Code({ text, language, hang }: { text: string; language?: string; hang?: boolean }) {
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
    const draw = (children: CodeNode[]) => toJsxRuntime({ type: 'root', children }, { Fragment, jsx, jsxs })
    if (!hang) return tree ? draw(tree.children) : text
    return cutLines(tree ? tree.children : [{ type: 'text', value: text }]).map(({ indent, children }, line) => (
      <Fragment key={line}>
        {line > 0 && '\n'}
        <span className="code-line" style={{ paddingLeft: `${indent}ch`, textIndent: `${-indent}ch` }}>
          {draw(children)}
        </span>
      </Fragment>
    ))
  }, [text, language, highlighter, hang])
  return <code>{coloured}</code>
}
