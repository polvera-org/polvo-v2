import { useEffect, useState } from 'react'
import { PlusIcon } from '@phosphor-icons/react'
import { listArms, makeArmCode, removeArm, useSpaceData, type Arm, type ArmCodeResponse } from '../../api'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import type { Space } from '../../shared/model'
import { ConfirmRemoval } from '../extensions/ConfirmRemoval'
import { ArmRow } from './ArmRow'
import { ARMS_CHANGED, armAddress, newArm } from './arms'
import { CloneSpace } from './CloneSpace'
import { JoinArm } from './JoinArm'
import './arms.css'

// How long the hub takes a code.
const CODE_LIFETIME_MS = 10 * 60_000

/** Says at once that the update was asked, unless the list already says how far it is. */
const withAsked = (arm: Arm): Arm =>
  arm.update?.state === 'ready' || arm.update?.state === 'failed'
    ? { ...arm, update: { ...arm.update, state: 'asked', message: undefined } }
    : arm

/** The arms of the hub, which every space shares, and how to clone the open `space` onto one. */
export function ArmsSettings({ space }: { space: Space }) {
  const [listed, setListed, failed, reload] = useSpaceData(space.id, ARMS_CHANGED, listArms)
  const arms = listed?.arms
  const hub = armAddress(window.location.origin, listed?.public_url)
  // The code on screen, with when each arm that was there had joined.
  const [join, setJoin] = useState<{ code: ArmCodeResponse; before: Set<string> }>()
  const [making, setMaking] = useState(false)
  const [error, setError] = useState<string>()
  const [removing, setRemoving] = useState<Arm>()
  // The id of what takes the focus next, when what had it is gone or was disabled.
  const [focusOn, setFocusOn] = useState<string>()

  const joined = join && arms && newArm(arms, join.before)
  useEffect(() => {
    if (!joined) return
    // Only from inside the panel: a join must not pull the focus from somewhere else.
    if (document.querySelector('.arm-join')?.contains(document.activeElement)) setFocusOn(`arm-${joined.id}`)
    setJoin(undefined)
  }, [joined])

  useEffect(() => {
    if (!focusOn || removing) return
    document.getElementById(focusOn)?.focus()
    setFocusOn(undefined)
  }, [focusOn, removing])

  async function add() {
    setMaking(true)
    setError(undefined)
    try {
      // The browser's clock can be far from the hub's: the code's time counts from when it arrived.
      const code = { ...(await makeArmCode()), expires_at: new Date(Date.now() + CODE_LIFETIME_MS).toISOString() }
      setJoin({ code, before: new Set(arms?.map((arm) => arm.joined_at)) })
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Polvo did not answer.')
      setFocusOn('arm-add')
    } finally {
      setMaking(false)
    }
  }

  return (
    <>
      <p className="arm-intro" id="arm-intro" tabIndex={-1}>
        An arm is another computer of yours that you join to this Polvo, so that your agents can build and check there.
        Your arms are the same in every space.
      </p>
      {failed && (
        <div className="arm-failed" role="alert">
          <p>
            <b>The arms did not load.</b>
          </p>
          <Button variant="quiet" onClick={reload}>
            Try again
          </Button>
        </div>
      )}
      {!arms && !failed && (
        <div className="bones arm-list" aria-hidden>
          <div className="pref-row">
            <Bone width={20} height={20} at={0.05} />
            <span className="pref-copy">
              <Bone width={120} at={0.2} />
              <Bone width={170} at={0.3} />
            </span>
          </div>
        </div>
      )}
      {arms?.length === 0 && !join && <div className="pref-empty">No arms yet. To clone this space onto another computer, join it first.</div>}
      {!!arms?.length && (
        <ul className="arm-list">
          {arms.map((arm) => (
            <ArmRow
              key={arm.id}
              arm={arm}
              spaceId={space.id}
              remove={() => setRemoving(arm)}
              asked={() => setListed((now) => now && { ...now, arms: now.arms.map((a) => (a.id === arm.id ? withAsked(a) : a)) })}
            />
          ))}
        </ul>
      )}
      {arms && !join && (
        <div className="arm-add">
          <Button id="arm-add" variant="primary" disabled={making} onClick={() => void add()}>
            <PlusIcon />
            Add an arm
          </Button>
        </div>
      )}
      {error && (
        <p className="arm-failed" role="alert">
          <b>No code was made.</b> {error}
        </p>
      )}
      {join && (
        <JoinArm
          hub={hub}
          code={join.code}
          renew={() => void add()}
          done={() => {
            setJoin(undefined)
            setFocusOn('arm-add')
            reload()
          }}
        />
      )}
      {!!arms?.length && <CloneSpace hub={hub} space={space} />}
      {removing && (
        <ConfirmRemoval
          title={`Remove ${removing.name}?`}
          action="Remove"
          close={() => setRemoving(undefined)}
          remove={async () => {
            await removeArm(removing.id)
            setListed((now) => now && { ...now, arms: now.arms.filter((arm) => arm.id !== removing.id) })
            // The row and its button are gone: the focus goes to the top.
            setFocusOn('arm-intro')
          }}
        >
          Polvo forgets <b>{removing.name}</b> and no longer accepts it. Nothing on that computer is deleted. To join it
          again, make a new code.
        </ConfirmRemoval>
      )}
    </>
  )
}
