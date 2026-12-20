import { useState } from 'react'
import { ArrowUpRightIcon } from '@phosphor-icons/react'
import type { Agent, Doc, Open } from '../../shared/model'
import { Actions, AgentAccess, MarkdownEditor, Sheet } from '../../shared/Preferences'
import { skillSlug, type Skill } from './skill'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function SkillEditor({
  initial,
  agents,
  assignTo,
  skills,
  save,
  close,
  files,
  open,
}: {
  initial?: Skill
  agents: Agent[]
  assignTo?: string
  skills: Skill[]
  save: (skill: Skill, assigned: string[]) => void
  close: () => void
  files: Doc[]
  open: Open
}) {
  const [name, rename] = useState(initial?.name ?? ''),
    [description, describe] = useState(initial?.description ?? ''),
    [body, write] = useState(initial?.body ?? '')
  const [ids, setIds] = useState(
    assignTo
      ? [assignTo]
      : agents.filter((a) => initial && a.skills?.includes(initial.id)).map((a) => a.id),
  )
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
    <Sheet title={initial?.id ? 'Edit skill' : 'New skill'} close={close} wide>
      <div className="stack">
        <Field label="Name">
          <Input value={name} placeholder="Research" onChange={(e) => rename(e.target.value)} />
        </Field>
        {(duplicate || conflict) && <p role="alert">A skill or folder with that name already exists.</p>}
        <Field label="Description">
          <Input
            value={description}
            placeholder="When should an agent use this skill?"
            onChange={(e) => describe(e.target.value)}
          />
        </Field>
        {assignTo ? (
          <p>Save the agent’s changes to assign this skill.</p>
        ) : (
          <AgentAccess agents={agents} ids={ids} change={setIds} />
        )}
        <strong>Instructions</strong>
        <MarkdownEditor value={body} change={write} label="Skill instructions" />
        {initial?.id && !assignTo && (
          <Button
            variant="link"
            onClick={() => open({ kind: 'file', id }, false, true)}
          >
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
        {!!initial?.id && !!related.length && (
          <details>
            <summary>Supporting files ({related.length})</summary>
            {related.map((f) => (
              <Button
                className="pref-row"
                key={f.path}
                onClick={() => open({ kind: 'file', id: f.path })}
              >
                {f.path}
              </Button>
            ))}
          </details>
        )}
        <Actions
          cancel={close}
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
                revision: initial?.revision,
                supporting: initial?.supporting?.map((f) => ({
                  ...f,
                  path: `skills/${slug}/${f.path}`,
                })),
              },
              ids,
            )
            close()
          }}
        />
      </div>
    </Sheet>
  )
}
