import { describe, expect, it } from 'vitest'
import { addressFor, addressIn, localeOf, localeOfPath, pageOfPath, pathOf } from './locale'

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

describe('the address says the language and the page', () => {
  it('reads both from the path, however the host spells it', () => {
    expect([localeOfPath('/'), pageOfPath('/')]).toEqual(['en-US', 'home'])
    expect([localeOfPath('/pt'), pageOfPath('/pt')]).toEqual(['pt-BR', 'home'])
    expect([localeOfPath('/pt/'), pageOfPath('/pt.html')]).toEqual(['pt-BR', 'home'])
    expect([localeOfPath('/waitlist'), pageOfPath('/waitlist/')]).toEqual(['en-US', 'waitlist'])
    expect([localeOfPath('/pt/waitlist'), pageOfPath('/pt/waitlist.html')]).toEqual(['pt-BR', 'waitlist'])
  })

  it('takes any other path for the English landing, as the host serves it', () => {
    expect([localeOfPath('/ptolemy'), pageOfPath('/ptolemy')]).toEqual(['en-US', 'home'])
    expect(pageOfPath('/waitlisted')).toBe('home')
  })

  it('writes the path of each page in each language', () => {
    expect(pathOf('home', 'en-US')).toBe('/')
    expect(pathOf('home', 'pt-BR')).toBe('/pt')
    expect(pathOf('waitlist', 'en-US')).toBe('/waitlist')
    expect(pathOf('waitlist', 'pt-BR')).toBe('/pt/waitlist')
  })

  it('asks for English outright when switching to it, and keeps the rest of the query', () => {
    expect(addressIn('en-US', 'home', '?utm_source=x', '#faq')).toBe('/?utm_source=x&lang=en-US#faq')
    expect(addressIn('pt-BR', 'home', '?lang=en-US&utm_source=x')).toBe('/pt?utm_source=x')
    expect(addressIn('pt-BR', 'waitlist', '')).toBe('/pt/waitlist')
  })
})

describe('addressFor: where a page that just opened should be', () => {
  const at = (url: string) => {
    const { pathname, search, hash } = new URL(url, 'https://polvo.work')
    return { pathname, search, hash }
  }

  it('sends a Portuguese browser from the English pages to the Portuguese ones', () => {
    expect(addressFor(at('/'), ['pt-BR', 'en-US'])).toBe('/pt')
    expect(addressFor(at('/waitlist?from=hero'), ['pt-PT'])).toBe('/pt/waitlist?from=hero')
    expect(addressFor(at('/?utm_source=x#faq'), ['pt'])).toBe('/pt?utm_source=x#faq')
  })

  it('takes the first language of the browser that the site speaks', () => {
    expect(addressFor(at('/'), ['es-AR', 'pt-BR', 'en-US'])).toBe('/pt')
    expect(addressFor(at('/'), ['en-GB', 'pt-BR'])).toBeNull()
    expect(addressFor(at('/'), ['de-DE', 'fr'])).toBeNull()
    expect(addressFor(at('/'), [])).toBeNull()
  })

  it('leaves a Portuguese page alone, whatever the browser speaks', () => {
    expect(addressFor(at('/pt'), ['en-US'])).toBeNull()
    expect(addressFor(at('/pt/waitlist'), ['de'])).toBeNull()
  })

  it('lets ?lang= win, so an English choice sticks in a Portuguese browser with nothing stored', () => {
    expect(addressFor(at('/?lang=en-US'), ['pt-BR'])).toBeNull()
    expect(addressFor(at('/waitlist?lang=en'), ['pt-BR'])).toBeNull()
    expect(addressFor(at('/pt?lang=en-US'), ['pt-BR'])).toBe('/?lang=en-US')
  })

  it('opens old ?lang=pt-BR links on the Portuguese page, without the tag', () => {
    expect(addressFor(at('/?lang=pt-BR'), ['en-US'])).toBe('/pt')
    expect(addressFor(at('/waitlist?lang=pt-BR&utm_source=x'), ['en-US'])).toBe('/pt/waitlist?utm_source=x')
    expect(addressFor(at('/pt?lang=pt-BR'), ['en-US'])).toBeNull()
  })

  it('ignores a language it does not know', () => {
    expect(addressFor(at('/?lang=xx'), ['pt-BR'])).toBe('/pt')
    expect(addressFor(at('/?lang=xx'), ['en-US'])).toBeNull()
  })

  it('leaves every other path alone', () => {
    expect(addressFor(at('/terms'), ['pt-BR'])).toBeNull()
    expect(addressFor(at('/anything/else'), ['pt-BR'])).toBeNull()
  })

  it('stands alone, because it is written into the page as an inline script', () => {
    const copy = new Function(`return (${addressFor.toString()})`)() as typeof addressFor
    expect(copy(at('/'), ['pt-BR'])).toBe('/pt')
    expect(copy(at('/?lang=en-US'), ['pt-BR'])).toBeNull()
  })
})
