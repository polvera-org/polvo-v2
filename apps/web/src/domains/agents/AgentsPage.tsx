import { UsersIcon } from '@phosphor-icons/react'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import type { Agent, Chat, Doc, Membership, Open } from '../../shared/model'
import type { Section } from '../settings/Settings'
import type { Skill } from '../skills/skill'

/** The agents of a space, each with its editor. */
export function AgentsPage({
  frame,
}: {
  frame: PageFrame
  agents: Agent[]
  chats: Chat[]
  /** Empty or a removed ID: none on a phone, the main agent on a wide window. */
  selected: string
  select: (id: string) => void
  /** Opens the "New agent" dialog. */
  create: () => void
  update: (agent: Agent, access?: string[]) => Promise<void>
  memberships: (agent: Agent) => Membership[]
  makeMain: (id: string) => void
  deleteAgent: (id: string) => void
  /** The ID of the space. */
  current: string
  files: Doc[]
  skills: Skill[]
  addSkill: (skill: Skill) => void
  open: Open
  /** Starts a new chat with an agent. */
  fresh: (id: string) => void
  /** Opens a section of Settings. */
  choose: (section: Section) => void
}) {
  return (
    <SidePage frame={frame} label="Agents" list={null} showDetail={false}>
      <section>
        <DetailBar>
          <strong>Agents</strong>
        </DetailBar>
        <PageEmpty icon={<UsersIcon />} title="Agents" />
      </section>
    </SidePage>
  )
}
