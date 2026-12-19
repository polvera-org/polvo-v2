import type { Doc, Item, Open } from '../../shared/model'

export type FilesSidebarProps = {
  docs: Doc[]
  open: Open
  focus: Item | null
  close: () => void
  create: () => void
}