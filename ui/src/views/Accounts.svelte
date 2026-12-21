<script lang="ts">
  import CopyButton from "../components/CopyButton.svelte";
  import { ask } from "../lib/confirm.svelte";
  import { Copy, ExternalLink, Plus } from "@lucide/svelte";
  import Avatar from "../components/Avatar.svelte";
  import Modal from "../components/Modal.svelte";
  import { api, message } from "../lib/api";
  import { ago } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Account, LoginCode } from "../lib/types";

  let signingIn = $state(false);
  let code = $state<LoginCode | null>(null);
  let loginError = $state<string | null>(null);
  /** A sign-in is running in the backend. Kept apart from `signingIn`: the
   * dialog clears that (its bound `open`) before calling `closeLogin`. */
  let pending = false;
  /** Counts sign-in attempts, so a cancelled one finishing late changes nothing. */
  let attempt = 0;

  async function add() {
    signingIn = true;
    pending = true;
    const mine = ++attempt;
    code = null;
    loginError = null;
    try {
      const account = await api.loginBrowser();
      if (mine !== attempt) return;
      pending = false;
      await app.refreshAccounts();
      signingIn = false;
      app.info(`Signed in as ${account.username}`);
    } catch (e) {
      if (mine !== attempt) return;
      pending = false;
      if (signingIn) loginError = message(e);
    }
  }

  // Fallback for machines without a usable browser: enter a code on another device.
  async function addWithCode() {
    signingIn = true;
    pending = true;
    const mine = ++attempt;
    code = null;
    loginError = null;
    try {
      const c = await api.startLogin();
      if (mine !== attempt) return;
      code = c;
      const account = await api.completeLogin();
      if (mine !== attempt) return;
      pending = false;
      await app.refreshAccounts();
      signingIn = false;
      app.info(`Signed in as ${account.username}`);
    } catch (e) {
      if (mine !== attempt) return;
      pending = false;
      if (signingIn) loginError = message(e);
    }
  }

  function closeLogin() {
    signingIn = false;
    if (pending) {
      pending = false;
      attempt++;
      api.cancelLogin().catch(() => {});
    }
  }

  async function use(a: Account) {
    try {
      await api.setActiveAccount(a.uuid);
      await app.refreshAccounts();
    } catch (e) {
      app.error(message(e));
    }
  }

  async function remove(a: Account) {
    const ok = await ask(`Sign out ${a.username}? Its saved sign-in is deleted from the system keyring.`, {
      title: "Sign out?",
      kind: "warning",
      okLabel: "Sign out",
      cancelLabel: "Cancel",
    });
    if (!ok) return;
    try {
      await api.removeAccount(a.uuid);
      await app.refreshAccounts();
    } catch (e) {
      app.error(message(e));
    }
  }
</script>

<div class="page">
  <header>
    <h1>Accounts</h1>
    <button class="btn primary" onclick={add}><Plus size={15} /> Add Microsoft account</button>
  </header>

  {#if app.config?.dev_offline_account}
    <p class="note">
      Development mode is on: every launch uses the offline account “{app.config.dev_offline_account}”. Turn it off in
      Settings to play with these accounts.
    </p>
  {/if}

  {#if app.accounts.accounts.length === 0}
    <div class="empty">
      <p>No accounts yet. Add the Microsoft account that owns Minecraft: Java Edition.</p>
      <button class="btn ghost" onclick={addWithCode}>No browser here? Sign in with a code</button>
    </div>
  {:else}
    <ul class="accounts">
      {#each app.accounts.accounts as a (a.uuid)}
        {@const active = a.uuid === app.accounts.active}
        <li class:active>
          <Avatar account={a} size={40} />
          <div class="who">
            <h3>{a.username}</h3>
            <span class="faint num">{a.uuid}</span>
          </div>
          <span class="dim">{a.last_used ? `Played ${ago(a.last_used).toLowerCase()}` : "Not used yet"}</span>
          {#if active}
            <span class="chip current">In use</span>
          {:else}
            <button class="btn" onclick={() => use(a)}>Use this account</button>
          {/if}
          <button class="btn ghost" onclick={() => remove(a)}>Sign out</button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<Modal bind:open={signingIn} title="Sign in with Microsoft" onclose={closeLogin}>
  {#if loginError}
    <p class="err">{loginError} <CopyButton text={loginError} label="Copy error" size={13} /></p>
  {:else if code}
    {@const c = code}
    <p>Open the Microsoft sign-in page and enter this code:</p>
    <div class="code">
      <span class="num">{c.user_code}</span>
      <button
        class="btn ghost icon"
        aria-label="Copy code"
        title="Copy code"
        onclick={() => navigator.clipboard.writeText(c.user_code).catch(() => {})}><Copy size={16} /></button
      >
    </div>
    <button class="btn primary" onclick={() => api.openUrl(c.verification_uri)}>
      <ExternalLink size={15} /> Open {c.verification_uri.replace(/^https:\/\//, "")}
    </button>
    <p class="dim waiting">Waiting for you to finish signing in…</p>
  {:else}
    <p>Finish signing in in your browser, then come back here.</p>
    <p class="dim waiting">Waiting for Microsoft…</p>
  {/if}

  {#snippet footer()}
    <button class="btn" onclick={closeLogin}>{loginError ? "Close" : "Cancel"}</button>
  {/snippet}
</Modal>

<style>
  .page {
    display: grid;
    align-content: start;
    gap: var(--s5);
    height: 100%;
    overflow: auto;
    padding: var(--s5) var(--s6) var(--s6);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .note {
    max-width: 720px;
    padding: var(--s3) var(--s4);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
  }

  .accounts {
    display: grid;
    gap: var(--s2);
    margin: 0;
    padding: 0;
    list-style: none;
    max-width: 900px;
  }

  li {
    display: grid;
    grid-template-columns: auto 1fr auto auto auto;
    align-items: center;
    gap: var(--s4);
    padding: var(--s3) var(--s4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  li.active {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  }

  .who {
    display: grid;
    min-width: 0;
  }

  .who .faint {
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .current {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .code {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--s2);
    padding: var(--s4);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: 28px;
    font-weight: 600;
    letter-spacing: 0.12em;
  }

  .waiting {
    font-size: 12px;
  }

  .err {
    color: var(--danger);
  }
</style>
