//! Logique des ventilateurs, indépendante du matériel : tout passe par le trait [`Smc`],
//! que les tests remplacent par un faux. Aucun test n'écrit dans le vrai SMC.
//!
//! Garde-fous (PLAN §3) : consigne bornée à `[min, max]` lus dans le matériel, retour au
//! mode automatique au démarrage, sur demande, et au `Drop` (fin, erreur, panique).

use std::time::Duration;

/// Erreur d'accès au SMC.
#[derive(Debug, Clone, PartialEq)]
pub enum SmcError {
    /// Service introuvable ou impossible à ouvrir.
    Unavailable(String),
    /// Échec de l'appel IOKit.
    Io(String),
    /// Le SMC a refusé la clé (code renvoyé par le firmware, 132 = clé inconnue).
    Key(u8),
    /// Taille de donnée inattendue pour la clé.
    Size { expected: usize, got: usize },
    /// Type de donnée inconnu pour cette clé.
    Type(String),
}

impl std::fmt::Display for SmcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(why) => write!(f, "SMC indisponible ({why})"),
            Self::Io(why) => write!(f, "appel SMC en échec ({why})"),
            Self::Key(code) => write!(f, "clé refusée par le SMC (code {code})"),
            Self::Size { expected, got } => write!(f, "taille {got} au lieu de {expected}"),
            Self::Type(kind) => write!(f, "type de donnée inconnu « {kind} »"),
        }
    }
}

/// Lecture et écriture brutes de clés SMC.
pub trait Smc {
    /// Lit une clé : son type (4 caractères, ex. `flt `) et ses octets.
    fn read(&mut self, key: [u8; 4]) -> Result<(String, Vec<u8>), SmcError>;
    /// Écrit une clé ; la taille doit être celle annoncée par le SMC.
    fn write(&mut self, key: [u8; 4], bytes: &[u8]) -> Result<(), SmcError>;
}

/// État d'un ventilateur, en tours par minute.
#[derive(Debug, Clone, PartialEq)]
pub struct Fan {
    pub id: u8,
    pub actual: f32,
    pub min: f32,
    pub max: f32,
    pub target: Option<f32>,
    pub manual: bool,
}

fn fan_key(id: u8, suffix: &[u8; 2]) -> [u8; 4] {
    [b'F', b'0' + id, suffix[0], suffix[1]]
}

fn decode(kind: &str, bytes: &[u8]) -> Result<f32, SmcError> {
    match (kind, bytes) {
        ("flt ", [a, b, c, d, ..]) => Ok(f32::from_le_bytes([*a, *b, *c, *d])),
        ("fpe2", [a, b, ..]) => Ok(f32::from(u16::from_be_bytes([*a, *b]) >> 2)),
        ("ui8 ", [a, ..]) => Ok(f32::from(*a)),
        ("ui16", [a, b, ..]) => Ok(f32::from(u16::from_be_bytes([*a, *b]))),
        _ => Err(SmcError::Type(kind.to_owned())),
    }
}

fn encode(kind: &str, value: f32) -> Result<Vec<u8>, SmcError> {
    match kind {
        "flt " => Ok(value.to_le_bytes().to_vec()),
        // fpe2 : virgule fixe 14.2 (Mac Intel). La consigne est bornée avant d'arriver ici.
        "fpe2" => Ok(((value.clamp(0.0, 16_383.0) as u16) << 2)
            .to_be_bytes()
            .to_vec()),
        _ => Err(SmcError::Type(kind.to_owned())),
    }
}

fn read_number(smc: &mut dyn Smc, key: [u8; 4]) -> Result<f32, SmcError> {
    let (kind, bytes) = smc.read(key)?;
    decode(&kind, &bytes)
}

/// Comment le mode manuel s'obtient sur cette machine.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ModeKey {
    /// `F<n>Md` (Apple Silicon, certains Intel).
    Upper,
    /// `F<n>md` (M5, non vérifié).
    Lower,
    /// Masque `FS! ` (Intel ancien).
    ForceBits,
    /// Aucune clé connue : lecture seule.
    None,
}

fn detect_mode_key(smc: &mut dyn Smc) -> ModeKey {
    if smc.read(fan_key(0, b"Md")).is_ok() {
        ModeKey::Upper
    } else if smc.read(fan_key(0, b"md")).is_ok() {
        ModeKey::Lower
    } else if smc.read(*b"FS! ").is_ok() {
        ModeKey::ForceBits
    } else {
        ModeKey::None
    }
}

fn is_manual(smc: &mut dyn Smc, mode: ModeKey, id: u8) -> bool {
    match mode {
        ModeKey::Upper => read_number(smc, fan_key(id, b"Md")).is_ok_and(|m| m == 1.0),
        ModeKey::Lower => read_number(smc, fan_key(id, b"md")).is_ok_and(|m| m == 1.0),
        ModeKey::ForceBits => {
            read_number(smc, *b"FS! ").is_ok_and(|bits| (bits as u32) & (1 << id) != 0)
        }
        ModeKey::None => false,
    }
}

/// Lit tous les ventilateurs. Une machine sans ventilateur renvoie une liste vide.
pub fn read_fans(smc: &mut dyn Smc) -> Result<Vec<Fan>, SmcError> {
    let count = match smc.read(*b"FNum") {
        Ok((kind, bytes)) => decode(&kind, &bytes)? as u8,
        Err(SmcError::Key(_)) => 0,
        Err(other) => return Err(other),
    };
    let mode = detect_mode_key(smc);
    let mut fans = Vec::new();
    for id in 0..count.min(9) {
        fans.push(Fan {
            id,
            actual: read_number(smc, fan_key(id, b"Ac"))?,
            min: read_number(smc, fan_key(id, b"Mn"))?,
            max: read_number(smc, fan_key(id, b"Mx"))?,
            target: read_number(smc, fan_key(id, b"Tg")).ok(),
            manual: is_manual(smc, mode, id),
        });
    }
    Ok(fans)
}

/// Vrai si la machine expose une clé de mode : le pilotage est alors tenté (avec root).
pub fn controllable(smc: &mut dyn Smc) -> bool {
    detect_mode_key(smc) != ModeKey::None
}

/// Borne une consigne aux limites lues dans le matériel.
pub fn clamp_rpm(requested: f32, min: f32, max: f32) -> f32 {
    if requested.is_nan() {
        return min;
    }
    requested.clamp(min, max.max(min))
}

/// Pilote les ventilateurs ; rend la main au mode automatique au démarrage et au `Drop`.
pub struct Controller<S: Smc> {
    smc: S,
    mode: ModeKey,
    /// Puces M1 à M4 : `Ftst` doit valoir 1 pour que le mode manuel soit accepté.
    has_ftst: bool,
    /// Nombre de ventilateurs, lu une fois au départ : le retour au mode automatique ne
    /// dépend pas d'une relecture qui pourrait échouer à ce moment-là.
    count: u8,
    wait: fn(Duration),
}

impl<S: Smc> Controller<S> {
    /// Prend le SMC et remet immédiatement tous les ventilateurs en automatique.
    pub fn new(mut smc: S, wait: fn(Duration)) -> Result<Self, SmcError> {
        let mode = detect_mode_key(&mut smc);
        if mode == ModeKey::None {
            return Err(SmcError::Unavailable(
                "aucune clé de mode : ventilateurs non pilotables sur ce Mac".into(),
            ));
        }
        let has_ftst = smc.read(*b"Ftst").is_ok();
        let count = read_fans(&mut smc)?.len() as u8;
        let mut controller = Self {
            smc,
            mode,
            has_ftst,
            count,
            wait,
        };
        // Retour à l'automatique au départ (reprise après un arrêt brutal). Un refus n'est
        // bloquant que si un ventilateur est réellement resté en manuel.
        if let Err(error) = controller.auto()
            && (0..count).any(|id| is_manual(&mut controller.smc, mode, id))
        {
            return Err(error);
        }
        Ok(controller)
    }

    /// État courant des ventilateurs.
    pub fn fans(&mut self) -> Result<Vec<Fan>, SmcError> {
        read_fans(&mut self.smc)
    }

    fn write_mode(&mut self, id: u8, manual: bool) -> Result<(), SmcError> {
        match self.mode {
            ModeKey::Upper => self.smc.write(fan_key(id, b"Md"), &[u8::from(manual)]),
            ModeKey::Lower => self.smc.write(fan_key(id, b"md"), &[u8::from(manual)]),
            ModeKey::ForceBits => {
                let bits = read_number(&mut self.smc, *b"FS! ")? as u16;
                let bits = if manual {
                    bits | (1 << id)
                } else {
                    bits & !(1 << id)
                };
                self.smc.write(*b"FS! ", &bits.to_be_bytes())
            }
            ModeKey::None => Err(SmcError::Unavailable("pas de clé de mode".into())),
        }
    }

    /// Fixe la vitesse d'un ventilateur ; renvoie la consigne réellement envoyée.
    pub fn set(&mut self, id: u8, requested: f32) -> Result<f32, SmcError> {
        let fan = self
            .fans()?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or(SmcError::Key(132))?;
        let rpm = clamp_rpm(requested, fan.min, fan.max);
        if !fan.manual {
            if self.has_ftst {
                self.smc.write(*b"Ftst", &[1])?;
            }
            // Sur M3/M4, le firmware n'accepte le mode manuel que quelques secondes après
            // `Ftst` : on réessaie, au plus ~6 s.
            let mut attempts = 0;
            loop {
                match self.write_mode(id, true) {
                    Ok(()) => break,
                    Err(error) if attempts >= 20 => return Err(error),
                    Err(_) => {
                        attempts += 1;
                        (self.wait)(Duration::from_millis(300));
                    }
                }
            }
        }
        let (kind, _) = self.smc.read(fan_key(id, b"Tg"))?;
        self.smc.write(fan_key(id, b"Tg"), &encode(&kind, rpm)?)?;
        Ok(rpm)
    }

    /// Écrit en réessayant (au plus 3 fois) : un refus passager du firmware ne doit pas
    /// laisser un ventilateur en manuel.
    fn retry(&mut self, write: impl Fn(&mut Self) -> Result<(), SmcError>) -> Result<(), SmcError> {
        let mut last = Ok(());
        for attempt in 0..3 {
            last = write(self);
            if last.is_ok() {
                break;
            }
            if attempt < 2 {
                (self.wait)(Duration::from_millis(200));
            }
        }
        last
    }

    /// Rend tous les ventilateurs au mode automatique du constructeur, chacun quoi qu'il
    /// arrive aux autres ; la première erreur est remontée. Un ventilateur déjà en automatique
    /// n'est pas réécrit : sur M1 à M4, le firmware refuse toute écriture du mode tant que
    /// `Ftst` vaut 0 (constaté sur un MacBook Pro M4). Le mode est rendu avant `Ftst`.
    pub fn auto(&mut self) -> Result<(), SmcError> {
        let mut first_error = None;
        for id in 0..self.count {
            if !is_manual(&mut self.smc, self.mode, id) && self.mode != ModeKey::ForceBits {
                continue;
            }
            if let Err(error) = self.retry(|c| c.write_mode(id, false)) {
                first_error.get_or_insert(error);
            }
        }
        let ftst_on = read_number(&mut self.smc, *b"Ftst") != Ok(0.0);
        if self.has_ftst
            && ftst_on
            && let Err(error) = self.retry(|c| c.smc.write(*b"Ftst", &[0]))
        {
            first_error.get_or_insert(error);
        }
        first_error.map_or(Ok(()), Err)
    }
}

impl<S: Smc> Drop for Controller<S> {
    fn drop(&mut self) {
        // Dernier filet : quoi qu'il arrive (fin, erreur, panique), le constructeur reprend.
        let _ = self.auto();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    type Keys = HashMap<[u8; 4], (String, Vec<u8>)>;
    type Writes = Vec<([u8; 4], Vec<u8>)>;

    /// Faux SMC d'un MacBook Pro M4 à un ventilateur (clés de PLAN §2.4).
    #[derive(Clone)]
    struct FakeSmc {
        keys: Rc<RefCell<Keys>>,
        writes: Rc<RefCell<Writes>>,
        /// Nombre d'écritures du mode refusées après `Ftst=1` (délai du firmware M4).
        refuse_mode: Rc<RefCell<u32>>,
    }

    impl FakeSmc {
        fn m4() -> Self {
            let mut keys = HashMap::new();
            keys.insert(*b"FNum", ("ui8 ".to_owned(), vec![1]));
            keys.insert(
                *b"F0Ac",
                ("flt ".to_owned(), 2317.0f32.to_le_bytes().to_vec()),
            );
            keys.insert(
                *b"F0Mn",
                ("flt ".to_owned(), 1200.0f32.to_le_bytes().to_vec()),
            );
            keys.insert(
                *b"F0Mx",
                ("flt ".to_owned(), 6000.0f32.to_le_bytes().to_vec()),
            );
            keys.insert(*b"F0Tg", ("flt ".to_owned(), 0.0f32.to_le_bytes().to_vec()));
            keys.insert(*b"F0Md", ("ui8 ".to_owned(), vec![0]));
            keys.insert(*b"Ftst", ("ui8 ".to_owned(), vec![0]));
            Self {
                keys: Rc::new(RefCell::new(keys)),
                writes: Rc::new(RefCell::new(Vec::new())),
                refuse_mode: Rc::new(RefCell::new(2)),
            }
        }

        fn value(&self, key: &[u8; 4]) -> Vec<u8> {
            self.keys
                .borrow()
                .get(key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        }

        fn written_keys(&self) -> Vec<String> {
            self.writes
                .borrow()
                .iter()
                .map(|(k, v)| format!("{}={:?}", String::from_utf8_lossy(k), v))
                .collect()
        }
    }

    impl Smc for FakeSmc {
        fn read(&mut self, key: [u8; 4]) -> Result<(String, Vec<u8>), SmcError> {
            self.keys
                .borrow()
                .get(&key)
                .cloned()
                .ok_or(SmcError::Key(132))
        }

        fn write(&mut self, key: [u8; 4], bytes: &[u8]) -> Result<(), SmcError> {
            let mut keys = self.keys.borrow_mut();
            let ftst_off = keys.get(b"Ftst").is_some_and(|(_, v)| v == &[0]);
            let Some((_, value)) = keys.get_mut(&key) else {
                return Err(SmcError::Key(132));
            };
            if value.len() != bytes.len() {
                return Err(SmcError::Size {
                    expected: value.len(),
                    got: bytes.len(),
                });
            }
            // Comme le vrai firmware M4 : pas d'écriture du mode tant que Ftst vaut 0.
            if &key == b"F0Md" && ftst_off {
                return Err(SmcError::Key(130));
            }
            if &key == b"F0Md" && bytes == [1] {
                let mut refuse = self.refuse_mode.borrow_mut();
                if *refuse > 0 {
                    *refuse -= 1;
                    return Err(SmcError::Key(130));
                }
            }
            *value = bytes.to_vec();
            self.writes.borrow_mut().push((key, bytes.to_vec()));
            Ok(())
        }
    }

    fn no_wait(_: Duration) {}

    #[test]
    fn a_fan_is_read_with_its_limits() -> Result<(), SmcError> {
        let mut smc = FakeSmc::m4();
        let fans = read_fans(&mut smc)?;
        assert_eq!(fans.len(), 1);
        assert_eq!(
            (fans[0].actual, fans[0].min, fans[0].max),
            (2317.0, 1200.0, 6000.0)
        );
        assert!(!fans[0].manual);
        assert!(controllable(&mut smc));
        Ok(())
    }

    #[test]
    fn a_machine_without_fan_reports_none() -> Result<(), SmcError> {
        let mut smc = FakeSmc::m4();
        smc.keys.borrow_mut().clear();
        assert!(read_fans(&mut smc)?.is_empty());
        assert!(!controllable(&mut smc));
        assert!(Controller::new(smc, no_wait).is_err());
        Ok(())
    }

    // Scenario: Impossible de descendre sous le minimum
    #[test]
    fn asking_500_rpm_sends_the_1200_minimum() -> Result<(), SmcError> {
        let smc = FakeSmc::m4();
        let mut controller = Controller::new(smc.clone(), no_wait)?;
        assert_eq!(controller.set(0, 500.0)?, 1200.0);
        assert_eq!(smc.value(b"F0Tg"), 1200.0f32.to_le_bytes().to_vec());
        assert_eq!(controller.set(0, 99_999.0)?, 6000.0);
        assert_eq!(controller.set(0, f32::NAN)?, 1200.0);
        Ok(())
    }

    #[test]
    fn on_m4_ftst_comes_first_and_the_mode_is_retried() -> Result<(), SmcError> {
        let smc = FakeSmc::m4();
        let mut controller = Controller::new(smc.clone(), no_wait)?;
        smc.writes.borrow_mut().clear();
        controller.set(0, 3000.0)?;
        assert_eq!(
            smc.written_keys(),
            vec![
                "Ftst=[1]",
                "F0Md=[1]",
                &format!("F0Tg={:?}", 3000.0f32.to_le_bytes())
            ]
        );
        Ok(())
    }

    // Scenario: Retour au mode automatique
    #[test]
    fn auto_and_drop_give_control_back_to_the_firmware() -> Result<(), SmcError> {
        let smc = FakeSmc::m4();
        {
            let mut controller = Controller::new(smc.clone(), no_wait)?;
            controller.set(0, 3000.0)?;
            assert_eq!(smc.value(b"F0Md"), vec![1]);
            controller.auto()?;
            assert_eq!((smc.value(b"F0Md"), smc.value(b"Ftst")), (vec![0], vec![0]));
            controller.set(0, 3000.0)?;
        }
        // Le contrôleur est détruit sans appel explicite : le Drop a tout rendu.
        assert_eq!((smc.value(b"F0Md"), smc.value(b"Ftst")), (vec![0], vec![0]));
        Ok(())
    }

    #[test]
    fn starting_the_controller_resets_a_fan_left_in_manual() -> Result<(), SmcError> {
        let smc = FakeSmc::m4();
        smc.keys
            .borrow_mut()
            .insert(*b"F0Md", ("ui8 ".to_owned(), vec![1]));
        smc.keys
            .borrow_mut()
            .insert(*b"Ftst", ("ui8 ".to_owned(), vec![1]));
        let _controller = Controller::new(smc.clone(), no_wait)?;
        assert_eq!((smc.value(b"F0Md"), smc.value(b"Ftst")), (vec![0], vec![0]));
        Ok(())
    }

    #[test]
    fn auto_does_not_depend_on_reading_the_fans_again() -> Result<(), SmcError> {
        let smc = FakeSmc::m4();
        let mut controller = Controller::new(smc.clone(), no_wait)?;
        controller.set(0, 3000.0)?;
        // Le compteur de ventilateurs devient illisible : le retour en automatique a lieu quand même.
        smc.keys.borrow_mut().remove(b"FNum");
        controller.auto()?;
        assert_eq!((smc.value(b"F0Md"), smc.value(b"Ftst")), (vec![0], vec![0]));
        Ok(())
    }

    // Constaté sur le vrai Mac M4 : le helper s'arrêtait avant de contacter l'app, car
    // remettre en automatique un ventilateur qui l'était déjà était refusé (Ftst = 0).
    #[test]
    fn starting_on_an_m4_already_in_auto_writes_nothing() -> Result<(), SmcError> {
        let smc = FakeSmc::m4();
        let _controller = Controller::new(smc.clone(), no_wait)?;
        assert!(smc.written_keys().is_empty(), "{:?}", smc.written_keys());
        Ok(())
    }

    #[test]
    fn intel_fixed_point_targets_are_encoded() -> Result<(), SmcError> {
        assert_eq!(
            encode("fpe2", 2000.0)?,
            (2000u16 << 2).to_be_bytes().to_vec()
        );
        assert_eq!(decode("fpe2", &(2000u16 << 2).to_be_bytes())?, 2000.0);
        assert!(encode("ui8 ", 1.0).is_err());
        Ok(())
    }
}
