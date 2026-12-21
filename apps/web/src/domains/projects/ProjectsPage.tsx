import { useContext, useEffect, useState } from 'react'
import { CopyIcon, FolderIcon, TrashIcon, PlusIcon } from '@phosphor-icons/react'
import { removeProject, type ProjectBindingInfo } from '../../api'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import { ProjectsArt } from '../../app/emptyArt'
import { Sheet } from '../../shared/Preferences'
import type { Doc, Item, Open } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import '../settings/settings.css'
import { HistoryBody } from '../wiki/WorkspacePanels'
import { FolderTree } from '../workspace/FolderTree'
import { RailButton } from '../workspace/sidebarShared'
import { Button } from '../../ui/Button'
import { AddProject } from './AddProject'
import './projects.css'

const kinds: Record<string, string> = {
  git_repo: 'Git repository',
  subfolder: 'Folder inside a Git repository',
  ordinary_folder: 'Folder (Polvo keeps its history)',
}

/** The projects of a space, each with its files and history. */
export function ProjectsPage({
  frame,
  spaceId,
  docs,
  focus,
  open,
}: {
  frame: PageFrame
  spaceId: string
  docs: Doc[]
  focus: Item | null
  open: Open
}) {
  const backend = useContext(BackendContext)
  const [selected, select] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [removing, setRemoving] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [copied, setCopied] = useState(false)

  const projects = backend.projects
  // On a phone nothing is chosen until a row is tapped; on a wide window the first project is.
  const chosen = projects.find((p) => p.id === selected) ?? (frame.compact ? undefined : projects[0])

  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 1500)
    return () => clearTimeout(timer)
  }, [copied])

  async function remove(project: ProjectBindingInfo) {
    setBusy(true)
    setError('')
    try {
      await removeProject(spaceId, project.id)
      await backend.refresh()
      setRemoving(false)
      select(null)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not remove the project.')
    }
    setBusy(false)
  }

  const trail = backend.gitSpace && (
    <RailButton title="Add project" label={!frame.compact && 'Add project'} click={() => setAdding(true)}>
      <PlusIcon />
    </RailButton>
  )

  const list = projects.map((p) => (
    <Button
      key={p.id}
      className="side-row"
      aria-current={chosen?.id === p.id ? 'true' : undefined}
      data-tone={p.missing_hint ? 'warning' : undefined}
      onClick={() => select(p.id)}
    >
      <FolderIcon size={20} weight="duotone" />
      <span className="copy">
        <strong>{p.alias}</strong>
        <small>{p.missing_hint ?? p.path}</small>
      </span>
    </Button>
  ))

  const facts = (p: ProjectBindingInfo): [string, string | undefined][] => [
    ['Folder', p.path],
    ['Branch', p.branch],
    ['Remote', p.remote_url],
    ['Kind', kinds[p.kind]],
    ['Description', p.description],
  ]

  const empty =
    !projects.length &&
    (backend.gitSpace ? (
      <PageEmpty
        icon={<ProjectsArt />}
        title="Bring in some real work"
        actions={
          <Button variant="primary" onClick={() => setAdding(true)}>
            <PlusIcon />
            Add your first project
          </Button>
        }
      >
        <p>Pick a folder and your agents can work inside it. Your files stay where they are.</p>
      </PageEmpty>
    ) : (
      <PageEmpty icon={<FolderIcon />} title="Projects are not available in this space." />
    ))

  return (
    <SidePage frame={frame} label="Projects" trail={trail} list={list} empty={empty} showDetail={!!chosen}>
      {!empty && (
        <section>
          {chosen ? (
            <>
              <DetailBar
                back={
                  frame.compact && {
                    label: 'Back to projects',
                    click: () => select(null),
                  }
                }
                actions={
                  <>
                    {chosen.path && (
                      <RailButton
                        title={copied ? 'Copied' : 'Copy path'}
                        label={!frame.compact && (copied ? 'Copied' : 'Copy path')}
                        click={() => {
                          void navigator.clipboard.writeText(chosen.path!).then(() => setCopied(true))
                        }}
                      >
                        <CopyIcon />
                      </RailButton>
                    )}
                    <RailButton
                      title="Remove project"
                      label={!frame.compact && 'Remove'}
                      click={() => {
                        setError('')
                        setRemoving(true)
                      }}
                    >
                      <TrashIcon />
                    </RailButton>
                  </>
                }
              >
                <FolderIcon size={18} weight="duotone" />
                <strong>{chosen.alias}</strong>
              </DetailBar>
              <div className="prefs-scroll">
                <div className="prefs" key={chosen.id}>
                  <dl className="facts">
                    {facts(chosen)
                      .filter(([, value]) => value)
                      .map(([name, value]) => (
                        <div key={name}>
                          <dt>{name}</dt>
                          <dd>{value}</dd>
                        </div>
                      ))}
                  </dl>
                  {chosen.missing_hint ? (
                    <>
                      <p className="pref-warning">{chosen.missing_hint}</p>
                      <p>
                        To work in a folder again, choose Add project and give it the alias “{chosen.alias}”.
                      </p>
                    </>
                  ) : (
                    <>
                      <h3>Files</h3>
                      <FolderTree
                        prefix={`projects/${chosen.alias}/`}
                        docs={docs}
                        focus={focus}
                        open={open}
                      />
                      <h3>History</h3>
                      <HistoryBody spaceId={spaceId} projectId={chosen.id} />
                    </>
                  )}
                </div>
              </div>
            </>
          ) : null}
        </section>
      )}
      {adding && (
        <AddProject
          spaceId={spaceId}
          close={() => setAdding(false)}
          added={async (space) => {
            const known = new Set(projects.map((p) => p.id))
            setAdding(false)
            await backend.refresh()
            select(space.projects.find((p) => !known.has(p.id))?.id ?? null)
          }}
        />
      )}
      {removing && chosen && (
        <Sheet title={`Remove ${chosen.alias}?`} close={() => setRemoving(false)}>
          <div className="stack">
            <p>
              Agents in this space lose access to this folder. The folder and its files stay where they are.
            </p>
            {error && (
              <p className="pv-error" role="alert">
                {error}
              </p>
            )}
            <footer className="pref-actions">
              <Button variant="quiet" onClick={() => setRemoving(false)}>
                Cancel
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => void remove(chosen)}>
                Remove project
              </Button>
            </footer>
          </div>
        </Sheet>
      )}
    </SidePage>
  )
}
