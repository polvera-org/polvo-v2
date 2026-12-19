import { useEffect, type RefObject } from 'react'
import { type Modal } from './SpaceDialogs'
import type { SpacePage } from './useSpaceApp'

export function useSpaceAppNavigationEffects({
  space,
  page,
  modal,
  dialog,
  type,
  spaceMenu,
  toggle,
  setRootPath,
}: {
  space: string
  page: SpacePage
  modal: Modal
  dialog: RefObject<HTMLDialogElement | null>
  type: (v: string) => void
  spaceMenu: RefObject<HTMLDivElement | null>
  toggle: (m: Modal) => void
  setRootPath?: (v: string) => void
}) {
  useEffect(() => {
    document.title = `${page} · ${space} · Polvo`
  }, [page, space])
  useEffect(() => {
    if (modal) {
      type('')
      setRootPath?.('')
      dialog.current?.showModal()
    } else dialog.current?.close()
  }, [modal, dialog, type, setRootPath])
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        spaceMenu.current?.hidePopover()
        toggle('Find anything')
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [spaceMenu, toggle])
}