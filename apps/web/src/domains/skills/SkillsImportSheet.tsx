import { Sheet } from '../../shared/Preferences'

export function SkillsImportSheet({
  open,
  close,
  onPickFile,
  onPickFolder,
}: {
  open: boolean
  close: () => void
  onPickFile: () => void
  onPickFolder: () => void
}) {
  if (!open) return null
  return (
    <Sheet title="Import skill" close={close}>
      <div className="pref-stack">
        <p>
          Choose a SKILL.md file or a skill folder. Only text under references, scripts and assets is included
          alongside SKILL.md. Review files before saving. Nothing is executed.
        </p>
        <button className="quiet" onClick={onPickFile}>
          Import SKILL.md
        </button>
        <button className="quiet" onClick={onPickFolder}>
          Import folder
        </button>
      </div>
    </Sheet>
  )
}