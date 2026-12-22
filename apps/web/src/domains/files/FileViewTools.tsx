import { CodeIcon, EyeIcon, MarkdownLogoIcon, PencilSimpleIcon, TextAaIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { Segments } from '../../ui/Segments'

export function FileViewTools({
  canPreview,
  canEdit,
  dirty,
  canSave,
  editing,
  canVisual,
  visual,
  setAsMarkdown,
  mode,
  setMode,
  startEditing,
  cancelEdit,
  saveFile,
}: {
  canPreview: boolean
  canEdit: boolean
  dirty: boolean
  canSave: boolean
  editing: boolean
  canVisual: boolean
  visual: boolean
  setAsMarkdown: (v: boolean) => void
  mode: 'preview' | 'raw'
  setMode: (m: 'preview' | 'raw') => void
  startEditing: () => void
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
            <Segments
              label="File view"
              options={[
                { value: 'preview', name: 'Preview', icon: <EyeIcon size={14} /> },
                { value: 'raw', name: 'Raw', icon: <CodeIcon size={14} /> },
              ]}
              value={mode}
              choose={setMode}
            />
          )}
          {canEdit && (
            <Button className="pv-content-edit" title="Edit" aria-label="Edit" onClick={startEditing}>
              <PencilSimpleIcon size={14} />
              <span>Edit</span>
            </Button>
          )}
        </>
      ) : (
        <>
          {canVisual && (
            <Segments
              label="Editor"
              options={[
                { value: 'visual', name: 'Visual', icon: <TextAaIcon size={14} /> },
                { value: 'markdown', name: 'Markdown', icon: <MarkdownLogoIcon size={14} /> },
              ]}
              value={visual ? 'visual' : 'markdown'}
              choose={(editor) => setAsMarkdown(editor === 'markdown')}
            />
          )}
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
