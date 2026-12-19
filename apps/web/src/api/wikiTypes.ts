export interface WikiRenamePatch {
  path: string
  expected_revision: string
  updated_text: string
}

export interface WikiRenamePreviewResponse {
  v: number
  space_id: string
  from: string
  to: string
  patches: WikiRenamePatch[]
}

export interface WikiRenameApplyResponse {
  v: number
  space_id: string
  paths: string[]
}
