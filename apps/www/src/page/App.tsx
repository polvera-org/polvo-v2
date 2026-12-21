import { useCallback } from 'react'
import type { Content } from '../content/en'
import { I18nProvider } from '../i18n'
import type { SaveStep } from '../waitlist/client'
import { useWaitlist, WaitlistProvider } from '../waitlist/useWaitlist'
import { Cases } from './Cases'
import { Hero } from './Hero'
import { Nav } from './Nav'
import { Faq, Final, Folders, Footer, How, More, Safety } from './sections'
import { Team } from './Team'

const title = (t: Content) => t.meta.title

/** The landing page: the sections in the order they are read. */
export function App({ save }: { save: SaveStep }) {
  return (
    <I18nProvider title={title}>
      <WaitlistProvider save={save}>
        <Landing />
      </WaitlistProvider>
    </I18nProvider>
  )
}

function Landing() {
  const { arriveBy } = useWaitlist()
  /* the nav's button leads to the form at the end of the page, and puts the cursor in it */
  const toForm = useCallback(() => {
    arriveBy('nav')
    document.getElementById('join')?.scrollIntoView({ block: 'center' })
    document.querySelector<HTMLInputElement>('#join input[type="email"]')?.focus({ preventScroll: true })
  }, [arriveBy])
  return (
    <>
      <Nav home onJoin={toForm} />
      <main id="main">
        <Hero />
        <How />
        <Team />
        <Folders />
        <Safety />
        <Cases />
        <More />
        <Faq />
        <Final />
      </main>
      <Footer />
    </>
  )
}
