import { mount } from "svelte";
import App from "./App.svelte";
import "./lib/tokens.css";
import "./lib/ui.css";

const target = document.getElementById("app");
if (target === null) {
  throw new Error("Élément #app introuvable dans index.html");
}
mount(App, { target });
