import {
  getSpaceDetail,
  mapUnknownError,
  PolvoApiError,
  type MappedApiError,
  type SpaceDetailResponse,
  type SpaceInfo,
} from '../../api'
import { writeSelectedSpaceId } from './liveBackendStorage'

export function pickSpace(spaces: SpaceInfo[], preferred: string | null): SpaceInfo | null {
  if (preferred) {
    const match = spaces.find((s) => s.id === preferred)
    if (match) return match
  }
  return spaces[0] ?? null
}

export function spaceFromDetail(detail: SpaceDetailResponse): SpaceInfo {
  return {
    id: detail.id,
    name: detail.name,
    agents: detail.agents.map((a) => ({ id: a.id, space_id: a.space_id, name: a.name })),
    threads: detail.threads,
  }
}

export async function loadDetail(spaceId: string): Promise<{
  detail: SpaceDetailResponse | null
  gitSpace: boolean
  detailError: MappedApiError | null
}> {
  try {
    const detail = await getSpaceDetail(spaceId)
    return { detail, gitSpace: true, detailError: null }
  } catch (err) {
    const mapped = mapUnknownError(err)
    const notGit =
      mapped.code === 'not_git_space' ||
      (err instanceof PolvoApiError && err.mapped.status === 400 && /git space/i.test(mapped.message))
    return { detail: null, gitSpace: false, detailError: notGit ? null : mapped }
  }
}

export async function applyListedSpaces(
  listed: SpaceInfo[],
  preferred: string | null,
  set: {
    spaces: (v: SpaceInfo[]) => void
    space: (v: SpaceInfo | null) => void
    thread: (v: SpaceInfo['threads'][0] | null) => void
    selectedId: (v: string | null) => void
    detail: (v: SpaceDetailResponse | null) => void
    gitSpace: (v: boolean) => void
    detailError: (v: MappedApiError | null) => void
  },
) {
  const next = pickSpace(listed, preferred)
  set.spaces(listed)
  set.space(next)
  set.thread(next?.threads[0] ?? null)
  if (!next) {
    writeSelectedSpaceId(null)
    set.selectedId(null)
    set.detail(null)
    set.gitSpace(false)
    set.detailError(null)
    return
  }
  writeSelectedSpaceId(next.id)
  set.selectedId(next.id)
  const loaded = await loadDetail(next.id)
  set.detail(loaded.detail)
  set.gitSpace(loaded.gitSpace)
  set.detailError(loaded.detailError)
  if (!loaded.detail) return
  set.space(spaceFromDetail(loaded.detail))
  set.thread(loaded.detail.threads[0] ?? next.threads[0] ?? null)
}
