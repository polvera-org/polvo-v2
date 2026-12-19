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
  save: Library['saveSkill']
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
export function Skills({ agents, skills, saveSkill, open, files }: Library) {
  const [query, search] = useState(''),
    [skill, set] = useState<Skill | null>(),
    [error, fail] = useState('')
  const input = useRef<HTMLInputElement>(null),
    folder = useRef<HTMLInputElement>(null)
  const [importing, showImport] = useState(false)
  const available = skills.filter((s) =>
    `${s.name} ${s.description}`.toLowerCase().includes(query.toLowerCase()),
  )
  async function importFiles(selected: File[]) {
    if (!selected.length) return
    showImport(false)
    const relative = (file: File) => file.webkitRelativePath.split('/').slice(1).join('/')
    try {
      const file = selected.find((f) => !f.webkitRelativePath || relative(f) === 'SKILL.md')
      if (!file || selected.length > 100 || selected.reduce((n, f) => n + f.size, 0) > 512000)
        throw Error()
      const imported = skillFromFile({
        path: `skills/${file.webkitRelativePath.split('/')[0] || file.name.replace(/\.md$/i, '')}/SKILL.md`,
        text: await file.text(),
      })
      const supporting: Doc[] = []
      for (const f of selected) {
        if (f === file) continue
        const path = relative(f)
        if (
          !/^(references|scripts|assets)\//.test(path) ||
          path.split('/').some((p) => p.startsWith('.'))
        )
          continue
        const text = new TextDecoder('utf-8', { fatal: true }).decode(await f.arrayBuffer())
        if (text.includes('\0')) throw Error()
        supporting.push({ path, text })
      }
      fail('')
      set({ ...imported, id: '', supporting })
    } catch {
      fail('Choose a valid SKILL.md or a folder containing it. Limit: 100 text files and 500 KB total.')
    }
  }
  return (
    <>
      <p>
        Reusable instructions for agents in this space. Assigning a skill does not grant credentials.
      </p>
      <div className="pref-heading skill-search">
        <input
          type="search"
          aria-label="Search skills"
          placeholder="Search skills…"
          value={query}
          onChange={(e) => search(e.target.value)}
        />
        <input
          type="file"
          ref={input}
          accept=".md"
          hidden
          onChange={(e) => {
            importFiles(Array.from(e.target.files ?? []))
            e.target.value = ''
          }}
        />
        <input
          type="file"
          hidden
          ref={folder}
          {...{ webkitdirectory: '' }}
          onChange={(e) => {
            importFiles(Array.from(e.target.files ?? []))
            e.target.value = ''
          }}
        />
        <button className="quiet" onClick={() => showImport(true)}>
          <UploadSimpleIcon />
          Import
        </button>
        {importing && (
          <Sheet title="Import skill" close={() => showImport(false)}>
            <div className="pref-stack">
              <p>
                Choose a SKILL.md file or a skill folder. Only text under references, scripts and assets
                is included alongside SKILL.md. Review files before saving. Nothing is executed.
              </p>
              <button className="quiet" onClick={() => input.current?.click()}>
                Import SKILL.md
              </button>
              <button className="quiet" onClick={() => folder.current?.click()}>
                Import folder
              </button>
            </div>
          </Sheet>
        )}
        <button className="primary" onClick={() => set(null)}>
          <PlusIcon />
          New skill
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {available.map((s) => (
        <button
          className="pref-row"
          key={s.id}
          onClick={() => {
            if ('invalid' in s) open({ kind: 'file', id: s.id })
            else set(s)
          }}
        >
          <SparkleIcon size={20} />
          <span className="pref-copy">
            <strong>{s.name}</strong>
            <small>{s.description}</small>
          </span>
          <Faces agents={agents.filter((a) => a.skills?.includes(s.id))} />
          <CaretRightIcon />
        </button>
      ))}
      {!available.length && (
        <div className="pref-empty">
          {query ? 'No matching skills.' : 'Create a skill or import a SKILL.md file.'}
        </div>
      )}
      {skill !== undefined && (
        <SkillEditor
          initial={skill ?? undefined}
          agents={agents}
          skills={skills}
          save={saveSkill}
          files={files}
          open={open}
          close={() => {
            set(undefined)
            search('')
          }}
        />
      )}
    </>
  )
}
