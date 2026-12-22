import { expect, it } from 'vitest'
import { readComments } from './readComments'

it('reads comments, and shows what is none as it is', () => {
  const lines = [
    '{"by":"owner","at":"2026-01-02T03:04:05Z","text":"Hi\\n\\nthere\\n"}',
    '{"by":"polvo","at":"soon","text":"No time"}\r',
    '',
    '{"by":"polvo","text":',
    '{"text":"nobody"}',
    'null',
  ]
  expect(readComments(lines.join('\n'))).toEqual([
    { by: 'owner', at: '2026-01-02T03:04:05Z', text: 'Hi\n\nthere' },
    { by: 'polvo', text: 'No time' },
    { raw: '{"by":"polvo","text":' },
    { raw: '{"text":"nobody"}' },
    { raw: 'null' },
  ])
})
