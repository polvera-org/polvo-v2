import { useContext, useEffect, useState, type ReactNode } from 'react'
import { ArrowUpRightIcon } from '@phosphor-icons/react'
import { SpacePrefix, type Agent, type Doc, type Open } from '../../shared/model'
import { Actions, AgentAccess, MarkdownEditor, Sheet } from '../../shared/Preferences'
import { skillSlug, type Skill } from './skill'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

type Fields = { name: string; description: string; body: string; ids: string[] }
/** What the fields started from, and the revision of the file it was read at. */
type Base = Fields & { revision?: string }

const sameText = (a: Fields, b: Fields) =>
  a.name.trim() === b.name.trim() &&
  a.description.trim() === b.description.trim() &&
  a.body.trim() === b.body.trim()
const sameAgents = (a: Fields, b: Fields) => [...a.ids].sort().join() === [...b.ids].sort().join()

/** Edits that were not saved, by space and skill. They are still there when the form opens again. */
const unsaved = new Map<string, { fields: Fields; base: Base }>()

type FormProps = {
  initial?: Skill
  agents: Agent[]
  assignTo?: string
  skills: Skill[]
  save: (skill: Skill, assigned: string[]) => void
  /** Called when the form is cancelled, and after Save unless `saved` is given. */
  close: () => void
  /** For a form that stays on a page: what to do after Save. */
  saved?: () => void
  files: Doc[]
  open: Open
  /** For a form on a page: keeps unsaved edits under this name while the form is away. */
  keep?: string
  /** Shows in place of the list of supporting files. */
  filesSlot?: ReactNode
}

/** A skill in a sheet. */
export function SkillEditor(props: FormProps) {
  return (
    <Sheet title={props.initial?.id ? 'Edit skill' : 'New skill'} close={props.close} wide>
      <SkillForm {...props} />
    </Sheet>
  )
}

/** The fields of a skill, the files it comes with, and Save. */
export function SkillForm({
  initial,
  agents,
  assignTo,
  skills,
  save,
  close,
  saved = close,
  files,
  open,
  keep,
  filesSlot,
}: FormProps) {
  const space = useContext(SpacePrefix)
  const key = keep && space + keep
  const given: Base = {
    name: initial?.name ?? '',
    description: initial?.description ?? '',
    body: initial?.body ?? '',
    ids: assignTo
      ? [assignTo]
      : agents.filter((a) => initial && a.skills?.includes(initial.id)).map((a) => a.id),
    revision: initial?.revision,
  }
  const [kept] = useState(() => (key ? unsaved.get(key) : undefined))
  const [fields, setFields] = useState<Fields>(kept?.fields ?? given)
  const [base, setBase] = useState<Base>(kept?.base ?? given)
  const [seen, setSeen] = useState<Base>(base)
  // Remounts the instructions editor, which reads its value only once.
  const [loads, setLoads] = useState(0)
  // Fields without edits follow the file. Edited ones keep the revision they started from,
  // so that a save never replaces newer text without a word.
  if (given.revision !== seen.revision || !sameText(given, seen) || !sameAgents(given, seen)) {
    const { ids: givenIds, revision, ...text } = given
    let next = fields
    let from = base
    if (sameText(fields, base)) {
      next = { ...next, ...text }
      from = { ...from, ...text, revision }
      if (!sameText(fields, given)) setLoads(loads + 1)
    } else if (sameText(given, base)) from = { ...from, revision }
    if (sameAgents(fields, base)) {
      next = { ...next, ids: givenIds }
      from = { ...from, ids: givenIds }
    }
    setSeen(given)
    setFields(next)
    setBase(from)
  }
  const edited = !sameText(fields, base) || !sameAgents(fields, base)
  useEffect(() => {
    if (!key) return
    if (edited) unsaved.set(key, { fields, base })
    else unsaved.delete(key)
  }, [key, edited, fields, base])
  const forget = () => key && unsaved.delete(key)

  const { name, description, body, ids } = fields
  const patch = (change: Partial<Fields>) => setFields((now) => ({ ...now, ...change }))
  const slug = skillSlug(name)
  const id = initial?.id || `skills/${slug}/SKILL.md`
  const duplicate = skills.some(
    (s) =>
      s.id !== initial?.id &&
      (s.id.toLowerCase() === id.toLowerCase() || s.name.toLowerCase() === name.trim().toLowerCase()),
  )
  const related = files.filter((d) => d.path !== id && d.path.startsWith(id.slice(0, -8)))
  const conflict = !initial?.id && !!related.length
  const canSave = name.trim() && slug && body.trim() && !duplicate && !conflict
  return (
    <div className="stack">
      <Field label="Name">
        <Input value={name} placeholder="Research" onChange={(e) => patch({ name: e.target.value })} />
      </Field>
      {(duplicate || conflict) && <p role="alert">A skill or folder with that name already exists.</p>}
      <Field label="Description">
        <Input
          value={description}
          placeholder="When should an agent use this skill?"
          onChange={(e) => patch({ description: e.target.value })}
        />
      </Field>
      {assignTo ? (
        <p>Save the agent’s changes to assign this skill.</p>
      ) : (
        <AgentAccess agents={agents} ids={ids} change={(next) => patch({ ids: next })} />
      )}
      <strong>Instructions</strong>
      <MarkdownEditor
        key={loads}
        value={body}
        change={(text) => patch({ body: text })}
        label="Skill instructions"
      />
      {initial?.id && !assignTo && !filesSlot && (
        <Button variant="link" onClick={() => open({ kind: 'file', id })}>
          {id} <ArrowUpRightIcon />
        </Button>
      )}
      {!!initial?.supporting?.length && (
        <details>
          <summary>Files to import ({initial.supporting.length})</summary>
          {initial.supporting.map((f) => (
            <p key={f.path}>{f.path}</p>
          ))}
        </details>
      )}
      {filesSlot}
      {!filesSlot && !!initial?.id && !!related.length && (
        <details>
          <summary>Supporting files ({related.length})</summary>
          {related.map((f) => (
            <Button className="pref-row" key={f.path} onClick={() => open({ kind: 'file', id: f.path })}>
              {f.path}
            </Button>
          ))}
        </details>
      )}
      <Actions
        cancel={() => {
          forget()
          close()
        }}
        disabled={!canSave}
        label="Save skill"
        onSave={() => {
          save(
            {
              id,
              name: name.trim(),
              description: description.trim(),
              body,
              meta: initial?.meta ?? {},
              revision: base.revision,
              supporting: initial?.supporting?.map((f) => ({
                ...f,
                path: `skills/${slug}/${f.path}`,
              })),
            },
            ids,
          )
          // What was sent is no longer an edit. The file brings its new revision.
          setBase({ ...fields, revision: base.revision })
          forget()
          saved()
        }}
      />
    </div>
  )
}
