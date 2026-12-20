import { CodeIcon, EyeIcon, PencilSimpleIcon } from '@phosphor-icons/react'

export function FileViewHeaderTools({
  dirty,
  editing,
  mode,
  setMode,
  setEditing,
  cancelEdit,
  saveFile,
}: {
  dirty: boolean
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
          <div className="pv-content-mode" role="group" aria-label="File view">
            <button type="button" title="Preview" aria-label="Preview" aria-pressed={mode === 'preview'} onClick={() => setMode('preview')}>
              <EyeIcon size={14} />
              <span>Preview</span>
            </button>
            <button type="button" title="Raw" aria-label="Raw" aria-pressed={mode === 'raw'} onClick={() => setMode('raw')}>
              <CodeIcon size={14} />
              <span>Raw</span>
            </button>
          </div>
          <button type="button" className="pv-content-edit" title="Edit" aria-label="Edit" onClick={() => setEditing(true)}>
            <PencilSimpleIcon size={14} />
            <span>Edit</span>
          </button>
        </>
      ) : (
        <>
          <button type="button" className="pv-content-cancel" onClick={cancelEdit}>
            Cancel
          </button>
          <button type="button" className="pv-content-save" disabled={!dirty} onClick={saveFile}>
            Save
          </button>
        </>
      )}
    </>
  )
}