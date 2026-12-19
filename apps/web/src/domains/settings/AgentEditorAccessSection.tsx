import { SearchSelect } from '../../shared/SearchSelect'
import type { Membership } from '../../shared/agentSpaces'

export function AgentEditorAccessSection({
  spaces,
  current,
  access,
  setAccess,
}: {
  spaces: Membership[]
  current: string
  access: string[]
  setAccess: (ids: string[]) => void
}) {
  return (
    <section className="pref-group">
      <h3>Space access</h3>
      <SearchSelect
        label="Space access"
        placeholder="Search spaces…"
        value={access}
        options={spaces.map((s) => ({
          value: s.id,
          label: s.name,
          disabled: s.main || (access.length === 1 && access.includes(s.id)),
          hint: [s.id === current ? 'Current' : '', s.main ? 'Main agent' : ''].filter(Boolean).join(' · '),
        }))}
        change={(id) => setAccess(access.includes(id) ? access.filter((x) => x !== id) : [...access, id])}
      />
      <p>
        Identity and personality are shared. Chats, models, skills and credentials stay separate in each space.
      </p>
      {!access.includes(current) && (
        <p className="pref-warning">
          Saving will remove this agent from the current space and close its chats here.
        </p>
      )}
    </section>
  )
}