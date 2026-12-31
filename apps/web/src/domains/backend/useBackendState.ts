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
import { forgetChatDrafts } from '../../api/chatDrafts'
import { forgetTaskSaves } from '../tasks/taskSaves'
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

  /** The id of the open space. An answer for another one came too late. */
  const opened = useRef<string | null>(null)

  /**
   * The only way to the sign-in screen and to the screen of a server that is away. On the way to
   * the sign-in screen the tab forgets what it kept for chats and the task changes not sent yet, so
   * whoever signs in next starts with nothing, however the session ended.
   */
  const clearLive = useCallback((next: BackendStatus) => {
    if (next === 'unauthed') {
      forgetChatDrafts()
      forgetTaskSaves()
    }
    opened.current = null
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

  /** Says whether the space is still the open one once its answer is there. */
  const openSpace = useCallback(async (next: SpaceInfo | null, started?: ReturnType<typeof loadDetail>) => {
    const listed = () => {
      setSpace(next)
      setThread(next?.threads[0] ?? null)
    }
    // The list and the details of the open space change together. The list alone can already have the chats of an
    // agent under its new id, and an open chat would look deleted.
    const isOpen = next !== null && opened.current === next.id
    opened.current = next?.id ?? null
    if (!isOpen) {
      listed()
      // It was about the space before.
      setDetailError(null)
    }
    const loaded = next ? await (started ?? loadDetail(next.id)) : { detail: null, gitSpace: false, detailError: null }
    if (opened.current !== (next?.id ?? null)) return false
    setDetail(loaded.detail)
    setGitSpace(loaded.gitSpace)
    setDetailError(loaded.detailError)
    if (loaded.detail) {
      setSpace(spaceFromDetail(loaded.detail))
      setThread(loaded.detail.threads[0] ?? null)
    } else if (isOpen) listed()
    return true
  }, [])

  const refresh = useCallback(async () => {
    // The three answers are asked for together. Without a session the last two fail, and nobody reads them.
    const early = readSelectedSpaceId()
    const listed = listSpaces()
    listed.catch(() => {})
    const detail = early ? loadDetail(early) : undefined
    const probe = await probeBackend()
    if (probe.state === 'absent') return clearLive('absent')
    if (probe.state === 'unauthed') {
      setPasswordSet(probe.passwordSet)
      return clearLive('unauthed')
    }
    setHealth(probe.health)
    try {
      const res = await listed.catch(() => listSpaces())
      setSpaces(res.spaces)
      // The owner may have chosen another space since the answers were asked for.
      const next = pickSpace(res.spaces, readSelectedSpaceId())
      writeSelectedSpaceId(next?.id ?? null)
      if (!(await openSpace(next, next?.id === early ? detail : undefined))) return
      setError(null)
      setStatus('authed')
    } catch (err) {
      const mapped = mapUnknownError(err)
      // The session ended after the probe: the same way out as when the probe finds nobody signed in.
      if (mapped.code === 'unauthorized') return clearLive('unauthed')
      setError(mapped)
      setStatus('authed')
    }
  }, [clearLive, openSpace])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const selectSpace = useCallback(
    (id: string) => {
      writeSelectedSpaceId(id)
      // A space that was just created is not listed yet: the next refresh opens it.
      const next = spaces.find((s) => s.id === id)
      if (next) void openSpace(next)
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
