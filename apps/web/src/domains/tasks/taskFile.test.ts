import { expect, it } from 'vitest'
import { bodyOf, newTask, setBody, setField, setTitle, taskId } from './taskFile'

const file = '---\nstatus: todo\norder: 2000\nowner: Ana\n---\n# Ship it\n\nFirst.\n\n- status: done\n'

it('changes one line of the frontmatter and nothing else', () => {
  expect(setField(file, 'status', 'doing')).toBe(file.replace('status: todo', 'status: doing'))
  expect(setField(file, 'order', -0.5)).toBe(file.replace('order: 2000', 'order: -0.5'))
  expect(setField(file, 'order', null)).toBe(file.replace('order: 2000\n', ''))
  expect(setField('---\nstatus: "odd" # why\n---\nText', 'status', 'done')).toBe('---\nstatus: done\n---\nText')
})

it('sets who should do a task, and removes the line again', () => {
  const assigned = file.replace('owner: Ana\n', 'owner: Ana\nassignee: ada\n')
  expect(setField(file, 'assignee', 'ada')).toBe(assigned)
  expect(setField(assigned, 'assignee', 'owner')).toBe(assigned.replace('assignee: ada', 'assignee: owner'))
  expect(setField(assigned, 'assignee', null)).toBe(file)
})

it('leaves one line where a key stands twice', () => {
  expect(setField('---\norder: 1\nstatus: todo\norder: 2\n---\n', 'order', 3)).toBe('---\norder: 3\nstatus: todo\n---\n')
})

it('adds a line that is missing, and frontmatter where there is none', () => {
  expect(setField('---\nstatus: todo\n---\n# A\n', 'order', 1000)).toBe('---\nstatus: todo\norder: 1000\n---\n# A\n')
  expect(setField('---\n---\n# A\n', 'status', 'done')).toBe('---\nstatus: done\n---\n# A\n')
  expect(setField('# A\n\nText\n', 'status', 'done')).toBe('---\nstatus: done\n---\n# A\n\nText\n')
  expect(setField('# A\n', 'order', null)).toBe('# A\n')
  // A rule at the top is text.
  expect(setField('---\n\nstatus: done\n\n---\n', 'status', 'doing')).toBe(
    '---\nstatus: doing\n---\n---\n\nstatus: done\n\n---\n',
  )
})

it('keeps the line endings of the file', () => {
  const windows = file.replaceAll('\n', '\r\n')
  expect(setField(windows, 'status', 'done')).toBe(windows.replace('status: todo', 'status: done'))
  expect(setTitle(windows, 'New')).toBe(windows.replace('Ship it', 'New'))
  expect(setBody(windows, 'Text')).toBe('---\r\nstatus: todo\r\norder: 2000\r\nowner: Ana\r\n---\r\n# Ship it\r\n\r\nText\r\n')
})

it('changes the title, or adds one', () => {
  expect(setTitle(file, 'Costs $& more')).toBe(file.replace('Ship it', () => 'Costs $& more'))
  expect(setTitle('Intro\n# Old\nText', 'New')).toBe('Intro\n# New\nText')
  expect(setTitle('---\nstatus: todo\n---\nText\n', 'New')).toBe('---\nstatus: todo\n---\n# New\n\nText\n')
  expect(setTitle('', 'New')).toBe('# New\n')
})

it('reads and writes the description under the title', () => {
  expect(bodyOf(file)).toBe('First.\n\n- status: done')
  expect(bodyOf('# Only a title')).toBe('')
  expect(bodyOf('---\nstatus: todo\n---\nNo title\n')).toBe('No title')
  expect(bodyOf('Intro\n\n# Later\n')).toBe('Intro\n\n# Later')
  expect(setBody(newTask('A', 1), 'Text')).toBe('---\nstatus: todo\norder: 1\n---\n# A\n\nText\n')
  expect(setBody('# A\nText', 'More')).toBe('# A\nMore\n')
  expect(setBody('# A', 'Text')).toBe('# A\n\nText\n')
})

it.each([file, '# A', '# A\n', '# A\n\n', '# A\nx', '', 'x', '---\nstatus: todo\n---', '---\nstatus: todo\n---\nx\n'])(
  'gives back the description it was given: %j',
  (text) => {
    expect(setBody(text, bodyOf(text))).toBe(text)
    for (const body of ['one', 'one\n\ntwo', '\none', 'one\n', '## Part\n\ntwo']) expect(bodyOf(setBody(text, body))).toBe(body)
  },
)

it('names the file of a new task', () => {
  expect(taskId('Fix the login!', new Set())).toBe('fix-the-login')
  expect(taskId('Fix the login!', new Set(['fix-the-login', 'fix-the-login-2']))).toBe('fix-the-login-3')
  expect(taskId('Configuração às 9h', new Set())).toBe('configuracao-as-9h')
  expect(taskId('日本', new Set())).toBe('task')
  expect(taskId('word '.repeat(30), new Set()).length).toBeLessThanOrEqual(48)
  expect(taskId('x'.repeat(90), new Set())).toBe('x'.repeat(48))
})
