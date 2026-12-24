import {
  createSpaceFile,
  deleteSpaceFile,
  listSpaceFiles,
  PolvoApiError,
  readSpaceFile,
  saveSpaceFile,
  type FileEntry,
} from '../../api'
import type { Doc, FileSaveUiResult } from '../../shared/model'
import { fileEntryUiPath, uiPathToApi } from './spaceFilePaths'

export function docsFromEntries(entries: FileEntry[]): Doc[] {
  return entries.map((e) => ({ path: fileEntryUiPath(e), text: '', loaded: false }))
}

export async function listSpaceDocs(spaceId: string): Promise<Doc[]> {
  const res = await listSpaceFiles(spaceId)
  return docsFromEntries(res.entries)
}

export async function readSpaceDoc(spaceId: string, uiPath: string): Promise<Doc> {
  const ref = uiPathToApi(uiPath)
  if (!ref) throw new Error('Unsupported file path')
  const file = await readSpaceFile(spaceId, ref.root, ref.path)
  return {
    path: uiPath,
    text: file.text ?? '',
    revision: file.revision,
    loaded: true,
    ...(file.is_binary && { binary: true }),
  }
}

export async function saveSpaceDoc(
  spaceId: string,
  uiPath: string,
  text: string,
  expectedRevision: string,
): Promise<FileSaveUiResult> {
  const ref = uiPathToApi(uiPath)
  if (!ref) return { ok: false, error: 'Unsupported file path' }
  try {
    const outcome = await saveSpaceFile(spaceId, ref.root, ref.path, text, expectedRevision)
    if (outcome.conflict) {
      return {
        ok: false,
        conflict: {
          current_revision: outcome.current_revision,
          current_text: outcome.current_text,
        },
      }
    }
    return { ok: true, revision: outcome.revision }
  } catch (err) {
    const unreachable = err instanceof PolvoApiError && err.mapped.code === 'network_error'
    return { ok: false, unreachable, error: err instanceof Error ? err.message : 'Save failed' }
  }
}

export async function createSpaceDoc(spaceId: string, uiPath: string, text: string): Promise<Doc> {
  const ref = uiPathToApi(uiPath)
  if (!ref) throw new Error('Choose a path under wiki, tasks, skills, agents, or projects.')
  const saved = await createSpaceFile(spaceId, ref.root, ref.path, text)
  return { path: uiPath, text, revision: saved.revision, loaded: true }
}

export async function deleteSpaceDoc(spaceId: string, uiPath: string): Promise<void> {
  const ref = uiPathToApi(uiPath)
  if (!ref) throw new Error('Unsupported file path')
  await deleteSpaceFile(spaceId, ref.root, ref.path)
}

/** Lists the files, and reads again the open ones and the skills. `previous` gives the known files. */
export async function reloadSpaceDocs(spaceId: string, previous: () => Doc[]): Promise<Doc[]> {
  const listed = await listSpaceDocs(spaceId)
  const loaded = loadedByPath(previous())
  return Promise.all(
    listed.map(async (doc) => {
      const current = loaded.get(doc.path)
      if (!current && !/^skills\/[^/]+\/SKILL\.md$/.test(doc.path)) return doc
      const next = await readSpaceDoc(spaceId, doc.path).catch(() => current ?? doc)
      return current && current.revision === next.revision ? current : next
    }),
  )
}

/** The reloaded list, with the text of files that were opened while it loaded. */
export function keepLoadedDocs(previous: Doc[], reloaded: Doc[]): Doc[] {
  const loaded = loadedByPath(previous)
  return reloaded.map((doc) => (doc.loaded ? doc : (loaded.get(doc.path) ?? doc)))
}

const loadedByPath = (docs: Doc[]) => new Map(docs.filter((d) => d.loaded).map((d) => [d.path, d]))

/** Adds the deleted files that still have a draft. They have no revision. */
export function withDeletedDrafts(docs: Doc[], draftPaths: string[]): Doc[] {
  // Without a list, nobody knows what was deleted.
  if (!docs.length) return docs
  const deleted = draftPaths.filter((path) => !docs.some((doc) => doc.path === path))
  if (!deleted.length) return docs
  return [...docs, ...deleted.map((path) => ({ path, text: '', revision: '', loaded: true }))].sort((a, b) =>
    a.path < b.path ? -1 : 1,
  )
}

export function mergeDoc(docs: Doc[], next: Doc): Doc[] {
  return docs.some((d) => d.path === next.path)
    ? docs.map((d) => (d.path === next.path ? next : d))
    : [...docs, next]
}
