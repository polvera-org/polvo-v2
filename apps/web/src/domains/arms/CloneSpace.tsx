import type { Space } from '../../shared/model'
import { armRefuses, cloneCommand, onlyOnThisComputer } from './arms'
import { ShownCommand } from './ShownCommand'

/** The command that clones the open space onto an arm of the hub at `hub`. */
export function CloneSpace({ hub, space }: { hub: string; space: Space }) {
  return (
    <section className="stack pref-group">
      <h3>Clone this space</h3>
      <p>
        On a computer that is an arm, this command clones this space’s wiki, tasks, agents, skills and workflows with
        Git, while its projects and chats stay on the hub.
      </p>
      <ShownCommand command={cloneCommand(hub, space)} copyLabel="Copy clone command" />
      {onlyOnThisComputer(new URL(hub).hostname) && (
        <p className="pref-warning">
          <span>
            This command only works on the computer that runs Polvo, for an arm that joined at <code>{hub}</code>. For
            any other arm, open Polvo at the address it joined and copy the command there.
          </span>
        </p>
      )}
      {armRefuses(hub) && (
        <p className="pref-warning">
          <span>
            A computer cannot join over http://, so this command does not work on an arm. Start Polvo with a public HTTPS
            address (<code>--public-url</code>) and join the arm there.
          </span>
        </p>
      )}
    </section>
  )
}
