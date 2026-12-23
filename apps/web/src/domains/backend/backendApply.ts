import {
  getSpaceDetail,
  mapUnknownError,
  PolvoApiError,
  type MappedApiError,
  type SpaceDetailResponse,
  type SpaceInfo,
} from '../../api'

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
