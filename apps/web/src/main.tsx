import { createRoot } from 'react-dom/client'
import './character/tokens.css'
import './app/shell.css'
import './ui/ui.css'
import { BackendProvider } from './domains/backend/BackendProvider'
import { PlanRunsProvider } from './domains/plans/PlanRunsProvider'
import { App } from './app/App'

createRoot(document.getElementById('root')!).render(
  <BackendProvider>
    <PlanRunsProvider>
      <App />
    </PlanRunsProvider>
  </BackendProvider>,
)
