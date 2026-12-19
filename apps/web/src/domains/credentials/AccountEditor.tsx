import { AccountEditorForm } from './AccountEditorForm'
import type { AccountEditorProps } from './AccountEditor.types'

export function AccountEditor(props: AccountEditorProps) {
  return <AccountEditorForm {...props} />
}
export type { AccountEditorProps } from './AccountEditor.types'
