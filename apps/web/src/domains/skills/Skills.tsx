import { useRef, useState } from 'react'
import { PlusIcon, UploadSimpleIcon } from '@phosphor-icons/react'
import type { Agent, Doc, Open } from '../../shared/model'
import { DeleteSkill } from './DeleteSkill'
import { SkillEditor } from './SkillEditor'
import type { Skill } from './skill'
import { importSkillFiles } from './skillsImportFiles'
import { SkillsList } from './SkillsList'
import { SkillsImportSheet } from './SkillsImportSheet'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'

export function Skills({
  agents,
  skills,
  saveSkill,
  deleteSkill,
  open,
  files,
}: {
  agents: Agent[]
  skills: Skill[]
  saveSkill: (skill: Skill, assigned: string[]) => void
  deleteSkill: (skill: Skill) => Promise<void>
  files: Doc[]
  open: Open
}) {
  const [query, search] = useState(''),
    [skill, set] = useState<Skill | null>(),
    [error, fail] = useState('')
  const input = useRef<HTMLInputElement>(null),
    folder = useRef<HTMLInputElement>(null)
  const [importing, showImport] = useState(false)
  const [deleting, setDeleting] = useState<Skill | null>(null)
  const available = skills.filter((s) =>
    `${s.name} ${s.description}`.toLowerCase().includes(query.toLowerCase()),
  )
  async function onImport(selected: File[]) {
    try {
      const imported = await importSkillFiles(selected)
      fail('')
      set(imported)
    } catch {
      fail('Choose a valid SKILL.md or a folder containing it. Limit: 100 text files and 500 KB total.')
    }
    showImport(false)
  }
  return (
    <>
      <p>Reusable instructions for agents in this space. Assigning a skill does not grant credentials.</p>
      <div className="pref-heading skill-search">
        <Input
          type="search"
          aria-label="Search skills"
          placeholder="Search skills…"
          value={query}
          onChange={(e) => search(e.target.value)}
        />
        <Input
          type="file"
          ref={input}
          accept=".md"
          hidden
          onChange={(e) => {
            void onImport(Array.from(e.target.files ?? []))
            e.target.value = ''
          }}
        />
        <Input
          type="file"
          hidden
          ref={folder}
          {...{ webkitdirectory: '' }}
          onChange={(e) => {
            void onImport(Array.from(e.target.files ?? []))
            e.target.value = ''
          }}
        />
        <Button variant="quiet" onClick={() => showImport(true)}>
          <UploadSimpleIcon />
          Import
        </Button>
        <SkillsImportSheet
          open={importing}
          close={() => showImport(false)}
          onPickFile={() => input.current?.click()}
          onPickFolder={() => folder.current?.click()}
        />
        <Button variant="primary" onClick={() => set(null)}>
          <PlusIcon />
          New skill
        </Button>
      </div>
      {error && <p role="alert">{error}</p>}
      <SkillsList
        available={available}
        agents={agents}
        open={open}
        onSelect={set}
        onDelete={setDeleting}
        emptyMessage={query ? 'No matching skills.' : 'Create a skill or import a SKILL.md file.'}
      />
      {deleting && (
        <DeleteSkill
          skill={deleting}
          assigned={agents.filter((a) => a.skills?.includes(deleting.id)).length}
          deleteSkill={deleteSkill}
          close={() => setDeleting(null)}
        />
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
