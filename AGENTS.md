# Organizer — règles pour les agents (OpenCode)

Les règles du projet sont dans [CLAUDE.md](CLAUDE.md) (stack, règles fichiers et matériel
absolues, IA, confidentialité, anti AI slop, design) et le plan dans
[docs/PLAN.md](docs/PLAN.md). Ce fichier les reprend pour OpenCode ; les deux harnais sont
équivalents :

| Rôle | OpenCode | Claude Code |
|---|---|---|
| Orchestrateur (n'écrit pas de code) | `.opencode/agent/architect.md` | session principale |
| Seul agent qui écrit | `.opencode/agent/dev.md` | session principale |
| Relecture (lecture seule) | `.opencode/agent/reviewer.md` | `.claude/agents/reviewer.md` |
| Sécurité (lecture seule) | `.opencode/agent/safety.md` | `.claude/agents/safety.md` |
| Incrément | `/increment` (`.opencode/command/increment.md`) | `/increment` (`.claude/commands/`) |
| Vérif. après écriture | plugin `.opencode/plugin/checks.js` | hook `PostToolUse` (`.claude/settings.json`) |
| Design | skill `anti-slop-design` (`.claude/skills/`) | idem |
| Filet bloquant | hook git `.githooks/pre-commit` → `npm run check` | idem |

Commande à lancer avant de déclarer une tâche finie : `npm run check`.
