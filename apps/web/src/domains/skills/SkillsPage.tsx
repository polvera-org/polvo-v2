import { useState } from 'react'
import { ArrowSquareOutIcon, PlusIcon, SparkleIcon, TrashIcon } from '@phosphor-icons/react'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import { SkillsArt } from '../../app/emptyArt'
import { Faces, Sheet } from '../../shared/Preferences'
import type { Agent, Doc, Open } from '../../shared/model'
import '../settings/settings.css'
import { FolderTree } from '../workspace/FolderTree'
import { RailButton } from '../workspace/sidebarShared'
import { Button } from '../../ui/Button'
import { SkillForm } from './SkillEditor'
import { SkillImportButton } from './SkillImportButton'
import type { Skill } from './skill'

const isInvalid = (skill: Skill) => 'invalid' in skill

/** The skills of a space, each with its editor. */
export function SkillsPage({
  frame,
  agents,
  skills,
  files,
  filesError,
  saveSkill,
  deleteSkill,
  open,
}: {
  frame: PageFrame
  agents: Agent[]
  skills: Skill[]
  files: Doc[]
  filesError: string | null
  saveSkill: (skill: Skill, assigned?: string[]) => void
  deleteSkill: (skill: Skill) => Promise<void>
  open: Open
}) {
  const [selected, select] = useState<string | null>(null)
  // undefined: not creating. null: a blank skill. A skill: one that was imported.
  const [draft, setDraft] = useState<Skill | null>()
  const [cancelled, cancel] = useState(0)
  const [importError, failImport] = useState('')
  // The skill itself, because the chosen one can change while the question is open.
  const [deleting, setDeleting] = useState<Skill | null>(null)
  const [deleteError, setDeleteError] = useState('')
  const [busy, setBusy] = useState(false)

  const creating = draft !== undefined
  // On a phone nothing is chosen until a row is tapped; on a wide window the first skill is.
  const chosen = skills.find((s) => s.id === selected) ?? (frame.compact ? undefined : skills[0])
  // Stay on the first skill when one that sorts before it arrives.
  if (!selected && chosen) select(chosen.id)
  const folder = (skill: Skill) => skill.id.slice(0, skill.id.lastIndexOf('/') + 1)
  const assigned = (skill: Skill) => agents.filter((a) => a.skills?.includes(skill.id))
  const back = () => {
    select(null)
    setDraft(undefined)
  }

  async function remove(skill: Skill) {
    setBusy(true)
    setDeleteError('')
    try {
      await deleteSkill(skill)
      setDeleting(null)
      select(null)
    } catch (err) {
      setDeleteError(err instanceof Error ? err.message : 'Could not delete the skill.')
    }
    setBusy(false)
  }

  const trail = (
    <>
      <SkillImportButton
        compact
        imported={(skill) => {
          failImport('')
          setDraft(skill)
        }}
        failed={failImport}
      />
      <RailButton title="New skill" label={!frame.compact && 'New'} click={() => setDraft(null)}>
        <PlusIcon />
      </RailButton>
    </>
  )

  const list = (
    <>
      {filesError && (
        <p className="pv-error" role="alert">
          Could not reload the files. {filesError}
        </p>
      )}
      {importError && (
        <p className="pv-error" role="alert">
          {importError}
        </p>
      )}
      {!files.length && !filesError && <p className="page-note">Loading skills…</p>}
      {skills.map((s) => (
        <Button
          key={s.id}
          className="side-row"
          aria-current={!creating && chosen?.id === s.id ? 'true' : undefined}
          data-tone={isInvalid(s) ? 'warning' : undefined}
          onClick={() => {
            setDraft(undefined)
            select(s.id)
          }}
        >
          <SparkleIcon size={20} weight="duotone" />
          <span className="copy">
            <strong>{s.name}</strong>
            <small>{s.description}</small>
          </span>
          {!isInvalid(s) && <Faces agents={assigned(s)} />}
        </Button>
      ))}
    </>
  )

  const empty = !creating && !skills.length && files.length > 0 && (
    <PageEmpty
      icon={<SkillsArt />}
      title="Teach your agents a skill"
      actions={
        <>
          <Button variant="primary" onClick={() => setDraft(null)}>
            <PlusIcon />
            Create your first skill
          </Button>
          <SkillImportButton imported={setDraft} failed={failImport} />
        </>
      }
    >
      <p>
        A skill is a set of steps your agents can follow, like a recipe. Write it once and any agent can use
        it.
      </p>
    </PageEmpty>
  )

  return (
    <SidePage
      frame={frame}
      label="Skills"
      trail={trail}
      list={list}
      empty={empty}
      showDetail={creating || !!chosen}
    >
      {!empty && (
        <section>
          {creating ? (
            <>
              <DetailBar back={frame.compact && { label: 'Back to skills', click: back }}>
                <SparkleIcon size={18} weight="duotone" />
                <strong>New skill</strong>
              </DetailBar>
              <div className="prefs-scroll">
                <div className="prefs">
                  <SkillForm
                    key={`new-${cancelled}`}
                    keep={draft ? undefined : 'new'}
                    initial={draft ?? undefined}
                    agents={agents}
                    skills={skills}
                    files={files}
                    open={open}
                    save={(skill, ids) => {
                      saveSkill(skill, ids)
                      select(skill.id)
                    }}
                    saved={() => setDraft(undefined)}
                    close={() => setDraft(undefined)}
                  />
                </div>
              </div>
            </>
          ) : chosen ? (
            <>
              <DetailBar
                back={frame.compact && { label: 'Back to skills', click: back }}
                actions={
                  <>
                    <RailButton
                      title="Open file"
                      label={!frame.compact && 'Open file'}
                      click={() => open({ kind: 'file', id: chosen.id })}
                    >
                      <ArrowSquareOutIcon />
                    </RailButton>
                    <RailButton
                      title="Delete skill"
                      label={!frame.compact && 'Delete'}
                      click={() => {
                        setDeleteError('')
                        setDeleting(chosen)
                      }}
                    >
                      <TrashIcon />
                    </RailButton>
                  </>
                }
              >
                <SparkleIcon size={18} weight="duotone" />
                <strong>{chosen.name}</strong>
              </DetailBar>
              {isInvalid(chosen) ? (
                <PageEmpty icon={<SparkleIcon />} title="This skill cannot be read">
                  <span>Its header is not valid YAML.</span>
                  <Button variant="quiet" onClick={() => open({ kind: 'file', id: chosen.id })}>
                    Open SKILL.md to repair
                  </Button>
                </PageEmpty>
              ) : (
                <div className="prefs-scroll">
                  <div className="prefs">
                    <SkillForm
                      key={`${chosen.id}-${cancelled}`}
                      keep={chosen.id}
                      initial={chosen}
                      agents={agents}
                      skills={skills}
                      files={files}
                      open={open}
                      save={saveSkill}
                      close={() => cancel(cancelled + 1)}
                      saved={() => {}}
                      filesSlot={
                        <div className="stack">
                          <strong>Files</strong>
                          <FolderTree prefix={folder(chosen)} docs={files} focus={null} open={open} />
                        </div>
                      }
                    />
                  </div>
                </div>
              )}
            </>
          ) : (
            <DetailBar>
              <strong>Skills</strong>
            </DetailBar>
          )}
        </section>
      )}
      {deleting && (
        <Sheet title={`Delete ${deleting.name}?`} close={() => setDeleting(null)}>
          <div className="stack">
            <p>
              This removes the skill and its files from this space
              {assigned(deleting).length > 0 &&
                `, and unassigns it from ${assigned(deleting).length} ${assigned(deleting).length === 1 ? 'agent' : 'agents'}`}
              . This cannot be undone.
            </p>
            {deleteError && (
              <p className="pv-error" role="alert">
                {deleteError}
              </p>
            )}
            <footer className="pref-actions">
              <Button variant="quiet" onClick={() => setDeleting(null)}>
                Cancel
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => void remove(deleting)}>
                Delete skill
              </Button>
            </footer>
          </div>
        </Sheet>
      )}
    </SidePage>
  )
}
