import {
  createSpaceFile,
  listSpaceFiles,
  readSpaceFile,
  saveSpaceFile,
  type FileEntry,
} from '../../api'
import type { Doc } from '../../shared/model'
import { fileEntryUiPath, uiPathToApi } from './spaceFilePaths'

export type FileSaveUiResult =
  | { ok: true; revision?: string; text?: string }
  | {
      ok: false
      conflict?: { current_revision: string; current_text?: string; message: string }
      error?: string
    }

export function docsFromEntries(entries: FileEntry[]): Doc[] {
  return entries
    .filter((e) => !e.is_dir)
    .map((e) => ({
      path: fileEntryUiPath(e),
      text: '',
      revision: e.revision,
      loaded: false,
    }))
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
    text: file.is_binary ? '' : (file.text ?? ''),
    revision: file.revision,
    loaded: true,
  }
}

export async function saveSpaceDoc(
  spaceId: string,
  uiPath: string,
  text: string,
  expectedRevision?: string,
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
          message: outcome.message,
        },
      }
    }
    return { ok: true, revision: outcome.revision, text }
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : 'Save failed' }
  }
}

export async function createSpaceDoc(spaceId: string, uiPath: string, text: string): Promise<Doc> {
  const ref = uiPathToApi(uiPath)
  if (!ref) throw new Error('Choose a path under wiki, skills, agents, or projects.')
  const saved = await createSpaceFile(spaceId, ref.root, ref.path, text)
  return { path: uiPath, text, revision: saved.revision, loaded: true }
}

export async function loadSkillDocs(spaceId: string, docs: Doc[]): Promise<Doc[]> {
  const pending = docs.filter((doc) => /^skills\/[^/]+\/SKILL\.md$/.test(doc.path) && !doc.loaded)
  const loaded = await Promise.all(
    pending.map((doc) => readSpaceDoc(spaceId, doc.path).catch(() => doc)),
  )
  return loaded.reduce(mergeDoc, docs)
}

export function mergeDoc(docs: Doc[], next: Doc): Doc[] {
  return docs.some((d) => d.path === next.path)
    ? docs.map((d) => (d.path === next.path ? { ...d, ...next } : d))
    : [...docs, next]
}

export function retainLoadedDocs(previous: Doc[], listed: Doc[]): Doc[] {
  return listed.map((entry) => {
    const current = previous.find((doc) => doc.path === entry.path)
    if (!current?.loaded) return entry
    if (current.revision && entry.revision && current.revision !== entry.revision) return entry
    return { ...entry, text: current.text, loaded: true, revision: current.revision ?? entry.revision }
  })
}
