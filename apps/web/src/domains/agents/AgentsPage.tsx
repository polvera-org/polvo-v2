import { ChatCircleIcon, CrownSimpleIcon, PlusIcon, UsersIcon } from '@phosphor-icons/react'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Chat, Doc, Membership, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { AgentEditor } from '../settings/AgentEditor'
import type { Section } from '../settings/Settings'
import '../settings/settings.css'
import './agentsPage.css'
import type { Skill } from '../skills/skill'
import { age, RailButton, Status } from '../workspace/sidebarShared'
import { FolderTree } from '../workspace/FolderTree'

/** The agents of a space, each with its editor. */
export function AgentsPage({
  frame,
  agents,
  chats,
  selected,
  select,
  create,
  update,
  memberships,
  makeMain,
  deleteAgent,
  current,
  files,
  skills,
  addSkill,
  open,
  fresh,
  choose,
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
  const { compact } = frame
  const main = agents[0]
  const agent = agents.find((a) => a.id === selected) ?? (compact ? undefined : main)
  return (
    <SidePage
      frame={frame}
      label="Agents"
      trail={
        <RailButton title="New agent" label={!compact && 'New agent'} click={create}>
          <PlusIcon />
        </RailButton>
      }
      list={agents.map((a) => (
        <Button
          key={a.id}
          className="side-row"
          aria-current={a.id === agent?.id ? 'true' : undefined}
          aria-description={a === main ? 'Main agent' : undefined}
          onClick={() => select(a.id)}
        >
          <Avatar agent={a} size={34} />
          <span className="copy">
            <strong>
              {a.name}
              {a === main && <CrownSimpleIcon className="agent-crown" weight="fill" aria-hidden="true" />}
            </strong>
            <small>{a.role}</small>
          </span>
          <Status status={a.status} />
        </Button>
      ))}
      showDetail={!!agent}
    >
      <section>
        <DetailBar
          back={compact && { label: 'Back to agents', click: () => select('') }}
          actions={
            agent && (
              <>
                <RailButton
                  title={`Chat with ${agent.name}`}
                  label={!compact && 'Chat'}
                  click={() => open({ kind: 'chat', id: agent.id })}
                >
                  <ChatCircleIcon />
                </RailButton>
                <RailButton
                  title={`New chat with ${agent.name}`}
                  label={!compact && 'New chat'}
                  click={() => fresh(agent.id)}
                >
                  <PlusIcon />
                </RailButton>
                {agent !== main && (
                  <RailButton
                    title={`Make ${agent.name} the main agent instead of ${main.name}`}
                    label={!compact && 'Set as main'}
                    click={() => makeMain(agent.id)}
                  >
                    <CrownSimpleIcon />
                  </RailButton>
                )}
              </>
            )
          }
        >
          {agent && (
            <>
              <Avatar agent={agent} size={22} />
              <strong>{agent.name}</strong>
              <small>{agent.role}</small>
            </>
          )}
        </DetailBar>
        {agent ? (
          <div className="prefs-scroll">
            <div className="prefs">
              <AgentEditor
                key={agent.id}
                agent={agent}
                agents={agents}
                deleteAgent={deleteAgent}
                current={current}
                spaces={memberships(agent)}
                update={update}
                open={open}
                skills={skills}
                files={files}
                addSkill={addSkill}
                choose={choose}
                extra={<AgentWork agent={agent} chats={chats} files={files} open={open} />}
              />
            </div>
          </div>
        ) : (
          <PageEmpty icon={<UsersIcon />} title="Choose an agent" />
        )}
      </section>
    </SidePage>
  )
}

/** What the agent has been doing, and the files that make it who it is. */
function AgentWork({ agent, chats, files, open }: { agent: Agent; chats: Chat[]; files: Doc[]; open: Open }) {
  const recent = chats
    .filter((c) => c.agent === agent.id)
    .sort((a, b) => b.updated - a.updated)
    .slice(0, 5)
  return (
    <>
      <section className="stack pref-group">
        <h3>Chats</h3>
        {recent.length ? (
          recent.map((c) => (
            <Button
              key={c.thread}
              className="pref-row"
              onClick={() => open({ kind: 'chat', id: agent.id, thread: c.thread })}
            >
              <ChatCircleIcon size={16} />
              <span className="pref-copy">
                <strong>{c.title}</strong>
              </span>
              <small>{age(c.updated)}</small>
            </Button>
          ))
        ) : (
          <p className="pref-empty">No chats yet</p>
        )}
      </section>
      <section className="stack pref-group">
        <h3>Files</h3>
        <div className="agent-files">
          <FolderTree prefix={`agents/${agent.id}/`} docs={files} focus={null} open={open} />
        </div>
      </section>
    </>
  )
}
