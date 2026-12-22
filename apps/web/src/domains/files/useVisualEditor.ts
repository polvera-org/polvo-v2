import { useEffect, useState } from 'react'

type VisualEditor = typeof import('../../shared/markdown/VisualEditor').VisualEditor
let loaded: VisualEditor | undefined

/**
 * The editor for Markdown, once `needed`. It is large, so it loads on its own; `failed` is called if it cannot.
 * Not with `lazy`: React shows such a component later than it makes it, and tiptap has dropped its editor by then.
 */
export function useVisualEditor(needed: boolean, failed: () => void) {
  const [VisualEditor, setVisualEditor] = useState(() => loaded)
  const missing = needed && !VisualEditor
  useEffect(() => {
    if (!missing) return
    let current = true
    import('../../shared/markdown/VisualEditor').then(
      (module) => {
        loaded = module.VisualEditor
        if (current) setVisualEditor(() => module.VisualEditor)
      },
      // Without it, the file can still be edited as text.
      () => current && failed(),
    )
    return () => {
      current = false
    }
  }, [missing])
  return VisualEditor
}
