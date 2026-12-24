import type { ExtensionInfo } from '../../api'

/** The state of an extension in this space, in a word or two. */
export function ExtensionState({ extension, unsaved = false }: { extension: ExtensionInfo; unsaved?: boolean }) {
  const connected = extension.state === 'connected'
  if (unsaved) return <span className="connection-off extension-state">Not saved</span>
  if (extension.error)
    return <span className="extension-state extension-stuck">{connected ? 'Needs attention' : 'Cannot be read'}</span>
  return (
    <span className={(connected ? 'connection-ok' : 'connection-off') + ' extension-state'}>
      {connected ? 'Connected' : 'Not connected'}
    </span>
  )
}
