import { useCallback, useEffect, useReducer, useRef, useState } from 'react'
import { CaretRightIcon, PuzzlePieceIcon } from '@phosphor-icons/react'
import { listExtensions, type ExtensionInfo } from '../../api'
import type { Agent, Doc } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { changeOf, draftOf, failureOf, settled } from './drafts'
import { ExtensionPage } from './ExtensionPage'
import { ExtensionState } from './ExtensionState'
import './extensions.css'

/** The extensions that are installed, with what this space connected, and the page of the one that is open. */
export function Extensions({ spaceId, agents, files }: { spaceId: string; agents: Agent[]; files: Doc[] }) {
  const [extensions, setExtensions] = useState<ExtensionInfo[]>()
  const [error, setError] = useState<string>()
  // The one whose page is open, and the one whose row gets the focus when its page closes.
  const [open, setOpen] = useState<string>()
  const [left, setLeft] = useState<string>()

  const load = useCallback(async () => {
    setError(undefined)
    try {
      // A save that still runs ends first, so the list never shows what it is about to change.
      await settled()
      setExtensions((await listExtensions(spaceId)).extensions)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Polvo did not answer.')
    }
  }, [spaceId])
  useEffect(() => {
    void load()
  }, [load])

  // The row of the one that was left is gone with its connection: the focus goes to the top of the list.
  const intro = useRef<HTMLParagraphElement>(null)
  useEffect(() => {
    if (left && extensions && !extensions.some((e) => e.id === left)) intro.current?.focus()
  }, [left, extensions])

  // A save can end after its page closed: the list is drawn again then, so its row says how it ended.
  const [, redraw] = useReducer((times: number) => times + 1, 0)
  useEffect(() => {
    if (!open) void settled().then(redraw)
  }, [open])

  const close = () => {
    setLeft(open)
    setOpen(undefined)
  }
  const extension = extensions?.find((e) => e.id === open)
  if (extension)
    return (
      <ExtensionPage
        key={extension.id}
        spaceId={spaceId}
        extension={extension}
        extensions={extensions ?? []}
        agents={agents}
        files={files}
        saved={(next) => setExtensions((all) => all?.map((e) => (e.id === next.id ? next : e)))}
        removed={async () => {
          await load()
          setLeft(open)
        }}
        close={close}
      />
    )

  return (
    <>
      <p className="extension-intro" ref={intro} tabIndex={-1}>
        An extension gives the agents and workflows of this space actions in another service.
        {extensions?.length === 0 && ' None is installed.'}
      </p>
      {error && (
        <div className="extension-failed" role="alert">
          <p>
            <b>The extensions did not load.</b> {error}
          </p>
          <Button variant="quiet" onClick={() => void load()}>
            Try again
          </Button>
        </div>
      )}
      {!extensions && !error && (
        <div className="bones extension-list" aria-hidden>
          {[0, 1].map((row) => (
            <div className="pref-row" key={row}>
              <Bone width={20} height={20} at={0.05} />
              <span className="pref-copy">
                <Bone width={row ? 96 : 132} at={0.2} />
                <Bone width={row ? 180 : 140} at={0.3} />
              </span>
            </div>
          ))}
        </div>
      )}
      {!!extensions?.length && (
        <div className="extension-list">
          {extensions.map((e) => (
            <Button key={e.id} className="pref-row" autoFocus={e.id === left} onClick={() => setOpen(e.id)}>
              <PuzzlePieceIcon size={20} />
              <span className="pref-copy">
                <strong>{e.title}</strong>
                <small>{failureOf(spaceId, e.id) ?? e.error ?? (e.actions.map((a) => a.name).join(', ') || 'No actions')}</small>
              </span>
              <ExtensionState extension={e} unsaved={unsaved(spaceId, e)} />
              <CaretRightIcon />
            </Button>
          ))}
        </div>
      )}
    </>
  )
}

/** Whether the owner typed something for it that a save would still send. */
const unsaved = (spaceId: string, extension: ExtensionInfo) =>
  Object.keys(changeOf(extension, draftOf(spaceId, extension.id))).length > 0
