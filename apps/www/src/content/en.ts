/* Every word of the page in English (United States). The same shape as pt.ts. */
import type { AgentId } from '../cast'

export interface Scenario {
  id: string
  /** The name on the switcher. */
  label: string
  /** What the visitor's stand-in asks for. */
  ask: string
  /** The main agent's first tool line. */
  lookup: string
  /** The main agent, after it made the plan. */
  reply: string
  /** The attached folder the work lands in. */
  folder: string
  planFile: string
  tasks: { agent: AgentId; title: string; doing: string; file: string }[]
  /** The main agent, when everything is done. */
  done: string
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
    waitlistTitle: 'Join the Polvo waitlist',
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
    language: 'Language',
    themeToDark: 'Switch to dark theme',
    themeToLight: 'Switch to light theme',
    skip: 'Skip to content',
  },
  hero: {
    eyebrow: 'The agent workspace you run yourself',
    title: ['One request.', 'A whole team on it.'],
    lede: 'Polvo gives you a team of AI agents on your own computer. Ask once: the main agent plans the job, hands parts to teammates, and the results land as real files in your folders.',
    sceneCaption: 'A scene drawn from the Polvo app.',
    replay: 'Replay',
  },
  app: {
    space: 'My space',
    agents: 'Agents',
    files: 'Files',
    mainChat: 'Main chat',
    mainRole: 'Main agent',
    you: 'You',
    now: 'now',
    composer: 'Message Polvo…',
    plan: 'Plan',
    steps: (done: number, total: number) => `${done} of ${total} done`,
    queued: 'Queued',
    idle: 'Idle',
    fresh: 'new',
    folders: ['Agents', 'Skills', 'Wiki'],
    history: 'History',
    /** What a screen reader hears in place of the drawn scene. */
    alt: (s: Scenario) =>
      `Illustration of the Polvo app. You ask: “${s.ask}” The main agent, Polvo, makes a plan with ${s.tasks.length} steps and hands them to teammates: ${s.tasks
        .map((t) => t.title)
        .join('; ')}. The files ${s.tasks.map((t) => t.file).join(', ')} appear in the folder ${s.folder}.`,
  },
  roles: {
    polvo: 'Main agent',
    mila: 'Researcher',
    pena: 'Writer',
    pixel: 'Page maker',
    vero: 'Reviewer',
    ayan: 'Developer',
  } satisfies Record<AgentId, string>,
  scenarios: [
    {
      id: 'newsletter',
      label: 'Launch a newsletter',
      ask: 'Launch my coffee newsletter: research the readers, write the first issue and build a signup page.',
      lookup: 'Searching the wiki for “newsletter”',
      reply: 'On it. Three parts, three teammates, all working at once.',
      folder: 'newsletter',
      planFile: 'launch.plan',
      tasks: [
        { agent: 'mila', title: 'Research the readers', doing: 'Reading coffee forums', file: 'readers.md' },
        { agent: 'pena', title: 'Write the first issue', doing: 'Writing issue-01.md', file: 'issue-01.md' },
        { agent: 'pixel', title: 'Build the signup page', doing: 'Writing signup.html', file: 'signup.html' },
      ],
      done: 'Done. The research, the first issue and the signup page are in your newsletter folder.',
    },
    {
      id: 'research',
      label: 'Size up a market',
      ask: 'I want to sell a planner for freelancers. Who else sells one, what do they charge, and where is the gap?',
      lookup: 'Searching the wiki for “planner”',
      reply: 'Good question. I split it so the facts get checked before you read them.',
      folder: 'planner-research',
      planFile: 'market.plan',
      tasks: [
        { agent: 'mila', title: 'Find competitors and prices', doing: 'Searching the web', file: 'competitors.md' },
        { agent: 'vero', title: 'Check every number and link', doing: 'Reading competitors.md', file: 'sources.md' },
        { agent: 'pena', title: 'Write a one-page summary', doing: 'Writing summary.md', file: 'summary.md' },
      ],
      done: 'Done. Start with summary.md: there is a gap at the low end. Every claim links to a source.',
    },
    {
      id: 'notes',
      label: 'Tidy my notes',
      ask: 'My meeting notes are a mess. Turn them into a wiki I can search, with a page for each client.',
      lookup: 'Looking through the files',
      reply: 'I found 38 notes. Here is how we will sort them.',
      folder: 'wiki',
      planFile: 'tidy-notes.plan',
      tasks: [
        { agent: 'mila', title: 'Group the notes by client', doing: 'Reading 38 notes', file: 'clients/index.md' },
        { agent: 'pena', title: 'Rewrite each one as a clean page', doing: 'Writing acme.md', file: 'clients/acme.md' },
        { agent: 'vero', title: 'Link the pages and list open tasks', doing: 'Writing open-tasks.md', file: 'open-tasks.md' },
      ],
      done: 'Done. Each client has a page, the pages link to each other, and open-tasks.md lists what is still owed.',
    },
    {
      id: 'bug',
      label: 'Fix a bug in my app',
      ask: 'The checkout button does nothing on phones. Find out why, fix it and make sure it stays fixed.',
      lookup: 'Searching the files for “checkout”',
      reply: 'I can see where to look. One finds it, one fixes it, one checks the fix.',
      folder: 'shop',
      planFile: 'checkout-fix.plan',
      tasks: [
        { agent: 'mila', title: 'Reproduce the bug', doing: 'Running the tests', file: 'notes/checkout-bug.md' },
        { agent: 'ayan', title: 'Fix it and add a test', doing: 'Writing checkout.js', file: 'src/checkout.js' },
        { agent: 'vero', title: 'Review the change', doing: 'Checking what changed', file: 'notes/review.md' },
      ],
      done: 'Fixed. A tap handler was missing on small screens. The tests pass and the review is in notes/.',
    },
  ] as Scenario[],
  how: {
    eyebrow: 'How it works',
    title: 'Ask once. Watch it get done.',
    steps: [
      {
        title: 'Say what you need',
        text: 'Write it the way you would tell a colleague. Attach files or a whole folder if that helps.',
      },
      {
        title: 'The main agent makes a plan',
        text: 'It breaks the job into steps, picks a teammate for each and runs them side by side. Open the plan and follow every step.',
      },
      {
        title: 'The work lands in your folder',
        text: 'Drafts, pages, notes and code are saved as ordinary files, where you already keep your work.',
      },
    ],
    askSample: 'Plan my product launch and draft the announcement.',
    planSample: ['Research', 'Draft', 'Review'],
    filesFolder: 'launch',
    filesSample: ['plan.md', 'announcement.md', 'checklist.md'],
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
      ayan: 'I fix one thing at a time, and I run the tests before I say it is done.',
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
      { title: 'Nothing to import or export', text: 'Attach a folder and the team works right there.' },
      { title: 'Plain files', text: 'Markdown, HTML, code. Nothing is locked inside Polvo.' },
      { title: 'History built in', text: 'Every space is a Git folder, so changes to it are recorded.' },
    ],
    columns: { name: 'Name', modified: 'Modified' },
    justNow: 'Just now',
    earlier: 'Yesterday',
  },
  safety: {
    eyebrow: 'Safety',
    title: 'Free to work. Inside clear limits.',
    lede: 'Each agent works inside an isolated container on your machine, called a sandbox. Inside, it uses the tools it needs without asking you about every step. Outside, it cannot touch what you did not hand over.',
    points: [
      { title: 'Only the folders you attach', text: 'An agent sees the folders of its job and nothing else on your computer.' },
      { title: 'No permission pop-ups', text: 'The boundary does the protecting, so you are not asked to approve every command.' },
      { title: 'Your accounts, your call', text: 'Keys are stored encrypted on your machine. You choose which agent gets which, and you can switch off internet access for a space.' },
      { title: 'It asks before changing itself', text: 'When an agent wants to rewrite its own personality or settings, you get a proposal to accept or reject.' },
    ],
    plain: 'In plain words: inside its sandbox an agent can use the internet and the accounts you gave it. Give each one only what its job needs.',
    diagram: {
      computer: 'Your computer',
      sandbox: 'Sandbox',
      attached: ['newsletter', 'shop'],
      outside: ['Documents', 'Photos', 'Finances'],
      alt: 'Diagram: on your computer, the agents work inside a sandbox that holds only the folders you attached (newsletter and shop). Documents, Photos and Finances stay outside, out of reach.',
    },
  },
  cases: {
    eyebrow: 'What people hand off',
    title: 'What would you hand off first?',
    lede: 'Pick a job and watch the team take it.',
    pick: 'Jobs',
  },
  more: {
    eyebrow: 'The workspace',
    title: 'Everything side by side.',
    cards: {
      panes: { title: 'Tabs and split panes', text: 'Keep a chat next to the file it is writing and the plan it is following.' },
      wiki: { title: 'A wiki of linked notes', text: 'What the team learns goes into notes that link to each other. Agents search them before they start.' },
      plans: { title: 'Plans you can read', text: 'Every big job has a plan: the steps, who does each one, and what waits on what.' },
      models: { title: 'Bring your own models', text: 'Connect the accounts you already have and give each agent the model that suits its job.' },
      skills: { title: 'Skills you teach once', text: 'A skill is a folder of instructions. Write it once, hand it to any agent.' },
      phone: { title: 'On your phone too', text: 'Polvo opens in the browser. Run it on a server and check on your team from anywhere.' },
    },
    paneLabels: ['Chat', 'issue-01.md', 'launch.plan'],
    skillFile: ['# House style', 'Short sentences.', 'No exclamation marks.', 'Say “you”, never “users”.'],
  },
  faq: {
    eyebrow: 'Questions',
    title: 'Straight answers.',
    items: [
      {
        q: 'What is Polvo?',
        a: 'A workspace for a team of AI agents. It is one program that you run on your own computer or server and open in the browser. You chat with a main agent; it plans the work and hands parts to other agents. What they make is saved as files in your folders.',
      },
      {
        q: 'Who is it for?',
        a: 'People who build things with AI: sites, content, research, small products. You do not have to be a programmer to use it, and agents can write and run code when a job calls for it.',
      },
      {
        q: 'What do I need to run it?',
        a: 'Today it runs on Macs with Apple Silicon and on Linux (x86_64), and it needs Docker. Setup still takes a few terminal commands. You also need at least one AI model account.',
      },
      {
        q: 'Which AI models can it use?',
        a: 'The ones you connect: sign in with ChatGPT, Claude Code or Antigravity, or add a key from Anthropic, OpenRouter, OpenCode Go or SubQ. You pay your provider directly.',
      },
      {
        q: 'Where does my data live?',
        a: 'On the machine that runs Polvo: your files, chats, notes and keys. When an agent works, the text it needs goes to the model provider you connected, as with any AI tool.',
      },
      {
        q: 'What does it cost?',
        a: 'Prices are not set yet. You bring your own model account and pay that provider. On the waitlist we ask what a hosted version should cost; that is a question, not an offer.',
      },
      {
        q: 'When do I get in?',
        a: 'We send one email when your spot opens. Joining does not guarantee a date. The short optional questions after you sign up help us decide who to invite first.',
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
    pageLede: 'Polvo is a team of AI agents that works in your real folders, on your own computer. Leave your email and we will write once, when your spot opens.',
    back: 'Back to the home page',
    emailLabel: 'Email address',
    emailPlaceholder: 'you@example.com',
    join: 'Join the waitlist',
    joining: 'Joining…',
    /** Under the email. `terms` and `privacy` are the link words. */
    consent: { before: 'One email when your spot opens. By joining you accept the ', terms: 'Terms', between: ' and the ', privacy: 'Privacy Policy', after: '.' },
    joinedTitle: 'You are on the list.',
    joinedText: (email: string) => `We will write to ${email} when your spot opens.`,
    alreadyTitle: 'You are already on the list.',
    alreadyText: (email: string) => `${email} joined before. We will write when your spot opens.`,
    offer: 'A few optional questions help us decide who to invite first. It takes about a minute.',
    answer: 'Answer the questions',
    notNow: 'Not now',
    progress: (step: number, total: number) => `${step} of ${total}`,
    stepTitles: { 2: 'About you', 3: 'What you use today', 4: 'The job', 5: 'How you would run it', 6: 'Almost done' } as Record<number, string>,
    optional: 'optional',
    next: 'Next',
    skip: 'Skip',
    finish: 'Finish',
    saving: 'Saving…',
    doneTitle: 'All set. Thank you.',
    doneText: 'Your answers are saved. We will be in touch.',
    emailInvalid: 'Enter an email address, like you@example.com.',
    termsRequired: 'Tick the box to accept the Terms and the Privacy Policy.',
    failed: 'That did not save. Check your connection and try again.',
    tooMany: 'Too many tries from here. Wait a minute and try again.',
    refused: 'We could not save this. Try again later.',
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
        options: { '1': 'Just me', '2_5': '2 to 5', '6_20': '6 to 20', '21_100': '21 to 100', '100_plus': 'More than 100' },
      },
      agents_used: {
        label: 'Which coding agents do you use now?',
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
  noscript: 'This page needs JavaScript to show the product and the waitlist form.',
}

export type Content = typeof en
