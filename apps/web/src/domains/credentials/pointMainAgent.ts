import { getSpaceDetail, listProviderAccounts, updateAgent, updateSpace, type ProviderAccountInfo, type SpaceDetailResponse } from '../../api'
import { accountsFromProviders } from './modelAccounts'
import { ANTIGRAVITY_DEFAULT_MODEL, CLAUDE_DEFAULT_MODEL, catalog, harnessForAccount } from './modelCatalog'

/** The harness and model an account runs: a coding agent login runs its own agent, an API account the space default. */
export function targetFor(account: ProviderAccountInfo) {
  const mapped = accountsFromProviders([account])[0]
  if (!mapped) return undefined
  const harness = harnessForAccount(mapped)
  if (harness === 'claude') return { harness, model: CLAUDE_DEFAULT_MODEL }
  if (harness === 'antigravity') return { harness, model: ANTIGRAVITY_DEFAULT_MODEL }
  const model = catalog(mapped)[0]?.id
  return model ? { harness, model } : undefined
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

export const newestAccount = (accounts: ProviderAccountInfo[]): ProviderAccountInfo | undefined =>
  [...accounts].sort((a, b) => b.created_at.localeCompare(a.created_at))[0]

/** Gives a space the newest account when no account offers the model that its main agent would use. */
export async function ensureMainAgentHasModel(space: SpaceDetailResponse) {
  const main = space.agents.find((agent) => agent.id === space.main_agent_id)
  if (!main?.use_default_model) return
  const { accounts } = await listProviderAccounts()
  const offered = accountsFromProviders(accounts).some((account) =>
    catalog(account).some((model) => model.id === space.default_model),
  )
  const newest = newestAccount(accounts)
  if (newest && !offered) await pointMainAgentAt(space.id, newest)
}
