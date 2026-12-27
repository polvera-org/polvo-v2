import { createRoot } from 'react-dom/client'
import './character/tokens.css'
import './app/shell.css'
import './ui/ui.css'
import { BackendProvider } from './domains/backend/BackendProvider'
import { App } from './app/App'
import { AskTab, isAskTab } from './shared/OpenAddress'
// Last: it changes what the styles above set.
import './app/phone.css'

createRoot(document.getElementById('root')!).render(
  isAskTab() ? (
    <AskTab />
  ) : (
    <BackendProvider>
      <App />
    </BackendProvider>
  ),
)
