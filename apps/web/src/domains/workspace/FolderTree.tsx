import { useStored, type Doc, type Item, type Open } from '../../shared/model'
import { renderFilesTree } from './filesTreeRender'

/** The files under `prefix`, which is empty for the whole space or ends with a slash. */
export function FolderTree({
  prefix,
  docs,
  focus,
  open,
}: {
  prefix: string
  docs: Doc[]
  focus: Item | null
  open: Open
}) {
  const [expanded, setExpanded] = useStored('expanded', ['projects', 'wiki'])
  const paths = docs.map((d) => d.path)
  return renderFilesTree({ prefix, depth: 0, paths, expanded, setExpanded, focus, open })
}
