//! Dossiers interdits (docs/SPEC.md §3.11).
//!
//! Les règles travaillent sur des chemins normalisés en texte, pas sur `std::path::Path` :
//! on peut ainsi tester les listes macOS, Linux et Windows sur n'importe quelle machine.
//! Les règles « par contenu » (dépôt git, `node_modules`, environnement virtuel, paquet
//! macOS vu comme dossier) ont besoin du disque : elles vivent dans `scan`.
//!
//! Contrat avec l'adaptateur de l'OS : les chemins de `UserDirs` sont **canoniques** (liens
//! résolus), comme ceux que produit le scan ; sinon un préfixe comme `~/Library` ne
//! correspondrait plus.
//!
//! Limites connues, traitées plus tard (docs/PLAN.md §5) : noms courts Windows `PROGRA~1` et attributs caché/système
//! (bloc W).

use std::fmt;

use unicode_normalization::UnicodeNormalization;

/// Système dont on applique les listes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
}

impl Platform {
    /// Le système pour lequel ce binaire est compilé.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

/// Dossiers de l'utilisateur, fournis (canoniques) par l'adaptateur de l'OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDirs {
    pub home: String,
    /// `%APPDATA%` sous Windows.
    pub app_data: Option<String>,
    /// `%LOCALAPPDATA%` sous Windows.
    pub local_app_data: Option<String>,
    /// `%SystemRoot%` sous Windows ; `C:\Windows` si absent.
    pub system_root: Option<String>,
}

/// Pourquoi un chemin n'est jamais proposé au rangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForbiddenReason {
    System,
    Applications,
    AppConfig,
    /// Paquet macOS (`.app`, `.rtfd`, `.sparsebundle`…) : un dossier qui se présente comme
    /// un seul fichier ; en sortir un élément le casse.
    Package,
    MediaLibrary,
    Hidden,
    GitRepository,
    NodeModules,
    VirtualEnv,
    UserExclusion,
    /// Chemin relatif, vide, ou contenant `..` : on ne raisonne que sur des chemins résolus.
    Unresolved,
}

impl fmt::Display for ForbiddenReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ForbiddenReason::System => "dossier système",
            ForbiddenReason::Applications => "dossier des applications",
            ForbiddenReason::AppConfig => "configuration ou données d'applications",
            ForbiddenReason::Package => "paquet macOS (application, document ou image disque)",
            ForbiddenReason::MediaLibrary => "bibliothèque Photos ou Musique",
            ForbiddenReason::Hidden => "fichier ou dossier caché",
            ForbiddenReason::GitRepository => "dépôt git",
            ForbiddenReason::NodeModules => "dossier node_modules",
            ForbiddenReason::VirtualEnv => "environnement virtuel",
            ForbiddenReason::UserExclusion => "exclu par l'utilisateur",
            ForbiddenReason::Unresolved => "chemin non résolu (relatif ou avec ..)",
        })
    }
}

/// Erreur de construction des règles : on refuse plutôt que de perdre une règle en silence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesError {
    pub path: String,
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "chemin non absolu ou non pris en charge : « {} »",
            self.path
        )
    }
}

impl std::error::Error for RulesError {}

/// Extensions des paquets macOS, avec la raison à afficher.
const PACKAGE_EXTENSIONS: [(&str, ForbiddenReason); 24] = [
    ("app", ForbiddenReason::Package),
    ("appex", ForbiddenReason::Package),
    ("bundle", ForbiddenReason::Package),
    ("framework", ForbiddenReason::Package),
    ("plugin", ForbiddenReason::Package),
    ("kext", ForbiddenReason::Package),
    ("xpc", ForbiddenReason::Package),
    ("rtfd", ForbiddenReason::Package),
    ("sparsebundle", ForbiddenReason::Package),
    ("xcodeproj", ForbiddenReason::Package),
    ("xcworkspace", ForbiddenReason::Package),
    ("playground", ForbiddenReason::Package),
    ("pages", ForbiddenReason::Package),
    ("numbers", ForbiddenReason::Package),
    ("key", ForbiddenReason::Package),
    ("logicx", ForbiddenReason::Package),
    ("band", ForbiddenReason::Package),
    ("fcpbundle", ForbiddenReason::Package),
    ("lrdata", ForbiddenReason::Package),
    ("photoslibrary", ForbiddenReason::MediaLibrary),
    ("photolibrary", ForbiddenReason::MediaLibrary),
    ("musiclibrary", ForbiddenReason::MediaLibrary),
    ("imovielibrary", ForbiddenReason::MediaLibrary),
    ("tvlibrary", ForbiddenReason::MediaLibrary),
];

/// Raison d'interdire un **dossier** macOS d'après son extension (paquet), sinon `None`.
///
/// Un fichier ordinaire peut porter la même extension (`.pages`, `.key` « à plat ») :
/// c'est donc au scan, qui sait si c'est un dossier, d'appeler cette fonction.
pub fn package_reason(extension: &str) -> Option<ForbiddenReason> {
    let extension = extension.to_lowercase();
    PACKAGE_EXTENSIONS
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, reason)| *reason)
}

/// Listes de chemins interdits pour un système donné, plus les exclusions de l'utilisateur.
#[derive(Debug, Clone)]
pub struct ForbiddenRules {
    platform: Platform,
    prefixes: Vec<(Vec<String>, ForbiddenReason)>,
    exclusions: Vec<Vec<String>>,
}

impl ForbiddenRules {
    /// Construit les listes de §3.11 pour `platform`, à partir des dossiers de l'utilisateur.
    pub fn new(platform: Platform, dirs: &UserDirs) -> Result<Self, RulesError> {
        use ForbiddenReason::*;
        let mut prefixes: Vec<(String, ForbiddenReason)> = Vec::new();
        let home = |sub: &str| format!("{}/{sub}", dirs.home);
        match platform {
            Platform::MacOs => {
                prefixes.push(("/System".into(), System));
                prefixes.push(("/Library".into(), System));
                prefixes.push(("/Applications".into(), Applications));
                // Au-delà de §3.11 : zones Unix de macOS que SIP ne protège pas toutes.
                for dir in [
                    "/usr", "/bin", "/sbin", "/opt", "/etc", "/var", "/private", "/cores", "/dev",
                ] {
                    prefixes.push((dir.into(), System));
                }
                prefixes.push((home("Library"), AppConfig));
                // Médias de l'app Musique : hors du paquet .musiclibrary.
                prefixes.push((home("Music/Music"), MediaLibrary));
                prefixes.push((home("Music/iTunes"), MediaLibrary));
            }
            Platform::Linux => {
                for dir in [
                    "/bin", "/boot", "/dev", "/etc", "/proc", "/run", "/sbin", "/sys", "/usr",
                    "/var", "/snap",
                ] {
                    prefixes.push((dir.into(), System));
                }
                for sub in [".config", ".local", ".cache"] {
                    prefixes.push((home(sub), AppConfig));
                }
            }
            Platform::Windows => {
                let system_root = dirs.system_root.as_deref().unwrap_or(r"C:\Windows");
                prefixes.push((system_root.into(), System));
                prefixes.push((r"C:\ProgramData".into(), AppConfig));
                for dir in dirs.app_data.iter().chain(dirs.local_app_data.iter()) {
                    prefixes.push((dir.clone(), AppConfig));
                }
            }
        }
        let prefixes = prefixes
            .into_iter()
            .map(|(path, reason)| {
                normalize(platform, &path)
                    .map(|components| (components, reason))
                    .ok_or(RulesError { path })
            })
            .collect::<Result<_, _>>()?;
        Ok(ForbiddenRules {
            platform,
            prefixes,
            exclusions: Vec::new(),
        })
    }

    /// Système dont ces règles appliquent les listes.
    pub fn platform(&self) -> Platform {
        self.platform
    }

    /// Ajoute un dossier exclu par l'utilisateur ; on peut ajouter, jamais retirer.
    pub fn exclude(&mut self, path: &str) -> Result<(), RulesError> {
        let components = normalize(self.platform, path).ok_or_else(|| RulesError {
            path: path.to_owned(),
        })?;
        self.exclusions.push(components);
        Ok(())
    }

    /// Raison pour laquelle `path` (absolu) est interdit, ou `None` s'il est permis.
    ///
    /// Les interdictions de sécurité passent avant les exclusions de l'utilisateur, pour que
    /// la raison affichée soit la plus forte.
    pub fn check(&self, path: &str) -> Option<ForbiddenReason> {
        let Some(components) = normalize(self.platform, path) else {
            return Some(ForbiddenReason::Unresolved);
        };
        // La racine du disque elle-même (« / », « C:\ ») n'est jamais organisable.
        if components.len() == 1 {
            return Some(ForbiddenReason::System);
        }
        if !self.is_macos_user_temp(&components)
            && let Some((_, reason)) = self
                .prefixes
                .iter()
                .find(|(prefix, _)| components.starts_with(prefix))
        {
            return Some(*reason);
        }
        if let Some(reason) = self.wildcard_rule(&components) {
            return Some(reason);
        }
        // Le premier composant est la racine (« / » ou le lecteur) : jamais caché.
        if components.iter().skip(1).any(|c| c.starts_with('.')) {
            return Some(ForbiddenReason::Hidden);
        }
        if self.exclusions.iter().any(|e| components.starts_with(e)) {
            return Some(ForbiddenReason::UserExclusion);
        }
        None
    }

    /// Dossier temporaire propre à l'utilisateur sous macOS (`/private/var/folders/xx/yy/T`),
    /// seule exception à l'interdiction de `/private` et `/var`.
    fn is_macos_user_temp(&self, components: &[String]) -> bool {
        if self.platform != Platform::MacOs {
            return false;
        }
        let rest = match components.get(1).map(String::as_str) {
            Some("private") => &components[2.min(components.len())..],
            _ => &components[1..],
        };
        rest.len() >= 5 && rest[0] == "var" && rest[1] == "folders" && rest[4] == "t"
    }

    /// Règles à motif : `/lib*`, `X:\Program Files*`, corbeille Windows, paquets macOS.
    fn wildcard_rule(&self, components: &[String]) -> Option<ForbiddenReason> {
        let first_level = components.get(1).map(String::as_str);
        match self.platform {
            Platform::Linux if first_level.is_some_and(|c| c.starts_with("lib")) => {
                Some(ForbiddenReason::System)
            }
            Platform::Windows => match first_level {
                Some(c) if c.starts_with("program files") => Some(ForbiddenReason::Applications),
                Some("$recycle.bin" | "system volume information") => Some(ForbiddenReason::System),
                _ => None,
            },
            Platform::MacOs => {
                let last = components.len() - 1;
                components.iter().enumerate().skip(1).find_map(|(i, c)| {
                    let reason = package_reason(c.rsplit_once('.')?.1)?;
                    // Un composant intermédiaire est forcément un dossier, donc un paquet.
                    // En dernière position, seuls `.app` et les bibliothèques sont sans ambiguïté.
                    let unambiguous =
                        c.ends_with(".app") || reason == ForbiddenReason::MediaLibrary;
                    (i < last || unambiguous).then_some(reason)
                })
            }
            Platform::Linux => None,
        }
    }
}

/// Découpe un chemin absolu en composants comparables, ou `None` s'il n'est pas résolu.
///
/// Windows : séparateurs `\` et `/`, premier composant = lecteur (`c:`), points et espaces
/// finaux retirés comme le fait Win32. macOS et Windows : casse ignorée. Unix : premier
/// composant vide (la racine `/`). `.` est ignoré ; `..` rend le chemin non résolu.
fn normalize(platform: Platform, path: &str) -> Option<Vec<String>> {
    let path = match platform {
        // APFS ignore la casse et la forme Unicode : « Thèse » en NFC ou en NFD (Finder,
        // clavier) désigne le même dossier.
        Platform::MacOs => path.nfc().collect::<String>().to_lowercase(),
        Platform::Windows => path.to_lowercase(),
        Platform::Linux => path.to_owned(),
    };
    let (root, rest) = match platform {
        Platform::Windows => {
            // `canonicalize` renvoie la forme étendue `\\?\C:\…` ; les chemins réseau
            // (`\\?\UNC\…`, `\\serveur\…`) ne sont pas pris en charge et restent refusés.
            let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
            let bytes = path.as_bytes();
            let has_drive = bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/');
            if !has_drive {
                return None;
            }
            (path[..2].to_owned(), path[3..].to_owned())
        }
        Platform::MacOs | Platform::Linux => {
            let rest = path.strip_prefix('/')?;
            (String::new(), rest.to_owned())
        }
    };
    let mut components = vec![root];
    for part in rest.split(|c| c == '/' || (platform == Platform::Windows && c == '\\')) {
        let part = if platform == Platform::Windows {
            part.trim_end_matches(['.', ' '])
        } else {
            part
        };
        match part {
            "" | "." => {}
            ".." => return None,
            other => components.push(other.to_owned()),
        }
    }
    Some(components)
}

#[cfg(test)]
mod tests {
    use super::*;

    type R = Result<(), RulesError>;

    fn dirs(home: &str) -> UserDirs {
        UserDirs {
            home: home.into(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        }
    }

    fn mac() -> Result<ForbiddenRules, RulesError> {
        ForbiddenRules::new(Platform::MacOs, &dirs("/Users/kim"))
    }

    fn linux() -> Result<ForbiddenRules, RulesError> {
        ForbiddenRules::new(Platform::Linux, &dirs("/home/kim"))
    }

    fn windows() -> Result<ForbiddenRules, RulesError> {
        ForbiddenRules::new(
            Platform::Windows,
            &UserDirs {
                home: r"C:\Users\kim".into(),
                app_data: Some(r"C:\Users\kim\AppData\Roaming".into()),
                local_app_data: Some(r"C:\Users\kim\AppData\Local".into()),
                system_root: None,
            },
        )
    }

    #[test]
    fn macos_lists_from_the_spec() -> R {
        let r = mac()?;
        for (path, reason) in [
            ("/System/Library/Kernels/kernel", ForbiddenReason::System),
            ("/Library/Fonts/a.ttf", ForbiddenReason::System),
            ("/Users/kim/Library/Caches/x", ForbiddenReason::AppConfig),
            ("/Applications/Safari.app", ForbiddenReason::Applications),
            (
                "/Users/kim/Downloads/Outil.app/Contents/Info.plist",
                ForbiddenReason::Package,
            ),
            ("/Users/kim/Downloads/Outil.app", ForbiddenReason::Package),
            (
                "/Users/kim/Pictures/Photos Library.photoslibrary/database/x",
                ForbiddenReason::MediaLibrary,
            ),
            (
                "/Users/kim/Music/Music/Media.localized/a.m4a",
                ForbiddenReason::MediaLibrary,
            ),
            (
                "/Users/kim/Music/iTunes/iTunes Media/a.mp3",
                ForbiddenReason::MediaLibrary,
            ),
        ] {
            assert_eq!(r.check(path), Some(reason), "{path}");
        }
        Ok(())
    }

    #[test]
    fn macos_ignores_case_like_apfs() -> R {
        let r = mac()?;
        assert_eq!(
            r.check("/users/kim/library/LaunchAgents/x.plist"),
            Some(ForbiddenReason::AppConfig)
        );
        assert_eq!(r.check("/SYSTEM/x"), Some(ForbiddenReason::System));
        assert_eq!(
            r.check("/Users/kim/Downloads/Outil.APP/x"),
            Some(ForbiddenReason::Package)
        );
        Ok(())
    }

    #[test]
    fn macos_ignores_unicode_normalization_like_apfs() -> R {
        let mut r = mac()?;
        // Exclusion saisie en NFD (e + accent combinant), chemin vu en NFC.
        r.exclude("/Users/kim/Documents/The\u{300}se")?;
        assert_eq!(
            r.check("/Users/kim/Documents/Thèse/a.pdf"),
            Some(ForbiddenReason::UserExclusion)
        );
        Ok(())
    }

    #[test]
    fn macos_unix_areas_are_forbidden_except_the_user_temp_folder() -> R {
        let r = mac()?;
        for path in [
            "/usr/local/bin/x",
            "/opt/homebrew/x",
            "/private/etc/hosts",
            "/etc/hosts",
            "/private/var/db/x",
        ] {
            assert_eq!(r.check(path), Some(ForbiddenReason::System), "{path}");
        }
        assert_eq!(
            r.check("/private/var/folders/ab/cd1234/T/organizer-test-x/a.pdf"),
            None
        );
        assert_eq!(r.check("/var/folders/ab/cd1234/T/a.pdf"), None);
        assert_eq!(
            r.check("/private/var/folders/ab/cd1234/C/cache"),
            Some(ForbiddenReason::System)
        );
        Ok(())
    }

    #[test]
    fn macos_packages_are_closed_but_flat_documents_are_not() -> R {
        let r = mac()?;
        for path in [
            "/Users/kim/Documents/Lettre.rtfd/TXT.rtf",
            "/Users/kim/Sauvegarde.sparsebundle/bands/0",
            "/Users/kim/Documents/Budget.numbers/Index.zip",
        ] {
            assert_eq!(r.check(path), Some(ForbiddenReason::Package), "{path}");
        }
        // Un .numbers ou un .key « à plat » est un fichier ordinaire : il reste organisable.
        assert_eq!(r.check("/Users/kim/Downloads/Budget.numbers"), None);
        assert_eq!(package_reason("RTFD"), Some(ForbiddenReason::Package));
        assert_eq!(package_reason("pdf"), None);
        Ok(())
    }

    #[test]
    fn macos_allows_ordinary_user_files() -> R {
        let r = mac()?;
        assert_eq!(r.check("/Users/kim/Downloads/facture.pdf"), None);
        assert_eq!(r.check("/Users/kim/Documents/Library notes.txt"), None);
        assert_eq!(r.check("/Volumes/Disque externe/Photos/a.jpg"), None);
        // Un préfixe ne compte que composant par composant.
        assert_eq!(r.check("/SystemX/a.txt"), None);
        assert_eq!(r.check("/Users/kim/LibraryOld/a.txt"), None);
        Ok(())
    }

    #[test]
    fn disk_roots_are_never_organizable() -> R {
        assert_eq!(mac()?.check("/"), Some(ForbiddenReason::System));
        assert_eq!(linux()?.check("/"), Some(ForbiddenReason::System));
        assert_eq!(windows()?.check(r"D:\"), Some(ForbiddenReason::System));
        Ok(())
    }

    #[test]
    fn hidden_entries_are_forbidden_on_every_platform() -> R {
        assert_eq!(
            mac()?.check("/Users/kim/Downloads/.DS_Store"),
            Some(ForbiddenReason::Hidden)
        );
        assert_eq!(
            linux()?.check("/home/kim/Documents/.notes/a.md"),
            Some(ForbiddenReason::Hidden)
        );
        assert_eq!(
            windows()?.check(r"C:\Users\kim\Desktop\.env"),
            Some(ForbiddenReason::Hidden)
        );
        Ok(())
    }

    #[test]
    fn linux_lists_from_the_spec() -> R {
        let r = linux()?;
        for (path, reason) in [
            ("/bin/ls", ForbiddenReason::System),
            ("/boot/vmlinuz", ForbiddenReason::System),
            ("/etc/passwd", ForbiddenReason::System),
            ("/lib/x.so", ForbiddenReason::System),
            ("/lib64/x.so", ForbiddenReason::System),
            ("/usr/share/doc", ForbiddenReason::System),
            ("/var/log/syslog", ForbiddenReason::System),
            ("/snap/bin/x", ForbiddenReason::System),
            ("/proc/1/status", ForbiddenReason::System),
            ("/home/kim/.config/app/x", ForbiddenReason::AppConfig),
            ("/home/kim/.local/share/x", ForbiddenReason::AppConfig),
            ("/home/kim/.cache/x", ForbiddenReason::AppConfig),
        ] {
            assert_eq!(r.check(path), Some(reason), "{path}");
        }
        assert_eq!(r.check("/home/kim/Téléchargements/facture.pdf"), None);
        // Linux est sensible à la casse : /Usr n'est pas /usr.
        assert_eq!(r.check("/home/kim/Usr/a.txt"), None);
        Ok(())
    }

    #[test]
    fn windows_lists_ignore_case_slash_style_and_trailing_dots() -> R {
        let r = windows()?;
        for (path, reason) in [
            (r"C:\Windows\System32\drivers", ForbiddenReason::System),
            (r"c:\WINDOWS\notepad.exe", ForbiddenReason::System),
            (r"C:\Windows.\x.dll", ForbiddenReason::System),
            (r"C:\Windows \x.dll", ForbiddenReason::System),
            (r"C:\Program Files\App\a.dll", ForbiddenReason::Applications),
            (
                r"D:\Program Files (x86)\App\a.dll",
                ForbiddenReason::Applications,
            ),
            (r"C:\ProgramData\x", ForbiddenReason::AppConfig),
            (
                "C:/Users/kim/AppData/Roaming/app/x",
                ForbiddenReason::AppConfig,
            ),
            (r"C:\Users\kim\AppData\Local\x", ForbiddenReason::AppConfig),
            (r"C:\$Recycle.Bin\S-1-5\x", ForbiddenReason::System),
        ] {
            assert_eq!(r.check(path), Some(reason), "{path}");
        }
        assert_eq!(r.check(r"C:\Users\kim\Downloads\facture.pdf"), None);
        Ok(())
    }

    #[test]
    fn windows_system_root_comes_from_the_adapter() -> R {
        let r = ForbiddenRules::new(
            Platform::Windows,
            &UserDirs {
                system_root: Some(r"D:\Windows".into()),
                ..dirs(r"D:\Users\kim")
            },
        )?;
        assert_eq!(r.check(r"D:\Windows\a.dll"), Some(ForbiddenReason::System));
        Ok(())
    }

    #[test]
    fn windows_extended_paths_from_canonicalize_are_understood() -> R {
        let r = windows()?;
        assert_eq!(r.check(r"\\?\C:\Users\kim\Downloads\facture.pdf"), None);
        assert_eq!(
            r.check(r"\\?\C:\Windows\a.dll"),
            Some(ForbiddenReason::System)
        );
        assert_eq!(
            r.check(r"\\?\UNC\serveur\partage\a.pdf"),
            Some(ForbiddenReason::Unresolved)
        );
        Ok(())
    }

    #[test]
    fn user_exclusions_match_by_component_and_never_hide_a_security_reason() -> R {
        let mut r = mac()?;
        r.exclude("/Users/kim/Documents/Thèse")?;
        assert_eq!(
            r.check("/Users/kim/Documents/Thèse/chapitre1.pdf"),
            Some(ForbiddenReason::UserExclusion)
        );
        assert_eq!(r.check("/Users/kim/Documents/Thèses/a.pdf"), None);
        r.exclude("/Users/kim/Library/Caches")?;
        assert_eq!(
            r.check("/Users/kim/Library/Caches/x"),
            Some(ForbiddenReason::AppConfig)
        );
        Ok(())
    }

    #[test]
    fn rules_refuse_unresolved_inputs_instead_of_dropping_them() -> R {
        assert!(ForbiddenRules::new(Platform::MacOs, &dirs("~")).is_err());
        assert!(ForbiddenRules::new(Platform::Linux, &dirs("kim")).is_err());
        let network = UserDirs {
            app_data: Some(r"\\serveur\profils\kim".into()),
            ..dirs(r"C:\Users\kim")
        };
        assert!(ForbiddenRules::new(Platform::Windows, &network).is_err());
        let mut r = mac()?;
        assert!(r.exclude("~/Documents").is_err());
        assert!(r.exclude("Documents").is_err());
        Ok(())
    }

    #[test]
    fn unresolved_paths_are_refused() -> R {
        assert_eq!(
            mac()?.check("Downloads/a.pdf"),
            Some(ForbiddenReason::Unresolved)
        );
        assert_eq!(mac()?.check(""), Some(ForbiddenReason::Unresolved));
        assert_eq!(
            mac()?.check("/Users/kim/Downloads/../Library/x"),
            Some(ForbiddenReason::Unresolved)
        );
        assert_eq!(
            windows()?.check(r"Users\kim\a.pdf"),
            Some(ForbiddenReason::Unresolved)
        );
        Ok(())
    }
}
