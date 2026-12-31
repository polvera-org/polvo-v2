import { useCallback, useEffect, useRef, useState } from 'react'
import { CaretRightIcon, PuzzlePieceIcon } from '@phosphor-icons/react'
import { listenToSpace, listExtensions, type ExtensionInfo } from '../../api'
import type { Agent, Doc, Open } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { changeOf, draftOf, failureOf, settled } from './drafts'
import { ExtensionPage } from './ExtensionPage'
import { ExtensionState } from './ExtensionState'
import { Setup } from './setup/Setup'
import { nextOf } from './setup/steps'
import { CHANGES } from './useEventRules'
import './extensions.css'

/** The extensions that are installed, with what this space connected, and the page of the one that is open. */
export function Extensions({
  spaceId,
  agents,
  files,
  open: openPane,
}: {
  spaceId: string
  agents: Agent[]
  files: Doc[]
  open: Open
}) {
  const [extensions, setExtensions] = useState<ExtensionInfo[]>()
  const [error, setError] = useState<string>()
  // The one whose page is open. `setup`: at its setup, which stays open after it connected the space.
  const [open, setOpen] = useState<{ id: string; setup?: boolean } | null>(null)
  // The owner opened the setup of one that has nothing saved, and its address is still to be asked for. Only a
  // click sets this: a connection that goes away while a page is open is not set up again.
  const unasked = useRef(false)
  // The one whose row gets the focus when its page closes.
  const [left, setLeft] = useState<string>()

  // The last request that may show its answer: an older one can answer later.
  const last = useRef(0)
  const load = useCallback(async () => {
    const mine = ++last.current
    setError(undefined)
    try {
      // A save that still runs ends first, so the list never shows what it is about to change.
      await settled()
      const { extensions } = await listExtensions(spaceId)
      // What comes with Polvo itself is no other service: it is the page Automations.
      if (mine === last.current) setExtensions(extensions.filter((e) => !e.has_schedules))
    } catch (err) {
      if (mine === last.current) setError(err instanceof Error ? err.message : 'Polvo did not answer.')
    }
  }, [spaceId])
  const extension = extensions?.find((e) => e.id === open?.id)
  // One that is gone does not open by itself if it comes back.
  const gone = !!open && !!extensions && !extension
  useEffect(() => {
    if (gone) setOpen(null)
  }, [gone, setOpen])
  // The list and the pages follow what a service sends and what others change. A page that closes also reads it
  // again: what was typed or saved there shows in its row.
  const listed = !extension
  useEffect(() => {
    void load()
    return listenToSpace(spaceId, {
      open: () => void load(),
      event: (event) => {
        if (CHANGES.includes(event.kind)) void load()
      },
    })
  }, [load, listed, spaceId])
  const setup = extension?.setup
  // What is saved for it cannot be read: only its page can remove that.
  const settingUp = !!setup && !!open?.setup && (extension.state === 'connected' || !extension.error)
  // One that is not connected opens at its setup.
  const show = (next: ExtensionInfo, atSetup = next.state !== 'connected' && !next.error) => {
    unasked.current = atSetup && next.state === 'not_connected'
    setOpen({ id: next.id, setup: atSetup })
  }

  // The row of the one that was left is gone with its connection: the focus goes to the top of the list.
  const intro = useRef<HTMLParagraphElement>(null)
  useEffect(() => {
    if (!left || !extensions || extensions.some((e) => e.id === left)) return
    intro.current?.focus()
    setLeft(undefined)
  }, [left, extensions])

  const close = () => {
    setLeft(open?.id)
    setOpen(null)
  }
  const saved = (next: ExtensionInfo) => {
    // What was asked before does not undo it.
    last.current++
    setExtensions((all) => all?.map((e) => (e.id === next.id ? next : e)))
    void load()
  }
  if (settingUp)
    return (
      <Setup
        key={extension.id}
        spaceId={spaceId}
        extension={extension}
        setup={setup}
        extensions={extensions ?? []}
        agents={agents}
        files={files}
        open={openPane}
        unasked={unasked}
        saved={saved}
        reload={load}
        close={close}
        finish={() => setOpen({ id: extension.id })}
      />
    )
  if (extension)
    return (
      <ExtensionPage
        key={extension.id}
        spaceId={spaceId}
        extension={extension}
        extensions={extensions ?? []}
        agents={agents}
        files={files}
        saved={saved}
        removed={async () => {
          // Its page would now be the setup, from the start.
          if (setup) close()
          await load()
          setLeft(extension.id)
        }}
        openSetup={setup && (() => show(extension, true))}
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
            <Button key={e.id} className="pref-row" autoFocus={e.id === left} onClick={() => show(e)}>
              <PuzzlePieceIcon size={20} />
              <span className="pref-copy">
                <strong>{e.title}</strong>
                <small>
                  {failureOf(spaceId, e.id) ??
                    e.error ??
                    (nextOf(e)
                      ? `Next: ${nextOf(e)}`
                      : e.events_stuck
                        ? 'An event cannot start its workflow now.'
                        : e.actions.map((a) => a.name).join(', ') || 'No actions')}
                </small>
              </span>
              <ExtensionState extension={e} unsaved={unsaved(spaceId, e)} stuck={e.events_stuck} />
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
