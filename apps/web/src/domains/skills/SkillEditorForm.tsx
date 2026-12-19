import { useRef, useState } from 'react'
import {
  ArrowUpRightIcon,
  CaretRightIcon,
  PlusIcon,
  SparkleIcon,
  UploadSimpleIcon,
} from '@phosphor-icons/react'
import { parse, stringify } from 'yaml'
import { MarkdownEditor, Actions, AgentAccess, Faces, Sheet, type Resource } from '../../shared/Preferences'
import type { Doc, Agent, Open } from '../../shared/model'

export type Skill = Resource & { body: string; meta: Record<string, unknown>; supporting?: Doc[] }
export type Library = {
  skills: Skill[]
  saveSkill: (skill: Skill, assigned: string[]) => void
  files: Doc[]
  open: Open
  agents: Agent[]
}
export function skillSlug(name: string) {
  return name
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '-')
    .replace(/^-|-$/g, '')
}
export function skillFromFile(doc: Doc): Skill {
  const match = doc.text.match(/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/)
  let meta: Record<string, unknown> = {}
  if (match) {
    const value = parse(match[1], { maxAliasCount: 0 })
    if (!value || typeof value !== 'object' || Array.isArray(value)) throw Error()
    meta = value
  }
  const body = doc.text.slice(match?.[0].length ?? 0).trimStart()
  const title = body.match(/^# (.+)$/m)?.[1]
  return {
    id: doc.path,
    name: typeof meta.name === 'string' ? meta.name : title || doc.path.split('/')[1],
    description:
      typeof meta.description === 'string'
        ? meta.description
        : (body
            .split('\n')
            .find((l) => l.trim() && !l.startsWith('#'))
            ?.slice(0, 160) ?? ''),
    body,
    meta,
  }
}
export function skillText(skill: Skill) {
  return `---\n${stringify({ ...skill.meta, name: skill.name, description: skill.description })}---\n\n${skill.body}`
}
export function listSkills(files: Doc[]) {
  return files
    .filter((f) => /^skills\/[^/]+\/SKILL\.md$/.test(f.path))
    .map((f) => {
      try {
        return skillFromFile(f)
      } catch {
        return {
          id: f.path,
          name: f.path.split('/')[1],
          description: 'Invalid YAML · Open file to repair',
          meta: {},
          body: f.text,
          invalid: true,
        }
      }
    })
}
import type { SkillEditorProps } from './SkillEditor.types'

export function SkillEditorForm({ initial, agents, assignTo, skills, save, close, files, open }: SkillEditorProps) {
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
      <div className="pref-stack">
        <label>
          Name
          <input value={name} placeholder="Research" onChange={(e) => rename(e.target.value)} />
        </label>
        {(duplicate || conflict) && <p role="alert">A skill or folder with that name already exists.</p>}
        <label>
          Description
          <input
            value={description}
            placeholder="When should an agent use this skill?"
            onChange={(e) => describe(e.target.value)}
          />
        </label>
        {assignTo ? (
          <p>Save the agent’s changes to assign this skill.</p>
        ) : (
          <AgentAccess agents={agents} ids={ids} change={setIds} />
        )}
        <strong>Instructions</strong>
        <MarkdownEditor value={body} change={write} label="Skill instructions" />
        {initial?.id && !assignTo && (
          <button
            type="button"
            className="pref-link"
            onClick={() => open({ kind: 'file', id }, false, true)}
          >
            {id} <ArrowUpRightIcon />
          </button>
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
              <button
                className="pref-row"
                key={f.path}
                onClick={() => open({ kind: 'file', id: f.path })}
              >
                {f.path}
              </button>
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
