import { setProviderFee, type ProviderAccountInfo } from '../../api'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'

/** The fixed monthly price of an account, which Overview adds to the space's costs. */
export function FeeField({
  value,
  change,
  disabled,
}: {
  value: string
  change: (fee: string) => void
  disabled?: boolean
}) {
  return (
    <Field label="Monthly fee (USD, optional)">
      <Input inputMode="decimal" value={value} disabled={disabled} onChange={(event) => change(event.target.value)} />
      <small>What the account costs each month, if it has a fixed price. Overview adds it to the space&apos;s costs.</small>
    </Field>
  )
}

export function feeCents(fee: string) {
  return Math.round((Number(fee) || 0) * 100)
}

/** A changed fee of an account that signs in, which Save keeps without signing in again. */
export function useFeeChange(account: ProviderAccountInfo | undefined, fee: string) {
  const cents = feeCents(fee)
  const changed = !!account && account.monthly_fee_cents !== cents
  return { changed, save: () => setProviderFee(account!.id, cents) }
}
