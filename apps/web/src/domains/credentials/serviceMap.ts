import type { ServiceCredentialInfo } from '../../api'

export type Service = {
  id: string
  name: string
  variable: string
  origin: string
  auth: 'Bearer token' | 'API key header' | 'Basic authentication'
  header: string
}

const authFromScheme: Record<string, Service['auth']> = {
  bearer: 'Bearer token',
  api_key_header: 'API key header',
  basic: 'Basic authentication',
}

const schemeFromAuth: Record<Service['auth'], 'bearer' | 'api_key_header' | 'basic'> = {
  'Bearer token': 'bearer',
  'API key header': 'api_key_header',
  'Basic authentication': 'basic',
}

export function serviceFromCredential(info: ServiceCredentialInfo): Service {
  return {
    id: info.id,
    name: info.alias,
    variable: info.variable,
    origin: info.upstream_origin,
    auth: authFromScheme[info.scheme] ?? 'Bearer token',
    header: info.header_name || 'X-API-Key',
  }
}

export function schemeForAuth(auth: Service['auth']) {
  return schemeFromAuth[auth]
}
