// In-app confirmations, drawn by ConfirmDialog.svelte inside the window
// (not the desktop's own dialog). Same call shape as the dialog plugin's
// `ask`, so callers only change their import.

export interface AskOptions {
  title: string;
  kind?: "info" | "warning";
  okLabel?: string;
  cancelLabel?: string;
}

interface Pending extends AskOptions {
  message: string;
  resolve: (ok: boolean) => void;
}

class ConfirmStore {
  current = $state<Pending | null>(null);

  ask(message: string, opts: AskOptions): Promise<boolean> {
    // A new question answers an open one with "no".
    this.current?.resolve(false);
    return new Promise((resolve) => {
      this.current = { ...opts, message, resolve };
    });
  }

  finish(ok: boolean) {
    const c = this.current;
    if (!c) return;
    this.current = null;
    c.resolve(ok);
  }
}

export const confirmStore = new ConfirmStore();

export function ask(message: string, opts: AskOptions): Promise<boolean> {
  return confirmStore.ask(message, opts);
}
