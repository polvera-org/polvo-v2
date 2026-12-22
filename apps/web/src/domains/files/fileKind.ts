/** Markdown reads better drawn than as text. */
export const hasPreview = (path: string) => /\.(?:md|markdown|plan)$/i.test(path)

/** Markdown is written as a document. A plan is a form for agents, so it stays text. */
export const hasVisualEditor = (path: string) => /\.(?:md|markdown)$/i.test(path)
