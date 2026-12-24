import { useContext, useRef, type FormEvent, type KeyboardEvent, type ReactNode, type RefObject } from 'react'
import { ArrowUpIcon, CircleNotchIcon, PaperclipIcon, StopIcon, XIcon } from '@phosphor-icons/react'
import { pictureUrl, type MappedApiError } from '../../api'
import type { Agent } from '../../shared/model'
import { ChatModelPicker } from './ChatModelPicker'
import { FileChips, isPicture } from './FileChips'
import type { ComposerFile } from './useAttachments'
import { usePictureUrls } from './usePictureUrls'
import { ModelContext } from '../credentials/Models'
import { Button } from '../../ui/Button'
import { Input, Textarea } from '../../ui/Input'

const sendAllKey = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl +'
// A touch screen has no keys to name: Return adds a line there.
const touch = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches

export function ChatPaneCompose({
  agent,
  spaceId,
  threadId,
  agentName,
  draft,
  setDraft,
  files,
  addFiles,
  removeFiles,
  isSending,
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
  queueing,
  queued,
}: {
  agent: Agent
  spaceId: string
  threadId: string
  agentName: string
  draft: string
  setDraft: (v: string) => void
  files: ComposerFile[]
  addFiles: (files: Iterable<File>) => void
  removeFiles: (files: ComposerFile[]) => void
  isSending: boolean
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
  /** True while messages wait for the agent. */
  queueing?: boolean
  /** Messages waiting for the agent, shown above the composer. */
  queued?: ReactNode
}) {
  const { noModel, connect } = useContext(ModelContext)
  const picker = useRef<HTMLInputElement>(null)
  const hasMessage = Boolean(draft.trim() || files.length)
  const pictures = usePictureUrls(files)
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
      {queued}
      <form
        className="pv-content-compose"
        // On a phone an empty one is a single row until it is tapped.
        data-filled={hasMessage || undefined}
        // A press on a button leaves the focus where it is, so the buttons do not move from under the finger.
        onMouseDown={(event) => {
          if ((event.target as Element).closest('button')) event.preventDefault()
        }}
        onSubmit={(e) => void onSubmit(e)}
      >
        {files.length > 0 && (
          <FileChips
            files={files.map((file) => ({
              name: file.name,
              // A picture that a queued message had is in the chat's folder already.
              src:
                pictures.get(file) ??
                (!(file instanceof File) && isPicture(file.name)
                  ? pictureUrl(spaceId, threadId, file.name)
                  : undefined),
            }))}
            remove={isSending ? undefined : (index) => removeFiles([files[index]])}
          />
        )}
        <Textarea
          bare
          readOnly={isSending}
          ref={input}
          rows={2}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={onKeyDown}
          onPaste={(event) => {
            const pasted = event.clipboardData
            // Text copied from an app such as Word comes with a picture of it.
            if (!pasted.files.length || pasted.types.includes('text/plain')) return
            event.preventDefault()
            addFiles(pasted.files)
          }}
          placeholder={`Message ${agentName}…`}
          aria-label={`Message ${agentName}`}
        />
        <div className="pv-content-compose-tools">
          <Input
            hidden
            multiple
            ref={picker}
            type="file"
            aria-label="Files to attach"
            onChange={(event) => {
              addFiles(event.target.files ?? [])
              event.target.value = ''
              input.current?.focus()
            }}
          />
          <Button
            variant="tool"
            title="Attach files"
            aria-label="Attach files"
            onClick={() => picker.current?.click()}
          >
            <PaperclipIcon />
          </Button>
          <ChatModelPicker agent={agent} spaceId={spaceId} />
          {activeRunId && (
            <Button
              className="pv-stop"
              aria-label="Stop run"
              disabled={isCancelling || activeRunStatus === 'cancelling'}
              onClick={() => void cancel(activeRunId)}
            >
              <StopIcon size={14} weight="fill" />
              <span>{isCancelling || activeRunStatus === 'cancelling' ? 'Stopping…' : 'Stop'}</span>
            </Button>
          )}
          {(!activeRunId || hasMessage) && (
            <Button
              type="submit"
              className="pv-content-send"
              disabled={isSending || !hasMessage}
              title={isBusy ? 'Queue message' : 'Send message'}
              aria-label={isBusy ? 'Queue message' : 'Send message'}
              aria-busy={isSending}
            >
              {isSending ? <CircleNotchIcon size={17} /> : <ArrowUpIcon size={17} weight="bold" />}
            </Button>
          )}
        </div>
      </form>
      {queueing && !touch ? (
        <div className="pv-content-compose-caption">
          Enter to {isBusy ? 'queue' : 'send'} <span>·</span> {sendAllKey} Enter to send all now
        </div>
      ) : (
        noModel && (
          <div className="pv-content-compose-caption">
            Agents need a model to reply.{' '}
            <Button variant="link" onClick={connect}>
              Connect a model
            </Button>
          </div>
        )
      )}
    </div>
  )
}