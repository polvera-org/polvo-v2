import { useRef, useState } from 'react'
import { UploadSimpleIcon } from '@phosphor-icons/react'
import { importSkillFiles } from './skillsImportFiles'
import { SkillsImportSheet } from './SkillsImportSheet'
import type { Skill } from './skill'
import { RailButton } from '../workspace/sidebarShared'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'

/** Imports a SKILL.md or a skill folder, and hands the skill over to be reviewed and saved. */
export function SkillImportButton({
  compact = false,
  imported,
  failed,
}: {
  /** Only the icon, for a header. */
  compact?: boolean
  imported: (skill: Skill) => void
  failed: (message: string) => void
}) {
  const input = useRef<HTMLInputElement>(null),
    folder = useRef<HTMLInputElement>(null)
  const [importing, showImport] = useState(false)
  async function onImport(selected: File[]) {
    try {
      const skill = await importSkillFiles(selected)
      failed('')
      imported(skill)
    } catch {
      failed('Choose a valid SKILL.md or a folder containing it. Limit: 100 text files and 500 KB total.')
    }
    showImport(false)
  }
  const picked = (e: React.ChangeEvent<HTMLInputElement>) => {
    void onImport(Array.from(e.target.files ?? []))
    e.target.value = ''
  }
  return (
    <>
      <Input type="file" ref={input} accept=".md" hidden onChange={picked} />
      <Input type="file" hidden ref={folder} {...{ webkitdirectory: '' }} onChange={picked} />
      {compact ? (
        <RailButton title="Import skill" click={() => showImport(true)}>
          <UploadSimpleIcon />
        </RailButton>
      ) : (
        <Button variant="quiet" onClick={() => showImport(true)}>
          <UploadSimpleIcon />
          Import
        </Button>
      )}
      <SkillsImportSheet
        open={importing}
        close={() => showImport(false)}
        onPickFile={() => input.current?.click()}
        onPickFolder={() => folder.current?.click()}
      />
    </>
  )
}
