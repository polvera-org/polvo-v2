/** Whether the backlinks panel may offer create-from-link for this status. */
export function isCreatableUnresolvedStatus(status: string): boolean {
  return status === 'unresolved' || status === 'missing'
}

function cleanLinkTarget(rawTarget: string): string {
  return rawTarget.trim().replace(/^\.\//, '').replace(/^wiki\//, '')
}

function isSafeWikiRelPath(rel: string): boolean {
  return rel
    .split('/')
    .every((part) => part !== '' && part !== '.' && part !== '..' && !part.includes('\\'))
}

function targetWithMd(clean: string): string {
  if (!clean) return ''
  return /\.md$/i.test(clean) ? clean : `${clean}.md`
}

/** Relative path under `wiki/` for a new note that would resolve `rawTarget` from `sourceUiPath`. */
export function wikiRelPathFromLinkTarget(rawTarget: string, sourceUiPath: string): string | null {
  const clean = cleanLinkTarget(rawTarget)
  const rel = targetWithMd(clean)
  if (!rel || !isSafeWikiRelPath(rel)) return null
  if (!sourceUiPath.startsWith('wiki/')) return rel
  const sourceRel = sourceUiPath.slice('wiki/'.length)
  const slash = sourceRel.lastIndexOf('/')
  const sourceDir = slash >= 0 ? sourceRel.slice(0, slash) : ''
  if (!sourceDir) return rel
  const nested = `${sourceDir}/${rel}`
  return isSafeWikiRelPath(nested) ? nested : null
}

export function wikiUiPathFromLinkTarget(rawTarget: string, sourceUiPath: string): string | null {
  const rel = wikiRelPathFromLinkTarget(rawTarget, sourceUiPath)
  return rel ? `wiki/${rel}` : null
}

export function wikiStarterTitle(uiPath: string, displayText?: string): string {
  const trimmed = displayText?.trim()
  if (trimmed) return trimmed
  const rel = uiPath.startsWith('wiki/') ? uiPath.slice('wiki/'.length) : uiPath
  const base = rel.split('/').pop()?.replace(/\.md$/i, '') ?? rel
  return base.replace(/-/g, ' ')
}

export function wikiStarterMarkdown(uiPath: string, displayText?: string): string {
  return `# ${wikiStarterTitle(uiPath, displayText)}\n`
}