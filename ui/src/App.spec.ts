import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import App from "./App.svelte";

let app: ReturnType<typeof mount> | undefined;

async function render(): Promise<HTMLElement> {
  const target = document.createElement("div");
  document.body.append(target);
  app = mount(App, { target });
  // Laisse la promesse d'invoke se résoudre, puis le bloc {#await} se mettre à jour.
  await tick();
  await Promise.resolve();
  flushSync();
  return target;
}

afterEach(() => {
  if (app) unmount(app);
  document.body.innerHTML = "";
  invoke.mockReset();
});

describe("App", () => {
  it("affiche l'identité renvoyée par le cœur", async () => {
    invoke.mockResolvedValue({ core_name: "organizer-core", core_version: "1.2.3" });
    const view = await render();
    expect(invoke).toHaveBeenCalledWith("app_info");
    expect(view.textContent).toContain("organizer-core 1.2.3");
  });

  it("affiche l'erreur au lieu de planter si le cœur ne répond pas", async () => {
    invoke.mockRejectedValue("canal IPC fermé");
    const view = await render();
    expect(view.querySelector(".error")?.textContent).toContain("canal IPC fermé");
  });
});
