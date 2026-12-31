import type { Arm, ArmState } from '../../api'
import type { Space } from '../../shared/model'

/** The events after which the arms and their workbenches are loaded again. */
export const ARMS_CHANGED = ['arms.changed']

export const STATES: Record<ArmState, { words: string; dot: string }> = {
  online: { words: 'Online', dot: 'connection-ok' },
  offline: { words: 'Offline', dot: 'connection-off' },
  needs_update: { words: 'Needs an update', dot: 'arm-outdated' },
}

/** The command that joins another computer to the hub at `hub`. */
export const joinCommand = (hub: string, code: string) => `polvo arm --hub ${hub} --code ${code}`

/** Installs that version of Polvo on an arm by hand, and writes the file of the arm's service anew. */
export const updateCommand = (version: string) =>
  `curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | POLVO_VERSION=${version} POLVO_INSTALL_ARM_SERVICE=1 sh`

/** Whether version `a` of Polvo, such as `0.2.10`, came after version `b`. */
export const newerThan = (a: string, b: string) => a.localeCompare(b, 'en', { numeric: true }) > 0

/**
 * The folder a clone of `space` goes into: the letters and numbers of its name, in any script, with one
 * hyphen between the runs of them. So it is one plain name, never a path or an option.
 */
export function folderName({ id, name }: Space) {
  const words = name.match(/(?:[\p{L}\p{N}]\p{M}*)+/gu) ?? []
  // A file name holds 255 bytes: 60 characters always fit.
  const folder = [...words.join('-')].slice(0, 60).join('').replace(/-$/, '')
  return folder || id
}

/**
 * The command that clones a space onto an arm of the hub at `hub`. Git then asks `polvo arm` for the
 * token at each pull. The empty helper comes first: it takes the computer's own helpers away for this
 * address, so none of them keeps the token.
 */
export function cloneCommand(hub: string, space: Space) {
  const helper = `credential.${hub}.helper=`
  // The installer's folder is often not on the PATH. It comes first: a PATH can also name the folder
  // Git is in, and a space can hold a file called `polvo`.
  const polvo = '!PATH="$HOME/.local/bin:$PATH" polvo arm git-credential'
  const address = `${hub}/git/${encodeURIComponent(space.id)}`
  return `git clone -c ${quoted(helper)} -c ${quoted(helper + polvo)} ${quoted(address)} ${quoted(folderName(space))}`
}

/** One word for a shell, whatever is in it. */
const quoted = (word: string) => `'${word.replaceAll("'", `'\\''`)}'`

/** `polvo arm` joins over http only on the computer of the hub. */
export function armRefuses(address: string) {
  const { protocol, hostname } = new URL(address)
  return protocol === 'http:' && !onlyOnThisComputer(hostname)
}

/**
 * The address that the join and the clone command carry: the hub's public one when it has one that an
 * arm takes, else the one the page is open at. An arm gives Git its token only for the address it joined.
 */
export const armAddress = (page: string, publicUrl?: string) =>
  publicUrl && !armRefuses(publicUrl) ? publicUrl : page

/** Whether only the computer of the hub can reach it at this host name. */
export const onlyOnThisComputer = (hostname: string) =>
  hostname === 'localhost' || hostname === '[::1]' || /^127(\.\d+){3}$/.test(hostname)

/** An arm that joined, or joined again, since `before`: the times at which the arms of then had joined. */
export const newArm = (arms: Arm[], before: ReadonlySet<string>) => arms.find((arm) => !before.has(arm.joined_at))
