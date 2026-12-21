import { describe, expect, it } from 'vitest'
import { detectLocale, localeOf } from './locale'

describe('localeOf', () => {
  it('reads any Portuguese tag as pt-BR and any English tag as en-US', () => {
    expect(localeOf('pt-BR')).toBe('pt-BR')
    expect(localeOf('pt')).toBe('pt-BR')
    expect(localeOf('PT-pt')).toBe('pt-BR')
    expect(localeOf('en-GB')).toBe('en-US')
    expect(localeOf('en')).toBe('en-US')
  })

  it('knows no other language', () => {
    expect(localeOf('es-AR')).toBeNull()
    expect(localeOf('')).toBeNull()
    expect(localeOf(null)).toBeNull()
  })
})

describe('detectLocale', () => {
  it('follows the browser when nothing else is said', () => {
    expect(detectLocale('', null, ['pt-BR', 'en-US'])).toBe('pt-BR')
    expect(detectLocale('', null, ['pt-PT'])).toBe('pt-BR')
    expect(detectLocale('', null, ['en-GB', 'pt-BR'])).toBe('en-US')
  })

  it('takes the first language of the browser that the page has', () => {
    expect(detectLocale('', null, ['es-AR', 'pt-BR', 'en-US'])).toBe('pt-BR')
  })

  it('falls back to English', () => {
    expect(detectLocale('', null, ['de-DE', 'fr'])).toBe('en-US')
    expect(detectLocale('', null, [])).toBe('en-US')
  })

  it('puts a saved choice above the browser', () => {
    expect(detectLocale('', 'en-US', ['pt-BR'])).toBe('en-US')
    expect(detectLocale('', 'nonsense', ['pt-BR'])).toBe('pt-BR')
  })

  it('puts ?lang= above everything, so a link opens in its language', () => {
    expect(detectLocale('?lang=pt-BR', 'en-US', ['en-US'])).toBe('pt-BR')
    expect(detectLocale('?utm_source=x&lang=en-US', 'pt-BR', ['pt-BR'])).toBe('en-US')
    expect(detectLocale('?lang=xx', 'pt-BR', ['en-US'])).toBe('pt-BR')
  })
})
