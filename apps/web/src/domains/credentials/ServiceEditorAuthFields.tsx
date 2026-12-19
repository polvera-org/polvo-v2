import { SearchSelect } from '../../shared/SearchSelect'
import { MockSecret } from './credentialsMockSecret'
import type { Service } from './Credentials'

export function ServiceEditorAuthFields({
  draft,
  patch,
  needsSecret,
  onReplace,
}: {
  draft: Service
  patch: (p: Partial<Service>) => void
  needsSecret: boolean
  onReplace: () => void
}) {
  return (
    <>
      <div className="pref-stack">
        <strong>Authentication</strong>
        <SearchSelect
          label="Authentication"
          value={draft.auth}
          options={(['Bearer token', 'API key header', 'Basic authentication'] as const).map((value) => ({
            value,
            label: value,
          }))}
          change={(auth) => patch({ auth })}
        />
      </div>
      {draft.auth === 'API key header' && (
        <label>
          Header name
          <input required pattern="[A-Za-z0-9\-]+" value={draft.header} onChange={(e) => patch({ header: e.target.value })} />
        </label>
      )}
      {draft.auth === 'Basic authentication' && (
        <label>
          Username
          <input required value={draft.username} onChange={(e) => patch({ username: e.target.value })} />
        </label>
      )}
      {needsSecret ? (
        <MockSecret label={draft.auth === 'Basic authentication' ? 'Password' : 'Secret'} />
      ) : (
        <button className="quiet" type="button" onClick={onReplace}>
          Replace secret
        </button>
      )}
    </>
  )
}