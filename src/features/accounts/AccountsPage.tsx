import { confirm } from "@tauri-apps/plugin-dialog";
import { useState, type FormEvent } from "react";
import { Button, FIELD, Menu, NameField, Rows } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { Empty, Page } from "../../components/Page";
import { ProviderMark, PROVIDERS } from "../../components/ProviderMark";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import {
  addAccount,
  cancelSignIn,
  checkAccount,
  getSignInLine,
  listAccounts,
  removeAccount,
  renameAccount,
  setDefaultAccount,
  signInAccount,
  signOutAccount,
} from "../../services/backend";
import type { Account, Provider } from "../../types";
import { LimitBars } from "./Limits";

export function AccountsPage() {
  const { data: accounts, error } = useLive(listAccounts, "accounts:changed");
  const [adding, setAdding] = useState(false);
  const action = useAction();

  const add = (name: string, provider: Provider) => {
    setAdding(false);
    void action.run(async () => signInAccount((await addAccount(name, provider)).id));
  };

  return (
    <Page
      title="Accounts"
      error={error}
      action={
        <Button primary disabled={adding} onClick={() => setAdding(true)}>
          Add account
        </Button>
      }
    >
      {action.error && <Notice>{action.error}</Notice>}
      {adding && <NewAccount onSubmit={add} onCancel={() => setAdding(false)} />}
      {accounts?.length === 0 && !adding && (
        <Empty title="No accounts yet">
          Add each Claude and ChatGPT account you want agents to use. You sign in on Claude's or ChatGPT's own page, and
          every account keeps separate settings and history.
        </Empty>
      )}
      {accounts && accounts.length > 0 && (
        <Rows>
          {accounts.map((account) => (
            <AccountRow key={account.id} account={account} sameLogin={sameLogin(account, accounts)} />
          ))}
        </Rows>
      )}
    </Page>
  );
}

const KINDS = [
  ["claude", "Claude", "Agents run in Claude Code"],
  ["codex", "ChatGPT", "Agents run in Codex"],
] as const;

function NewAccount({ onSubmit, onCancel }: { onSubmit: (name: string, provider: Provider) => void; onCancel: () => void }) {
  const [provider, setProvider] = useState<Provider>("claude");
  const [name, setName] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (name.trim()) onSubmit(name.trim(), provider);
  };
  return (
    <form
      aria-label="New account"
      className="mb-6 space-y-3 rounded-[26px] bg-white/5 p-5"
      onSubmit={submit}
      onKeyDown={(event) => event.key === "Escape" && onCancel()}
    >
      <h2 className="px-1 pb-1 font-round text-[18px] font-semibold">Whose account is it?</h2>
      <div role="radiogroup" aria-label="Whose account" className="grid grid-cols-2 gap-3">
        {KINDS.map(([kind, label, what]) => (
          <label
            key={kind}
            className="flex items-center gap-3.5 rounded-[20px] bg-white/4 px-4 py-3.5 has-checked:bg-white/8 has-checked:ring-[1.5px] has-checked:ring-accent has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent"
          >
            <input
              type="radio"
              name="provider"
              aria-label={label}
              checked={provider === kind}
              onChange={() => setProvider(kind)}
              className="sr-only"
            />
            <ProviderMark provider={kind} size={kind === "claude" ? 24 : 30} />
            <span>
              <span className="block font-round text-[16px] font-semibold">{label}</span>
              <span className="block text-muted">{what}</span>
            </span>
          </label>
        ))}
      </div>
      <div className="flex items-center gap-2">
        <input
          autoFocus
          required
          aria-label="Account name"
          placeholder="Name it: Work, Personal…"
          maxLength={80}
          value={name}
          onChange={(event) => setName(event.target.value)}
          className={`${FIELD} min-w-0 flex-1`}
        />
        <Button onClick={onCancel}>Cancel</Button>
        <Button primary type="submit" disabled={!name.trim()}>
          Continue in the browser
        </Button>
      </div>
      <p className="px-1 text-faint">
        You sign in on {PROVIDERS[provider].login}'s own page. Crewisle never sees your password.
      </p>
    </form>
  );
}

/** The browser may still be signed in to another account, so one login is easily added twice. */
function sameLogin(account: Account, accounts: Account[]) {
  if (!account.email) return undefined;
  const isSame = (other: Account) => other.provider === account.provider && other.email === account.email;
  return accounts.find((other) => other.id !== account.id && isSame(other))?.name;
}

function AccountRow({ account, sameLogin }: { account: Account; sameLogin?: string }) {
  const { run, error, busy } = useAction();
  const [renaming, setRenaming] = useState(false);
  const signedIn = account.authStatus === "signed_in";
  const waiting = account.signIn?.state === "in_progress";
  const { tool, login } = PROVIDERS[account.provider];

  const remove = async () => {
    const confirmed = await confirm(
      `It will be signed out, and its ${tool} settings and session history will be deleted from this Mac. The ${login} account itself is not affected.`,
      { title: `Remove ${account.name}?`, kind: "warning", okLabel: "Remove" },
    );
    if (confirmed) await run(() => removeAccount(account.id));
  };

  return (
    <div className="grid grid-cols-[2rem_minmax(0,1fr)] gap-x-4 px-1.5 py-5">
      <span className="grid h-7 place-items-center">
        <ProviderMark provider={account.provider} size={account.provider === "claude" ? 20 : 26} />
      </span>
      <div className="flex items-start justify-between gap-6">
        <div className="min-w-0">
          <div className="flex h-7 items-center gap-2.5">
            {renaming ? (
              <NameField
                label="Account name"
                initial={account.name}
                onCancel={() => setRenaming(false)}
                onSubmit={(name) => {
                  setRenaming(false);
                  void run(() => renameAccount(account.id, name));
                }}
              />
            ) : (
              <span className="truncate font-round text-[18px] font-semibold">{account.name}</span>
            )}
            {account.isDefault && <span className="text-accent">Default</span>}
          </div>
          <p className="truncate text-muted">
            <AuthLine account={account} />
            {account.agentCount > 0 && (
              <span className="ml-3 text-faint">
                Used by {account.agentCount === 1 ? "1 agent" : `${account.agentCount} agents`}
              </span>
            )}
          </p>
          {sameLogin && <p className="mt-0.5 text-waiting">Same {login} login as {sameLogin}</p>}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {waiting ? (
            <Button onClick={() => run(() => cancelSignIn(account.id))}>Cancel</Button>
          ) : (
            !signedIn && (
              <Button disabled={busy} onClick={() => run(() => signInAccount(account.id))}>
                Sign in
              </Button>
            )
          )}
          <Menu
            label={`Actions for ${account.name}`}
            items={[
              { label: "Rename", onSelect: () => setRenaming(true) },
              ...(account.isDefault
                ? []
                : [{ label: "Make default", onSelect: () => void run(() => setDefaultAccount(account.id)) }]),
              { label: "Check sign-in", onSelect: () => void run(() => checkAccount(account.id)) },
              ...(signedIn ? [{ label: "Sign out", onSelect: () => void run(() => signOutAccount(account.id)) }] : []),
              { label: "Remove…", destructive: true, onSelect: () => void remove() },
            ]}
          />
        </div>
      </div>
      <div className="col-start-2">
        {signedIn && account.limits.length > 0 && (
          <div className="mt-3.5">
            <LimitBars limits={account.limits} />
          </div>
        )}
        {signedIn && account.limits.length === 0 && (
          <p className="mt-0.5 text-faint">Its limits show here once an agent has got its first answer.</p>
        )}
        {waiting && <SignInHelp account={account} />}
        {account.signIn?.state === "failed" && <Problem>Sign-in didn't finish. {account.signIn.problem}</Problem>}
        {error && <Problem>{error}</Problem>}
      </div>
    </div>
  );
}

const Problem = ({ children }: { children: React.ReactNode }) => (
  <p role="alert" className="mt-2 text-failed select-text">
    {children}
  </p>
);

function AuthLine({ account }: { account: Account }) {
  if (account.signIn?.state === "in_progress") return "Waiting for you to sign in";
  switch (account.authStatus) {
    case "signed_in": {
      const plan = account.plan && account.plan.charAt(0).toUpperCase() + account.plan.slice(1);
      return (
        <>
          <span className="text-ink">Signed in</span>
          {[account.email, plan].filter(Boolean).map((detail) => (
            <span key={detail} className="ml-3 select-text">
              {detail}
            </span>
          ))}
        </>
      );
    }
    case "signed_out":
      return "Signed out";
    case "error":
      return <span className="text-failed">Sign-in could not be checked</span>;
    case "unknown":
      return "Not checked yet";
  }
}

function SignInHelp({ account }: { account: Account }) {
  const [line, setLine] = useState<string>();
  const { login } = PROVIDERS[account.provider];
  const { run, error } = useAction();
  return (
    <div className="mt-3 rounded-2xl bg-white/5 px-4 py-3 text-muted">
      <p>Finish signing in in your browser. If the page shows a different {login} account, switch
        accounts there first.</p>
      {line ? (
        <>
          <p className="mt-2">Cancel here, run this in Terminal, then choose Check sign-in from the account's menu:</p>
          <code className="mt-1.5 block rounded-xl bg-canvas px-3 py-2 font-mono text-[12px] break-all text-ink select-all">
            {line}
          </code>
        </>
      ) : (
        <button
          type="button"
          className="mt-1.5 text-ink underline decoration-line underline-offset-3 hover:decoration-current"
          onClick={() => run(async () => setLine(await getSignInLine(account.id)))}
        >
          The browser didn't work
        </button>
      )}
      {error && <Problem>{error}</Problem>}
    </div>
  );
}
