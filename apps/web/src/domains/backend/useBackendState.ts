import { useCallback, useEffect, useState } from 'react'
import {
  getUserSettings,
  listSpaces,
  mapUnknownError,
  probeBackend,
  saveUserSettings,
  type HealthResponse,
  type LayoutMode,
  type MappedApiError,
  type SpaceDetailResponse,
  type SpaceInfo,
  type ThreadInfo,
} from '../../api'
import { applyListedSpaces, loadDetail, spaceFromDetail } from './backendApply'
import { readSelectedSpaceId, writeSelectedSpaceId } from './backendStorage'
import type { BackendStatus } from './BackendProvider'
import { useSignIn } from './useSignIn'

export function useBackendState() {
  const [status, setStatus] = useState<BackendStatus>('checking')
  const [health, setHealth] = useState<HealthResponse | null>(null)
  const [layout, setLayout] = useState<LayoutMode>('technical')
  const [spaces, setSpaces] = useState<SpaceInfo[]>([])
  const [space, setSpace] = useState<SpaceInfo | null>(null)
  const [thread, setThread] = useState<ThreadInfo | null>(null)
  const [detail, setDetail] = useState<SpaceDetailResponse | null>(null)
  const [gitSpace, setGitSpace] = useState(false)
  const [detailError, setDetailError] = useState<MappedApiError | null>(null)
  const [error, setError] = useState<MappedApiError | null>(null)
  const [isSigningIn, setIsSigningIn] = useState(false)
  const [passwordSet, setPasswordSet] = useState(true)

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
    if (probe.state === 'unauthed') {
      setPasswordSet(probe.passwordSet)
      return clearLive('unauthed')
    }
    setHealth(probe.health)
    try {
      const [res, settings] = await Promise.all([listSpaces(), getUserSettings()])
      setLayout(settings.layout)
      await applyListedSpaces(res.spaces, readSelectedSpaceId(), {
        spaces: setSpaces,
        space: setSpace,
        thread: setThread,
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

  const changeLayout = useCallback(async (next: LayoutMode) => {
    await saveUserSettings({ layout: next })
    setLayout(next)
  }, [])

  const submitSignIn = useSignIn(isSigningIn, setIsSigningIn, setError, refresh)

  return {
    status,
    health,
    layout,
    changeLayout,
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
