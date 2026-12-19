import { useCallback, useEffect, useState } from 'react'
import {
  listSpaces,
  mapUnknownError,
  probeBackend,
  type HealthResponse,
  type MappedApiError,
  type SpaceDetailResponse,
  type SpaceInfo,
  type ThreadInfo,
} from '../../api'
import { applyListedSpaces, loadDetail, spaceFromDetail } from './liveBackendApply'
import { readSelectedSpaceId, writeSelectedSpaceId } from './liveBackendStorage'
import type { BackendStatus } from './LiveBackendProvider'
import { useLivePairSubmit } from './useLivePairSubmit'

export function useLiveBackendState() {
  const [status, setStatus] = useState<BackendStatus>('checking')
  const [health, setHealth] = useState<HealthResponse | null>(null)
  const [spaces, setSpaces] = useState<SpaceInfo[]>([])
  const [space, setSpace] = useState<SpaceInfo | null>(null)
  const [thread, setThread] = useState<ThreadInfo | null>(null)
  const [detail, setDetail] = useState<SpaceDetailResponse | null>(null)
  const [gitSpace, setGitSpace] = useState(false)
  const [detailError, setDetailError] = useState<MappedApiError | null>(null)
  const [error, setError] = useState<MappedApiError | null>(null)
  const [isPairing, setIsPairing] = useState(false)
  const [selectedId, setSelectedId] = useState<string | null>(() => readSelectedSpaceId())

  const clearLive = useCallback((next: BackendStatus) => {
    setStatus(next)
    setHealth(null)
    setSpaces([])
    setSpace(null)
    setThread(null)
    setDetail(null)
    setGitSpace(false)
    setDetailError(null)
    setError(null)
  }, [])

  const refresh = useCallback(async () => {
    const probe = await probeBackend()
    if (probe.state === 'absent') return clearLive('absent')
    if (probe.state === 'unauthed') return clearLive('unauthed')
    setHealth(probe.health)
    try {
      const res = await listSpaces()
      await applyListedSpaces(res.spaces, readSelectedSpaceId(), {
        spaces: setSpaces,
        space: setSpace,
        thread: setThread,
        selectedId: setSelectedId,
        detail: setDetail,
        gitSpace: setGitSpace,
        detailError: setDetailError,
      })
      setError(null)
      setStatus('authed')
    } catch (err) {
      const mapped = mapUnknownError(err)
      setError(mapped)
      setStatus(mapped.code === 'unauthorized' ? 'unauthed' : 'authed')
    }
  }, [clearLive])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const selectSpace = useCallback(
    (id: string) => {
      writeSelectedSpaceId(id)
      setSelectedId(id)
      const next = spaces.find((s) => s.id === id) ?? null
      setSpace(next)
      setThread(next?.threads[0] ?? null)
      if (!next) return
      void loadDetail(id).then((loaded) => {
        setDetail(loaded.detail)
        setGitSpace(loaded.gitSpace)
        setDetailError(loaded.detailError)
        if (!loaded.detail) return
        setSpace(spaceFromDetail(loaded.detail))
        setThread(loaded.detail.threads[0] ?? null)
      })
    },
    [spaces],
  )

  const submitPairCode = useLivePairSubmit(isPairing, setIsPairing, setError, refresh)

  return {
    status,
    health,
    spaces,
    space,
    thread,
    detail,
    gitSpace,
    detailError,
    error,
    isPairing,
    submitPairCode,
    refresh,
    selectSpace,
  }
}
