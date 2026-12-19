import { CredentialsPanel } from '../credentials/CredentialsPanel'
import type { SettingsProps } from './Settings'
import type { Service } from '../credentials/Credentials'

export function SettingsCredentialsSection({
  props,
  liveAuthed,
  liveSpaceId,
}: {
  props: SettingsProps
  saveService: (service: Service, ids?: string[]) => void
  assign: (kind: 'skills' | 'credentials', id: string, ids: string[]) => void
  liveAuthed: boolean
  liveSpaceId: string | null
}) {
  if (liveAuthed && liveSpaceId) {
    return <CredentialsPanel spaceId={liveSpaceId} agents={props.agents} />
  }
  return <p>Connect to the Polvo server to manage credentials.</p>
}
