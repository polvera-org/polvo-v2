import type { Space } from '../../shared/model'
import { cloneCommand, onlyOnThisComputer } from './arms'
import { ShownCommand } from './ShownCommand'

/** The command that clones the open space onto an arm. */
export function CloneSpace({ space }: { space: Space }) {
  return (
    <section className="stack pref-group">
      <h3>Clone this space</h3>
      <p>
        On a computer that is an arm, this command clones this space’s wiki, tasks, agents, skills and workflows with
        Git, while its projects and chats stay on the hub.
      </p>
      <ShownCommand command={cloneCommand(window.location.origin, space)} copyLabel="Copy clone command" />
      {onlyOnThisComputer(window.location.hostname) && (
        <p className="pref-warning">
          <span>
            This command only works on the computer that runs Polvo. For another arm, open Polvo at its public address
            and copy the command there.
          </span>
        </p>
      )}
    </section>
  )
}
