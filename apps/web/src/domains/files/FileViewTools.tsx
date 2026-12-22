import { CodeIcon, EyeIcon, PencilSimpleIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'

export function FileViewTools({
  canPreview,
  canEdit,
  dirty,
  canSave,
  editing,
  mode,
  setMode,
  setEditing,
  cancelEdit,
  saveFile,
}: {
  canPreview: boolean
  canEdit: boolean
  dirty: boolean
  canSave: boolean
  editing: boolean
  mode: 'preview' | 'raw'
  setMode: (m: 'preview' | 'raw') => void
  setEditing: (v: boolean) => void
  cancelEdit: () => void
  saveFile: () => void
}) {
  return (
    <>
      {dirty && (
        <i className="pv-content-dirty" title="Unsaved changes">
          •
        </i>
      )}
      {!editing ? (
        <>
          {canPreview && (
            <div className="pv-content-mode" role="group" aria-label="File view">
              <Button
                title="Preview"
                aria-label="Preview"
                aria-pressed={mode === 'preview'}
                onClick={() => setMode('preview')}
              >
                <EyeIcon size={14} />
                <span>Preview</span>
              </Button>
              <Button title="Raw" aria-label="Raw" aria-pressed={mode === 'raw'} onClick={() => setMode('raw')}>
                <CodeIcon size={14} />
                <span>Raw</span>
              </Button>
            </div>
          )}
          {canEdit && (
            <Button className="pv-content-edit" title="Edit" aria-label="Edit" onClick={() => setEditing(true)}>
              <PencilSimpleIcon size={14} />
              <span>Edit</span>
            </Button>
          )}
        </>
      ) : (
        <>
          <Button className="pv-content-cancel" onClick={cancelEdit}>
            Cancel
          </Button>
          <Button className="pv-content-save" disabled={!canSave} onClick={saveFile}>
            Save
          </Button>
        </>
      )}
    </>
  )
}