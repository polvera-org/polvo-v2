import { requestJson, requestRemoval } from './client'
import type { ArmCodeResponse, ArmsResponse, Workbench, WorkbenchesResponse } from './armsTypes'

// The arms belong to the hub, so these routes name no space.
export const listArms = () => requestJson<ArmsResponse>('/api/v1/arms')
export const makeArmCode = () => requestJson<ArmCodeResponse>('/api/v1/arms/codes', { method: 'POST' })
export const removeArm = (id: string) => requestRemoval<null>(`/api/v1/arms/${encodeURIComponent(id)}`)

const workbenches = (arm: string) => `/api/v1/arms/${encodeURIComponent(arm)}/workbenches`
export const listWorkbenches = (arm: string) => requestJson<WorkbenchesResponse>(workbenches(arm))
export const removeWorkbench = (arm: string, { space_id, name, id }: Workbench) =>
  requestRemoval<null>(`${workbenches(arm)}/${[space_id, name, id].map(encodeURIComponent).join('/')}`)
