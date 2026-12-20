import type { ServiceCredentialInfo } from '../../api'

export type Service = {
  id: string
  name: string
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
    origin: info.upstream_origin,
    auth: authFromScheme[info.scheme] ?? 'Bearer token',
    header: info.header_name || 'X-API-Key',
  }
}

/** The environment variable of a credential. The server names it the same way in `variable_name`. */
export function variableName(alias: string) {
  return alias
    .trim()
    .replace(/[^A-Za-z0-9]/gu, '_')
    .toUpperCase()
    .replace(/^(?=\d)/, '_')
}

export function schemeForAuth(auth: Service['auth']) {
  return schemeFromAuth[auth]
}
