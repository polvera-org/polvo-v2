import { FileXIcon } from '@phosphor-icons/react'
import { useCallback, useContext, useEffect, useMemo } from 'react'
import { getWikiLinks, useSpaceData } from '../../api'
import { Code } from '../../shared/Code'
import { fileLanguage } from '../../shared/codeText'
import { PageFrame } from '../../shared/PageFrame'
import type { Doc } from '../../shared/model'
import { MarkdownDocument } from '../plans/PlanDocument'
import { WorkflowDocument } from '../plans/WorkflowDocument'
import { BackendContext } from '../backend/BackendProvider'
import { noteChoices } from '../wiki/noteChoices'
import { linkedFile } from '../wiki/noteLinks'
import { WikiNotePanels } from '../wiki/WikiNotePanels'
import type { ContentProps } from '../../app/Content'
import { useFileViewState } from './useFileViewState'
import { FileViewTools } from './FileViewTools'
import { FileConflictBanner } from './FileConflictBanner'
import { PlainTextEditor } from './PlainTextEditor'
import { hasPreview, isPage, isWorkflow } from './fileKind'
import { useVisualEditor } from './useVisualEditor'

const changes = ['files.changed']

/**
 * A longer page, in characters, is shown as its source. A browser can take quadratic time to read a crafted page,
 * on each open: Firefox needs 2 s for 480 kB of attributes in one element, and 33 s for 2 MB.
 */
const largestPage = 500_000

export function FileView({
  doc,
  save,
  agents,
  docs,
  open,
  loadFile,
  createFile,
}: Omit<ContentProps, 'item' | 'paneKey'> & { doc: Doc }) {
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
  // Outside the wiki, Polvo does not follow note links.
  const notes = useMemo(
    () => (isNote && view.editing ? noteChoices(docs, doc.path) : undefined),
    [isNote, view.editing, docs, doc.path],
  )
  const VisualEditor = useVisualEditor(view.editing && view.visual, () => view.setAsMarkdown(true))
  const linkTarget = (href: string) => linkedFile(href, noteLinks ?? { path: doc.path, list: null }, docs)
  const openLink = (href: string) => {
    if (/^(?:https?:|mailto:)/i.test(href)) return void window.open(href, '_blank', 'noopener')
    const file = linkTarget(href)
    if (file) open({ kind: 'file', id: file })
  }
  const label = `Edit ${view.name}`
  const shown = view.dirty ? { ...doc, text: view.text } : doc
  const showsPage = isPage(doc.path) && !view.editing && view.mode === 'preview' && !!view.text.trim()
  const preview = (
    <article className="md-doc pv-content-markdown">
      {isWorkflow(doc.path) ? (
        <WorkflowDocument doc={shown} agents={agents} docs={docs} open={open} />
      ) : (
        <MarkdownDocument doc={shown} agents={agents} docs={docs} open={open} links={noteLinks} />
      )}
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
      ) : showsPage && view.text.length <= largestPage ? (
        <PageFrame key={doc.path} title={view.name} html={view.text} />
      ) : (
        <div className="pv-content-scroll">
          {showsPage && (
            <div className="page-bar">
              <span role="status">This page is over 500,000 characters, too long to show safely. This is its source.</span>
            </div>
          )}
          {view.editing && VisualEditor ? (
            <VisualEditor
              label={label}
              text={view.text}
              saved={view.saved}
              change={view.onTextChange}
              className="pv-content-markdown"
              autoFocus={view.choseEdit}
              openLink={openLink}
              notes={notes}
              isFile={(href) => !!linkTarget(href)}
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
          ) : canPreview && view.mode === 'preview' && !showsPage ? (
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
