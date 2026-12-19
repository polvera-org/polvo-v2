import type { Agent } from '../../shared/model'
import type { Selection } from '../credentials/Models'
import type { MockSession } from './mockChatDemo'

export type MockChatComposeProps = {
  agent: Agent
  model: Agent | Selection
  baseline: string
  disconnected: boolean
  handoff: boolean
  thinking: boolean
  draft: string
  files: string[]
  setSession: React.Dispatch<React.SetStateAction<MockSession>>
  upload: React.RefObject<HTMLInputElement | null>
  input: React.RefObject<HTMLTextAreaElement | null>
  send: (event?: React.FormEvent) => void
  composeKey: (event: React.KeyboardEvent<HTMLTextAreaElement>) => void
}

export type MockChatComposeFormProps = MockChatComposeProps