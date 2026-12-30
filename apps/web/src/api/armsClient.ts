import { requestJson } from './client'
import type { ArmCodeResponse, ArmsResponse, Workbench, WorkbenchesResponse } from './armsTypes'

// The arms belong to the hub, so these routes name no space.
export const listArms = () => requestJson<ArmsResponse>('/api/v1/arms')
export const makeArmCode = () => requestJson<ArmCodeResponse>('/api/v1/arms/codes', { method: 'POST' })
export const removeArm = (id: string) =>
  requestJson<null>(`/api/v1/arms/${encodeURIComponent(id)}`, { method: 'DELETE' })

const workbenches = (arm: string) => `/api/v1/arms/${encodeURIComponent(arm)}/workbenches`
export const listWorkbenches = (arm: string) => requestJson<WorkbenchesResponse>(workbenches(arm))
export const removeWorkbench = (arm: string, { space_id, name, id }: Workbench) =>
  requestJson<null>(`${workbenches(arm)}/${[space_id, name, id].map(encodeURIComponent).join('/')}`, {
    method: 'DELETE',
  })
