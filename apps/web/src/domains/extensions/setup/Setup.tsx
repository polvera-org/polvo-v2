import { useState, type RefObject } from 'react'
import type { ExtensionInfo, ExtensionSetup } from '../../../api'
import type { Agent, Doc, Open } from '../../../shared/model'
import { Bone } from '../../../ui/Bone'
import { useEventRules } from '../useEventRules'
import { Connect } from './Connect'
import { Failed, Frame, type Way } from './pieces'
import { stageOf, stagesOf, type Stage } from './steps'
import { TryIt } from './TryIt'
import { WhoAnswers } from './WhoAnswers'

type Props = {
  spaceId: string
  extension: ExtensionInfo
  setup: ExtensionSetup
  extensions: ExtensionInfo[]
  agents: Agent[]
  files: Doc[]
  open: Open
  /** Set when the owner opened this setup and its address is still to be asked for. */
  unasked: RefObject<boolean>
  saved: (next: ExtensionInfo) => void
  reload: () => Promise<void>
  /** Goes to the list. */
  close: () => void
  /** Goes to the page of the extension. */
  finish: () => void
}

/** The setup that an extension describes, from nothing to a first answer. It opens at the first step that is not done. */
export function Setup(props: Props) {
  if (props.extension.state === 'connected' && props.setup.answer) return <ConnectedSetup {...props} />
  const way: Way = { stages: stagesOf(props.setup), now: 'connect', reached: 'connect', choose: () => {}, close: props.close }
  return <Connect {...props} way={way} done={(last) => last && props.finish()} />
}

function ConnectedSetup(props: Props) {
  const { spaceId, extension, setup, close, finish } = props
  const events = useEventRules(spaceId, extension.id)
  const { rules } = events
  // A stage that the owner opened again. Without one it is the first that is not done.
  const [chosen, setChosen] = useState<{ stage: Stage; again?: string }>()
  const reached = stageOf(extension, setup, rules)
  const stage = chosen?.stage ?? reached
  const way: Way = { stages: stagesOf(setup), now: stage, reached, choose: (stage) => setChosen({ stage }), close }
  const go = () => setChosen(undefined)

  if (stage === 'connect')
    return <Connect {...props} way={way} again={chosen?.again} done={(last) => (last ? finish() : go())} />
  if (!rules || !props.agents.length)
    return (
      <Frame way={way} title={extension.title} lead="">
        {events.error ? (
          <Failed retry={() => void events.load()}>
            <b>The setup did not load.</b> {events.error}
          </Failed>
        ) : (
          <div className="bones stack" aria-hidden>
            <Bone width="60%" height={26} at={0.1} />
            <Bone width="85%" at={0.2} />
            <Bone width="100%" height={120} at={0.3} />
          </div>
        )}
      </Frame>
    )
  if (stage === 'answer')
    return (
      <WhoAnswers
        {...props}
        answer={setup.answer!}
        way={way}
        events={events}
        rules={rules}
        done={() => (setup.try.length ? go() : finish())}
      />
    )
  return <TryIt {...props} way={way} events={events} rules={rules} again={(key) => setChosen({ stage: 'connect', again: key })} />
}
