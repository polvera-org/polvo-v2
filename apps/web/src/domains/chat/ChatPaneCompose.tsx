import { useContext, type FormEvent, type KeyboardEvent, type RefObject } from 'react'
import { ArrowUpIcon, StopIcon, XIcon } from '@phosphor-icons/react'
import type { MappedApiError } from '../../api'
import type { Agent } from '../../shared/model'
import { ChatModelPicker } from './ChatModelPicker'
import { ModelContext } from '../credentials/Models'
import { Button } from '../../ui/Button'
import { Textarea } from '../../ui/Input'

export function ChatPaneCompose({
  agent,
  spaceId,
  agentName,
  draft,
  setDraft,
  error,
  clearError,
  activeRunId,
  activeRunStatus,
  isBusy,
  isCancelling,
  cancel,
  onSubmit,
  onKeyDown,
  input,
}: {
  agent: Agent
  spaceId: string
  agentName: string
  draft: string
  setDraft: (v: string) => void
  error: MappedApiError | null
  clearError: () => void
  activeRunId: string | null | undefined
  activeRunStatus?: string
  isBusy: boolean
  isCancelling: boolean
  cancel: (id: string) => Promise<boolean>
  onSubmit: (event?: FormEvent) => void
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void
  input: RefObject<HTMLTextAreaElement | null>
}) {
  const { noModel, connect } = useContext(ModelContext)
  return (
    <div className="pv-content-compose-area">
      {error && (
        <div className="pv-error" role="alert">
          <div>
            <strong>{error.title}:</strong> {error.message}
            {error.repair && <div className="pv-error-repair">{error.repair}</div>}
          </div>
          <Button aria-label="Dismiss error" onClick={clearError}>
            <XIcon size={14} />
          </Button>
        </div>
      )}
      <form className="pv-content-compose" onSubmit={(e) => void onSubmit(e)}>
        <Textarea
          bare
          ref={input}
          rows={2}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={onKeyDown}
          placeholder={`Message ${agentName}…`}
          aria-label={`Message ${agentName}`}
        />
        <div className="pv-content-compose-tools">
          <ChatModelPicker agent={agent} spaceId={spaceId} />
          {activeRunId ? (
            <Button
              className="pv-stop"
              aria-label="Stop run"
              disabled={isCancelling || activeRunStatus === 'cancelling'}
              onClick={() => void cancel(activeRunId)}
            >
              <StopIcon size={14} weight="fill" />
              {isCancelling || activeRunStatus === 'cancelling' ? 'Stopping…' : 'Stop'}
            </Button>
          ) : (
            <Button
              type="submit"
              className="pv-content-send"
              disabled={isBusy || !draft.trim()}
              title="Send message"
              aria-label="Send message"
            >
              <ArrowUpIcon size={17} weight="bold" />
            </Button>
          )}
        </div>
      </form>
      <div className="pv-content-compose-caption">
        {noModel ? (
          <>
            Agents need a model to reply.{' '}
            <Button variant="link" onClick={connect}>
              Connect a model
            </Button>
          </>
        ) : (
          <>
            Enter to send <span>·</span> Shift + Enter for a new line
          </>
        )}
      </div>
    </div>
  )
}