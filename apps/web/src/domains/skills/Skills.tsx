import { useState } from 'react'
import { PlusIcon } from '@phosphor-icons/react'
import type { Agent, Doc, Open } from '../../shared/model'
import { SkillEditor } from './SkillEditor'
import type { Skill } from './skill'
import { SkillsList } from './SkillsList'
import { SkillImportButton } from './SkillImportButton'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'

export function Skills({
  agents,
  skills,
  saveSkill,
  open,
  files,
}: {
  agents: Agent[]
  skills: Skill[]
  saveSkill: (skill: Skill, assigned: string[]) => void
  files: Doc[]
  open: Open
}) {
  const [query, search] = useState(''),
    [skill, set] = useState<Skill | null>(),
    [error, fail] = useState('')
  const available = skills.filter((s) =>
    `${s.name} ${s.description}`.toLowerCase().includes(query.toLowerCase()),
  )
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
        <SkillImportButton imported={set} failed={fail} />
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
        emptyMessage={query ? 'No matching skills.' : 'Create a skill or import a SKILL.md file.'}
      />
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
