import { createRoot } from 'react-dom/client'
import './character/tokens.css'
import './app/shell.css'
import { LiveBackendProvider } from './domains/chat/LiveChatPane'
import { PlanRunsProvider } from './domains/plans/PlanRunsProvider'
import { App } from './app/App'

createRoot(document.getElementById('root')!).render(
  <LiveBackendProvider>
    <PlanRunsProvider>
      <App />
    </PlanRunsProvider>
  </LiveBackendProvider>,
)
