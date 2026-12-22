import dockerfile from 'highlight.js/lib/languages/dockerfile'
import { common, createLowlight } from 'lowlight'
import { largeTextLimit } from './codeText'
import { splitFrontmatter } from './markdown/frontmatter'

// Large, so nothing imports this file directly: see Code.tsx.
export const lowlight = createLowlight({ ...common, dockerfile })

/** The text as a tree of coloured parts, or null when it stays plain. */
export function highlight(text: string, language: string) {
  // Some languages take minutes over one endless word.
  if (text.length > largeTextLimit || /\w{5000}/.test(text) || !lowlight.registered(language)) return null
  try {
    const tree = colour(text, language)
    // A few languages change a line break or add one. The text matters more than its colours.
    return textOf(tree) === text ? tree : null
  } catch {
    // A language definition can fail on odd text.
    return null
  }
}

function colour(text: string, language: string) {
  if (!/^(?:markdown|md)$/.test(language)) return lowlight.highlight(language, text)
  // Markdown itself would take the YAML at the top for a heading.
  const { frontmatter, body } = splitFrontmatter(text)
  const tree = lowlight.highlight(language, body)
  tree.children.unshift(...lowlight.highlight('yaml', frontmatter).children)
  return tree
}

type Node = { type: string; value?: string; children?: Node[] }
const textOf = (node: Node): string => node.value ?? (node.children ?? []).map(textOf).join('')
