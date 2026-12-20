import { useState } from 'react'
import { getSpaceDetail, mapUnknownError, updateAgent, type SpaceDetailResponse } from '../../api'
import { mapAgentDetail } from '../agents/mapAgentDetail'
import { Identity } from '../agents/Identity'
import { SpaceProjects } from '../settings/SpaceProjects'
import { MarkdownEditor } from '../../shared/Preferences'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { ModelStep } from './ModelStep'
import { SpaceForm } from './SpaceForm'
import { WelcomeFrame } from './WelcomeFrame'
import '../settings/settings.css'

type Step = 'space' | 'agent' | 'model' | 'project'

/**
 * The first run after the password: a space, its main agent, a model, a project. Every step after the
 * space is prefilled or skippable, and what is skipped shows in the app later.
 */
export function Onboarding({
  created,
  done,
}: {
  created: (space: SpaceDetailResponse) => Promise<void>
  done: () => void
}) {
  const [step, setStep] = useState<Step>('space')
  const [space, setSpace] = useState<SpaceDetailResponse | null>(null)

  if (step === 'space' || !space) {
    return (
      <WelcomeFrame title="Where should Polvo work?" lead="A space is a folder that holds your agents, notes and chats.">
        <SpaceForm
          done={async (next) => {
            setSpace(next)
            await created(next)
            setStep('agent')
          }}
        />
      </WelcomeFrame>
    )
  }
  if (step === 'agent') return <AgentStep space={space} next={() => setStep('model')} />
  if (step === 'model') return <ModelStep space={space} next={() => setStep('project')} />
  return (
    <ProjectStep
      space={space}
      reload={async () => setSpace(await getSpaceDetail(space.id))}
      done={done}
    />
  )
}

function AgentStep({ space, next }: { space: SpaceDetailResponse; next: () => void }) {
  const main = space.agents.find((agent) => agent.id === space.main_agent_id) ?? space.agents[0]
  const [initial] = useState(() => mapAgentDetail(main))
  const [draft, setDraft] = useState<Agent>(initial)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const patch = (change: Partial<Agent>) => setDraft((current) => ({ ...current, ...change }))

  async function save() {
    setBusy(true)
    setError(null)
    try {
      if (JSON.stringify(draft) !== JSON.stringify(initial)) {
        await updateAgent(space.id, draft.id, {
          name: draft.name,
          role: draft.role,
          color: draft.color,
          shape: draft.shape ?? null,
          avatar: draft.avatar ?? null,
          soul: draft.soul,
        })
      }
      next()
    } catch (err) {
      setError(mapUnknownError(err).message)
      setBusy(false)
    }
  }

  return (
    <WelcomeFrame
      title="Meet your main agent"
      lead="It answers first and hands work to other agents. Keep these or make it yours; you can change them later."
    >
      <Identity agent={draft} patch={patch} />
      <section className="stack">
        <strong>Personality</strong>
        <MarkdownEditor value={draft.soul} label="Personality" change={(soul) => patch({ soul })} />
      </section>
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
      <div className="welcome-actions">
        <span className="spacer" />
        <Button variant="primary" disabled={busy || !draft.name.trim()} onClick={() => void save()}>
          Continue
        </Button>
      </div>
    </WelcomeFrame>
  )
}

function ProjectStep({
  space,
  reload,
  done,
}: {
  space: SpaceDetailResponse
  reload: () => Promise<void>
  done: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  // An agent works only in the projects it lists, so the main agent gets the ones attached here.
  async function finish() {
    const main = space.agents.find((agent) => agent.id === space.main_agent_id)
    const projects = [...new Set([...(main?.projects ?? []), ...space.projects.map((project) => project.alias)])]
    if (!main || projects.length === main.projects.length) return done()
    setBusy(true)
    setError(null)
    try {
      await updateAgent(space.id, main.id, { projects })
      done()
    } catch (err) {
      setError(mapUnknownError(err).message)
      setBusy(false)
    }
  }

  return (
    <WelcomeFrame
      title="Bring a project"
      lead="Optional. Attach a code folder for your main agent to work in. Settings › Space keeps the projects and the Git account."
    >
      <SpaceProjects spaceId={space.id} projects={space.projects} onChanged={reload} />
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
      <div className="welcome-actions">
        <span className="spacer" />
        <Button variant="primary" disabled={busy} onClick={() => void finish()}>
          {space.projects.length ? 'Finish' : 'Skip and finish'}
        </Button>
      </div>
    </WelcomeFrame>
  )
}
