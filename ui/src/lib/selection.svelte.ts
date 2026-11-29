// List selection like a file manager: click selects one item, Ctrl/Cmd+click
// adds or removes one, Shift+click selects the range from the last clicked
// item (Ctrl+Shift adds the range to what is already selected).

export class Selection {
  keys = $state<Set<string>>(new Set());
  /** The item the next Shift+click measures from. */
  anchor: string | null = null;

  get size() {
    return this.keys.size;
  }

  has(key: string) {
    return this.keys.has(key);
  }

  /** `order` is the visible list, top to bottom. */
  click(e: MouseEvent | KeyboardEvent, key: string, order: string[]) {
    const additive = e.ctrlKey || e.metaKey;
    if (e.shiftKey && this.anchor !== null && order.includes(this.anchor)) {
      const a = order.indexOf(this.anchor);
      const b = order.indexOf(key);
      const range = order.slice(Math.min(a, b), Math.max(a, b) + 1);
      this.keys = new Set(additive ? [...this.keys, ...range] : range);
      return;
    }
    if (additive) this.toggle(key);
    else this.keys = new Set([key]);
    this.anchor = key;
  }

  /** A checkbox: toggles one item (Shift extends the range like a click). */
  check(e: MouseEvent, key: string, order: string[]) {
    if (e.shiftKey) this.click({ ctrlKey: true, metaKey: false, shiftKey: true } as MouseEvent, key, order);
    else {
      this.toggle(key);
      this.anchor = key;
    }
  }

  toggle(key: string) {
    const next = new Set(this.keys);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    this.keys = next;
  }

  set(keys: Iterable<string>) {
    this.keys = new Set(keys);
  }

  clear() {
    this.keys = new Set();
    this.anchor = null;
  }

  /** Keeps only keys still present (after a reload) and applies renames. */
  retain(present: Set<string>, renamed?: Map<string, string>) {
    const next = [...this.keys].map((k) => renamed?.get(k) ?? k).filter((k) => present.has(k));
    if (next.length !== this.keys.size || renamed?.size) this.keys = new Set(next);
    if (this.anchor) this.anchor = renamed?.get(this.anchor) ?? this.anchor;
  }
}

/** True when the click landed on a control inside the row (switch, button, link). */
export function onControl(e: Event): boolean {
  const t = e.target as HTMLElement | null;
  return !!t?.closest("button, input, a, select, textarea, [role=switch], [data-no-select]");
}
