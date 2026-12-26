import { createRoot, type Root } from 'react-dom/client'
import { beforeEach, expect, it, vi } from 'vitest'
import { getSpaceDetail, listSpaces } from '../../api'
import type { Agent } from '../../shared/model'
import { BackendContext, type BackendContextValue } from '../backend/BackendProvider'
import { useBackendState } from '../backend/useBackendState'
import { AgentChat } from './AgentChat'

vi.mock('../../api', async (original) => ({
  ...(await original<typeof import('../../api')>()),
  probeBackend: async () => ({ state: 'authed', health: {} }),
  listSpaces: vi.fn(),
  getSpaceDetail: vi.fn(),
}))
vi.mock('./ChatPane', () => ({ ChatPane: () => null }))

/** The tests run without a browser: just enough of a page for React to put elements on. */
class Node {
  nodeType = 1
  nodeName = 'DIV'
  tagName = 'DIV'
  namespaceURI = 'http://www.w3.org/1999/xhtml'
  style = {}
  addEventListener() {}
  setAttribute() {}
  removeAttribute() {}
  appendChild() {}
  insertBefore() {}
  removeChild() {}
  get ownerDocument() {
    return page
  }
}
const page = Object.assign(new Node(), {
  nodeType: 9,
  createElement: () => new Node(),
  createTextNode: () => new Node(),
})

let root: Root | undefined

beforeEach(() => {
  vi.stubGlobal('document', page)
  vi.stubGlobal('window', { event: undefined, HTMLIFrameElement: class {} })
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} })
  vi.stubGlobal('sessionStorage', { getItem: () => null, setItem() {}, removeItem() {} })
  return async () => {
    root?.unmount()
    // React ends its work a moment later, and still asks for the page.
    await new Promise((done) => setTimeout(done, 20))
    vi.unstubAllGlobals()
  }
})

const space = (agent: string) => ({
  id: 's1',
  name: 'My space',
  agents: [{ id: agent, space_id: 's1', name: agent }],
  threads: ['Main', 'Plans'].map((title) => ({ id: title, space_id: 's1', agent_id: agent, title })),
})

/** The server gives the list at once and the details after `delay`, both as they are when asked for. */
function serve(agent: string, delay: number, failing = false) {
  vi.mocked(listSpaces).mockImplementation(async () => ({ v: 1, spaces: [space(agent)] }) as never)
  vi.mocked(getSpaceDetail).mockImplementation(async () => {
    await new Promise((done) => setTimeout(done, delay))
    if (failing) throw new Error('No details')
    return space(agent) as never
  })
}

async function openChat() {
  let live = {} as ReturnType<typeof useBackendState>
  const threadCreated = vi.fn()
  function Page() {
    live = useBackendState()
    const id = live.detail?.agents[0].id
    if (!id) return null
    return (
      <BackendContext.Provider value={live as unknown as BackendContextValue}>
        <AgentChat agent={{ id, name: id } as Agent} threadId="Plans" threadCreated={threadCreated} team={{} as never} />
      </BackendContext.Provider>
    )
  }
  root = createRoot(new Node() as unknown as Element)
  root.render(<Page />)
  await vi.waitFor(() => expect(live.detail?.agents[0].id).toBe('brain'))
  return { live: () => live, threadCreated }
}

it.each([0, 30, 100])('a chat stays open when its agent gets another id and the details take %i ms', async (delay) => {
  serve('brain', 0)
  const { live, threadCreated } = await openChat()
  serve('nexo', delay)
  await live().refresh()
  await vi.waitFor(() => expect(live().detail?.agents[0].id).toBe('nexo'))
  expect(live().space?.threads[1].agent_id).toBe('nexo')
  expect(threadCreated).not.toHaveBeenCalled()
})

it('the list of the open space still counts when its details do not load', async () => {
  serve('brain', 0)
  const { live } = await openChat()
  serve('nexo', 30, true)
  await live().refresh()
  await vi.waitFor(() => expect(live().detailError).not.toBeNull())
  expect(live().space?.agents[0].id).toBe('nexo')
})
