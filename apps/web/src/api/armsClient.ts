import { requestJson } from './client'
import type { Arm, ArmCodeResponse, ArmsResponse } from './types'

// The arms belong to the hub, so these routes name no space.
export const listArms = async (): Promise<Arm[]> => (await requestJson<ArmsResponse>('/api/v1/arms')).arms
export const makeArmCode = () => requestJson<ArmCodeResponse>('/api/v1/arms/codes', { method: 'POST' })
export const removeArm = (id: string) =>
  requestJson<null>(`/api/v1/arms/${encodeURIComponent(id)}`, { method: 'DELETE' })
