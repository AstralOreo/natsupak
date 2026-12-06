// Closing popups (dropdowns, menus) from their full-window scrim.
//
// They close on the press of the left button rather than on `click`: in the
// app window a left click on the scrim did not always arrive (the user could
// only close them with the right button, whose contextmenu event comes on
// press). The click that follows the press is swallowed, so it does not also
// hit whatever lies under the closed popup.

/** Swallows the next click (within half a second), e.g. the release that ends
 *  a press which already closed a popup. */
export function swallowNextClick() {
  const stop = (e: MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    window.removeEventListener("click", stop, true);
  };
  window.addEventListener("click", stop, true);
  setTimeout(() => window.removeEventListener("click", stop, true), 500);
}

/** Props for a scrim: closes on any button press; right clicks never show the
 *  webview's menu. */
export function scrimHandlers(close: () => void) {
  return {
    onpointerdown: (e: PointerEvent) => {
      e.preventDefault();
      if (e.button === 0) swallowNextClick();
      close();
    },
    oncontextmenu: (e: MouseEvent) => e.preventDefault(),
  };
}
