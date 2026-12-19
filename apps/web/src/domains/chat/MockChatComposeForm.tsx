import { MockChatComposeWarnings } from './MockChatComposeWarnings'
import { MockChatComposeChips } from './MockChatComposeChips'
import { MockChatComposeToolbar } from './MockChatComposeToolbar'
import type { MockChatComposeFormProps } from './MockChatCompose.types'

export function MockChatComposeForm(props: MockChatComposeFormProps) {
  const { agent, disconnected, handoff, send, files, setSession, input, draft, composeKey, ...toolbar } = props
  return (
    <div className="pv-content-compose-area">
      <MockChatComposeWarnings disconnected={disconnected} handoff={handoff} />
      <form className="pv-content-compose" onSubmit={send}>
        <MockChatComposeChips files={files} setSession={setSession} />
        <textarea
          ref={input}
          rows={2}
          value={draft}
          onChange={(event) => setSession((current) => ({ ...current, draft: event.target.value }))}
          onKeyDown={composeKey}
          placeholder={`Message ${agent.name}…`}
          aria-label={`Message ${agent.name}`}
        />
        <MockChatComposeToolbar {...toolbar} disconnected={disconnected} draft={draft} files={files} setSession={setSession} />
      </form>
      <div className="pv-content-compose-caption">
        Enter to send <span>·</span> Shift + Enter for a new line
      </div>
    </div>
  )
}