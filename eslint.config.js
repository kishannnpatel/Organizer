import js from "@eslint/js";
import svelte from "eslint-plugin-svelte";
import globals from "globals";
import ts from "typescript-eslint";

export default ts.config(
  { ignores: ["dist/", "target/", "src-tauri/gen/", "src-tauri/target/", ".claude/"] },
  js.configs.recommended,
  ...ts.configs.recommended,
  ...svelte.configs.recommended,
  {
    languageOptions: { globals: { ...globals.browser } },
    rules: { eqeqeq: "error", "no-debugger": "error", "no-eval": "error" },
  },
  {
    files: ["**/*.svelte", "**/*.svelte.ts"],
    languageOptions: { parserOptions: { parser: ts.parser } },
  },
  {
    // Scripts JavaScript for Automation (osascript) : pont ObjC (`ObjC`, `$`) ; une méthode
    // sans argument s'appelle en lisant la propriété (`$.NSGraphicsContext.saveGraphicsState;`).
    files: ["crates/os/src/*.js"],
    languageOptions: { globals: { ObjC: "readonly", $: "readonly" } },
    rules: {
      "@typescript-eslint/no-unused-expressions": "off",
      "@typescript-eslint/no-unused-vars": ["error", { varsIgnorePattern: "^run$" }],
    },
  },
);
