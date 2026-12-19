import { useContext, useState } from 'react'
import type { ReactNode } from 'react'
import { CodeIcon, EyeIcon, PencilSimpleIcon } from '@phosphor-icons/react'
import { SpacePrefix, type Agent, type Doc } from '../../shared/model'
import { planPath, previousPlanPath } from '../plans/flow'
import { MarkdownDocument } from '../plans/PlanDocument'
import { LiveBackendContext } from './LiveChatPane'
import { WikiBacklinksPanel } from '../wiki/LiveWorkspacePanels'
import type { ContentProps } from './Content'

export function FileView({
  doc,
  save,
  header,
  agents,
  docs,
  open,
}: Pick<ContentProps, 'agents' | 'docs' | 'open' | 'save' | 'header'> & { doc: Doc }) {
  const backend = useContext(LiveBackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  const draftKey = `${useContext(SpacePrefix)}polvo:file-draft:${doc.path}`
  const [working, setWorking] = useState<string | null>(() => {
    const draft = sessionStorage.getItem(draftKey)
    if (
      draft !== null ||
      draftKey !== `polvo:file-draft:${planPath}` ||
      docs.some((d) => d.path === previousPlanPath)
    )
      return draft
    const oldKey = `polvo:file-draft:${previousPlanPath}`
    const old = sessionStorage.getItem(oldKey)
    if (old !== null) {
      sessionStorage.setItem(draftKey, old)
      sessionStorage.removeItem(oldKey)
    }
    return old
  })
  const [mode, setMode] = useState<'preview' | 'raw'>('preview')
  const [editing, setEditing] = useState(working !== null || !doc.text)
  const text = working ?? doc.text
  const dirty = text !== doc.text
  const name = doc.path.split('/').at(-1)
  function saveFile() {
    if (!dirty) return
    save(doc.path, text)
    sessionStorage.removeItem(draftKey)
    setWorking(null)
    setEditing(false)
  }
  return (
    <section
      className="pv-content"
      aria-label={name}
      onKeyDown={(event) => {
        if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
          event.preventDefault()
          saveFile()
        }
      }}
    >
      {header(
        <>
          {dirty && (
            <i className="pv-content-dirty" title="Unsaved changes">
              •
            </i>
          )}
          {!editing ? (
            <>
              <div className="pv-content-mode" role="group" aria-label="File view">
                <button
                  type="button"
                  title="Preview"
                  aria-label="Preview"
                  aria-pressed={mode === 'preview'}
                  onClick={() => setMode('preview')}
                >
                  <EyeIcon size={14} />
                  <span>Preview</span>
                </button>
                <button
                  type="button"
                  title="Raw"
                  aria-label="Raw"
                  aria-pressed={mode === 'raw'}
                  onClick={() => setMode('raw')}
                >
                  <CodeIcon size={14} />
                  <span>Raw</span>
                </button>
              </div>
              <button
                type="button"
                className="pv-content-edit"
                title="Edit"
                aria-label="Edit"
                onClick={() => setEditing(true)}
              >
                <PencilSimpleIcon size={14} />
                <span>Edit</span>
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="pv-content-cancel"
                onClick={() => {
                  sessionStorage.removeItem(draftKey)
                  setWorking(null)
                  setEditing(false)
                }}
              >
                Cancel
              </button>
              <button type="button" className="pv-content-save" disabled={!dirty} onClick={saveFile}>
                Save
              </button>
            </>
          )}
        </>,
      )}
      {editing ? (
        <div className="pv-content-editor">
          <textarea
            aria-label={`Edit ${name}`}
            spellCheck={false}
            value={text}
            onChange={(event) => {
              sessionStorage.setItem(draftKey, event.target.value)
              setWorking(event.target.value)
            }}
          />
        </div>
      ) : (
        <div className="pv-content-scroll">
          <article className="pv-content-markdown">
            {!text.trim() ? (
              <p className="pv-content-md-empty">This file is empty. Choose Edit to start writing.</p>
            ) : mode === 'preview' && /\.(?:md|markdown|plan)$/i.test(doc.path) ? (
              <MarkdownDocument doc={doc} agents={agents} docs={docs} open={open} />
            ) : (
              <pre>
                <code>{text}</code>
              </pre>
            )}
          </article>
          {liveSpaceId && doc.path.startsWith('wiki/') && (
            <WikiBacklinksPanel spaceId={liveSpaceId} docPath={doc.path} open={open} />
          )}
        </div>
      )}
    </section>
  )
}
