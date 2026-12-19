import { useContext, useState } from 'react'
import type { ReactNode } from 'react'
import { CodeIcon, EyeIcon, PencilSimpleIcon } from '@phosphor-icons/react'
import { SpacePrefix, type Agent, type Doc } from '../../shared/model'
import { planPath, previousPlanPath } from '../plans/flow'
import { MarkdownDocument } from '../plans/PlanDocument'
import { LiveBackendContext } from './LiveChatPane'
import { WikiBacklinksPanel } from '../wiki/LiveWorkspacePanels'
import type { ContentProps } from './Content'

import type { FileViewProps } from "./FileView.types"
import { FileViewForm } from "./FileViewForm"

export function FileView(props: FileViewProps) {
  return <FileViewForm {...props} />
}
