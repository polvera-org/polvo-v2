import { uiPathToApi, type ApiFileRef } from '../workspace/spaceFilePaths'

export function proposalFileApiRef(path: string, agentId: string): ApiFileRef | null {
  const trimmed = path.replace(/^\/+/, '').replace(/\\/g, '/')
  const direct = uiPathToApi(trimmed)
  if (direct) return direct
  if (!trimmed || trimmed.split('/').some((part) => !part || part === '.' || part === '..')) {
    return null
  }
  return uiPathToApi(`agents/${agentId}/${trimmed}`)
}
