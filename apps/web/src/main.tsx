import { createRoot } from 'react-dom/client'
import './character/tokens.css'
import './app/shell.css'
import { LiveBackendProvider } from './domains/chat/LiveChatPane'
import { App } from './app/App'

createRoot(document.getElementById('root')!).render(
  <LiveBackendProvider>
    <App />
  </LiveBackendProvider>,
)