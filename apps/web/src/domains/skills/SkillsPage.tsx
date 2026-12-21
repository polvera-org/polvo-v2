import { SparkleIcon } from '@phosphor-icons/react'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import type { Agent, Doc, Open } from '../../shared/model'
import type { Skill } from './skill'

/** The skills of a space, each with its editor. */
export function SkillsPage({
  frame,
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
  return (
    <SidePage frame={frame} label="Skills" list={null} showDetail={false}>
      <section>
        <DetailBar>
          <strong>Skills</strong>
        </DetailBar>
        <PageEmpty icon={<SparkleIcon />} title="Skills" />
      </section>
    </SidePage>
  )
}
