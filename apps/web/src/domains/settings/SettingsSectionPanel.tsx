import type { SettingsProps, Section } from './Settings'
import { SettingsSpaceSection } from './SettingsSpaceSection'
import { SettingsAgentsSection } from './SettingsAgentsSection'
import { SettingsSkillsSection } from './SettingsSkillsSection'
import { SettingsCredentialsSection } from './SettingsCredentialsSection'
import { SettingsAppearanceSection } from './SettingsAppearanceSection'
import type { Skill } from '../skills/Skills'
import type { Service } from '../credentials/Credentials'

export function SettingsSectionPanel({
  section,
  props,
  name,
  setName,
  agent,
  skills,
  saveSkill,
  saveService,
  assign,
  liveAuthed,
  liveSpaceId,
  defaultModel,
}: {
  section: Section
  props: SettingsProps
  name: string
  setName: (n: string) => void
  agent: SettingsProps['agents'][number]
  skills: Skill[]
  saveSkill: (skill: Skill, ids?: string[]) => void
  saveService: (service: Service, ids?: string[]) => void
  assign: (kind: 'skills' | 'credentials', id: string, ids: string[]) => void
  liveAuthed: boolean
  liveSpaceId: string | null
  defaultModel: import('../credentials/Models').Selection
}) {
  switch (section) {
    case 'Space':
      return (
        <SettingsSpaceSection
          props={props}
          name={name}
          setName={setName}
          liveAuthed={liveAuthed}
          liveSpaceId={liveSpaceId}
          defaultModel={defaultModel}
        />
      )
    case 'Agents':
      return <SettingsAgentsSection props={props} agent={agent} skills={skills} saveSkill={saveSkill} saveService={saveService} />
    case 'Skills':
      return <SettingsSkillsSection props={props} skills={skills} saveSkill={saveSkill} />
    case 'Credentials':
      return (
        <SettingsCredentialsSection
          props={props}
          saveService={saveService}
          assign={assign}
          liveAuthed={liveAuthed}
          liveSpaceId={liveSpaceId}
        />
      )
    case 'Appearance':
      return <SettingsAppearanceSection theme={props.theme} changeTheme={props.changeTheme} />
  }
}