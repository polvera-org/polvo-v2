import { useEffect, useMemo, useRef, useState } from 'react'
import { ArrowSquareOutIcon, FileDashedIcon, GraphIcon, PlusIcon, XIcon } from '@phosphor-icons/react'
import { getWikiGraph, useSpaceData, type WikiGraphResponse } from '../../api'
import { Content, type ContentProps } from '../../app/Content'
import { WikiArt } from '../../app/emptyArt'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import { Actions, Sheet } from '../../shared/Preferences'
import { useStored, type Agent, type Doc, type Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'
import { Sidebar } from '../../ui/Sidebar'
import { FolderTree } from '../workspace/FolderTree'
import { SpaceHistoryFoot } from '../workspace/SpaceHistoryFoot'
import { RailButton } from '../workspace/sidebarShared'
import { WikiGraph } from './WikiGraph'
import { buildGraph, newNotePath, type GraphNode, type Missing } from './noteGraph'
import {
  isCreatableUnresolvedStatus,
  wikiStarterMarkdown,
  wikiUiPathFromLinkTarget,
} from './wikiLinkCreatePath'
import './wikiPage.css'

const changes = ['files.changed']
const loadGraph = (spaceId: string): Promise<WikiGraphResponse | { error: string }> =>
  getWikiGraph(spaceId).catch((err) => ({ error: messageOf(err) }))
const messageOf = (err: unknown) => (err instanceof Error ? err.message : String(err))
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`

/** The wiki of a space: its files, the graph of its links, and the open note. */
export function WikiPage({
  frame,
  spaceId,
  docs,
  filesError,
  open,
  ...content
}: {
  frame: PageFrame
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  filesError: string | null
  open: Open
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile'>) {
  // A path, or the ID of a missing note in the graph.
  const [stored, setNote] = useStored<string | null>('wiki-note', null)
  // Phones show one column at a time.
  const [graphShown, setGraphShown] = useState(false)
  const [creating, setCreating] = useState(false)
  const [answer] = useSpaceData(spaceId, changes, loadGraph)

  const graph = useMemo(
    () => (answer && !('error' in answer) ? buildGraph(answer, docs) : null),
    [answer, docs],
  )
  const node = graph?.nodes.find(({ id }) => id === stored)
  // A missing note leaves the graph once someone writes it.
  const note = stored?.startsWith('?') && !node ? null : stored

  /** Notes open here. Everything else, and a Shift-click, opens in a tab as on the other pages. */
  const openHere: Open = (item, split) => {
    if (item.kind === 'file' && item.id.startsWith('wiki/') && !split) setNote(item.id)
    else open(item, split)
  }
  async function create(path: string, title?: string) {
    await content.createFile(path, wikiStarterMarkdown(path, title))
    setNote(path)
  }

  // A new wiki has at most the note it came with. Its graph says less than what a wiki is for.
  const empty = graph && graph.nodes.length <= 1 && !note && (
    <PageEmpty
      icon={<WikiArt />}
      title="Your wiki is just getting started"
      actions={
        <Button variant="primary" onClick={() => setCreating(true)}>
          <PlusIcon />
          Write your first note
        </Button>
      }
    >
      <p>Notes you and your agents write live here, linked together as your knowledge grows.</p>
    </PageEmpty>
  )

  return (
    <SidePage
      frame={frame}
      label="Notes"
      showDetail={Boolean(note) || graphShown}
      trail={
        frame.compact && (
          <RailButton title="Show graph" label="Graph" click={() => setGraphShown(true)}>
            <GraphIcon />
          </RailButton>
        )
      }
      create={
        frame.compact && empty
          ? undefined
          : { title: 'New note', label: 'New note', click: () => setCreating(true) }
      }
      list={
        <>
          {filesError && (
            <p className="pv-error" role="alert">
              Could not reload the files. {filesError}
            </p>
          )}
          {!docs.length && !filesError && <p className="page-note">Loading notes…</p>}
          <FolderTree
            prefix="wiki/"
            docs={docs}
            focus={note && !node?.missing ? { kind: 'file', id: note } : null}
            reveal
            open={openHere}
          />
          {frame.compact && empty}
        </>
      }
      foot={<SpaceHistoryFoot />}
    >
      <section className="wiki-graph-col" aria-label="Graph">
        <DetailBar back={frame.compact && { label: 'Back to notes', click: () => setGraphShown(false) }}>
          <strong>Graph</strong>
          {graph && (
            <small>
              {count(graph.nodes.length - graph.missing, 'note')} · {count(graph.edges.length, 'link')}
              {graph.missing > 0 && ` · ${graph.missing} missing`}
            </small>
          )}
        </DetailBar>
        {!answer ? (
          <p className="page-empty">Loading graph…</p>
        ) : !graph ? (
          <PageEmpty icon={<GraphIcon />} title="The graph could not be loaded">
            <span>{'error' in answer && answer.error}</span>
          </PageEmpty>
        ) : (
          empty || <WikiGraph graph={graph} current={note} pick={setNote} />
        )}
      </section>
      {note && (
        <Sidebar
          as="section"
          name="open note"
          side="right"
          width={540}
          min={320}
          max={1000}
          share={0.45}
          className="wiki-note"
          aria-label="Note"
        >
          <DetailBar
            back={
              frame.compact && {
                label: graphShown ? 'Back to graph' : 'Back to notes',
                click: () => setNote(null),
              }
            }
            actions={
              <>
                {!node?.missing && (
                  <RailButton title="Open in tab" click={() => open({ kind: 'file', id: note })}>
                    <ArrowSquareOutIcon />
                  </RailButton>
                )}
                {!frame.compact && (
                  <RailButton title="Close note" click={() => setNote(null)}>
                    <XIcon />
                  </RailButton>
                )}
              </>
            }
          >
            <strong>{node?.label ?? note.split('/').pop()!.replace(/\.md$/i, '')}</strong>
          </DetailBar>
          {node?.missing ? (
            <MissingNote
              key={note}
              missing={node.missing}
              nodes={graph!.nodes}
              pick={setNote}
              create={create}
            />
          ) : (
            <Content
              {...content}
              docs={docs}
              item={{ kind: 'file', id: note }}
              paneKey="wiki"
              open={openHere}
              previewPlan={() => {}}
              threadCreated={() => {}}
            />
          )}
        </Sidebar>
      )}
      {creating && <NewNote docs={docs} close={() => setCreating(false)} create={create} />}
    </SidePage>
  )
}

/** What stands in for a note that other notes link to and nobody wrote yet. */
function MissingNote({
  missing: { raw, status, sources },
  nodes,
  pick,
  create,
}: {
  missing: Missing
  nodes: GraphNode[]
  pick: (id: string) => void
  create: (path: string, title?: string) => Promise<void>
}) {
  const [error, setError] = useState<string | null>(null)
  // A name with a folder counts from the wiki, so that it answers the links of every note.
  const path = isCreatableUnresolvedStatus(status)
    ? wikiUiPathFromLinkTarget(raw, raw.includes('/') ? 'wiki/' : sources[0])
    : null
  return (
    <PageEmpty
      icon={<FileDashedIcon />}
      title={status === 'ambiguous' ? 'More than one note has this name' : 'This note does not exist yet'}
    >
      <span>{status === 'ambiguous' ? 'Open a linking note to fix the link:' : 'Linked from:'}</span>
      <div className="wiki-sources">
        {sources.map((id) => (
          <Button key={id} variant="link" onClick={() => pick(id)}>
            {nodes.find((node) => node.id === id)?.label ?? id}
          </Button>
        ))}
      </div>
      {path && (
        <Button variant="primary" onClick={() => void create(path).catch((err) => setError(messageOf(err)))}>
          Create note
        </Button>
      )}
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
    </PageEmpty>
  )
}

function NewNote({
  docs,
  close,
  create,
}: {
  docs: Doc[]
  close: () => void
  create: (path: string) => Promise<void>
}) {
  const field = useRef<HTMLInputElement>(null)
  // The dialog puts the focus on its first button when it opens.
  useEffect(() => field.current?.focus(), [])
  const [typed, setTyped] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const { path, valid } = newNotePath(typed, docs)

  async function submit() {
    if (!valid || busy) return
    setBusy(true)
    try {
      await create(path)
      close()
    } catch (err) {
      setError(messageOf(err))
      setBusy(false)
    }
  }

  return (
    <Sheet title="New note" close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          void submit()
        }}
      >
        <Field label="Name">
          <Input
            ref={field}
            value={typed}
            onChange={(e) => setTyped(e.target.value)}
            placeholder="Pricing, or product/Pricing"
          />
        </Field>
        <p>{!typed.trim() ? 'A slash puts the note in a folder.' : valid ? path : 'Choose a unique name.'}</p>
        {error && <p role="alert">{error}</p>}
        <Actions label={busy ? 'Creating…' : 'Create'} disabled={!valid || busy} cancel={close} />
      </form>
    </Sheet>
  )
}
