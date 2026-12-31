import { useCallback, useEffect, useState } from 'react'
import { updateArm, type Arm } from '../../api'
import { Confirm } from '../../shared/Confirm'
import { Button } from '../../ui/Button'
import { newerThan, updateCommand } from './arms'
import { ShownCommand } from './ShownCommand'

const SAYS = {
  ready: 'You can update it from here while it is on and awake.',
  asked: 'Asked. The arm hears within a minute if it is on and awake.',
  waiting_for_package:
    'Waiting for the package for its system, which is not there yet. The arm tries again by itself.',
  installing:
    'Installing. The arm starts again and then shows as Online. If this stays, look at that computer.',
}

// The installer starts the service of a Mac again, and leaves one that runs on Linux on the old program.
const BY_HAND = (
  <>
    Run this on that computer. Its open workbenches end. On Linux, then run{' '}
    <code>systemctl --user restart polvo-arm</code>. Stop an arm started by hand first.
  </>
)

/** What the row of an arm that needs an update says and offers, until the arm is online again. */
export function ArmUpdate({ arm, asked }: { arm: Arm; asked: () => void }) {
  const [asking, setAsking] = useState(false)
  const update = arm.state === 'online' ? undefined : arm.update
  const state = update?.state
  // Installing the hub's version there would put an older one in the place of a newer one.
  const hubIsOlder = !!update?.arm_version && newerThan(update.arm_version, update.hub_version)
  const busy = state !== 'ready' && state !== 'failed'
  const name = busy ? 'Updating' : state === 'failed' ? 'Try again to update' : 'Update'
  const says =
    state === 'failed'
      ? `The update failed: ${update?.message ?? 'the arm did not say why.'}`
      : state
        ? SAYS[state]
        : hubIsOlder
          ? `Update the hub to Polvo ${update?.arm_version}: the arm then comes online by itself.`
          : <>It cannot be updated from here. {BY_HAND}</>

  const focusArm = useCallback(() => document.getElementById(`arm-${arm.id}`)?.focus(), [arm.id])
  // All of this goes once the arm is online: the focus it had goes to its row.
  const keepFocus = useCallback(
    (shown: HTMLDivElement) => () => {
      if (shown.contains(document.activeElement)) focusArm()
    },
    [focusArm],
  )
  useEffect(() => {
    if (!asking) return
    return () => {
      // The arm came back while the question was open, so the button that asked is gone.
      if (document.activeElement === document.body) focusArm()
    }
  }, [asking, focusArm])

  const command = update && !hubIsOlder && (
    <ShownCommand command={updateCommand(update.hub_version)} copyLabel={`Copy update command for ${arm.name}`} />
  )

  return (
    <>
      {update && (
        <div className="arm-update" ref={keepFocus}>
          {state && (
            <Button
              variant="quiet"
              // Not `disabled`, which would take the focus away.
              aria-disabled={busy || undefined}
              aria-label={`${name} ${arm.name}`}
              onClick={() => !busy && setAsking(true)}
            >
              {busy ? 'Updating…' : state === 'failed' ? 'Try again' : 'Update'}
            </Button>
          )}
          <p className={state === 'failed' ? 'arm-update-failed' : undefined} role="status">
            {says}
          </p>
          {command &&
            (state ? (
              <details>
                <summary>Update it by hand</summary>
                <p>{BY_HAND}</p>
                {command}
              </details>
            ) : (
              command
            ))}
        </div>
      )}
      {asking && (
        <Confirm
          title={`Update ${arm.name}?`}
          action="Update"
          running="Asking…"
          variant="primary"
          close={() => setAsking(false)}
          run={async () => {
            await updateArm(arm.id)
            asked()
          }}
        >
          <b>{arm.name}</b> installs this hub’s version of Polvo and starts again. Its open workbenches, of every
          space, end and their files are lost.
        </Confirm>
      )}
    </>
  )
}
