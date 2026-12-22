import { useCallback } from 'react'
import { useWaitlist } from '../waitlist/useWaitlist'
import { Hero } from './Hero'
import { Nav } from './Nav'
import { Faq, Final, Folders, Footer, How, Invite, More, Safety } from './sections'
import { Team } from './Team'

/** The landing page: the sections in the order they are read. */
export function Landing() {
  const { arriveBy } = useWaitlist()
  /* a button elsewhere on the page leads to the form at the end, and puts the cursor in it */
  const toForm = useCallback(
    (button: string) => {
      arriveBy(button)
      document.getElementById('join')?.scrollIntoView({ block: 'center' })
      document.querySelector<HTMLInputElement>('#join input[type="email"]')?.focus({ preventScroll: true })
    },
    [arriveBy],
  )
  return (
    <>
      <Nav home onJoin={() => toForm('nav')} />
      <main id="main">
        <Hero />
        <How />
        <Team />
        <Folders />
        <Safety />
        <Invite onJoin={() => toForm('mid')} />
        <More />
        <Faq />
        <Final />
      </main>
      <Footer />
    </>
  )
}
