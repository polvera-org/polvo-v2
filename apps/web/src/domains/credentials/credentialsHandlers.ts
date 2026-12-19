import {
  deleteProviderAccount,
  deleteServiceCredential,
  upsertProviderAccount,
  upsertServiceCredential,
} from '../../api'

export async function saveProviderAccount(
  spaceId: string,
  input: { provider: string; acctAlias: string; acctSecret: string; monthlyFee: string },
) {
  await upsertProviderAccount({
    provider: input.provider,
    alias: input.acctAlias.trim(),
    secret: input.acctSecret.trim(),
    billing_space_id: spaceId,
    monthly_fee_cents: Math.round((Number(input.monthlyFee) || 0) * 100),
  })
}

export async function removeProvider(id: string) {
  await deleteProviderAccount(id)
}

export async function saveServiceCredential(
  spaceId: string,
  input: {
    svcAlias: string
    svcOrigin: string
    svcScheme: 'bearer' | 'api_key_header' | 'basic'
    svcHeader: string
    svcSecret: string
  },
) {
  await upsertServiceCredential(spaceId, {
    alias: input.svcAlias.trim(),
    upstream_origin: input.svcOrigin.trim(),
    scheme: input.svcScheme,
    header_name: input.svcHeader.trim() || undefined,
    secret: input.svcSecret.trim(),
  })
}

export async function removeService(spaceId: string, id: string) {
  await deleteServiceCredential(spaceId, id)
}