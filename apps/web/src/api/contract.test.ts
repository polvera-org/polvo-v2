import { readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import ts from 'typescript'
import { expect, it } from 'vitest'

const examples = 'contracts/v1/examples'

/** The type of each contract example. Names come from `api/index.ts`. */
const types: Record<string, string> = {
  'activity.json': 'ActivityResponse',
  'arms.code.json': 'ArmCodeResponse',
  'arms.join.json': '{ code: string; name: string }',
  'arms.joined.json': '{ v: number; token: string }',
  'arms.list.json': 'ArmsResponse',
  'arms.workbenches.json': 'WorkbenchesResponse',
  'auth.status.json': 'AuthStatus',
  'cancel-ack.json': 'CancelAck',
  'cancel.json': 'CancelCommand',
  'delegations.list.json': 'DelegationsResponse',
  'error.forbidden_origin.json': 'ApiErrorEnvelope',
  'error.provider_check_failed.json': 'ApiErrorEnvelope',
  'error.provider_key_missing.json': 'ApiErrorEnvelope',
  'error.request_conflict.json': 'ApiErrorEnvelope',
  'error.revision_conflict.json':
    "ApiErrorEnvelope & Pick<RevisionConflictResult, 'current_revision' | 'current_text'>",
  'error.run_active.json': 'ApiErrorEnvelope',
  'error.sandbox_unavailable.json': 'ApiErrorEnvelope',
  'error.thread_not_found.json': 'ApiErrorEnvelope',
  'error.too_many_attempts.json': 'ApiErrorEnvelope',
  'error.unauthorized.json': 'ApiErrorEnvelope',
  'event.agent_files.synced.json': 'EventEnvelope<AgentFilesSyncedData>',
  'event.agents.changed.json': 'EventEnvelope<null>',
  'event.arms.changed.json': 'EventEnvelope<null>',
  'event.files.changed.json': 'EventEnvelope<null>',
  'event.limits.changed.json': 'EventEnvelope<null>',
  'event.message.completed.json': 'EventEnvelope<MessageCompletedData>',
  'event.message.created.json': 'EventEnvelope<MessageCreatedData>',
  'event.message.delta.json': 'EventEnvelope<MessageDeltaData>',
  'event.projects.changed.json': 'EventEnvelope<null>',
  'event.queue.changed.json': 'EventEnvelope<QueueChangedData>',
  'event.run.finished.json': 'EventEnvelope<RunFinishedData>',
  'event.run.queued.json': 'EventEnvelope<RunQueuedData>',
  'event.run.started.json': 'EventEnvelope<RunStartedData>',
  'event.run.usage.json': 'EventEnvelope<RunUsageData>',
  'event.tasks.changed.json': 'EventEnvelope<null>',
  'event.tool.finished.json': 'EventEnvelope<ToolFinishedData>',
  'event.tool.started.json': 'EventEnvelope<ToolStartedData>',
  'event.workflows.changed.json': 'EventEnvelope<null>',
  'file.read.json': 'FileReadResponse',
  'folders.list.json': 'FolderListResponse',
  'oauth.session.json': '{ v: number; session: OAuthSession }',
  'profile.json': 'OwnerProfileResponse',
  'send-ack.json': 'SendAck',
  'send-ack.queued.json': 'QueuedAck',
  'send.json': 'SendCommand',
  'snapshot.json': 'ThreadSnapshot',
  'tasks.list.json': 'TaskListResponse',
  'trace.json': 'RunTrace',
  'usage.summary.json': 'SpaceUsageSummaryResponse',
  'wiki.graph.json': 'WikiGraphResponse',
  'wiki.search.json': 'WikiSearchResponse',
  'wiki-search.setup.json': 'WikiSearchSetup',
  'workflows.runs.json': 'WorkflowRunsResponse',
}

/** Type errors when `json` is assigned to `type`: a missing, unknown or wrongly typed field. */
function typeErrors(entries: { type: string; json: string }[]): string[] {
  // JSON is a TypeScript literal, so the compiler checks each example like handwritten code.
  const source = entries.map(({ type, json }) => `;(${json}) satisfies ${type}`).join('\n')
  const names = [...new Set(entries.flatMap(({ type }) => type.match(/\b[A-Z]\w+/g) ?? []))]
    .filter((name) => name !== 'Pick')
  const file = resolve('apps/web/src/api/contract-examples.ts')
  const options: ts.CompilerOptions = {
    strict: true,
    noEmit: true,
    skipLibCheck: true,
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    types: ['vite/client'],
  }
  const host = ts.createCompilerHost(options)
  const readSource = host.getSourceFile
  host.getSourceFile = (path, target) =>
    path === file
      ? ts.createSourceFile(path, `import type { ${names} } from './index'\n${source}`, target)
      : readSource(path, target)
  const program = ts.createProgram([file], options, host)
  return ts
    .getPreEmitDiagnostics(program, program.getSourceFile(file))
    .map((problem) => ts.flattenDiagnosticMessageText(problem.messageText, '\n'))
}

it('gives every contract example a type', () => {
  expect(readdirSync(examples).sort()).toEqual(Object.keys(types).sort())
})

it('matches every contract example', () => {
  const entries = Object.entries(types).map(([name, type]) => ({
    type,
    json: readFileSync(join(examples, name), 'utf8'),
  }))
  expect(typeErrors(entries)).toEqual([])
}, 30_000)

it('reports missing, unknown and wrongly typed fields', () => {
  expect(typeErrors([{ type: 'RunStartedData', json: '{}' }])).toHaveLength(1)
  expect(typeErrors([{ type: 'RunStartedData', json: '{"run_id": "a", "extra": 1}' }])).toHaveLength(1)
  expect(typeErrors([{ type: 'RunFinishedData', json: '{"outcome": "done"}' }])).toHaveLength(1)
}, 30_000)
