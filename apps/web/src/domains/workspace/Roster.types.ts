import type { Chat, Agent, Item, Open } from '../../shared/model'

export type RosterProps = {
  agents: Agent[]
  chats: Chat[]
  focus: Item | null
  open: Open
  add: () => void
  close: () => void
  fresh: (id: string) => void
  edit: (id: string) => void
}