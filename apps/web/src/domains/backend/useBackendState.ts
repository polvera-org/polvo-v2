import { useCallback, useEffect, useRef, useState } from 'react'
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
import { loadDetail, pickSpace, spaceFromDetail } from './backendApply'
import { readSelectedSpaceId, writeSelectedSpaceId } from './backendStorage'
import type { BackendStatus } from './BackendProvider'
import { useSignIn } from './useSignIn'

export function useBackendState() {
  const [status, setStatus] = useState<BackendStatus>('checking')
  const [health, setHealth] = useState<HealthResponse | null>(null)
  const [spaces, setSpaces] = useState<SpaceInfo[]>([])
  const [space, setSpace] = useState<SpaceInfo | null>(null)
  const [thread, setThread] = useState<ThreadInfo | null>(null)
  const [detail, setDetail] = useState<SpaceDetailResponse | null>(null)
  const [gitSpace, setGitSpace] = useState(false)
  const [detailError, setDetailError] = useState<MappedApiError | null>(null)
  const [error, setError] = useState<MappedApiError | null>(null)
  const [isSigningIn, setIsSigningIn] = useState(false)
  const [passwordSet, setPasswordSet] = useState(true)

  /** Counts the times a space was opened: only the latest one may show what it loaded. */
  const opened = useRef(0)

  const clearLive = useCallback((next: BackendStatus) => {
    opened.current += 1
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

  const openSpace = useCallback(async (next: SpaceInfo | null) => {
    const turn = ++opened.current
    setSpace(next)
    setThread(next?.threads[0] ?? null)
    const loaded = next ? await loadDetail(next.id) : { detail: null, gitSpace: false, detailError: null }
    if (turn !== opened.current) return
    setDetail(loaded.detail)
    setGitSpace(loaded.gitSpace)
    setDetailError(loaded.detailError)
    if (!loaded.detail) return
    setSpace(spaceFromDetail(loaded.detail))
    setThread(loaded.detail.threads[0] ?? null)
  }, [])

  const refresh = useCallback(async () => {
    const probe = await probeBackend()
    if (probe.state === 'absent') return clearLive('absent')
    if (probe.state === 'unauthed') {
      setPasswordSet(probe.passwordSet)
      return clearLive('unauthed')
    }
    setHealth(probe.health)
    try {
      const res = await listSpaces()
      setSpaces(res.spaces)
      const next = pickSpace(res.spaces, readSelectedSpaceId())
      writeSelectedSpaceId(next?.id ?? null)
      await openSpace(next)
      setError(null)
      setStatus('authed')
    } catch (err) {
      const mapped = mapUnknownError(err)
      setError(mapped)
      setStatus(mapped.code === 'unauthorized' ? 'unauthed' : 'authed')
    }
  }, [clearLive, openSpace])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const selectSpace = useCallback(
    (id: string) => {
      // A space that was just created is not listed yet: the next refresh opens it.
      writeSelectedSpaceId(id)
      void openSpace(spaces.find((s) => s.id === id) ?? null)
    },
    [openSpace, spaces],
  )

  const submitSignIn = useSignIn(isSigningIn, setIsSigningIn, setError, refresh)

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
    passwordSet,
    isSigningIn,
    submitSignIn,
    refresh,
    selectSpace,
  }
}
