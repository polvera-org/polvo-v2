import type { ServiceCredentialInfo } from '../../api'
import type { Service } from './Credentials'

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
    username: '',
  }
}

export function schemeForAuth(auth: Service['auth']) {
  return schemeFromAuth[auth]
}
