import { app } from "./store.svelte";

/** Last scroll offset of each remembered scroller, for this session. */
const saved = new Map<string, number>();

const USER_INPUT = ["wheel", "touchstart", "mousedown", "keydown"] as const;

/**
 * Svelte action: remembers how far `node` is scrolled under `key` and, when
 * the page is reached with Back or Forward, scrolls it there again. Content
 * that is still loading is waited for (up to 3 s) by re-applying the offset
 * each frame; any input from the user ends the wait. A page opened any other
 * way starts at the top.
 */
export function keepScroll(node: HTMLElement, key: string) {
  let current = key;
  let frame = 0;

  const stop = () => {
    cancelAnimationFrame(frame);
    frame = 0;
  };
  const onScroll = () => {
    if (!frame) saved.set(current, node.scrollTop);
  };

  function start() {
    stop();
    const want = app.nav === "push" ? 0 : (saved.get(current) ?? 0);
    if (want <= 0) {
      node.scrollTop = 0;
      saved.set(current, 0);
      return;
    }
    const until = performance.now() + 3000;
    const step = () => {
      node.scrollTop = want;
      if (Math.abs(node.scrollTop - want) < 1 || performance.now() > until) {
        frame = 0;
        saved.set(current, node.scrollTop);
        return;
      }
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
  }

  node.addEventListener("scroll", onScroll, { passive: true });
  for (const ev of USER_INPUT) node.addEventListener(ev, stop, { passive: true });
  start();

  return {
    update(next: string) {
      if (next === current) return;
      current = next;
      start();
    },
    destroy() {
      stop();
      node.removeEventListener("scroll", onScroll);
      for (const ev of USER_INPUT) node.removeEventListener(ev, stop);
    },
  };
}
