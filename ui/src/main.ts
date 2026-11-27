import { mount } from "svelte";
import { theme } from "./lib/theme.svelte";
import "./app.css";
import App from "./App.svelte";
import { installNativeFeel } from "./lib/native";

installNativeFeel();

theme.init();

export default mount(App, { target: document.getElementById("app")! });
