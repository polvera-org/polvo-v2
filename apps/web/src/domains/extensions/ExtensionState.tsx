import type { ExtensionInfo } from '../../api'
import { begun } from './setup/steps'

/**
 * The state of an extension in this space, in a word or two. `stuck`: an event of it cannot start its workflow.
 * The page of the extension says that itself.
 */
export function ExtensionState({
  extension,
  unsaved = false,
  stuck = false,
}: {
  extension: ExtensionInfo
  unsaved?: boolean
  stuck?: boolean
}) {
  const connected = extension.state === 'connected'
  if (unsaved) return <span className="connection-off extension-state">Not saved</span>
  if (extension.error || stuck)
    return <span className="extension-state extension-stuck">{connected ? 'Needs attention' : 'Cannot be read'}</span>
  // The address that a setup starts with is nothing that the owner did.
  if (extension.state === 'in_setup' && begun(extension))
    return <span className="extension-state extension-stuck">Setup not finished</span>
  return (
    <span className={(connected ? 'connection-ok' : 'connection-off') + ' extension-state'}>
      {connected ? 'Connected' : 'Not connected'}
    </span>
  )
}
