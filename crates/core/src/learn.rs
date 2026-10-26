//! Règles de l'utilisateur et apprentissage par l'exemple (SPEC §3.8, §3.16), sans IA ni
//! réentraînement : les corrections deviennent des exemples, et un fichier qui ressemble
//! (mots du nom en commun) à des fichiers déjà rangés par l'utilisateur va au même endroit.
//! Ce n'est pas un modèle d'embeddings : la ressemblance est lexicale, et c'est affiché.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::policy::fold;

/// « Si le nom contient… / si l'extension est… alors ranger dans… »
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRule {
    pub name_contains: Option<String>,
    pub extension: Option<String>,
    pub folder: String,
}

impl UserRule {
    fn matches(&self, path: &Path) -> bool {
        let name = path
            .file_name()
            .map(|n| fold(&n.to_string_lossy()))
            .unwrap_or_default();
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let by_name = self
            .name_contains
            .as_ref()
            .is_none_or(|w| name.contains(&fold(w)));
        let by_ext = self
            .extension
            .as_ref()
            .is_none_or(|e| extension == e.trim_start_matches('.').to_lowercase());
        (self.name_contains.is_some() || self.extension.is_some()) && by_name && by_ext
    }

    /// Description lisible, pour « Pourquoi ? ».
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(w) = &self.name_contains {
            parts.push(format!("nom contient « {w} »"));
        }
        if let Some(e) = &self.extension {
            parts.push(format!("extension .{}", e.trim_start_matches('.')));
        }
        format!("ta règle : {} → {}/", parts.join(" et "), self.folder)
    }
}

/// Un fichier que l'utilisateur a rangé lui-même (ou dont il a corrigé la destination).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    pub name: String,
    pub folder: String,
}

/// Ce que l'organisateur a appris de l'utilisateur. Consultable, modifiable, effaçable.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Learning {
    pub rules: Vec<UserRule>,
    pub examples: Vec<Example>,
}

/// Comment une destination a été choisie.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    UserRule(String),
    /// Ressemble à ces fichiers déjà rangés par l'utilisateur dans ce dossier.
    Similar {
        similar: Vec<String>,
        score: f32,
    },
}

/// Un nom de dossier proposé par l'utilisateur : un seul composant, visible, sans `..`.
pub fn valid_folder(folder: &str) -> Result<String, String> {
    let folder = folder.trim().trim_matches('/');
    if folder.is_empty()
        || folder.starts_with('.')
        || folder.contains(['/', '\\'])
        || folder.len() > 80
    {
        return Err(
            "Nom de dossier invalide : un seul nom, sans « / », sans point au début.".into(),
        );
    }
    Ok(folder.to_owned())
}

/// Mots significatifs d'un nom de fichier (sans extension, sans nombres seuls).
fn tokens(name: &str) -> Vec<String> {
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out: Vec<String> = fold(&stem)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 1 && !t.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_owned)
        .collect();
    out.sort();
    out.dedup();
    out
}

fn jaccard(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = a.iter().filter(|t| b.contains(t)).count();
    common as f32 / (a.len() + b.len() - common) as f32
}

impl Learning {
    /// Ajoute une règle (le dossier est vérifié).
    pub fn add_rule(&mut self, mut rule: UserRule) -> Result<(), String> {
        rule.folder = valid_folder(&rule.folder)?;
        rule.name_contains = rule
            .name_contains
            .map(|w| w.trim().to_owned())
            .filter(|w| !w.is_empty());
        // « .PDF », « pdf » et « Pdf » sont la même extension : rangée sans point, en minuscules.
        rule.extension = rule
            .extension
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .filter(|e| !e.is_empty());
        if rule.name_contains.is_none() && rule.extension.is_none() {
            return Err("Une règle demande un mot du nom ou une extension.".into());
        }
        self.rules.push(rule);
        Ok(())
    }

    /// Retient qu'un fichier de ce nom va dans `folder` (correction ou choix de l'utilisateur).
    pub fn remember(&mut self, name: &str, folder: &str) -> Result<(), String> {
        let folder = valid_folder(folder)?;
        self.examples.retain(|e| e.name != name);
        self.examples.push(Example {
            name: name.to_owned(),
            folder,
        });
        Ok(())
    }

    /// Destination apprise pour `path`, avec l'explication ; `None` si rien ne s'applique.
    /// Règles de l'utilisateur d'abord, puis ressemblance : au moins 2 voisins sur les
    /// 5 plus proches dans le même dossier, similarité ≥ 0,4, et 80 % des voisins d'accord.
    pub fn decide(&self, path: &Path) -> Option<(String, Decision)> {
        if let Some(rule) = self.rules.iter().find(|r| r.matches(path)) {
            return Some((rule.folder.clone(), Decision::UserRule(rule.describe())));
        }
        let name = path.file_name()?.to_string_lossy();
        let mine = tokens(&name);
        let mut scored: Vec<(f32, &Example)> = self
            .examples
            .iter()
            .filter(|e| e.name != name)
            .map(|e| (jaccard(&mine, &tokens(&e.name)), e))
            .filter(|(score, _)| *score >= 0.4)
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.truncate(5);
        let leader = scored.first()?.1.folder.clone();
        let agreeing: Vec<&(f32, &Example)> =
            scored.iter().filter(|(_, e)| e.folder == leader).collect();
        if agreeing.len() < 2 || agreeing.len() * 5 < scored.len() * 4 {
            return None;
        }
        let score = agreeing.iter().map(|(s, _)| s).sum::<f32>() / agreeing.len() as f32;
        Some((
            leader,
            Decision::Similar {
                similar: agreeing.iter().map(|(_, e)| e.name.clone()).collect(),
                score,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Scenario: La ressemblance avec mes rangements passés
    #[test]
    fn five_bank_statements_teach_where_the_sixth_goes() -> Result<(), String> {
        let mut learning = Learning::default();
        for month in ["janvier", "fevrier", "mars", "avril", "mai"] {
            learning.remember(&format!("releve-banque-{month}.pdf"), "Banque")?;
        }
        learning.remember("photo-plage.jpg", "Vacances")?;
        let (folder, why) = learning
            .decide(Path::new("/r/releve-banque-octobre.pdf"))
            .ok_or("aucune décision")?;
        assert_eq!(folder, "Banque");
        assert!(matches!(why, Decision::Similar { ref similar, .. } if similar.len() >= 2));
        assert!(
            learning
                .decide(Path::new("/r/recette-gateau.pdf"))
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn user_rules_win_and_folders_are_checked() -> Result<(), String> {
        let mut learning = Learning::default();
        learning.add_rule(UserRule {
            name_contains: Some("Cours".into()),
            extension: Some("pdf".into()),
            folder: "Cours IUT".into(),
        })?;
        let (folder, why) = learning
            .decide(Path::new("/r/cours-ia-iut.pdf"))
            .ok_or("aucune décision")?;
        assert_eq!(folder, "Cours IUT");
        assert!(matches!(why, Decision::UserRule(_)));
        assert!(learning.decide(Path::new("/r/cours-ia.docx")).is_none());
        for bad in ["", "../Library", ".cache", "a/b"] {
            assert!(
                learning
                    .add_rule(UserRule {
                        name_contains: Some("x".into()),
                        extension: None,
                        folder: bad.into()
                    })
                    .is_err(),
                "{bad}"
            );
        }
        assert!(
            learning
                .add_rule(UserRule {
                    name_contains: None,
                    extension: None,
                    folder: "X".into()
                })
                .is_err()
        );
        Ok(())
    }

    // Bug : une règle saisie avec « .PDF » s'affichait « extension ..PDF » dans Règles.
    #[test]
    fn an_extension_is_kept_without_dot_and_in_lowercase() -> Result<(), String> {
        let mut learning = Learning::default();
        learning.add_rule(UserRule {
            name_contains: Some("  cours ".into()),
            extension: Some(" .PDF".into()),
            folder: "Cours IUT".into(),
        })?;
        assert_eq!(learning.rules[0].extension.as_deref(), Some("pdf"));
        assert_eq!(learning.rules[0].name_contains.as_deref(), Some("cours"));
        assert!(learning.rules[0].matches(Path::new("/r/Cours-Reseau.pdf")));
        Ok(())
    }
}
