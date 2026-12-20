import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'

/** The fixed monthly price of an account, which Overview adds to the space's costs. */
export function FeeField({ value, change }: { value: string; change: (fee: string) => void }) {
  return (
    <Field label="Monthly fee (USD, optional)">
      <Input inputMode="decimal" value={value} onChange={(event) => change(event.target.value)} />
      <small>What the account costs each month, if it has a fixed price. Overview adds it to the space&apos;s costs.</small>
    </Field>
  )
}
