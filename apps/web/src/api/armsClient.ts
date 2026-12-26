import { requestJson } from './client'
import type { ArmCodeResponse, ArmsResponse } from './types'

// The arms belong to the hub, so these routes name no space.
export const listArms = () => requestJson<ArmsResponse>('/api/v1/arms')
export const makeArmCode = () => requestJson<ArmCodeResponse>('/api/v1/arms/codes', { method: 'POST' })
export const removeArm = (id: string) =>
  requestJson<null>(`/api/v1/arms/${encodeURIComponent(id)}`, { method: 'DELETE' })
