import { CodeIcon, EyeIcon, MarkdownLogoIcon, PencilSimpleIcon, TextAaIcon, type Icon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'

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
            <div className="pv-content-mode" role="group" aria-label="File view">
              <Mode name="Preview" Icon={EyeIcon} on={mode === 'preview'} choose={() => setMode('preview')} />
              <Mode name="Raw" Icon={CodeIcon} on={mode === 'raw'} choose={() => setMode('raw')} />
            </div>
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
            <div className="pv-content-mode" role="group" aria-label="Editor">
              <Mode name="Visual" Icon={TextAaIcon} on={visual} choose={() => setAsMarkdown(false)} />
              <Mode name="Markdown" Icon={MarkdownLogoIcon} on={!visual} choose={() => setAsMarkdown(true)} />
            </div>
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

function Mode({ name, Icon, on, choose }: { name: string; Icon: Icon; on: boolean; choose: () => void }) {
  return (
    <Button title={name} aria-label={name} aria-pressed={on} onClick={choose}>
      <Icon size={14} />
      <span>{name}</span>
    </Button>
  )
}
