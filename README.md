# Organizer

Organisateur de fichiers assisté par IA, pour macOS, Linux et Windows (Tauri v2 : cœur Rust,
interface Svelte). L'IA **propose**, des politiques non contournables **filtrent**, et
l'utilisateur **décide** : rien ne bouge sans aperçu validé, tout est annulable, et la
suppression passe uniquement par la corbeille du système.

État : **incrément 0** (squelette, filet de vérification, CI). Le plan complet est dans
[`docs/PLAN.md`](docs/PLAN.md), le modèle de menaces dans [`docs/THREATS.md`](docs/THREATS.md).

## Lancer

Prérequis : Rust stable (via `rustup`), Node 24 LTS (voir `.nvmrc`). Sous Linux, les
dépendances système de Tauri (liste dans `.github/workflows/ci.yml`).

```bash
npm install        # installe les dépendances et branche le hook pre-commit
npm run tauri dev  # lance l'application
npm run check      # fmt, clippy -D warnings, tests Rust, typecheck, eslint, vitest
```

## Organisation

| Dossier | Contenu |
|---|---|
| `crates/core` | cœur sans dépendance OS |
| `src-tauri` | coquille Tauri (commandes = façades sur le cœur) |
| `ui` | interface Svelte 5 + TypeScript |
| `features` | comportements attendus (Gherkin) |
| `docs` | spec, plan, menaces, notes de recherche |
| `.claude` | harness Claude Code : agents, commande `/increment`, hooks, skill de design |
| `captures` | captures d'écran de l'app et de la chaîne au travail |
