import { useMemo } from 'react'
import { Code } from '../../shared/Code'
import '../../shared/markdown/markdown.css'
import type { Agent, Doc, Open } from '../../shared/model'
import { readWorkflow } from './flow'
import { WorkPlan } from './WorkPlan'

/** A saved workflow: its steps as the graph of a plan, then the file. */
export function WorkflowDocument({ doc, docs, agents, open }: { doc: Doc; docs: Doc[]; agents: Agent[]; open: Open }) {
  const name = doc.path.replace(/^.*\//, '').replace(/\.ya?ml$/i, '')
  const flow = useMemo(() => readWorkflow(doc.text, name), [doc.text, name])
  return (
    <>
      {'error' in flow ? (
        <p className="flow-error" role="alert">
          {flow.error} Choose Edit to correct the workflow.
        </p>
      ) : (
        <WorkPlan {...flow} docs={docs} agents={agents} open={open} />
      )}
      <pre data-source="Workflow">
        <Code text={doc.text} language="yaml" />
      </pre>
    </>
  )
}
