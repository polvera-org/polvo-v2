import type { Service } from './Credentials'

export function ServiceEditorRemove({
  initial,
  remove,
  deleting,
  del,
  close,
}: {
  initial: Service
  remove: (s: Service) => void
  deleting: boolean
  del: (v: boolean) => void
  close: () => void
}) {
  return (
    <button
      className="danger"
      type="button"
      onClick={() => {
        if (!deleting) del(true)
        else {
          remove(initial)
          close()
        }
      }}
    >
      {deleting ? 'Confirm removal from all agents' : 'Remove credential'}
    </button>
  )
}