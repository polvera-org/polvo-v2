import type { Arm, ArmState } from '../../api'

export const STATES: Record<ArmState, { words: string; dot: string }> = {
  online: { words: 'Online', dot: 'connection-ok' },
  offline: { words: 'Offline', dot: 'connection-off' },
  needs_update: { words: 'Needs an update', dot: 'arm-outdated' },
}

/** The command that joins another computer to the hub at `hub`. */
export const joinCommand = (hub: string, code: string) => `polvo arm --hub ${hub} --code ${code}`

/** Whether only the computer of the hub can reach it at this host name. */
export const onlyOnThisComputer = (hostname: string) =>
  hostname === 'localhost' || hostname === '[::1]' || /^127(\.\d+){3}$/.test(hostname)

/** An arm that joined, or joined again, since `before`: the times at which the arms of then had joined. */
export const newArm = (arms: Arm[], before: ReadonlySet<string>) => arms.find((arm) => !before.has(arm.joined_at))
