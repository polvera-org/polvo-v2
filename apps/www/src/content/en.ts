/* Every word of the page in English (United States). The same shape as pt.ts. */
import type { AgentId } from '../cast'

export interface Scenario {
  id: string
  /** The name on the job button. */
  label: string
  /** What the visitor's stand-in asks for. */
  ask: string
  /** The main agent's first tool line, in the words the app uses. */
  lookup: string
  /** The main agent, as it proposes the plan. */
  plan: string
  /** The project folder the work lands in. */
  folder: string
  planFile: string
  /** A task that `waits` starts when the ones before it are done; the others start together. */
  tasks: { agent: AgentId; title: string; file: string; waits?: boolean }[]
  /** The main agent, when everything is done. */
  done: string
  /** The file opened beside the chat at the end: `# ` and `## ` headings, `- ` items, paragraphs. */
  result: { file: string; lines: string[] }
}

export interface FieldWords {
  label: string
  help?: string
  placeholder?: string
  options?: Record<string, string>
}

export const en = {
  meta: {
    title: 'Polvo: a team of AI agents on your own computer',
    description:
      'Ask once. A main agent plans the job, hands the parts to teammates, and the work lands as real files in your folders. Polvo runs on your own computer.',
    waitlistTitle: 'Join the Polvo waitlist',
    waitlistDescription: 'Polvo is a team of AI agents that works in your real folders, on your own computer. Leave your email for early access.',
    /** On the picture that link previews show. */
    cardLine: 'A team of AI agents on your own computer.',
  },
  nav: {
    home: 'Polvo, home',
    links: [
      { href: '#how', label: 'How it works' },
      { href: '#team', label: 'The team' },
      { href: '#safety', label: 'Safety' },
      { href: '#faq', label: 'FAQ' },
    ],
    join: 'Join the waitlist',
    joinShort: 'Join',
    language: 'Language',
    theme: 'Switch between light and dark',
    skip: 'Skip to content',
  },
  hero: {
    eyebrow: 'A team of AI agents, on your own computer',
    title: ['One request.', 'A whole team on it.'],
    lede: 'Ask once. A main agent plans the job, hands the parts to teammates, and the work lands as real files in your folders.',
    requirements: 'Early access. Mac (Apple Silicon) and Linux. Bring your own AI account.',
    jobs: 'Pick a job and watch',
    sceneCaption: 'An illustration of Polvo at work.',
    replay: 'Replay',
  },
  app: {
    files: 'Files',
    you: 'You',
    composer: 'Message Polvo…',
    ask: 'Go?',
    go: 'Go.',
    planMeta: (tasks: number, agents: number, percent: number) => `${tasks} tasks · ${agents} agents · ${percent}%`,
    viewPlan: 'View plan',
    status: { idle: 'Idle', working: 'Working', ready: 'Ready' },
    folders: ['Agents', 'Skills', 'Wiki'],
    history: 'History',
    /** What a screen reader hears in place of the drawn scene. */
    alt: (s: Scenario) =>
      `Illustration of the Polvo app. You ask: “${s.ask}” The main agent, Polvo, proposes a plan with ${s.tasks.length} tasks and asks before it starts: ${s.tasks
        .map((t) => t.title)
        .join('; ')}. You answer “Go.” The teammates work, the files ${s.tasks.map((t) => t.file).join(', ')} appear in the folder ${s.folder}, and ${s.result.file} opens beside the chat.`,
  },
  roles: {
    polvo: 'Main agent',
    mila: 'Researcher',
    pena: 'Writer',
    pixel: 'Web designer',
    vero: 'Reviewer',
    ayan: 'Developer',
  } satisfies Record<AgentId, string>,
  scenarios: [
    {
      id: 'newsletter',
      label: 'Launch a newsletter',
      ask: 'Launch my coffee newsletter: research the readers, write the first issue and build a signup page.',
      lookup: 'Searching the wiki for “newsletter”',
      plan: 'Here’s the plan. The three parts can run at the same time.',
      folder: 'newsletter',
      planFile: 'launch.plan',
      tasks: [
        { agent: 'mila', title: 'Research the readers', file: 'readers.md' },
        { agent: 'pena', title: 'Write the first issue', file: 'issue-01.md' },
        { agent: 'pixel', title: 'Build the signup page', file: 'signup.html' },
      ],
      done: 'Done. The research, the first issue and the signup page are in your newsletter folder.',
      result: {
        file: 'issue-01.md',
        lines: [
          '# Slow Pour · Issue 1',
          'Hello, and welcome. Every Friday: one coffee worth buying, one way to brew it, and one thing you can skip.',
          '## This week',
          '- An Ethiopian natural that tastes like blueberries',
          '- French press in four minutes',
          '- Why “espresso roast” on the bag means little',
        ],
      },
    },
    {
      id: 'research',
      label: 'Size up a market',
      ask: 'I want to sell a planner for freelancers. Who else sells one, what do they charge, and where is the gap?',
      lookup: 'Searching the wiki for “planner”',
      plan: 'Here’s the plan. Mila goes first, so the facts are checked before you read them.',
      folder: 'planner-research',
      planFile: 'market.plan',
      tasks: [
        { agent: 'mila', title: 'Find competitors and prices', file: 'competitors.md' },
        { agent: 'vero', title: 'Check every number and link', file: 'sources.md', waits: true },
        { agent: 'pena', title: 'Write a one-page summary', file: 'summary.md', waits: true },
      ],
      done: 'Done. Start with summary.md: there’s a gap at the low end. Every claim links to a source.',
      result: {
        file: 'summary.md',
        lines: [
          '# Planners for freelancers: where the gap is',
          'Six products sell today. Five cost $12 to $29 a month and are built for agencies.',
          '## The gap',
          '- Nothing under $10 for people who work alone',
          '- Only one keeps track of unpaid invoices',
          'Sources are in competitors.md, checked in sources.md.',
        ],
      },
    },
    {
      id: 'notes',
      label: 'Tidy my notes',
      ask: 'My meeting notes are a mess. Sort them into one clean page per client, and list what I still owe.',
      lookup: 'Looking through the files',
      plan: 'I found 38 notes. Here’s the plan, one step after the other.',
      folder: 'client-notes',
      planFile: 'tidy-notes.plan',
      tasks: [
        { agent: 'mila', title: 'Group the notes by client', file: 'clients/index.md' },
        { agent: 'pena', title: 'Rewrite each one as a clean page', file: 'clients/acme.md', waits: true },
        { agent: 'vero', title: 'Link the pages and list open tasks', file: 'open-tasks.md', waits: true },
      ],
      done: 'Done. Each client has a page, the pages link to each other, and open-tasks.md lists what’s still owed.',
      result: {
        file: 'clients/acme.md',
        lines: [
          '# Acme',
          'Monthly retainer since March. Main contact: Dana.',
          '## Open tasks',
          '- Send the third-quarter report',
          '- Confirm the files for the new logo',
          'See also open-tasks.md and clients/index.md.',
        ],
      },
    },
    {
      id: 'bug',
      label: 'Fix a bug in my app',
      ask: 'The checkout button does nothing on phones. Find out why, fix it and make sure it stays fixed.',
      lookup: 'Searching the files for “checkout”',
      plan: 'I can see where to look. Here’s the plan: find it, fix it, check the fix.',
      folder: 'shop',
      planFile: 'checkout-fix.plan',
      tasks: [
        { agent: 'mila', title: 'Reproduce the bug', file: 'notes/checkout-bug.md' },
        { agent: 'ayan', title: 'Fix it and add a test', file: 'src/checkout.js', waits: true },
        { agent: 'vero', title: 'Review the change', file: 'notes/review.md', waits: true },
      ],
      done: 'Fixed. A tap handler was missing on small screens. The tests pass and the review is in notes/.',
      result: {
        file: 'notes/review.md',
        lines: [
          '# Review: checkout fix',
          'The button ignored taps because its handler only listened for mouse clicks.',
          '## What changed',
          '- src/checkout.js: one handler for taps and clicks',
          '- A new test covers phones',
          'All tests pass.',
        ],
      },
    },
  ] as Scenario[],
  how: {
    title: 'How it works',
    steps: [
      { title: 'Ask in plain words', text: 'Drop in files, or point the team at a folder.' },
      { title: 'Say go to the plan', text: 'The main agent splits the job and asks before work starts.' },
      { title: 'Get real files', text: 'Up to three teammates work at once, in your own folders.' },
    ],
  },
  team: {
    eyebrow: 'The team',
    title: 'Agents with names, faces and jobs.',
    lede: 'You start with one main agent. Add teammates yourself, or ask it to create one. Each has a personality you can read and edit, its own skills, and the model you choose for it.',
    note: 'A sample team. Yours can be anything.',
    pick: 'Meet the team',
    personality: 'Personality',
    skills: 'Skills',
    souls: {
      polvo: 'I keep the whole job in view. I plan, hand each part to whoever does it best, and tell you plainly where things stand.',
      mila: 'I read widely before I answer, and I always say where a fact came from.',
      pena: 'I write the way you talk. Short sentences, no filler, your voice.',
      pixel: 'I build small pages that load fast and look right on a phone.',
      vero: 'I check the work before you see it: facts, numbers, broken links.',
      ayan: 'I fix one thing at a time, and I run the tests before I say it’s done.',
    } satisfies Record<AgentId, string>,
    skillsOf: {
      polvo: ['planning', 'hand-offs'],
      mila: ['web-research', 'source-notes'],
      pena: ['house-style', 'newsletter'],
      pixel: ['landing-page', 'brand-kit'],
      vero: ['fact-check', 'code-review'],
      ayan: ['testing', 'git'],
    } satisfies Record<AgentId, string[]>,
  },
  folders: {
    eyebrow: 'Real folders',
    title: 'Your files stay your files.',
    lede: 'Agents work in the folders you already have, not in hidden copies. What they write shows up on your disk right away, in formats any app can open.',
    inPolvo: 'In Polvo',
    onDisk: 'On your computer',
    same: 'Same folder. Same files.',
    points: [
      { title: 'Nothing to import or export', text: 'Add a folder as a project and the team works right there.' },
      {
        title: 'The team keeps its own history',
        text: 'Its notes, skills and settings are kept in Git, so every change is recorded. Your project folders are left exactly as they are.',
      },
    ],
    columns: { name: 'Name', modified: 'Modified' },
    justNow: 'Just now',
  },
  safety: {
    eyebrow: 'Safety',
    title: 'Free to work. Inside clear limits.',
    lede: 'Agents work inside a sandbox: an isolated container on your machine. Inside, they use the tools they need without asking you about every step. Outside, they can’t touch what you didn’t hand over.',
    points: [
      { title: 'Only the folders you add', text: 'An agent sees the project folders you gave it and the team’s shared notes. Nothing else on your computer.' },
      { title: 'Your accounts, your call', text: 'Keys are stored encrypted on your machine, and you can switch off internet access for a whole space.' },
      { title: 'Nothing about it changes without you', text: 'When an agent wants to rewrite its own personality or settings, you get a proposal to accept or reject.' },
    ],
    plainLabel: 'In plain words',
    plain: 'Inside its sandbox, an agent can use the internet and the accounts you gave it. Give each one only what its job needs.',
    diagram: {
      computer: 'Your computer',
      sandbox: 'Sandbox',
      attached: ['newsletter', 'shop', 'wiki'],
      outside: ['Documents', 'Photos', 'Finances'],
      alt: 'Diagram: on your computer, the agents work inside a sandbox that holds only the project folders you added (newsletter and shop) and the team’s wiki. Documents, Photos and Finances stay outside, out of reach.',
    },
  },
  invite: {
    title: 'Polvo is in early access.',
    text: (version: string) => `Version ${version} runs today on Macs with Apple Silicon and on Linux. Join the list and we’ll email you when early access opens for you.`,
  },
  more: {
    eyebrow: 'The workspace',
    title: 'One workspace for the whole job.',
    cards: {
      wiki: { title: 'A wiki of linked notes', text: 'What the team learns goes into notes that link to each other. Agents can search them when a job starts.' },
      skills: { title: 'Skills you teach once', text: 'A skill is a folder of instructions. Write it once, hand it to any agent.' },
      models: {
        title: 'Bring your own models',
        text: 'Sign in with ChatGPT, Claude Code or Antigravity, or add a key from OpenAI, OpenRouter, OpenCode Go or SubQ. Each agent gets the model that suits its job.',
      },
    },
    note: { path: 'wiki/readers.md', title: 'Who reads coffee newsletters', text: 'Home brewers who buy beans online. They open on Friday mornings. See [[pricing]] and [[tone-of-voice]].' },
    skillFile: ['# House style', 'Short sentences.', 'No exclamation marks.', 'Say “you”, never “users”.'],
    signIn: 'Sign in',
    apiKey: 'API key',
    phone: 'Set it up on your own server and the same workspace opens on your phone.',
  },
  faq: {
    eyebrow: 'Questions',
    title: 'Straight answers.',
    items: [
      {
        q: 'What is Polvo?',
        a: 'A workspace for a team of AI agents. It’s one program that you run on your own computer or server and open in the browser. You chat with a main agent; it plans the work and hands parts to other agents. What they make is saved as files in your folders.',
      },
      {
        q: 'Who is it for?',
        a: 'People who build things with AI: sites, content, research, small products. You don’t have to be a programmer to use it, and agents can write and run code when a job calls for it.',
      },
      {
        q: 'What do I need to run it?',
        a: 'Today: a Mac with Apple Silicon (macOS 13 or later) or Linux x86_64 (Ubuntu 24.04 or similar), Docker, and a terminal for setup. No Windows or Intel Macs yet. You also need at least one AI account.',
      },
      {
        q: 'Which AI models can it use?',
        a: 'The ones you connect. Sign in with ChatGPT, Claude Code or Antigravity, or add a key from OpenAI, OpenRouter, OpenCode Go or SubQ. You pay your provider directly.',
      },
      {
        q: 'Where does my data live?',
        a: 'On the machine that runs Polvo: your files, chats, notes and keys. When an agent works, the text it needs goes to the model provider you connected, as with any AI tool.',
      },
      {
        q: 'What does it cost?',
        a: 'Prices aren’t set yet. You bring your own model account and pay that provider. On the waitlist we ask what a hosted version should cost; that’s a question, not an offer.',
      },
      {
        q: 'When do I get in?',
        a: 'We send one email when early access opens for you. Joining doesn’t guarantee a date. The optional questions after you sign up help us decide who to invite first.',
      },
    ],
  },
  final: {
    title: 'Give your next project a team.',
    lede: 'Leave your email and be among the first to use it.',
  },
  footer: {
    line: 'Polvo means octopus in Portuguese. Many arms, one mind.',
    terms: 'Terms',
    privacy: 'Privacy',
    contact: 'Contact',
    rights: '© 2026 Polvo',
  },
  waitlist: {
    pageTitle: 'Join the waitlist.',
    pageLede: 'Polvo is a team of AI agents that works in your real folders, on your own computer. Leave your email and we’ll write once, when early access opens for you.',
    back: 'Back to the home page',
    emailLabel: 'Email address',
    emailPlaceholder: 'you@example.com',
    join: 'Join the waitlist',
    joining: 'Joining…',
    /** Under the email. `terms` and `privacy` are the link words. */
    consent: { before: 'We’ll email you once, when early access opens for you. By joining you accept the ', terms: 'Terms', between: ' and the ', privacy: 'Privacy Policy', after: '.' },
    needsScript: 'Joining the waitlist needs JavaScript. Turn it on and load this page again.',
    joinedTitle: 'You’re on the list.',
    joinedText: (email: string) => `We’ll email ${email} when early access opens for you.`,
    alreadyTitle: 'You’re already on the list.',
    alreadyText: (email: string) => `${email} joined before, so there’s nothing else to do. We’ll email you when early access opens for you.`,
    offer: 'A few optional questions help us decide who to invite first. It takes about a minute.',
    answer: 'Answer the questions',
    resume: 'Continue the questions',
    notNow: 'Not now',
    questionsTitle: 'Optional questions',
    questionsNote: 'Some of these are for developers. Skip whatever doesn’t apply to you.',
    close: 'Close',
    progress: (step: number, total: number) => `${step} of ${total}`,
    stepTitles: { 2: 'About you', 3: 'What you use today', 4: 'The job', 5: 'How you would run it', 6: 'Almost done' } as Record<number, string>,
    optional: 'optional',
    next: 'Next',
    skip: 'Skip',
    finish: 'Finish',
    saving: 'Saving…',
    doneTitle: 'All set. Thank you.',
    doneText: 'Your answers are saved. We’ll be in touch.',
    emailInvalid: 'Enter an email address, like you@example.com.',
    termsRequired: 'Tick the box to accept the Terms and the Privacy Policy, or skip this step.',
    failed: 'That didn’t save. Check your connection and try again.',
    tooMany: 'Too many tries from here. Wait a minute and try again.',
    refused: 'We couldn’t save this. Try again later.',
    expired: 'That took a while, so the form started over. Your email is still here: send it again.',
    termsLink: 'Terms of Use',
    privacyLink: 'Privacy Policy',
    fields: {
      role: {
        label: 'Which describes you best?',
        options: {
          solo_founder: 'Solo founder or indie developer',
          engineer: 'Engineer on a team',
          eng_lead: 'Engineering lead or CTO',
          agency: 'Agency or freelancer with client work',
          homelab: 'I run things for myself (homelab, side projects)',
          non_dev: 'Not a developer',
          other: 'Other',
        },
      },
      team_size: {
        label: 'How many people write code with you?',
        help: 'Skip this one if you don’t write code.',
        options: { '1': 'Just me', '2_5': '2 to 5', '6_20': '6 to 20', '21_100': '21 to 100', '100_plus': 'More than 100' },
      },
      agents_used: {
        label: 'Which coding agents do you use now?',
        help: 'Pick “None yet” if you don’t use any.',
        options: {
          claude_code: 'Claude Code',
          codex: 'Codex',
          cursor: 'Cursor',
          copilot: 'GitHub Copilot',
          antigravity: 'Antigravity',
          hosted_agent: 'Devin or another hosted agent',
          oss_agent: 'OpenHands or another open-source agent',
          none: 'None yet',
        },
      },
      ai_spend: {
        label: 'About how much do you spend on AI coding tools each month?',
        options: {
          '0': 'Nothing',
          lt_20: 'Under $20',
          '20_100': '$20 to $100',
          '100_200': '$100 to $200',
          '200_plus': 'More than $200',
          employer: 'My employer pays, I don’t know',
        },
      },
      first_jobs: {
        label: 'What would you hand to an agent team first?',
        help: 'Pick up to 2.',
        options: {
          issues_to_prs: 'Turn issues from my backlog into pull requests',
          pr_review: 'Review and fix pull requests',
          chores: 'Bug fixes and small chores while I’m away',
          maintenance: 'Tests, refactors and dependency updates',
          research: 'Research with sources',
          routines: 'Scheduled jobs (reports, checks, digests)',
          pages: 'Small websites and internal pages',
          assistant: 'Personal assistant work (email, calendar, notes)',
          unsure: 'Not sure yet',
        },
      },
      blocker: {
        label: 'What gets in the way most today?',
        options: {
          babysitting: 'I have to sit and watch the agent',
          review_burden: 'Reviewing what agents produce takes too long',
          limits: 'Usage limits run out with no warning',
          cost: 'Cost is hard to predict',
          trust: 'I don’t trust an agent with my repo or my keys',
          upkeep: 'Setup and upkeep take too much time',
          curious: 'Nothing much, I’m just curious',
        },
      },
      task_this_week: {
        label: 'One task you wish you could hand off this week?',
        placeholder: 'e.g. triage new issues and open a fix PR',
      },
      hosting: {
        label: 'How would you want to run Polvo?',
        options: {
          self_host: 'On my own server, I set it up',
          managed_byok: 'Hosted for me, a private instance, with my own model plan or API key',
          managed_bundled: 'Hosted for me, with model usage included',
          company_infra: 'On my company’s infrastructure',
          unsure: 'Not sure yet',
        },
      },
      fair_price: {
        label: 'If we hosted it for you (server, updates, backups; you bring your own model plan), what monthly price would feel fair?',
        options: {
          '0': 'I would not pay, I’d host it myself',
          lt_10: 'Up to $10',
          '10_25': '$10 to $25',
          '25_50': '$25 to $50',
          '50_100': '$50 to $100',
          '100_plus': 'More than $100',
          unsure: 'No idea yet',
        },
      },
      call: {
        label: 'Open to a quick voice call with Polvo, our AI agent? You try it out and tell us what you think.',
        options: { yes: 'Yes', later: 'Maybe later', no: 'No thanks' },
      },
      handle: { label: 'GitHub handle or site, so we come prepared', placeholder: 'github.com/you or your site' },
      terms: { label: 'I accept the Terms of Use and the Privacy Policy' },
      newsletter: { label: 'Send me the occasional Polvo newsletter' },
    } as Record<string, FieldWords>,
  },
}

export type Content = typeof en
