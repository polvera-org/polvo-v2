import { describe, expect, it } from 'vitest'
import { FORM } from '../waitlist/form'
import { en } from './en'
import { pt } from './pt'

/** Every path to a piece of text or a function, such as `faq.items.0.q`. */
function paths(value: unknown, at = ''): string[] {
  if (value === null || typeof value !== 'object') return [at]
  return Object.entries(value).flatMap(([key, child]) => paths(child, at ? `${at}.${key}` : key))
}

describe('the two languages', () => {
  it('have the same pieces of text', () => {
    expect(paths(pt).sort()).toEqual(paths(en).sort())
  })

  it('leave nothing empty', () => {
    for (const content of [en, pt]) {
      const empty = paths(content).filter((path) => path.split('.').reduce<unknown>((at, key) => (at as Record<string, unknown>)[key], content) === '')
      expect(empty).toEqual([])
    }
  })
})

describe('the waitlist form', () => {
  const asked = FORM.fields.filter((field) => field.name !== 'email')

  it.each([
    ['en-US', en],
    ['pt-BR', pt],
  ])('has a %s label for every question and every option', (_name, content) => {
    for (const field of asked) {
      const words = content.waitlist.fields[field.name]
      expect(words?.label, field.name).toBeTruthy()
      for (const option of field.options ?? []) expect(words.options?.[option.value], `${field.name}.${option.value}`).toBeTruthy()
    }
  })

  it('has a title for every step after the email', () => {
    for (const step of FORM.steps.slice(1)) {
      expect(en.waitlist.stepTitles[step.step]).toBeTruthy()
      expect(pt.waitlist.stepTitles[step.step]).toBeTruthy()
    }
  })

  it('labels no question or option the form does not have', () => {
    for (const content of [en, pt]) {
      for (const [name, words] of Object.entries(content.waitlist.fields)) {
        const field = asked.find((f) => f.name === name)
        expect(field, name).toBeDefined()
        const values = (field?.options ?? []).map((o) => o.value)
        for (const value of Object.keys(words.options ?? {})) expect(values, `${name}.${value}`).toContain(value)
      }
    }
  })
})
