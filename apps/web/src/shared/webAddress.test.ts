import { expect, it } from 'vitest'
import { webAddress } from './webAddress'

it('takes an address on the web, as the browser reads it', () => {
  expect(webAddress('HTTPS://Example.com/a b')).toBe('https://example.com/a%20b')
  // The host that is asked for is after the @, and a letter that only looks Latin shows as what it is.
  expect(new URL(webAddress('https://polvo.dev@evil.example/')!).host).toBe('evil.example')
  expect(webAddress('https://аpple.com')).toBe('https://xn--pple-43d.com/')
})

it('takes nothing else', () => {
  const others = ['javascript:alert(1)', 'java\nscript:alert(1)', 'data:text/html,x', 'blob:https://a.com/1', 'file:///etc/passwd']
  for (const text of [...others, 'other.html', '//a.com', '#end', '', 'https://', `https://a.com/${'x'.repeat(10_000)}`])
    expect(webAddress(text)).toBeNull()
})
