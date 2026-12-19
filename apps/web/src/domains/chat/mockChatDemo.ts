import type { Selection } from '../credentials/Models'
import type { Agent, Doc } from '../../shared/model'
import { sampleChat } from '../../shared/chats'
import { launchUpdate } from '../plans/flow'

export type MockMessage = {
  id: string
  from: 'user' | 'agent'
  text: string
  files?: string[]
  plan?: boolean
  skillResult?: string
}
export type MockSession = {
  messages: MockMessage[]
  draft: string
  files: string[]
  override?: Selection
  baseline?: string
  transferred?: number
  pending?: boolean
}

export const mockConversations = [
  [
    'Can you put together a launch plan for Atlas? I’d like a clear story, a landing page, and a checklist so we know what needs to happen before launch.',
    'Nova’s positioning and Ada’s page shell are ready. Milo is working on the visual design while Ada connects signup. I’ll review them together before writing the launch checklist.',
  ],
  [
    'Ada, can you scope the work for the Atlas landing page?',
    'I’ll build the page in three sections: the promise, a concrete example, and a single launch CTA. Once Milo’s direction is ready, I’ll check the mobile layout and the signup flow before handoff.',
  ],
  [
    'Nova, what story should we tell for the Atlas launch?',
    'Lead with the outcome: one place to see where work stands and what needs attention. I’ve put the audience, proof points, and suggested launch message in the brief so the page and announcement tell the same story.',
  ],
  [
    'Milo, what direction are you taking for the Atlas landing page?',
    'I’m sketching a quiet, product-first page with one strong headline and a workspace screenshot. The first pass will test whether the value is clear before visitors have to scroll.',
  ],
]

export function readMockSession(
  key: string,
  agent: Agent,
  index: number,
  paneKey: string,
  demoSpace: boolean,
): MockSession {
  const blank: MockSession = { messages: [], draft: '', files: [] }
  try {
    const raw = localStorage.getItem(key)
    if (raw) return { ...blank, ...(JSON.parse(raw) as MockSession) }
    const sample = sampleChat(agent.id, paneKey)
    const demo = demoSpace && (sample ? sample.slice(1) : paneKey === 'main' && mockConversations[index])
    if (demo) {
      return {
        ...blank,
        messages: [
          { id: 'intro-user', from: 'user', text: demo[0] },
          { id: 'intro-agent', from: 'agent', text: demo[1], plan: !sample && index === 0 },
        ],
      }
    }
  } catch {
    /* Storage may be unavailable. */
  }
  return blank
}

export function mockChatReply(message: MockMessage, index: number, planDocs?: Doc[]) {
  if (message.skillResult) return message.skillResult
  const text = message.text.toLowerCase()
  if (message.files?.length)
    return `I’ve noted ${message.files.join(', ')} for this conversation. Attachments in this mockup are tracked by name only, so paste any excerpt you’d like me to work with.`
  if (/status|progress|update/.test(text)) {
    return planDocs ? launchUpdate(planDocs) : 'Which deliverable would you like an update on?'
  }
  if (/brief|file|doc/.test(text))
    return 'The Atlas launch brief is the source of truth for audience, messaging, and scope. Tell me which section you’d like to refine.'
  if (/thank|nice|great/.test(text))
    return 'Of course. I’ll keep the next handoff focused on what the team needs to move forward.'
  return (
    [
      'I’d make this part of the Atlas launch review. Let’s agree on the outcome first, then assign one owner and a clear sign-off for it.',
      'I’ll treat this as a build requirement. I’d confirm the expected behavior first, then check it on both desktop and mobile before handoff.',
      'I’d test this against the launch story: does it make the value of Atlas clearer to the audience? If it does, let’s bring it into the brief.',
      'I’ll take this into the next design pass. I’d compare it with the current direction and keep whichever makes the main action clearer.',
    ][index] ?? 'I can help turn that into a concrete next step. What should the result look like?'
  )
}