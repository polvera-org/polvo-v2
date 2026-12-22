/**
 * Splits the YAML at the top of a Markdown file from the rest. `frontmatter` is exactly what the
 * file starts with, so `frontmatter + body` is the file, and `yaml` is what stands between its lines.
 * An empty line after the first `---` makes it a rule in the text.
 */
export function splitFrontmatter(text: string): { frontmatter: string; yaml?: string; body: string } {
  const match = /^\uFEFF?---\r?\n(?!\r?\n)([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(text)
  const frontmatter = match?.[0] ?? ''
  return { frontmatter, yaml: match?.[1], body: text.slice(frontmatter.length) }
}
