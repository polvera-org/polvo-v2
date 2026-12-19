import { Credentials } from '../credentials/Credentials'
import { LiveCredentialsPanel } from '../credentials/LiveCredentialsPanel'
import type { SettingsProps } from './Settings'
import type { Service } from '../credentials/Credentials'

export function SettingsCredentialsSection({
  props,
  saveService,
  assign,
  liveAuthed,
  liveSpaceId,
}: {
  props: SettingsProps
  saveService: (service: Service, ids?: string[]) => void
  assign: (kind: 'skills' | 'credentials', id: string, ids: string[]) => void
  liveAuthed: boolean
  liveSpaceId: string | null
}) {
  const { agents, services, current, setAccounts, setServices } = props
  return (
    <>
      {liveAuthed && liveSpaceId && <LiveCredentialsPanel spaceId={liveSpaceId} />}
      <Credentials
        {...{ agents, services, current, saveService, setAccounts }}
        removeService={(s) => {
          setServices(services.filter((v) => v.id !== s.id))
          assign('credentials', s.id, [])
        }}
      />
    </>
  )
}