export function usd(amount: number) {
  return amount.toLocaleString(undefined, { style: 'currency', currency: 'USD' })
}
