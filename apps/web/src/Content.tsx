import { useContext, useEffect, useRef, useState } from 'react'
import type { FormEvent, KeyboardEvent, ReactNode } from 'react'
import {
  ArrowUpIcon,
  CaretDownIcon,
  CircleNotchIcon,
  CodeIcon,
  EyeIcon,
  FileTextIcon,
  PaperclipIcon,
  PencilSimpleIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Avatar } from './Avatar'
import { SpacePrefix, type Agent, type Doc, type Item } from './model'
import { sampleChat, sessionKey, type Chat } from './chats'
import './content.css'
import { PlanAttachment, MarkdownDocument } from './PlanDocument'
import { planPath, launchUpdate } from './flow'

type ContentProps = {
  record: (chat: Chat, createOnly?: boolean) => void
  item: Item
  paneKey: string
  header: (tools?: ReactNode) => ReactNode
  agents: Agent[]
  docs: Doc[]
  save: (path: string, text: string) => void
  open: (item: Item, split?: boolean, keep?: boolean) => void
  previewPlan: (path: string) => void
}
type Message = { id: string; from: 'user' | 'agent'; text: string; files?: string[]; plan?: boolean }
type Session = { messages: Message[]; draft: string; files: string[]; model: string }

const conversations = [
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

function readSession(
  key: string,
  agent: Agent,
  index: number,
  paneKey: string,
  demoSpace: boolean,
): Session {
  const blank: Session = { messages: [], draft: '', files: [], model: agent.model }
  try {
    const raw = localStorage.getItem(key)
    if (raw) return { ...blank, ...(JSON.parse(raw) as Session) }
    const sample = sampleChat(agent.id, paneKey)
    const demo = demoSpace && (sample ? sample.slice(1) : paneKey === 'main' && conversations[index])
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

function mockReply(message: Message, index: number, planDocs?: Doc[]) {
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

export function Content(props: ContentProps) {
  const { item, paneKey, agents, docs, save, open, header } = props
  const thread = item.thread ?? 'main'
  const key = sessionKey(useContext(SpacePrefix), item.id, item.kind === 'chat' ? thread : paneKey)
  if (item.kind === 'file') {
    const doc = docs.find(({ path }) => path === item.id)
    return doc ? (
      <FileView
        key={key}
        doc={doc}
        save={save}
        header={header}
        agents={agents}
        open={open}
        docs={docs}
      />
    ) : (
      <section className="pv-content">
        {header()}
        <div className="pv-content-empty">
          <FileTextIcon size={24} />
          <strong>File not found</strong>
          <span>{item.id}</span>
        </div>
      </section>
    )
  }
  const agent = agents.find(({ id }) => id === item.id)
  return agent ? (
    <ChatView
      key={key}
      storageKey={key}
      header={header}
      paneKey={thread}
      record={props.record}
      agent={agent}
      agents={agents}
      docs={docs}
      previewPlan={props.previewPlan}
    />
  ) : (
    <section className="pv-content">
      {header()}
      <div className="pv-content-empty">Agent not found.</div>
    </section>
  )
}

function ChatView({
  storageKey,
  paneKey,
  record,
  agent,
  agents,
  docs,
  previewPlan,
  header,
}: Pick<ContentProps, 'paneKey' | 'agents' | 'docs' | 'previewPlan' | 'header' | 'record'> & {
  storageKey: string
  agent: Agent
}) {
  const agentIndex = agents.findIndex(({ id }) => id === agent.id)
  const demoSpace = !useContext(SpacePrefix)
  const [session, setSession] = useState(() =>
    readSession(storageKey, agent, agentIndex, paneKey, demoSpace),
  )
  useEffect(() => {
    if (paneKey.startsWith('new-'))
      record({ agent: agent.id, thread: paneKey, title: 'New chat', updated: Date.now() }, true)
  }, [record, paneKey, agent.id])
  const scroll = useRef<HTMLDivElement>(null)
  const upload = useRef<HTMLInputElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const previousMessages = useRef(session.messages)
  const { messages, draft, files, model } = session
  const last = messages.at(-1)
  const thinking = last?.from === 'user'
  const plan = docs.find((d) => d.path === planPath)

  useEffect(() => {
    try {
      localStorage.setItem(storageKey, JSON.stringify(session))
    } catch {
      /* Keep this session usable without storage. */
    }
  }, [session, storageKey])

  useEffect(() => {
    if (last?.from !== 'user') return
    const timer = window.setTimeout(() => {
      setSession((current) => {
        if (current.messages.at(-1)?.id !== last.id) return current
        const planDocs = current.messages.some((message) => message.plan) ? docs : undefined
        const reply: Message = {
          id: `${last.id}-reply`,
          from: 'agent',
          text: mockReply(last, agentIndex, planDocs),
        }
        return { ...current, messages: [...current.messages, reply] }
      })
    }, 850)
    return () => window.clearTimeout(timer)
  }, [agentIndex, last, docs])

  useEffect(() => {
    if (previousMessages.current !== messages && scroll.current)
      scroll.current.scrollTop = scroll.current.scrollHeight
    previousMessages.current = messages
  }, [messages])

  function send(event?: FormEvent) {
    event?.preventDefault()
    if (thinking || (!draft.trim() && !files.length)) return
    const message: Message = { id: `message-${Date.now()}`, from: 'user', text: draft.trim(), files }
    const first = messages.find((m) => m.from === 'user') ?? message
    record({
      agent: agent.id,
      thread: paneKey,
      title:
        sampleChat(agent.id, paneKey)?.[0] ||
        first.text.slice(0, 70) ||
        first.files?.[0] ||
        'Conversation',
      updated: Date.now(),
    })
    setSession((current) => ({
      ...current,
      messages: [...current.messages, message],
      draft: '',
      files: [],
    }))
    input.current?.focus()
  }

  function composeKey(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      send()
    }
  }

  return (
    <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
      {header()}
      <div className="pv-content-scroll" ref={scroll}>
        {!messages.length ? (
          <div className="pv-content-empty">
            <Avatar agent={agent} size={48} />
            <strong>Start a conversation with {agent.name}</strong>
            <span>Ask a question or share what you’re working on.</span>
          </div>
        ) : (
          <div className="pv-content-transcript" role="log" aria-label="Conversation">
            <div className="pv-content-date">Today</div>
            {messages.map((message) =>
              message.from === 'user' ? (
                <div className="pv-content-user" key={message.id}>
                  <div className="pv-content-user-label">You</div>
                  <div className="pv-content-bubble">
                    {message.text && <p>{message.text}</p>}
                    {message.files?.map((file) => (
                      <span className="pv-content-user-file" key={file}>
                        <FileTextIcon size={14} /> {file}
                      </span>
                    ))}
                  </div>
                </div>
              ) : (
                <div className="pv-content-agent-message" key={message.id}>
                  <Avatar agent={agent} size={28} />
                  <div className="pv-content-agent-copy">
                    <div className="pv-content-byline">{agent.name}</div>
                    <p>
                      {message.plan && message.id === 'intro-agent' ? conversations[0][1] : message.text}
                    </p>
                    {message.plan && plan && <PlanAttachment doc={plan} preview={previewPlan} />}
                  </div>
                </div>
              ),
            )}
            {thinking && (
              <div className="pv-content-thinking">
                <Avatar agent={agent} size={22} />
                <CircleNotchIcon size={14} /> {agent.name} is thinking…
              </div>
            )}
          </div>
        )}
      </div>
      <div className="pv-content-compose-area">
        <form className="pv-content-compose" onSubmit={send}>
          {files.length > 0 && (
            <div className="pv-content-file-chips">
              {files.map((file) => (
                <span key={file}>
                  <FileTextIcon size={14} />
                  {file}
                  <button
                    type="button"
                    aria-label={`Remove ${file}`}
                    onClick={() =>
                      setSession((current) => ({
                        ...current,
                        files: current.files.filter((name) => name !== file),
                      }))
                    }
                  >
                    <XIcon size={12} />
                  </button>
                </span>
              ))}
            </div>
          )}
          <textarea
            ref={input}
            rows={2}
            value={draft}
            onChange={(event) => setSession((current) => ({ ...current, draft: event.target.value }))}
            onKeyDown={composeKey}
            placeholder={`Message ${agent.name}…`}
            aria-label={`Message ${agent.name}`}
          />
          <div className="pv-content-compose-tools">
            <input
              type="file"
              hidden
              multiple
              ref={upload}
              onChange={(event) => {
                const names = Array.from(event.target.files ?? [], (file) => file.name)
                setSession((current) => ({
                  ...current,
                  files: [...new Set([...current.files, ...names])],
                }))
                event.target.value = ''
              }}
            />
            <button
              type="button"
              className="pv-content-icon"
              title="Attach files"
              aria-label="Attach files"
              onClick={() => upload.current?.click()}
            >
              <PaperclipIcon size={17} />
            </button>
            <label className="pv-content-model">
              <select
                aria-label="Model"
                value={model}
                onChange={(event) =>
                  setSession((current) => ({ ...current, model: event.target.value }))
                }
              >
                {[...new Set([agent.model, 'Claude Sonnet 4.6', 'GPT-5.4', 'Gemini 3 Pro', model])]
                  .filter(Boolean)
                  .map((name) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
              </select>
              <CaretDownIcon size={10} />
            </label>
            <button
              type="submit"
              className="pv-content-send"
              disabled={thinking || (!draft.trim() && !files.length)}
              title="Send message"
              aria-label="Send message"
            >
              <ArrowUpIcon size={17} weight="bold" />
            </button>
          </div>
        </form>
        <div className="pv-content-compose-caption">
          Enter to send <span>·</span> Shift + Enter for a new line
        </div>
      </div>
    </section>
  )
}

function FileView({
  doc,
  save,
  header,
  agents,
  docs,
  open,
}: Pick<ContentProps, 'agents' | 'docs' | 'open' | 'save' | 'header'> & { doc: Doc }) {
  const draftKey = `${useContext(SpacePrefix)}polvo:file-draft:${doc.path}`
  const [working, setWorking] = useState<string | null>(() => sessionStorage.getItem(draftKey))
  const [mode, setMode] = useState<'preview' | 'raw'>('preview')
  const [editing, setEditing] = useState(working !== null || !doc.text)
  const text = working ?? doc.text
  const dirty = text !== doc.text
  const name = doc.path.split('/').at(-1)
  function saveFile() {
    if (!dirty) return
    save(doc.path, text)
    sessionStorage.removeItem(draftKey)
    setWorking(null)
    setEditing(false)
  }
  return (
    <section
      className="pv-content"
      aria-label={name}
      onKeyDown={(event) => {
        if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
          event.preventDefault()
          saveFile()
        }
      }}
    >
      {header(
        <>
          {dirty && (
            <i className="pv-content-dirty" title="Unsaved changes">
              •
            </i>
          )}
          {!editing ? (
            <>
              <div className="pv-content-mode" role="group" aria-label="File view">
                <button
                  type="button"
                  title="Preview"
                  aria-label="Preview"
                  aria-pressed={mode === 'preview'}
                  onClick={() => setMode('preview')}
                >
                  <EyeIcon size={14} />
                  <span>Preview</span>
                </button>
                <button
                  type="button"
                  title="Raw"
                  aria-label="Raw"
                  aria-pressed={mode === 'raw'}
                  onClick={() => setMode('raw')}
                >
                  <CodeIcon size={14} />
                  <span>Raw</span>
                </button>
              </div>
              <button
                type="button"
                className="pv-content-edit"
                title="Edit"
                aria-label="Edit"
                onClick={() => setEditing(true)}
              >
                <PencilSimpleIcon size={14} />
                <span>Edit</span>
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="pv-content-cancel"
                onClick={() => {
                  sessionStorage.removeItem(draftKey)
                  setWorking(null)
                  setEditing(false)
                }}
              >
                Cancel
              </button>
              <button type="button" className="pv-content-save" disabled={!dirty} onClick={saveFile}>
                Save
              </button>
            </>
          )}
        </>,
      )}
      {editing ? (
        <div className="pv-content-editor">
          <textarea
            aria-label={`Edit ${name}`}
            spellCheck={false}
            value={text}
            onChange={(event) => {
              sessionStorage.setItem(draftKey, event.target.value)
              setWorking(event.target.value)
            }}
          />
        </div>
      ) : (
        <div className="pv-content-scroll">
          <article className="pv-content-markdown">
            {!text.trim() ? (
              <p className="pv-content-md-empty">This file is empty. Choose Edit to start writing.</p>
            ) : mode === 'preview' && /\.(?:md|markdown|plan)$/i.test(doc.path) ? (
              <MarkdownDocument doc={doc} agents={agents} docs={docs} open={open} />
            ) : (
              <pre>
                <code>{text}</code>
              </pre>
            )}
          </article>
        </div>
      )}
    </section>
  )
}
