import { mount } from "svelte";
import { theme } from "./lib/theme.svelte";
import "./app.css";
import App from "./App.svelte";

// Keep the webview's own context menu out of the app (cards have their own).
if (!import.meta.env.DEV) {
  document.addEventListener("contextmenu", (e) => {
    const t = e.target as HTMLElement;
    if (!t.closest("input, textarea, .selectable")) e.preventDefault();
  });
}

theme.init();

export default mount(App, { target: document.getElementById("app")! });
