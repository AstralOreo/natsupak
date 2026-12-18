import { mount } from "svelte";
import { theme } from "./lib/theme.svelte";
import "./app.css";
import App from "./App.svelte";
import { installLinkHandler } from "./lib/links";
import { installNativeFeel } from "./lib/native";

installNativeFeel();
installLinkHandler();

theme.init();

export default mount(App, { target: document.getElementById("app")! });
