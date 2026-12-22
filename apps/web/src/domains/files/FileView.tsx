import { FileXIcon } from '@phosphor-icons/react'
import { useCallback, useContext, useEffect, useMemo, useState } from 'react'
import { getWikiLinks, useSpaceData } from '../../api'
import { Code } from '../../shared/Code'
import { fileLanguage } from '../../shared/codeText'
import type { Doc } from '../../shared/model'
import { MarkdownDocument } from '../plans/PlanDocument'
import { BackendContext } from '../backend/BackendProvider'
import { linkedFile } from '../wiki/noteLinks'
import { WikiNotePanels } from '../wiki/WikiNotePanels'
import type { ContentProps } from '../../app/Content'
import { useFileViewState } from './useFileViewState'
import { FileViewTools } from './FileViewTools'
import { FileConflictBanner } from './FileConflictBanner'
import { PlainTextEditor } from './PlainTextEditor'
import { hasPreview } from './fileKind'

type VisualEditor = typeof import('../../shared/markdown/VisualEditor').VisualEditor
let loadedEditor: VisualEditor | undefined

const changes = ['files.changed']

export function FileView({
  doc,
  save,
  agents,
  docs,
  open,
  loadFile,
  createFile,
}: Omit<ContentProps, 'item' | 'paneKey' | 'previewPlan'> & { doc: Doc }) {
  const backend = useContext(BackendContext)
  const liveSpaceId = backend.status === 'authed' ? (backend.space?.id ?? null) : null
  const view = useFileViewState(doc, save)
  useEffect(() => {
    if (liveSpaceId && doc.loaded === false) void loadFile(doc.path)
  }, [doc.loaded, doc.path, liveSpaceId, loadFile])
  const canPreview = hasPreview(doc.path) && !doc.binary
  const isNote = doc.path.startsWith('wiki/')
  const loadLinks = useCallback(
    (spaceId: string) => getWikiLinks(spaceId, doc.path.slice('wiki/'.length)),
    [doc.path],
  )
  const [links] = useSpaceData(isNote ? liveSpaceId : null, changes, loadLinks)
  const noteLinks = useMemo(
    () => (isNote ? { path: doc.path, list: links && [...links.outgoing, ...links.unresolved] } : undefined),
    [isNote, doc.path, links],
  )
  // Not with `lazy`: React shows such a component later than it makes it, and tiptap has dropped its editor by then.
  const [VisualEditor, setVisualEditor] = useState(() => loadedEditor)
  const needsEditor = view.editing && view.visual && !VisualEditor
  useEffect(() => {
    if (!needsEditor) return
    let current = true
    import('../../shared/markdown/VisualEditor').then(
      (module) => {
        loadedEditor = module.VisualEditor
        if (current) setVisualEditor(() => module.VisualEditor)
      },
      // Without it, the file can still be edited as text.
      () => current && view.setAsMarkdown(true),
    )
    return () => {
      current = false
    }
  }, [needsEditor])
  const linkTarget = (href: string) => linkedFile(href, noteLinks ?? { path: doc.path, list: null }, docs)
  const openLink = (href: string) => {
    if (/^(?:https?:|mailto:)/i.test(href)) return void window.open(href, '_blank', 'noopener')
    const file = linkTarget(href)
    if (file) open({ kind: 'file', id: file })
  }
  const label = `Edit ${view.name}`
  const preview = (
    <article className="md-doc pv-content-markdown">
      <MarkdownDocument
        doc={view.dirty ? { ...doc, text: view.text } : doc}
        agents={agents}
        docs={docs}
        open={open}
        links={noteLinks}
      />
    </article>
  )
  return (
    <section
      className="pv-content"
      aria-label={view.name}
      onKeyDown={(event) => {
        if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
          event.preventDefault()
          void view.saveFile()
        }
      }}
    >
      <div className="pv-file-bar">
        <span title={doc.path}>{doc.path}</span>
        <FileViewTools
          canPreview={canPreview}
          canEdit={!doc.binary}
          dirty={view.dirty}
          canSave={view.dirty && !view.conflict}
          editing={view.editing}
          canVisual={view.canVisual}
          visual={view.visual}
          setAsMarkdown={view.setAsMarkdown}
          mode={view.mode}
          setMode={view.setMode}
          startEditing={view.startEditing}
          cancelEdit={view.discard}
          saveFile={() => void view.saveFile()}
        />
      </div>
      {view.conflict && (
        <FileConflictBanner
          deleted={!doc.revision}
          currentText={doc.text}
          comparing={view.comparing}
          onCompare={() => view.setComparing(!view.comparing)}
          onSaveMine={() => void view.saveMine()}
          onDiscard={view.discard}
        />
      )}
      {view.saveError && (
        <div className="pv-error" role="alert">
          {view.saveError}
        </div>
      )}
      {liveSpaceId && doc.loaded === false && !view.dirty ? (
        <div className="pv-content-empty">
          <strong>Loading file…</strong>
        </div>
      ) : view.editing && !view.visual ? (
        <PlainTextEditor
          label={label}
          text={view.text}
          saved={view.saved}
          change={view.onTextChange}
          autoFocus={view.choseEdit}
        />
      ) : doc.binary && !view.editing ? (
        <div className="pv-content-empty">
          <FileXIcon size={24} />
          <strong>This file can't be shown here</strong>
          <span>It is not text, or it is larger than 2 MB.</span>
        </div>
      ) : (
        <div className="pv-content-scroll">
          {view.editing && VisualEditor ? (
            <VisualEditor
              label={label}
              text={view.text}
              saved={view.saved}
              change={view.onTextChange}
              className="pv-content-markdown"
              autoFocus={view.choseEdit}
              openLink={openLink}
              // The server has not looked for the note of a link that is new.
              missingNote={(name) =>
                !!links?.unresolved.some((link) => link.raw_target === name) && !linkTarget(encodeURIComponent(name))
              }
            />
          ) : view.editing ? (
            preview
          ) : !view.text.trim() ? (
            <div className="pv-content-empty">
              <strong>This file is empty</strong>
              <span>Choose Edit to start writing.</span>
            </div>
          ) : canPreview && view.mode === 'preview' ? (
            preview
          ) : (
            <article className="pv-content-text">
              <pre>
                <Code text={view.text} language={fileLanguage(view.name)} />
              </pre>
            </article>
          )}
          {liveSpaceId && isNote && !view.editing && (
            <WikiNotePanels
              spaceId={liveSpaceId}
              docPath={doc.path}
              links={links}
              open={open}
              docs={docs}
              createFile={createFile}
            />
          )}
        </div>
      )}
    </section>
  )
}
