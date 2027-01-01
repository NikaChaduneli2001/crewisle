<h1 align="center"><img src="docs/banner.png" alt="Crewisle" width="100%"></h1>

Crewisle is a Mac app that runs several Claude Code and Codex agents at once. Each agent has its own real terminal, works in one of your projects or in a folder of its own, and uses the account you choose. An island at the top of the screen shows what they are doing, and asks you when one of them needs a decision.

**Contents:** [What it does](#what-it-does) · [Requirements](#requirements) · [Install](#install) · [First start](#first-start) · [Update](#update) · [Uninstall](#uninstall) · [Troubleshooting](#troubleshooting) · [How it works](#how-it-works) · [Develop](#develop)

<p><img src="docs/task.png" alt="The page of an agent: its conversation, with its changes and the code beside it, and below it the island where its next task is written" width="100%"></p>

## What it does

- **Several accounts side by side.** Add as many Claude and ChatGPT accounts as you have. Each keeps its own sign-in, and you see how much of its limits is used.
- **Real terminals.** Every agent is the real `claude` or `codex` on your Mac. You can type into its terminal at any time.
- **A team, if the task needs one.** The agent you give a task to sees from what you ask for whom it needs besides itself, such as a designer, a reviewer or someone for a security audit, and brings them in. They write to each other, you read along, and what they can't settle they ask you.
- **Tasks with everything they need.** Write what should be done, choose the model and the effort, and add pictures or files.
- **See what changed, and change it.** You see each file an agent changed, line by line, beside the conversation or in the editor, where you can change it too. The terminals there are yours, side by side if you like, to push, to try something or to keep a server running.
- **An editor over the whole window.** Cmd+E opens all of the code, with tabs, a search in all files, old branches, commits and your terminals. Beside it you see how far each agent is, and in the code the line where one is writing.
- **See what runs on localhost.** Everything that listens on a port of your Mac is on one page, also what Crewisle did not start: who started it, from which folder, and how much it uses. What an agent left running is marked, and you can stop it there.
- **Few questions.** By default an agent asks only before something destructive, such as deleting work that Git does not have. You answer in the app, on the island or, for Claude Code, in the terminal.
- **Nobody waits unseen.** An agent that asks something turns the island yellow until you answer, and after 5 minutes you are reminded with a sound.
- **One memory.** What agents learn about your projects, and what you tell them about yourself, is kept on your Mac and shared by agents of all accounts.
- **No project needed.** Have something compared, planned or written. The agent gets a new folder for it, and what it makes is shown beside the conversation as it is meant to be read. If more comes of it, the folder becomes a project. It also knows what all your other agents are doing, so you can ask it.
- **Work apart if you want.** An agent works in the project folder, or in a Git worktree of its own.

A team at work. What the agents write each other is in the middle, and a question to you stays in sight below it:

<p><img src="docs/team.png" alt="The page of a team: its five agents, what they wrote each other, a question with two answers to choose from, the terminal of one of them and the files they changed" width="100%"></p>

What an agent changed in its task, with your own terminals below it:

<p><img src="docs/changes.png" alt="The editor with the files that changed since the task began, one of them before and after, and two terminals side by side, one with the tests and one with git push" width="100%"></p>

The code over the whole window. At the right is how far each agent is, and in the file the line where one of them writes:

<p><img src="docs/editor.png" alt="The editor: the files and the outline at the left, a file with its changed lines marked and a terminal below it, and at the right three agents with the steps of their plans, one of them waiting for an approval" width="100%"></p>

A task without a project. What the agent has made is beside what it says:

<p><img src="docs/own-folder.png" alt="An agent without a project: its conversation on the left, and on the right the comparison it wrote, with a table" width="100%"></p>

What runs on localhost, whoever started it. One of them was left running by an agent that is gone:

<p><img src="docs/localhost.png" alt="The Localhost page: a list of all that listens on a port, by project and folder, and beside it one server with where it comes from, its CPU and memory over the last half hour, and buttons to open and to stop it" width="100%"></p>

The island stays at the top of the screen over every app. Point at it to see all agents, and answer a request right there:

<p><img src="docs/island.png" alt="The island at the top of the screen, once with a list of three agents and once with a request to delete a folder" width="100%"></p>

A team is one entry there, with its helpers below it, and its questions are answered with a click:

<p><img src="docs/island-team.png" alt="The island with a team of four beside another agent, and with a question of one of them and its answers" width="100%"></p>

<table>
<tr>
<td width="50%"><img src="docs/editor-search.png" alt="The places where a word is found in all files, by file, beside the code"><br>A search in all files, which can replace too</td>
<td width="50%"><img src="docs/compare.png" alt="A file as the agent left it beside your own version, with a choice to save or discard yours"><br>When an agent changed the same lines, you choose</td>
</tr>
<tr>
<td width="50%"><img src="docs/editor-branches.png" alt="A file as it is on another branch, with the files of that branch and buttons to compare it and to take it over"><br>An old branch, looked at without switching to it</td>
<td width="50%"><img src="docs/editor-changes.png" alt="The changed files of a project, with a field for the message and a button that commits them"><br>One click writes the message and commits</td>
</tr>
<tr>
<td width="50%"><img src="docs/agents.png" alt="The list of agents with a request above it, the files that one without a project made, and below it the island for a new task"><br>All agents, with open requests first</td>
<td width="50%"><img src="docs/request.png" alt="An agent that asks before it deletes a folder"><br>A request, on the page of its agent</td>
</tr>
<tr>
<td width="50%"><img src="docs/new-task.png" alt="A new task being written, with its project, account, model, effort and place to work"><br>A new task, in a project or without one</td>
<td width="50%"><img src="docs/accounts.png" alt="Accounts with their limits"><br>Accounts and their limits</td>
</tr>
<tr>
<td width="50%"><img src="docs/team-map.png" alt="The same team as a map, with lines between those that wrote each other"><br>The same team as a map: who talks with whom</td>
<td width="50%"><img src="docs/beside.png" alt="An agent on a large screen, with its conversation on the left and its changes on the right"><br>On a large screen the changes stay beside the conversation</td>
</tr>
</table>

The pictures show example data.

Crewisle is an independent project and is not affiliated with Anthropic or OpenAI. It runs the Claude Code and the Codex installed on your Mac, with your own accounts. Claude, Codex and ChatGPT and their logos belong to their owners.

## Requirements

You need Claude Code or Codex, or both. The last four are only for building the app.

| | Needed | Check with |
|---|---|---|
| macOS | 14.5 or newer to build it, 13 or newer to run it. Windows and Linux are not supported. | `sw_vers -productVersion` |
| Claude Code | A recent version, and a paid Claude plan such as Pro, Max, Team or Enterprise. The free plan has no Claude Code, and Console (API) accounts can't be added to Crewisle. | `claude --version` |
| Codex | 0.151 or newer, and a ChatGPT plan that has Codex. API keys can't be added to Crewisle. | `codex --version` |
| Xcode command line tools | 16 or newer, for Swift 6 and Git | `xcrun swift --version` shows Swift 6 or newer |
| Node.js | An LTS version: 22.13 or newer, 24 or 26 | `node --version` |
| Rust | 1.94 or newer | `rustc --version` |
| Disk space | About 1.5 GB for building. The app itself takes 10 MB. | |

So far Crewisle has been built and used only on an Apple silicon Mac (M1 Pro) with macOS 27, Claude Code 2.1.358, Codex 0.151 and 0.180, Swift 6.4, Node 22.16 and Rust 1.98. Intel Macs and older versions of macOS should work but are untested.

There is no ready-made download yet. You build the app on your own Mac, as described here.

## Install

### 1. Get the tools

Skip what you already have. Run the commands in Terminal.

**Xcode command line tools.** A window opens. Choose Install and wait until it is done. The full Xcode works too.

```sh
xcode-select --install
```

**Node.js.** Download the LTS version from [nodejs.org](https://nodejs.org), or use [Homebrew](https://brew.sh):

```sh
brew install node
```

**Rust.** Accept the standard installation when it asks.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**Claude Code**, if you want to use Claude. This is the [official installer](https://code.claude.com/docs/en/setup). Claude Code then keeps itself up to date.

```sh
curl -fsSL https://claude.ai/install.sh | bash
```

**Codex**, if you want to use ChatGPT. This is OpenAI's installer. New models often need a new version, which `codex update` gets.

```sh
curl -fsSL https://chatgpt.com/codex/install.sh | sh
```

Now **open a new Terminal window**, so that it finds what was installed, and check:

```sh
xcrun swift --version
git --version
node --version
rustc --version
claude --version
codex --version
```

Each line should print a version, apart from the tool you left out, and none should be older than the table above says. You don't have to sign in to Claude Code or Codex here. That is done in Crewisle.

### 2. Get Crewisle

```sh
git clone https://github.com/NikaChaduneli2001/crewisle.git
cd crewisle
```

### 3. Build and install it

```sh
npm install
npm run install:app
```

The second command builds `Crewisle.app` and puts it into `/Applications`. The first time it compiles everything, which took two and a half minutes on an M1 Pro. It is done when it prints:

```
Installed /Applications/Crewisle.app
```

If you may not write to `/Applications`, choose another folder. It has to exist:

```sh
mkdir -p ~/Applications
CREWISLE_INSTALL_FOLDER=~/Applications npm run install:app
```

### 4. Open it

Open Crewisle from Applications or Spotlight like any other app. The terminal is not needed any more. Keep the `crewisle` folder for updates.

## First start

The Agents page leads you through the first steps until there is an agent.

1. **Check the tools.** Under **Settings → Tools**, Git and the tools you use should each show a version. A dot beside Tools means that something is missing. If Claude Code or Codex was not found, press **Choose…** beside it and select the `claude` or `codex` program. `which claude` in Terminal prints where it is.
2. **Add an account.** Under **Accounts**, press **Add account**, choose Claude or ChatGPT, type a name such as "Work" and press **Continue in the browser**. The sign-in page of Claude or ChatGPT opens there. If it shows a different account than you want, switch there first. Repeat this for each account. A sign-in you already have in the terminal is neither used nor changed.
3. **Add a project,** if the work is on something you already have, such as code. Under **Projects**, press **Add project** and choose a folder, or drop a folder on that page. Adding it changes nothing in the folder. A new project can use your default account, which is the first one you added. To allow others, open the project and switch them on under **Accounts agents can use here**.
4. **Give the first task.** Write in the island at the bottom of the Agents page what should be done, and press Return. In the same island you choose the project or **No project**, the account, the model, the effort and, in a project with Git, whether the agent works apart in a worktree. The account decides whether it runs in Claude Code or in Codex.
5. **Answer what macOS asks.** It asks about notifications when the first agent starts. If a project is in Desktop, Documents or Downloads, it can also ask whether Crewisle may use that folder. Agents can't work there without it.

**Without a project**, an agent gets a new folder in `~/Crewisle`, called like the task. **Files**, above its terminal, has all that it makes there: texts and tables as they are meant to be read, pictures, and code. You can copy them, change them, save them somewhere else, or open them in their own app. In a window of at least 1400 points the latest one stays beside the conversation. **Make it a project** keeps the folder where it is and lets other agents work in it too. When you remove the agent, its files stay.

**Ask it what is going on.** An agent without a project sees all the others, in every project: what each is doing and since when, what waits for you, what was finished, what it changed and what was said. "Which tasks are running?" or "What came of the search yesterday?" is enough. It only looks, and can't start, stop or tell another agent anything. Agents in a project still see only their own one.

> [!NOTE]
> What such an agent looks up goes to the account that it runs on, also if the project belongs to another account.

You don't put a team together. The agent with the task decides whether it needs anyone else, from what you ask for and in whatever language, and mostly it doesn't. Pages to redesign go to a designer, a review to a reviewer and the question whether something is safe to a security audit, without you having to say so. Then its page shows what they write each other instead of its terminal. **Chat** and **Map** are two views of that, and a click on an agent opens its terminal. What you write goes to the lead, unless you begin with a name, as in `@Tester`, or choose someone else or **Everyone** in the island.

To give an agent its next task, open it and write in the island below its terminal. Return sends, Shift-Return starts a new line. The prompt of Claude Code or Codex itself is out of sight while it is empty. It appears when you click into the terminal and type, for example `/` for the tool's commands or Shift-Tab to change its mode.

> [!IMPORTANT]
> Before you let agents work on something important:
>
> - They change real files in the project folder. Keep your work committed in Git, or choose **In a separate worktree** for the task.
> - Without a project they are asked before they change anything outside of their own folder. What a script does that they run can't be seen beforehand.
> - By default they ask only before something destructive. This is an additional protection and not a guarantee: it can miss a command. **Settings → General → When an agent wants to act → Ask every time** is stricter.
> - By default Claude agents run in Claude Code's auto mode. Where that is not available, for example because an organization turned it off, Claude Code starts in its manual mode and asks more often.
> - By default Codex agents run in Codex's sandbox, which lets them write only in the project folder. To go beyond it they ask Codex's own reviewer, which is a model and not you.
> - In a project folder it does not know yet, either tool first asks in the terminal whether you trust it. For the new, empty folder of a task without a project, Crewisle has said so already.

**Editor**, above the terminal, opens the code over the whole window, and Cmd+E leads back. **Changes** at its left shows what the agent did: **This task** is everything since its task began, and **Not committed** is what you can commit there. You can change the code, and Cmd+S saves it. **Terminal** opens your own shell in the agent's folder there, for example for `git push`. The plus sign adds another one, and the button with two columns splits the one you are in, up to four side by side. Drag the line between them to share the space. In a window of at least 1400 points the changes stay beside the conversation, until you hide them there, and on a large screen everything is drawn a little larger.

**New conversation**, above the terminal, lets the same agent begin again with nothing said yet, for example when the next task has nothing to do with the last one. A long conversation also uses more of your limits with every message. The agent keeps its folder, account, model and notes, and what it changed stays. If it is still at work, you are asked first. Those it brought in, and what they wrote, stay with the conversation you leave, so it begins alone. To go back to an earlier conversation, type `/resume` in the terminal: its team is there again too.

**Localhost** shows every program that can be reached at a port of your Mac: servers that agents or you started, containers, databases, and the ports of apps and of macOS. Each says where it comes from, and **Go to the conversation** leads to the agent that started it. **From elsewhere** shows only what was not started in Crewisle. **Open** shows a server in your browser, and **Stop** ends it with all that belongs to it. What was not started in Crewisle is stopped only after a question.

Closing the window leaves Crewisle and its agents running. Cmd+Q quits and stops them, and **Resume** continues an agent later.

| Shortcut | What it does |
|---|---|
| Cmd+N | New task, in the project that is open |
| Cmd+1 to Cmd+7 | Agents, Projects, Localhost, Accounts, Memory, Activity, Settings |
| Cmd+, | Settings |
| Cmd+E | The code of the agent's project over the whole window, and back. [More keys](#the-editor) for that |
| Cmd+J | Open or hide your own terminals |
| Cmd+T | While they are open: a new terminal |
| Cmd+\\ | While they are open: split the terminal |
| Cmd+F | In code you have clicked into: search and replace |
| Cmd+S | Save the file you changed |

## Update

In the `crewisle` folder:

```sh
git pull
npm install
npm run install:app
```

Then quit Crewisle with Cmd+Q and open it again. Accounts, projects and memory stay.

If you used the app under one of its former names, SYNVEX or CLAWDESK, Crewisle goes on with the same data in `~/.synvex` or `~/.clawdesk`. Quit the old app before you open Crewisle. **Settings → About** shows which folder is in use.

A new version can change the layout of the data, and an older one then refuses to open it. To be able to go back, quit Crewisle and copy the folder `~/.crewisle` before you update.

macOS may ask for access to folders again after an update, because the app is not signed with an Apple developer certificate.

## Uninstall

1. Merge or commit what you want to keep from agents that worked in worktrees. Their branches (`crewisle/…`) stay in your repositories.
2. To keep the memory, choose **Export…** from the menu on the **Memory** page.
3. Choose **Remove…** from the menu of each agent on its page, and then from the menu of each account under **Accounts**. Removing an account signs it out and takes its sign-in out of the Keychain.
4. Quit with Cmd+Q and move Crewisle from Applications to the Trash.
5. Delete the data. **This can't be undone.** It includes the memory and any worktrees that are still in `~/.crewisle/worktrees`.

```sh
rm -rf ~/.crewisle
rm -rf ~/Library/WebKit/ge.crewisle.desktop ~/Library/Caches/ge.crewisle.desktop
defaults delete ge.crewisle.desktop
```

Your projects and the Claude Code and Codex you use in the terminal are not affected. What agents made without a project stays in `~/Crewisle`.

## Troubleshooting

| What you see | What to do |
|---|---|
| `xcrun: error: invalid active developer path` | Run `xcode-select --install`. |
| `the island in macos-overlay/ did not compile` | Swift is probably older than 6. Update Xcode or its command line tools through System Settings → General → Software Update. Swift 6 needs macOS 14.5 or newer. |
| `rustc … is not supported by the following packages` | Run `rustup update stable`. |
| `cargo` or `rustc` is not found | Open a new Terminal window, or run `. "$HOME/.cargo/env"`. |
| `Permission denied` for `/Applications` | Install into another folder, see [step 3](#3-build-and-install-it). |
| `… is another app, so nothing was changed` | Something else named `Crewisle.app` is in that folder. Move it away, or install into another folder. |
| "Claude Code was not found", or Codex | Settings → Tools → **Choose…** |
| A newer model of Codex is not offered | Run `codex update`, or whatever you installed Codex with. |
| The sign-in in the browser does not work | Under Accounts, press **The browser didn't work**. It shows a line to run in Terminal. After that, choose **Check sign-in** from the account's menu. |
| "No account works in … yet" | Open the project and switch an account on under **Accounts agents can use here**. |
| "SYNVEX, as this app was called before, is still open" | Quit the old app with Cmd+Q, then open Crewisle again. Both use the same data. |
| A server is missing under Localhost | It runs as another user, for example because it was started with `sudo`, or it listens on no TCP port. `sudo lsof -nP -iTCP -sTCP:LISTEN` in Terminal shows those too. |
| No notifications | Settings → Notifications tells whether macOS allows them. The version run with `npm run tauri dev` never has any. |
| An update seems to change nothing | Closing the window is not enough. Quit with Cmd+Q and open Crewisle again. |
| Statuses or approvals stop working after an update of Claude Code or Codex | Run `npm run test:claude` or `npm run test:codex`. It shows whether something Crewisle depends on has changed. |
| macOS refuses to open a Crewisle that was built on another Mac | It is not notarized by Apple. If you trust where it comes from, try to open it once, then press **Open Anyway** under System Settings → Privacy & Security. Building it yourself avoids this. |

What Crewisle reports about its own problems is in `~/.crewisle/crewisle.log`.

## How it works

### How it fits together

- **`src-tauri/`** (Rust) owns all state. Each module holds its queries, commands and tests; `database/` runs the migrations in `migrations/`. A released migration is never edited, a schema change is a new one.
- **`src-tauri/macos-overlay/`** (Swift) is the island and the notifications. `build.rs` compiles it into the program. `src/island/` and `src/notices.rs` send it what to show and carry out its clicks.
- **`src/`** (React) only displays. It calls commands through `services/backend.ts` and reloads when Rust emits one of the events in `src-tauri/src/events.rs`. `types/` mirrors the Rust structs by hand.
- **`~/.crewisle/`** holds the data, readable only by you. `accounts/<id>/` is the `CLAUDE_CONFIG_DIR` or `CODEX_HOME` of one account and is never reused for another. `worktrees/<agent id>/` is the checkout of an agent that works apart. `memory/` is the memory as Markdown files. `snapshots/<agent id>/` is how the agent's folder was when its task began. `crewisle.log` has what Crewisle reported about its own problems, unless a terminal showed it.

### How an agent runs

1. `agents/runtime.rs` starts `claude` or `codex` in a pseudo-terminal (`terminal/`), as `agents/command.rs` puts it together. The window attaches to it and can leave without stopping it. What was printed is kept with the size the terminal had then, and shown again the same way.
2. It gets hooks that report to `hooks/`, a server on 127.0.0.1 with a random port and a token for each session: `claude` with `--settings`, `codex` with `-c`. Nothing is written to the account's or the project's settings.
3. The reports set the agent's status, task and activity. The text in the terminal decides none of this. Only the tool's own empty prompt is recognized there, to keep it out of sight (`src/features/terminal/prompt.ts`). While an agent that Claude Code started itself still works in the background, the task is not done. What Codex does not report, such as its limits and why an answer failed, is read from its own record of the conversation (`agents/transcript.rs`).
4. A permission request of Claude Code shows in the terminal and in the app at once, and the first answer counts. If Crewisle is gone, the terminal's own question still works.
5. A request of Codex is answered in the app or on the island. The terminal shows that it waits, and Esc there rejects it. By default, a tool that Crewisle could not look at first does not run.
6. What an agent asks with Crewisle's own tool (`ask_person`) is answered in the app or on the island. A question of the tool itself, a plan to review or whether to trust a folder is answered only in the terminal. Until then the agent counts as waiting, also while its helpers work on. Claude Code does not report that a question was closed with Esc, so Crewisle takes it from the key.

Claude Code runs without its fullscreen view (`CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN`). There it would draw each step of scrolling itself, which is slow. Without it the conversation lies in Crewisle's terminal and scrolls at once. The price: when the terminal gets wider or narrower, Claude Code prints about the last 100 lines again, so they are there twice further up.

Codex runs a hook only after someone has reviewed it. Crewisle vouches for its own ones, each by its exact content, and for no others: hooks from a project or an account still have to be reviewed.

### How a team works

Each agent has three more tools (`agents/team/tools.rs`), served beside those for the memory: `create_helper`, `message_agent` and `ask_person`. A helper is a real session of its own, in the same folder as its lead. A message is typed into its prompt, and what it says at the end of its turn goes to whoever gave it the work.

**Whom it needs.** Crewisle knows a designer, a reviewer, a security audit, a tester and someone for pipelines and deployments (`agents/team/roles.rs`): what calls for each, which the lead reads, and how such work is done well, which goes to the one that is brought in. For anything else the lead describes the part itself. With each new task of yours, Crewisle asks the lead to decide first who is needed, by what the task asks for and not by its words, and to tell you in one line. Whoever can begin comes at once, and a reviewer or a security audit when there is something to look at. No words are looked up. They have English names, whatever language you write in. A review or an audit that you ask for always goes to someone else, however little there is to look at. The lead is told to use this rather than Claude Code's own subagents, which you would not see here.

**A security audit** comes when you ask whether something is safe, before the app goes online, and when a change touches who gets in or sees what: sign-in, permissions, personal data, uploads or secrets. It takes the reviewer's place there. It goes by a list: everything that comes in from outside, one after the other, then secrets, sessions, packages and what is on only for development. It tries things only on what runs on your Mac, and says what it has only read, because Claude's own safety rules can keep it from trying. It changes nothing, and ends with what it went through and what it could not check. It finds a lot and not everything: for an app with other people's data or money it does not replace an audit by a person.

**Whether it needs anyone.** That is the model's judgment, and it is told to work alone unless the task itself calls for more. What it can't get around is in the code:

- It has to look at the project first, and to write down what in the task calls for a helper. You read that in the chat.
- A small change gets none: up to 3 files and 60 lines, counted from what has changed since the task began and the files the helper would begin with. The exceptions are work where a mistake would cost money, data or safety, a helper that you have asked for yourself, and a designer, because the size of a page does not tell how much work its look is. The same goes for waking a helper that has finished. Without Git the size is not known, and only the model's judgment is left.
- At most 15 helpers for a task, until you write again. Only the lead brings them in, and a helper has none of its own.
- None on an account that has used 85% of its current limit. Helpers use up your limits like any other agent.
- A helper can run on the other tool, if the project has a signed-in account for it. Otherwise it uses the lead's account and effort.
- **Settings → General → Agents bring in others** turns it off.

**What it costs.** A helper is a session of its own, so it costs about as much as a task of its own. This keeps that down:

- Claude helpers run on the newest Sonnet, whatever the lead runs on. You choose another model, or the lead's, under **Settings → General**. A designer and a security audit on Claude run on the lead's model until you choose one, because their work depends on the model more than most does. Codex helpers have the lead's model, or your default for Codex, until you choose one.
- A helper gets its part ready to begin with. `create_helper` is refused until the lead has said what to do, in which files and where in them, what is decided, how to check it and when it is done. Crewisle adds what has changed in the task so far. The helper is told to begin there and not to look through the project.
- Once a task has used 15% of an account's current limit, you are asked before anyone else is brought in. The count starts at your last word. It is of what is used already, so many who are brought in right at the beginning can go beyond it together. Other agents on the same account count along, because only the whole account's use is known. You can change the 15% too.

**That nobody goes round in circles.** This is counted, and not left to the agents. Your next word starts the counts again.

- After 6 messages between two helpers, the next one goes to the lead, to decide.
- After 12 between the lead and one helper, or 40 in the whole team (10 for each helper if there are more than four), everything they write is held back and Crewisle asks you: go on, or stop them.
- The same message is not sent twice.
- An agent that makes the same call with the same failing result is told so after 5 times, and the call is refused after 10. With a result that is no failure it is 15 and 40. This holds for an agent that works alone too.
- Two that wait for each other are noticed, and so is a helper that fails or that you stop: whoever waits for it is told.
- A helper that can't go on without a word from you, such as one you have interrupted, stands below the talk until you write to it or stop it. One that only waits while nobody needs it ends with the lead's task.

**What else holds.** One agent changes a file at a time, with its editing tools: until its turn is over, the others are told who has it. Commands are not covered by that. Helpers that are done end with the lead's task, and go on with what they know when someone writes to them. Stopping or removing the lead does the same to its helpers. A team belongs to the conversation of the lead that it was made in: after **New conversation**, or `/clear` and `/resume` in the lead's terminal, the helpers and messages of the one before are set aside (`aside` in the database) and come back with it. If one of them is still at work when you do that in the terminal, it waits until they are done and you write to the lead again. An agent asks you one question at a time and goes on with what doesn't depend on the answer.

### What agents ask about

By default an agent asks only before it destroys something that can't be brought back: deleting a folder with work in it or a file that Git has no copy of, throwing away uncommitted changes, force pushing, dropping a database and the like.

- Before each command, a hook has Crewisle read it (`agents/permissions.rs`, with a small shell reader in `permissions/shell.rs`). It looks inside `sh -c`, `xargs`, `find -exec` and `$(…)` too.
- A single file is asked about when Git ignores it, such as a local database or `.env`: then nobody has a copy of it, and neither does Crewisle. Names like `*.db` are looked up first, and Git is asked in the file's own folder, because a project can hold several repositories.
- A name that the command sets itself is followed (`F=dev.db; rm "$F"`, `for f in *.db`). If only the running command knows it, as in `rm "$FILE"`, the agent asks.
- Writing over such a file is asked about too, unless it is empty: with `>`, `cp`, `mv`, `tee` or `truncate`. Adding to its end with `>>` is not.
- Without Git nobody has a copy of anything, so a file is asked about if it was there before the agent began. What the agent made since then it can delete. After a restart, its files from before count as having been there.
- On another computer Crewisle can't look, so deleting over `ssh` is always asked about, except in `/tmp`.
- What is let pass: what a script or a program deletes by itself, what an agent changes with its own editing tools, and writing over a file whose name is not known, that is on another computer or in a project without Git.
- What is built or installed again does not count: `node_modules`, `dist`, caches, temporary files, or a folder that Git ignores entirely.
- Crewisle only ever adds a question. It approves nothing by itself. Claude Code's auto mode still blocks what it finds dangerous, and Codex's sandbox and reviewer still hold.
- What an agent types into a program that is already running, such as an open shell, is not looked at.
- An agent without a project is asked about whatever it would change outside of its own folder, with its editing tools and with commands (`agents/permissions/outside.rs`). Reading and temporary files don't count. What a script it runs does can't be told from the command.
- Settings can make agents ask every time, or leave it to the account. Both count from an agent's next start.
- **Activity → Approval history** shows what was asked, what was answered and where.

### Tasks without a project

- Each has a folder in `~/Crewisle` and a hidden entry among the projects (`projects/own_folder.rs`), which holds its memory and activity. **Make it a project** only makes that entry visible. A name that is taken gets a number.
- The agent is told that the folder is its own, that nobody has to know code to use what it makes, and to leave the result in files there.
- Claude Code asks about each new folder whether you trust it. Crewisle notes in the account's `.claude.json` that you do for this one, which it has just made and which is empty. Codex is told the same when it starts, and nothing is written for it.
- **Files** lists what is in the folder, the latest first, without hidden files. Markdown becomes elements of the page one by one (`features/results/Markdown.tsx`), so nothing in a file can run in the window, and a picture from the web is only a link. Documents open in their own app. Whatever could run is shown in the Finder instead.
- Removing the agent leaves the folder, unless it is empty.

**What it sees.** Two more tools (`agents/overview.rs`) are offered to it, and to nobody else: `see_all_work` lists all agents, finished tasks, projects and limits, and `look_at_agent` shows one of them with its tasks, changes, team and the latest of its conversation. The conversation is read from the record that Claude Code or Codex keeps (`agents/conversation.rs`). Known kinds of secrets are hidden, and a helper it brings in does not get these tools.

### Changes, code and your own terminals

- **This task** compares the folder with how it was when you gave the agent its task, so what it has already committed counts too, and so does what a command changed. What is pushed goes from the list, whoever pushed it, and a file that changes again after that is compared with what was pushed. After you change the branch, the folder is compared with the branch you are on now: what makes the two differ is not shown, and what the agent did on the other one is there again when you go back. A word to an agent that is still working belongs to the same task. **Not committed** compares with the last commit, and **Branch**, in a worktree, with where the branch began.
- For that, `changes/snapshots.rs` takes the folder into a Git tree when a task begins. The tree and the files in it are in `~/.crewisle/snapshots/<agent id>/`, and nothing is added to your repository. They are replaced with the next task and deleted with the agent. Whether something is pushed is read from what your repository knows of its remotes, without asking them, and whether the branch was changed from Git's own record of what was checked out (the reflog). Files that Git ignores are left out, and so are new ones over 20 MB.
- It shows what changed in the folder, and not by whom. When two agents work in the same folder, or you do too, the changes of all are shown for each. In a worktree an agent is alone.
- Code can be changed in the editor and wherever changes are shown, there on the side that is new. Nothing is written before you save with Cmd+S, so an agent never reads half a thought. A dot marks what is not saved. It stays while you look at something else, and quitting asks about it.
- An agent may be at the same file. What it changes elsewhere in the file is joined with yours as you go. If it changed the same lines, or ones right beside them, you compare the two and choose. A file is never written over unless it is still as you last saw it (`changes/save.rs`).
- Saving keeps the file's line ends and permissions. Links, protected files and text that is not in UTF-8 can only be read. What you save counts among the changes like everything else in the folder.
- A project without Git has its code, but no changes.
- A terminal is your login shell and no agent: Crewisle does not watch what you do in it, and it has your own sign-ins and not those of an account. Each agent's folder has its own, as many as you open. With more than one, the tabs show what runs in each. Hiding them leaves them running. `exit` and the trash can end one, and removing the agent or quitting ends all.
- They open in the editor, or below the files of a task without a project, and not below the conversation, because Claude Code would print its last lines again each time the size of its own terminal changes.

### The editor

**Editor** on the page of an agent, or Cmd+E, opens the code of its folder over the whole window. Cmd+E again leads back. It is CodeMirror, with the same saving as above: nothing is written before Cmd+S, and never over what an agent changed meanwhile.

| Keys | |
| --- | --- |
| Cmd+P | Find a file, or a branch. `@` finds a name in the file, `:` goes to a line |
| Cmd+Shift+O, Ctrl+G | The names in the file, a line |
| Cmd+Shift+F, Cmd+F | Search and replace in all files, in this one |
| Cmd+D | Choose the next place with the same word, to change several at once |
| Cmd+B, Cmd+J | Show or hide the side, the terminals |
| Cmd+\\ | Split, or split the terminal if you are in it |
| Ctrl+Tab | The next tab |

- **Branches** are read from Git without checking them out (`editor/branches.rs`), so nothing in the folder changes while agents work there. You see all files of a branch, what is different in your folder, and can take over a single file. **Switch to it** really changes the branch. It is refused while an agent works in the folder, and when Git would overwrite what is not committed.
- **Changes** → **Not committed** commits what you have put in, or everything if you have put in nothing. Leave the message empty, and **Auto commit** has it written first. Nothing is committed or pushed before you click, or press Cmd+Enter in the message. **Push after each commit** is off until you turn it on. Your Git hooks run as in the terminal, a push never overwrites what is on the remote, and a commit can be undone as long as it is not pushed.
- The message is written by the smallest model of the agent's own account (`cli/ask.rs`), without tools and without keeping a conversation. It gets the changes, shortened to about 40 KB and without known kinds of secrets, and the subjects of the last 12 commits, to write in the same way. That uses a little of the account's limits.
- **How far an agent is** comes from its own plan (`agents/progress.rs`): the list of tasks of Claude Code, for which Crewisle turns its tools on, or the plan of Codex. Nothing is guessed. An agent that made no plan, as for a small task, shows only what it does now. Keeping the plan up to date costs it a few short calls.
- The line where an agent writes is taken from what it reports when it changes a file. What a command changes has no such line, but is marked as changed like the rest.
- The search leaves out what Git ignores. Replacing looks at each file anew, and leaves out one that an agent changes at that moment. You are told which.
- What you delete goes to the Trash.
- It does not know what the code means: there is no going to where something is defined, and no errors are underlined. What is suggested while you type is from the language and the words of the file.

### What runs on localhost

- `localhost/` asks macOS who listens (`lsof`) and what each process uses (`ps`), every 2 seconds while the page is open and every 30 seconds otherwise, so that the curves have a past. They are kept in memory only and begin when Crewisle is opened. 100% is one core of the processor.
- Everything that an agent starts inherits the address that the agent reports to. That is how a server is known as the agent's own, also after the agent has ended. For the rest, the programs above it tell where it comes from, and once those are gone, what the terminal has left in its variables. Of these only the few that tell that are looked at, and none is stored.
- One entry is a whole command: with `npm run dev` come the shell, npm and what the server itself has started. Two servers of one command are two entries, and stopping one leaves the other.
- **Stop** asks the processes to end and ends those by force that are still there after 5 seconds. Databases are never ended by force. An app is asked to quit, as from its own menu. A container is stopped through Docker. A service, such as one of Homebrew, is taken from macOS until you next log in, since it would be started again otherwise. Crewisle itself, the agents and the parts of macOS can't be stopped there.
- A process is stopped only if it is still the one that was shown: its number could belong to another by now.
- What runs as another user is not shown, such as what was started with `sudo`. macOS tells that only to an administrator.

### Pictures and files

Photos and files go along with a task: choose them with the paper clip, drop them on the window or paste them. They wait in the island and are sent with the task. What you paste into the terminal itself goes into its prompt, for you to write on.

- The agent gets copies in `~/.crewisle/attachments/<agent id>/`. They are deleted when its session ends, and all of them when Crewisle opens or quits. A restart keeps them, since the conversation goes on. A file from the folder the agent works in is not copied: it is told where the file is.
- It may read these copies without asking, through a rule passed with `--settings`. Nothing else is allowed by that.
- Claude reads neither HEIC nor some other formats, and does not know that a photo is turned. Such pictures become JPEG, at most 2576 pixels wide or high. Others stay as they are.
- A file can have 200 MB, and a task 20 files. Folders are refused.
- What an agent has seen stays in its tool's own record of the conversation, in the account's folder. Without it Resume would not work, and neither would `/resume`. Claude Code deletes these records by itself, after 30 days unless its settings say otherwise.

### Models and limits

- An agent runs on the account's default model, or on the one chosen for it, which is passed as `--model`: the newest of a kind (`opus`, `sonnet`, `haiku`, `fable`), an exact version such as `claude-opus-5-5`, or any other name typed in. Claude Code itself lists only the newest ones, so the versions are kept in `src/features/agents/models.ts`, and a new one is added there.
- For Codex the models come from Codex itself (`codex debug models`), so an update brings the new ones.
- Effort is how hard it thinks, from Low to Max, and for some models of Codex up to Ultra. Only the levels a model has are offered. Without a choice it is up to the account and the model.
- A new choice counts from the agent's next start, and restarting continues the same conversation. The account's own settings are never changed by it.
- What an agent really runs on, model and effort, and how much of the account's limits is used, comes from the report Claude Code gives its status line, and from Codex's record of the conversation. Crewisle sends no requests of its own for this and reads no sign-in. If the account has a status line, it still shows.
- So limits appear after an agent's first answer on an account, are as old as the last answer, and exist only for subscriptions. A period that has ended since is shown as started again, not as used.

### Notifications

They tell when an agent needs you, is done, or has stopped with an error. Each kind can be turned off under Settings → Notifications.

- They come only while Crewisle is not the app in front. A request or a question is left to the island while the island is up.
- If it is still not answered after 5 minutes, you are reminded once with a sound, also when the island is up or Crewisle is in front.
- A helper that is done is not worth a notification. The lead is, once all of it is done.
- There is one for each agent, the latest. It goes away when the agent works on, and a click opens the agent.
- macOS asks for permission when an agent is first started.

### The island

macOS has no Dynamic Island for apps to use. This is a floating panel of our own that never takes the focus and lets clicks beside it through.

- It is always there. Settings can show it only while the main window is minimized, hidden or closed, or never.
- It is on one display: the one with a notch, or else the main one.
- While nobody works, Crewisle's own logo looks out of it: an island with two eyes, which blinks, looks around and follows the pointer when that is on the island. Claude Code's crab stands for Claude agents and Codex's logo, on two legs, for Codex agents. It walks and thinks at the top while they work, and comes down to a request and waits there. When agents of both work, the two take turns. Core Animation plays it, so it takes next to no processor time.
- In the list that opens, each agent has its character beside its task. It walks while the agent works, waves when it needs an answer and sleeps when it is done.
- When an agent is done, the island opens into a card with confetti, colored light runs around its edge and the agent's character cheers. The card stays until you point at it, or until the agent works again. It comes only while the island is up.
- Pointing at the card opens what the agent said last, and "Show all" the other agents. The light and the character follow the pointer there, and pressing beside it makes it leap. Leaving puts it all away. With "Reduce motion" in macOS nothing moves.
- Pointing at a finished agent shows an ×, which hides it from the island. Its session is not touched, and it is back as soon as it does something again.
- A team is one entry. Its helpers are listed below the lead, each with what it is doing. If there is only one team, the closed island shows a dot for each agent instead of their number: blue works, green is done, yellow waits for you. Only the end of the whole task is celebrated.
- It opens by itself for a new request or question, unless you are in Crewisle, and closes again after 12 seconds. It stays yellow until you have answered, and the list says how long each agent has waited. A question that came with answers is answered by pressing one, and "Something else…" opens the app, since the island never has the keyboard. A question of the tool itself leads to its terminal. An agent that is only ready for its next task does not count.
- Approve and Reject answer the same request as the app and the terminal do. They count only 0.6 seconds after they appear, and so do the answers to a question, so that a click meant for something else approves nothing.

### The memory

<p><img src="docs/memory.png" alt="The Memory page: what agents remember about you, with one guess that waits for an answer" width="100%"></p>

It has four layers: you, a project, an agent, and the record of each session. Agents of every account share it, and an agent sees only its own project's part. One without a project can search all of it. What one agent of a team noted for itself, the others of the team see too, so a helper does not start from nothing.

- **How it is learned.** `hooks/` also serves a small MCP server (`memory/tools.rs`) with three tools: `remember`, `search_memory` and `retire_memory`. The agent decides what is worth a note while it works. Crewisle never runs a model just for the memory, but reading and saving notes counts toward the agent's usage like the rest of its work. Session records are built from the reported events, without a model.
- **What is known about you.** A note is kept at once only if the agent quotes you and the quote is found in what you wrote to it. Everything else is a guess: it waits under Memory, no agent acts on it, and it is used only after you confirm it. A guess you turn down is kept, so that it is not suggested again.
- **What agents may change.** They can correct or retire what agents noted about the project and their own work. A note you wrote stays as it is, and one about you changes only when you say something new.
- **A new conversation** gets the whole memory again, along with what the agent was asked for and did not finish. It goes on with that only if you ask for it.
- **How agents are told.** The `SessionStart` hook adds the memory to a new conversation (`memory/context.rs`). A running or resumed one is told only what has changed since. Under an agent, Memory shows the exact text.
- **Where it is.** The database is what counts. The files in `~/.crewisle/memory/` are written from it, so change notes in the app and not in the files.
- The own memory of Claude Code and Codex is turned off for these agents. It belongs to one account, and would drift apart from this one.

Claude Code connects to MCP servers in the background, so the tools can be missing from the very first request of a conversation.

### When something is cut off

- **The window's process ends**, for example because memory ran out. The agents don't live there: the window is drawn again and they go on.
- **Crewisle ends unexpectedly.** Its agents end with it. At the next start, any that is left over is ended, open requests expire, and each agent shows as stopped with its conversation ready to resume. Nothing is resumed by itself, since that could repeat something.
- **The connection to Claude or ChatGPT is lost**, or their servers fail. The tool first tries again by itself. After it gives up, Crewisle tells the agent every 10 seconds to go on in the same conversation, at most 20 times, and to look at what is already done before it does anything. Typing in its terminal, Esc or Stop ends that. Limits that are used up, a missing sign-in and the like are not tried again, because waiting a few seconds doesn't help there.
- **An agent ends.** The others are not affected, and what it printed can still be read.
- **Quitting** stops all agents first, and what runs in your own terminals. It asks before that if there is any, or code you changed and did not save.
- While agents run, macOS is asked not to slow Crewisle down in the background, because they wait for its answers. The Mac may still go to sleep.
- The activity feed forgets what is older than 90 days, or as long as Settings say. Approval history, tasks and memory stay.

With eight Claude agents at work at once, Crewisle and its window took about half of one processor core and 180 MB together (M1 Pro). Claude Code comes on top of that, with about 70 MB for an agent that has just started.

### Rules that shape the design

- Claude Code and Codex do every sign-in and store their own credentials in the Keychain, one entry per account's folder. Codex would use a plain file, so Crewisle tells it to use the Keychain, with every command. Crewisle never reads, copies or stores credentials.
- Every `claude` and `codex` process of an account goes through `src-tauri/src/cli/`, which drops what that tool would inherit from your shell: `ANTHROPIC_*` and `CLAUDE*`, or `OPENAI_*` and `CODEX_*`. One stray `ANTHROPIC_API_KEY` would otherwise replace the account's own sign-in.
- Crewisle itself changes no project files and commits nothing, except what you do yourself in the code and the editor. For an agent that works apart it adds a worktree and a `crewisle/…` branch to the repository. It never merges, never deletes a branch, and never deletes a worktree with uncommitted changes.
- Agents work in the project folder unless a worktree is chosen, and in a new folder if there is no project.
- Nothing is started or repeated by itself, except that a running agent goes on after a lost connection. Resuming opens the conversation and waits.
- Text is cleaned of anything that looks like a secret (`redact.rs`) before it is stored.
- Memory belongs to Crewisle. No memory table refers to an account.
- An event is `confirmed` when a process or hook reported it, and `inferred` when Crewisle worked it out.
- Closing the window keeps the app running. Cmd+Q quits.

## Develop

With the [requirements](#requirements) installed:

```sh
npm install
npm run tauri dev                      # run with live reload
npm test                               # interface tests
npm run test:rust                      # backend tests
npm run test:claude                    # the same against the installed Claude Code
npm run test:codex                     # and against the installed Codex
```

The last two run the real, interactive `claude` and `codex` with a local stand-in for their servers, so they use no account and cost nothing. Run them after an update: they show whether the hooks Crewisle depends on still behave the same. `CREWISLE_TEST_CODEX` names another `codex` to test.

Set `CREWISLE_HOME` to an absolute path to run against other data than your own. Only one copy runs at a time, so quit the installed app before `tauri dev`. Both use the same data, and once a newer version has changed its layout, an older one refuses to open it.

macOS gives notifications only to a signed app in a bundle, so `tauri dev` has none.

The app is signed ad hoc, which is enough on the Mac that built it. To give it to others without a warning from macOS, it has to be signed with a Developer ID and notarized by Apple.

## License

Crewisle is under the [MIT License](LICENSE). The names and logos of Claude, Codex and ChatGPT belong to their owners and are not covered by it.
