import { createContext } from 'react'
import type { Doc } from '../../shared/model'

/** The files of the space, for the cards in the chats. Empty while the list loads. */
export const FilesContext = createContext<Doc[]>([])
