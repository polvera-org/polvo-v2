import { useContext, useEffect, useState } from 'react'
import {
  ArrowUpRightIcon,
  LightningIcon,
  CoinsIcon,
  CircleNotchIcon,
  ClockIcon,
} from '@phosphor-icons/react'
import type { Agent, Item } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { getSpaceUsage, type SpaceUsageSummaryResponse } from '../../api'
import './overview.css'

import type { OverviewProps } from './Overview.types'
import { OverviewBody } from './OverviewBody'

export function Overview(props: OverviewProps) {
  return <OverviewBody {...props} />
}
