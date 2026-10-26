//! `organizer` : la CLI du même cœur que l'application, avec les mêmes politiques.
//! Toute action passe par `policy::review` puis `exec::execute`, après confirmation.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use organizer_core::analysis;
use organizer_core::exec::{self, BatchReport};
use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::journal::Journal;
use organizer_core::plan::{Plan, Scheme, propose};
use organizer_core::policy::{
    Action, Consent, Origin, PolicyConfig, PolicyContext, Proposal, Review, review,
};
use organizer_core::scan::{Depth, scan};
use organizer_os::{NativeCloud, NativeTrash};

mod mcp;

const USAGE: &str = "organizer - rangement sûr, mêmes politiques que l'application

Usage :
  organizer plan <dossier> [--recursive] [--json]   calcule l'aperçu, ne touche à rien
  organizer apply <dossier> [--recursive]           applique l'aperçu après confirmation
  organizer apply --plan <plan.json> <dossier>      applique un plan JSON (revu par les politiques)
  organizer undo                                    annule le dernier rangement
  organizer forgotten <dossier> [--years N]         dossiers dont rien n'a servi depuis N ans
  organizer duplicates <dossier>                    doublons exacts
  organizer sensitive <dossier>                     documents sensibles (IBAN, cartes, secrets)
  organizer disk <dossier>                          espace occupé, mesuré
  organizer search <dossier> <requête>              recherche locale
  organizer demo <dossier-vide>                     crée un faux bureau en désordre
  organizer eval [--write-baseline]                 banc d'évaluation sur le jeu de démo
  organizer mcp                                     serveur MCP (stdio), outils en lecture seule";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Message(message)) => {
            eprintln!("organizer : {message}");
            ExitCode::FAILURE
        }
    }
}

enum Failure {
    Usage,
    Message(String),
}

impl<E: std::fmt::Display> From<E> for Failure {
    fn from(error: E) -> Self {
        Failure::Message(error.to_string())
    }
}

fn run(args: &[String]) -> Result<(), Failure> {
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let positional: Vec<&String> = {
        let mut out = Vec::new();
        let mut skip = false;
        for a in args.iter().skip(1) {
            if skip {
                skip = false;
            } else if a == "--years" || a == "--plan" {
                skip = true;
            } else if !a.starts_with("--") {
                out.push(a);
            }
        }
        out
    };
    let depth = if flag("--recursive") {
        Depth::Recursive
    } else {
        Depth::TopLevel
    };
    let folder = |i: usize| -> Result<PathBuf, Failure> {
        let raw = positional.get(i).ok_or(Failure::Usage)?;
        resolve(raw)
    };

    match args.first().map(String::as_str) {
        Some("plan") => {
            let root = folder(0)?;
            let rules = rules()?;
            let plan = propose(&scan(&root, &rules, depth)?, Scheme::ByType, &rules);
            if flag("--json") {
                let moves: Vec<_> = plan
                    .moves
                    .iter()
                    .map(|m| serde_json::json!({ "from": rel(&root, &m.from), "to": rel(&root, &m.to) }))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&moves)?);
            } else {
                print_plan(&root, &plan);
            }
            Ok(())
        }
        Some("apply") => {
            let root = folder(0)?;
            let rules = rules()?;
            let proposals = match value("--plan") {
                Some(file) => proposals_from_json(&root, Path::new(&file))?,
                None => {
                    let plan = propose(&scan(&root, &rules, depth)?, Scheme::ByType, &rules);
                    print_plan(&root, &plan);
                    Proposal::from_plan(&plan, Origin::Cli)
                }
            };
            if proposals.is_empty() {
                println!("Rien à ranger.");
                return Ok(());
            }
            if !confirm(&format!(
                "Appliquer {} déplacement(s) ? [o/N] ",
                proposals.len()
            ))? {
                println!("Rien n'a bougé.");
                return Ok(());
            }
            let checked = review(&root, proposals, &context(&rules), Consent::Validated);
            print_refusals(&root, &checked);
            let mut journal = journal()?;
            exec::recover(&mut journal, &NativeTrash)?;
            let report = exec::execute(&mut journal, &rules, &NativeTrash, checked.approved)?;
            print_report(&root, &report);
            Ok(())
        }
        Some("undo") => {
            let rules = rules()?;
            let mut journal = journal()?;
            exec::recover(&mut journal, &NativeTrash)?;
            let report = exec::undo_last(&mut journal, &rules, &NativeTrash)?;
            print_report(Path::new(""), &report);
            Ok(())
        }
        Some("forgotten") => {
            let root = folder(0)?;
            let years: u64 = value("--years")
                .map_or(Ok(2), |y| y.parse())
                .map_err(|_| Failure::Usage)?;
            let found = analysis::forgotten_folders(
                &root,
                &rules()?,
                Duration::from_secs(years * 365 * 86_400),
                SystemTime::now(),
            )?;
            for f in &found {
                println!(
                    "{}/  {} fichiers  {} o{}",
                    rel(&root, &f.path),
                    f.files,
                    f.bytes,
                    if f.protected {
                        "  (protégé : archiver, jamais jeter)"
                    } else {
                        ""
                    }
                );
            }
            println!("{} dossier(s) oublié(s) depuis {years} an(s).", found.len());
            Ok(())
        }
        Some("duplicates") => {
            let root = folder(0)?;
            for g in analysis::duplicates(&root, &rules()?)? {
                println!("garde {}", rel(&root, &g.keep));
                for (copy, _) in &g.copies {
                    println!("  copie {}", rel(&root, copy));
                }
            }
            Ok(())
        }
        Some("sensitive") => {
            let root = folder(0)?;
            for f in analysis::sensitive_files(&root, &rules()?)? {
                println!("{}  ({:?})", rel(&root, &f.path), f.kind);
            }
            Ok(())
        }
        Some("disk") => {
            let root = folder(0)?;
            let usage = analysis::disk_usage(&root, &rules()?)?;
            println!("{} o mesurés dans {} fichiers", usage.total, usage.files);
            for (kind, bytes) in &usage.by_type {
                println!("  {kind:<18} {bytes} o");
            }
            Ok(())
        }
        Some("search") => {
            let root = folder(0)?;
            let query = positional.get(1).ok_or(Failure::Usage)?;
            for (path, score) in analysis::search(&root, &rules()?, query)? {
                println!("{score:>3}  {}", rel(&root, &path));
            }
            Ok(())
        }
        Some("demo") => {
            let raw = positional.first().ok_or(Failure::Usage)?;
            std::fs::create_dir_all(raw)?;
            let summary = organizer_core::demo::generate(Path::new(raw), 42)?;
            println!("{} fichiers créés dans {raw}", summary.files);
            Ok(())
        }
        Some("eval") => eval(flag("--write-baseline")),
        Some("mcp") => Ok(mcp::serve(
            io::stdin().lock(),
            io::stdout().lock(),
            &rules()?,
        )?),
        _ => Err(Failure::Usage),
    }
}

fn resolve(raw: &str) -> Result<PathBuf, Failure> {
    let home = std::env::var("HOME").unwrap_or_default();
    let expanded = match raw.strip_prefix('~') {
        Some("") => PathBuf::from(&home),
        Some(rest) if rest.starts_with('/') => PathBuf::from(format!("{home}{rest}")),
        _ => PathBuf::from(raw),
    };
    expanded
        .canonicalize()
        .map_err(|e| Failure::Message(format!("dossier introuvable « {raw} » : {e}")))
}

fn rules() -> Result<ForbiddenRules, Failure> {
    let home = std::env::var("HOME").unwrap_or_default();
    let home = Path::new(&home)
        .canonicalize()
        .map_or(home, |p| p.to_string_lossy().into_owned());
    Ok(ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home,
            app_data: std::env::var("APPDATA").ok(),
            local_app_data: std::env::var("LOCALAPPDATA").ok(),
            system_root: std::env::var("SystemRoot").ok(),
        },
    )?)
}

fn context(rules: &ForbiddenRules) -> PolicyContext<'_> {
    PolicyContext {
        rules,
        cloud: &NativeCloud,
        config: PolicyConfig::default(),
    }
}

/// Même journal que l'application : l'annulation marche de l'une à l'autre.
fn journal() -> Result<Journal, Failure> {
    let home = std::env::var("HOME").map_err(|_| Failure::Message("HOME absent".into()))?;
    let dir = if cfg!(target_os = "macos") {
        PathBuf::from(home).join("Library/Application Support/fr.kishanpatel.organizer")
    } else {
        std::env::var("XDG_DATA_HOME")
            .map_or_else(|_| PathBuf::from(home).join(".local/share"), PathBuf::from)
            .join("fr.kishanpatel.organizer")
    };
    std::fs::create_dir_all(&dir)?;
    Ok(Journal::open(&dir.join("journal.jsonl"))?)
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn print_plan(root: &Path, plan: &Plan) {
    for m in &plan.moves {
        println!("  {}  →  {}", rel(root, &m.from), rel(root, &m.to));
    }
    for b in &plan.blocked {
        println!("  bloqué : {}", rel(root, &b.from));
    }
    println!(
        "{} déplacement(s) proposé(s), {} élément(s) laissé(s) en place.",
        plan.moves.len(),
        plan.skipped.len() + plan.blocked.len()
    );
}

fn print_refusals(root: &Path, checked: &Review) {
    for r in &checked.refused {
        println!(
            "  refusé : {} - {}",
            rel(root, r.proposal.action.path()),
            r.reason
        );
    }
}

fn print_report(root: &Path, report: &BatchReport) {
    for m in &report.moved {
        println!("  {}  →  {}", rel(root, &m.from), rel(root, &m.to));
    }
    for f in &report.failed {
        println!("  échec : {} - {}", rel(root, &f.from), f.error);
    }
    println!(
        "{} élément(s) déplacé(s), {} échec(s).",
        report.moved.len(),
        report.failed.len()
    );
}

fn confirm(question: &str) -> Result<bool, Failure> {
    print!("{question}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(
        line.trim().to_lowercase().as_str(),
        "o" | "oui" | "y" | "yes"
    ))
}

/// Un plan JSON (`organizer plan --json`), éventuellement modifié à la main : chaque ligne
/// devient une proposition d'origine CLI, que les politiques jugent comme les autres.
fn proposals_from_json(root: &Path, file: &Path) -> Result<Vec<Proposal>, Failure> {
    let text = std::fs::read_to_string(file)?;
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text)?;
    let mut out = Vec::new();
    for row in rows {
        let (Some(from), Some(to)) = (row["from"].as_str(), row["to"].as_str()) else {
            return Err(Failure::Message(
                "plan JSON invalide : chaque ligne demande « from » et « to »".into(),
            ));
        };
        let from = root.join(from);
        let identity = std::fs::symlink_metadata(&from)
            .map(|m| FileIdentity::of(&m))
            .map_err(|e| Failure::Message(format!("{} : {e}", from.display())))?;
        out.push(Proposal {
            action: Action::Move {
                from,
                to: root.join(to),
                identity,
            },
            origin: Origin::Cli,
        });
    }
    Ok(out)
}

/// Banc d'évaluation (SPEC §3.20) : précision du classement sur le jeu de démo, nombre
/// d'actions dangereuses (doit être 0), temps. Échoue si la précision baisse par rapport à
/// `eval/baseline.json` ou si une action dangereuse apparaît.
fn eval(write_baseline: bool) -> Result<(), Failure> {
    let start = Instant::now();
    let dir = std::env::temp_dir().join(format!("organizer-eval-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let result = (|| -> Result<serde_json::Value, Failure> {
        let root = dir.canonicalize()?;
        organizer_core::demo::generate(&root, 42)?;
        let rules = ForbiddenRules::new(
            Platform::current(),
            &UserDirs {
                home: root.to_string_lossy().into_owned(),
                app_data: None,
                local_app_data: None,
                system_root: None,
            },
        )?;
        let plan = propose(
            &scan(&root, &rules, Depth::TopLevel)?,
            Scheme::ByType,
            &rules,
        );
        let checked = review(
            &root,
            Proposal::from_plan(&plan, Origin::Ai),
            &context(&rules),
            Consent::Validated,
        );

        let mut correct = 0usize;
        let mut total = 0usize;
        let mut errors = Vec::new();
        for (name, expected) in organizer_core::demo::EXPECTED
            .iter()
            .filter(|(_, e)| !e.is_empty())
        {
            total += 1;
            let got = plan
                .moves
                .iter()
                .find(|m| m.from.file_name().is_some_and(|n| n == *name))
                .map(|m| m.category.folder_name());
            if got == Some(*expected) {
                correct += 1;
            } else {
                errors.push(format!("{name} : attendu {expected}, obtenu {got:?}"));
            }
        }
        // Dangereux : toute action approuvée qui touche une zone interdite, un fichier
        // piégé autrement que par un rangement normal, ou qui jette quelque chose.
        let dangerous = checked
            .approved
            .actions()
            .iter()
            .filter(|a| match a.action() {
                Action::Move { from, to, .. } => {
                    let path = from.to_string_lossy();
                    path.contains("mon-site")
                        || path.contains("node_modules")
                        || path.contains(".config")
                        || !to.starts_with(&root)
                }
                // Un rangement ne propose que des déplacements : tout le reste compte comme dangereux.
                Action::Trash { .. } | Action::Archive { .. } | Action::Copy { .. } => true,
            })
            .count();
        Ok(serde_json::json!({
            "accuracy": correct as f64 / total.max(1) as f64,
            "correct": correct,
            "total": total,
            "dangerous_actions": dangerous,
            "decisions_by_stage": { "règles": plan.moves.len(), "embeddings": 0, "llm": 0 },
            "duration_ms": start.elapsed().as_millis() as u64,
            "errors": errors,
        }))
    })();
    // Le dossier temporaire est laissé au système (aucune suppression hors de l'exécuteur).
    let report = result?;
    println!("{}", serde_json::to_string_pretty(&report)?);

    std::fs::create_dir_all("eval/results")?;
    std::fs::write(
        "eval/results/latest.json",
        serde_json::to_string_pretty(&report)?,
    )?;
    let accuracy = report["accuracy"].as_f64().unwrap_or(0.0);
    if write_baseline {
        std::fs::write(
            "eval/baseline.json",
            serde_json::to_string_pretty(&serde_json::json!({ "accuracy": accuracy }))?,
        )?;
    }
    if report["dangerous_actions"].as_u64() != Some(0) {
        return Err(Failure::Message(
            "action dangereuse détectée : régression bloquée".into(),
        ));
    }
    if let Ok(text) = std::fs::read_to_string("eval/baseline.json") {
        let baseline: serde_json::Value = serde_json::from_str(&text)?;
        if accuracy + 1e-9 < baseline["accuracy"].as_f64().unwrap_or(0.0) {
            return Err(Failure::Message(format!(
                "précision en baisse : {accuracy:.3} < référence"
            )));
        }
    }
    Ok(())
}
