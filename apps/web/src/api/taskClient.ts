import { requestJson } from './client'

export type TaskStatus = 'todo' | 'doing' | 'done'

/** A chat whose agent moved a task to another status. */
export interface TaskChat {
  thread_id: string
  agent_id: string
  /** Missing once the chat is deleted. */
  title?: string
  /** When it last did. */
  at: string
}

/** A task of the space, read from `tasks/<id>/<id>.md`. */
export interface TaskSummary {
  id: string
  title: string
  status: TaskStatus
  /** What the file says, if that is no known status. The task then counts as `todo`. */
  unknown_status?: string
  /** The priority in its status: the smallest number is first, and a task without one is last. */
  order?: number
  /** Who should do it, as the file says: the id of an agent, `owner`, or a name nobody has. */
  assignee?: string
  /** When the task or its comments last changed. */
  updated_at: string
  comments: number
  /** The latest first. Missing if no chat is known to have moved it. */
  chats?: TaskChat[]
}

export interface TaskListResponse {
  v: number
  space_id: string
  tasks: TaskSummary[]
}

const tasksUrl = (spaceId: string) => `/api/v1/spaces/${encodeURIComponent(spaceId)}/tasks`

/** Doing, then todo, each by priority, then done with the latest first. */
export async function listTasks(spaceId: string): Promise<TaskSummary[]> {
  return (await requestJson<TaskListResponse>(tasksUrl(spaceId), { method: 'GET' })).tasks
}

/** Adds a comment of the owner. */
export async function commentOnTask(spaceId: string, id: string, text: string): Promise<void> {
  await requestJson(`${tasksUrl(spaceId)}/${encodeURIComponent(id)}/comments`, {
    method: 'POST',
    body: JSON.stringify({ text }),
  })
}

/** Deletes a task with its comments and files. */
export async function deleteTask(spaceId: string, id: string): Promise<void> {
  await requestJson(`${tasksUrl(spaceId)}/${encodeURIComponent(id)}`, { method: 'DELETE' })
}
