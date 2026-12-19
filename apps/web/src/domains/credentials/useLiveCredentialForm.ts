import { useState } from 'react'

export function useLiveCredentialForm() {
  const [provider, setProvider] = useState('subq')
  const [acctAlias, setAcctAlias] = useState('')
  const [acctSecret, setAcctSecret] = useState('')
  const [monthlyFee, setMonthlyFee] = useState('0')
  const [svcAlias, setSvcAlias] = useState('')
  const [svcOrigin, setSvcOrigin] = useState('https://')
  const [svcScheme, setSvcScheme] = useState<'bearer' | 'api_key_header' | 'basic'>('bearer')
  const [svcHeader, setSvcHeader] = useState('Authorization')
  const [svcSecret, setSvcSecret] = useState('')
  return {
    provider,
    setProvider,
    acctAlias,
    setAcctAlias,
    acctSecret,
    setAcctSecret,
    monthlyFee,
    setMonthlyFee,
    svcAlias,
    setSvcAlias,
    svcOrigin,
    setSvcOrigin,
    svcScheme,
    setSvcScheme,
    svcHeader,
    setSvcHeader,
    svcSecret,
    setSvcSecret,
  }
}