import type { Account, Provider } from './Models'
import type { Connections } from './Credentials'

export type AccountEditorProps = {
  initial?: Account
  login?: Provider
  current: string
  close: () => void
  setAccounts: Connections['setAccounts']
}