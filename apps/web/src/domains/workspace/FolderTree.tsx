import { useEffect } from 'react'
import { useStored, type Doc, type Item, type Open } from '../../shared/model'
import { renderFilesTree } from './filesTreeRender'

/** The files under `prefix`, which is empty for the whole space or ends with a slash. */
export function FolderTree({
  prefix,
  docs,
  focus,
  reveal = false,
  open,
  enter,
}: {
  prefix: string
  docs: Doc[]
  focus: Item | null
  /** Opens the folders around the focused file, when something other than the tree chose it. */
  reveal?: boolean
  open: Open
  enter?: (path: string) => void
}) {
  const [expanded, setExpanded] = useStored('expanded', ['projects', 'wiki'])
  const file = reveal && focus?.kind === 'file' && focus.id.startsWith(prefix) ? focus.id : null
  useEffect(() => {
    if (!file) return
    const parts = file.split('/').slice(0, -1)
    const folders = parts.map((_, i) => parts.slice(0, i + 1).join('/'))
    setExpanded((prev) => [...new Set([...prev, ...folders])])
  }, [file, setExpanded])
  const paths = docs.map((d) => d.path)
  return renderFilesTree({ prefix, depth: 0, paths, expanded, setExpanded, focus, open, enter })
}
