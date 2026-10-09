import { mount } from "svelte";
import App from "./App.svelte";
import { applyAppearance } from "./lib/appearance.svelte";
import { i18n } from "./lib/i18n.svelte";
import "./lib/tokens.css";
import "./lib/ui.css";

const target = document.getElementById("app");
if (target === null) {
  throw new Error("Élément #app introuvable dans index.html");
}
// Apparence et langue choisies la dernière fois, avant le premier affichage.
applyAppearance();
document.documentElement.lang = i18n.lang;
mount(App, { target });
