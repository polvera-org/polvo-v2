import { useCallback, useContext } from 'react'
import { LiveBackendContext } from '../domains/chat/LiveChatPane'
import { runSpaceAppModalSubmit } from './spaceAppModalSubmit'
import { spaceAppModalFields } from './spaceAppModalFields'
import type { SpacePage } from './useSpaceApp'
import { useSpaceAppNavigationEffects } from './useSpaceAppNavigationEffects'
import type { UseSpaceAppNavigationArgs } from './useSpaceAppNavigation.types'

export function useSpaceAppNavigation(args: UseSpaceAppNavigationArgs) {
  const {
    space,
    page,
    setPage,
    spaceMenu,
    send,
    setDrawer,
    modal,
    toggle,
    dialog,
    type,
    value,
    rootPath,
    live,
    createFile,
    spaces,
    demo,
    createSpace,
    agents,
    defaultModel,
    addAgent,
    select,
    choose,
    files,
    setFiles,
    focus,
    docs,
  } = args

  useSpaceAppNavigationEffects({
    space,
    page,
    modal,
    dialog,
    type,
    spaceMenu,
    toggle,
    setRootPath: args.setRootPath,
  })

  const go = useCallback(
    (next: SpacePage) => {
      setPage(next)
      toggle(null)
    },
    [setPage, toggle],
  )

  const open = useCallback(
    (item: import('../shared/model').Item, split = false, keep = false, fresh = false) => {
      go('Workspace')
      send((prev) => ({
        item,
        seq: (prev?.seq ?? 0) + 1,
        mode: fresh ? 'new' : split ? 'split' : keep ? 'keep' : 'open',
      }))
      setDrawer(null)
    },
    [go, send, setDrawer],
  )

  const clean = value.trim()
  const { path, duplicateSpace, validPath, hits } = spaceAppModalFields({
    clean,
    focus,
    demo,
    files,
    docs,
    spaces,
    agents,
  })

  const backend = useContext(LiveBackendContext)

  function submit() {
    void runSpaceAppModalSubmit({
      modal, hits, open, clean, duplicateSpace, createSpace, validPath, path, files, setFiles,
      agents, defaultModel, addAgent, select, choose, go, live, rootPath, createFile, toggle,
    }).then((created) => finishLiveSpaceCreate(created, backend))
  }

  return { go, open, submit, hits, duplicateSpace, clean, validPath, path, live }
}

async function finishLiveSpaceCreate(
  created: unknown,
  backend: { selectSpace: (id: string) => void; refresh: () => Promise<void> },
) {
  if (created && typeof created === 'object' && 'id' in created) {
    backend.selectSpace(String((created as { id: string }).id))
    await backend.refresh()
  }
}