import { getSpaceDetail, updateAgent, updateSpace, type ProviderAccountInfo } from '../../api'
import { accountsFromProviders } from './modelAccounts'
import { ANTIGRAVITY_DEFAULT_MODEL, CLAUDE_DEFAULT_MODEL, catalog, harnessForAccount } from './modelCatalog'

/** The harness and model an account runs: a coding agent login runs its own agent, an API account the space default. */
export function targetFor(account: ProviderAccountInfo) {
  const mapped = accountsFromProviders([account])[0]
  if (!mapped) return undefined
  const harness = harnessForAccount(mapped)
  if (harness === 'claude') return { harness, model: CLAUDE_DEFAULT_MODEL }
  if (harness === 'antigravity') return { harness, model: ANTIGRAVITY_DEFAULT_MODEL }
  return { harness, model: catalog(mapped.provider)[0].id }
}

/**
 * Makes the space's main agent reply with this account. An API account sets the space default model,
 * because a Crab turn without an account sends that model to the newest API account.
 */
export async function pointMainAgentAt(spaceId: string, account: ProviderAccountInfo) {
  const target = targetFor(account)
  if (!target) return
  if (target.harness === 'crab') {
    await updateSpace(spaceId, { default_model: target.model })
    return
  }
  const { main_agent_id } = await getSpaceDetail(spaceId)
  await updateAgent(spaceId, main_agent_id, {
    harness: target.harness,
    account_alias: account.alias,
    model: target.model,
    use_default_model: false,
  })
}
