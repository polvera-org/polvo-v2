import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { QueuedMessage } from '../../api'
import { QueuedMessages } from './QueuedMessages'

const show = (...offered: boolean[]) => {
  const items = offered.map((offered, i): QueuedMessage => ({ id: `q${i}`, text: `text ${i}`, created_at: '', offered }))
  const nothing = () => {}
  return renderToStaticMarkup(
    <QueuedMessages items={items} agentName="Ada" paused={false} sending={[]} sendAllNow={nothing} edit={nothing} remove={nothing} />,
  )
}

it('says that the agent is taking a message, which only Send now can still reach', () => {
  expect(show(false)).toContain('Queued · sends when Ada is ready')
  expect(show(false)).not.toContain('disabled')
  const taking = show(true)
  expect(taking).toContain('Ada is taking this message now…')
  // Edit and Remove.
  expect(taking.split('disabled=""').length - 1).toBe(2)
  expect(show(true, true)).toContain('Ada is taking these messages now…')
  const mixed = show(true, false)
  expect(mixed).toContain('Ada is taking 1 of 2 messages now…')
  expect(mixed.split('disabled=""').length - 1).toBe(2)
})
