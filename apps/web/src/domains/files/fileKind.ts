/** A saved workflow of the space: `workflows/<name>.yaml`. */
export const isWorkflow = (path: string) => /^workflows\/[^/]+\.ya?ml$/i.test(path)

/** A page of HTML, shown in a frame of its own. */
export const isPage = (path: string) => /\.html?$/i.test(path)

/** Markdown and a page read better drawn than as text, and a workflow as its graph. */
export const hasPreview = (path: string) =>
  /\.(?:md|markdown|plan)$/i.test(path) || isWorkflow(path) || isPage(path)

/** Markdown is written as a document. A plan is a form for agents, so it stays text. */
export const hasVisualEditor = (path: string) => /\.(?:md|markdown)$/i.test(path)
