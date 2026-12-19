import { ArrowUpIcon, PaperclipIcon } from '@phosphor-icons/react'
import { ModelPicker } from '../credentials/Models'
import type { MockChatComposeFormProps } from './MockChatCompose.types'

type ToolbarProps = Pick<
  MockChatComposeFormProps,
  'model' | 'baseline' | 'disconnected' | 'thinking' | 'draft' | 'files' | 'setSession' | 'upload'
>

export function MockChatComposeToolbar({
  model,
  baseline,
  disconnected,
  thinking,
  draft,
  files,
  setSession,
  upload,
}: ToolbarProps) {
  return (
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
      <div className="pv-content-model">
        <ModelPicker
          scope="chat"
          value={model}
          change={(override, switched) =>
            setSession((current) => ({
              ...current,
              override,
              baseline,
              pending: switched || current.pending,
            }))
          }
        />
      </div>
      <button
        type="submit"
        className="pv-content-send"
        disabled={!!disconnected || thinking || (!draft.trim() && !files.length)}
        title="Send message"
        aria-label="Send message"
      >
        <ArrowUpIcon size={17} weight="bold" />
      </button>
    </div>
  )
}