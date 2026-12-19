import { useCallback } from 'react'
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

  useSpaceAppNavigationEffects({ space, page, modal, dialog, type, spaceMenu, toggle })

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

  function submit() {
    runSpaceAppModalSubmit({
      modal,
      hits,
      open,
      clean,
      duplicateSpace,
      createSpace,
      validPath,
      path,
      files,
      setFiles,
      agents,
      defaultModel,
      addAgent,
      select,
      choose,
      go,
    })
  }

  return { go, open, submit, hits, duplicateSpace, clean, validPath, path }
}