import type { Arm, ArmState } from '../../api'

export const STATES: Record<ArmState, { words: string; dot: string }> = {
  online: { words: 'Online', dot: 'connection-ok' },
  offline: { words: 'Offline', dot: 'connection-off' },
  needs_update: { words: 'Needs an update', dot: 'arm-outdated' },
}

/** The command that joins another computer to the hub at `hub`. */
export const joinCommand = (hub: string, code: string) => `polvo arm --hub ${hub} --code ${code}`

/**
 * The command that clones a space onto an arm of the hub at `hub`. Git then asks `polvo arm` for the
 * token at each pull. The empty helper comes first: it takes the computer's own helpers away for this
 * address, so none of them keeps the token.
 */
export function cloneCommand(hub: string, spaceId: string) {
  const helper = `credential.${hub}.helper=`
  // The installer's folder is often not on the PATH. It comes first: a PATH can also name the folder
  // Git is in, and a space can hold a file called `polvo`.
  const polvo = '!PATH="$HOME/.local/bin:$PATH" polvo arm git-credential'
  const address = `${hub}/git/${encodeURIComponent(spaceId)}`
  return `git clone -c ${quoted(helper)} -c ${quoted(helper + polvo)} ${quoted(address)}`
}

/** One word for a shell, whatever is in it. */
const quoted = (word: string) => `'${word.replaceAll("'", `'\\''`)}'`

/** Whether only the computer of the hub can reach it at this host name. */
export const onlyOnThisComputer = (hostname: string) =>
  hostname === 'localhost' || hostname === '[::1]' || /^127(\.\d+){3}$/.test(hostname)

/** An arm that joined, or joined again, since `before`: the times at which the arms of then had joined. */
export const newArm = (arms: Arm[], before: ReadonlySet<string>) => arms.find((arm) => !before.has(arm.joined_at))
