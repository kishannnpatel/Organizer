//! Mes papiers : les pièces d'identité retrouvées sur le Mac et leur date d'expiration, lue
//! dans le texte du document (reconnu sur ce Mac par l'adaptateur de `organizer-os`). Ici, que
//! de la lecture de texte : quel papier, quelle date, et d'où vient cette date.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::policy::fold;

/// Les papiers suivis : ceux qui expirent et dont le renouvellement prend des semaines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperKind {
    IdentityCard,
    Passport,
    ResidencePermit,
    DrivingLicence,
}

impl PaperKind {
    /// Nom affiché.
    pub fn label(self) -> &'static str {
        match self {
            Self::IdentityCard => "Carte d'identité",
            Self::Passport => "Passeport",
            Self::ResidencePermit => "Titre de séjour",
            Self::DrivingLicence => "Permis de conduire",
        }
    }
}

/// Expressions qui désignent chaque papier (texte replié), du plus précis au plus vague.
const KINDS: &[(&str, PaperKind)] = &[
    ("titre de sejour", PaperKind::ResidencePermit),
    ("titre sejour", PaperKind::ResidencePermit),
    ("carte de sejour", PaperKind::ResidencePermit),
    ("carte de resident", PaperKind::ResidencePermit),
    ("residence permit", PaperKind::ResidencePermit),
    ("permis de conduire", PaperKind::DrivingLicence),
    ("permis conduire", PaperKind::DrivingLicence),
    ("driving licence", PaperKind::DrivingLicence),
    ("driving license", PaperKind::DrivingLicence),
    ("driver license", PaperKind::DrivingLicence),
    ("drivers license", PaperKind::DrivingLicence),
    ("passeport", PaperKind::Passport),
    ("passport", PaperKind::Passport),
    ("carte nationale d'identite", PaperKind::IdentityCard),
    ("carte nationale d identite", PaperKind::IdentityCard),
    ("carte d'identite", PaperKind::IdentityCard),
    ("carte d identite", PaperKind::IdentityCard),
    ("carte identite", PaperKind::IdentityCard),
    ("identity card", PaperKind::IdentityCard),
    ("id card", PaperKind::IdentityCard),
    ("piece d'identite", PaperKind::IdentityCard),
    ("piece d identite", PaperKind::IdentityCard),
];

/// Le papier que désigne un texte (nom de fichier ou texte lu), s'il y en a un.
pub fn kind_in(text: &str) -> Option<PaperKind> {
    let folded = fold(text).replace(['-', '.'], " ");
    if let Some((_, kind)) = KINDS.iter().find(|(words, _)| folded.contains(words)) {
        return Some(*kind);
    }
    // « CNI.pdf », « cni_recto.jpg » : sigle seul, comme mot entier.
    folded
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == "cni")
        .then_some(PaperKind::IdentityCard)
}

/// Le nom du fichier annonce-t-il une pièce d'identité ? Images et PDF seulement.
pub fn candidate(path: &Path) -> Option<PaperKind> {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !matches!(
        extension.as_str(),
        "pdf" | "jpg" | "jpeg" | "png" | "heic" | "heif" | "tif" | "tiff"
    ) {
        return None;
    }
    kind_in(&path.file_stem()?.to_string_lossy())
}

/// D'où vient la date d'expiration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    /// Bande lisible par machine en bas du document, chiffres de contrôle vérifiés.
    Mrz,
    /// À côté d'une mention « date d'expiration », « valable jusqu'au »…
    Label,
    /// Date la plus tardive du document, faute de mieux : à vérifier.
    Latest,
    /// Saisie par l'utilisateur.
    Typed,
}

/// Date d'expiration lue (« 2031-03-12 », ISO 8601) et sa provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expiry {
    pub date: String,
    pub found: Found,
}

const MONTHS: &[(&str, u32)] = &[
    ("janvier", 1),
    ("janv", 1),
    ("jan", 1),
    ("january", 1),
    ("fevrier", 2),
    ("fevr", 2),
    ("fev", 2),
    ("feb", 2),
    ("february", 2),
    ("mars", 3),
    ("mar", 3),
    ("march", 3),
    ("avril", 4),
    ("avr", 4),
    ("apr", 4),
    ("april", 4),
    ("mai", 5),
    ("may", 5),
    ("juin", 6),
    ("jun", 6),
    ("june", 6),
    ("juillet", 7),
    ("juil", 7),
    ("jul", 7),
    ("july", 7),
    ("aout", 8),
    ("aug", 8),
    ("august", 8),
    ("septembre", 9),
    ("sept", 9),
    ("sep", 9),
    ("september", 9),
    ("octobre", 10),
    ("oct", 10),
    ("october", 10),
    ("novembre", 11),
    ("nov", 11),
    ("november", 11),
    ("decembre", 12),
    ("dec", 12),
    ("december", 12),
];

fn month_word(token: &str) -> Option<u32> {
    MONTHS.iter().find(|(w, _)| *w == token).map(|(_, m)| *m)
}

/// Date ISO si elle existe vraiment (29 février compris).
fn iso(year: u32, month: u32, day: u32) -> Option<String> {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    ((1900..=2100).contains(&year) && (1..=days).contains(&day))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// Dates d'un texte replié : « 12 03 2031 », « 12.03.2031 », « 12/03/2031 »,
/// « 12 MARS/MAR 2031 », « 12 mars 2031 ».
fn dates_in(folded: &str) -> Vec<String> {
    let tokens: Vec<&str> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let number = |t: &str, len: std::ops::RangeInclusive<usize>| {
        (len.contains(&t.len()) && t.chars().all(|c| c.is_ascii_digit()))
            .then(|| t.parse::<u32>().ok())
            .flatten()
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let Some(day) = number(tokens[i], 1..=2) else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        let month = match tokens.get(j) {
            Some(t) if number(t, 1..=2).is_some() => {
                j += 1;
                number(t, 1..=2)
            }
            Some(t) => month_word(t).inspect(|_| {
                j += 1;
                // « MARS/MAR » : le mois répété dans l'autre langue.
                while tokens.get(j).is_some_and(|t| month_word(t).is_some()) {
                    j += 1;
                }
            }),
            None => None,
        };
        match (month, tokens.get(j).and_then(|t| number(t, 4..=4))) {
            (Some(month), Some(year)) => {
                if let Some(date) = iso(year, month, day) {
                    out.push(date);
                    i = j + 1;
                    continue;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// Chiffre de contrôle d'un champ de bande MRZ (pondérations 7, 3, 1 ; « < » vaut 0).
fn check_digit(field: &[u8]) -> Option<u8> {
    let mut sum: u32 = 0;
    for (i, c) in field.iter().enumerate() {
        let value = match c {
            b'0'..=b'9' => u32::from(c - b'0'),
            b'A'..=b'Z' => u32::from(c - b'A') + 10,
            b'<' => 0,
            _ => return None,
        };
        sum += value * [7, 3, 1][i % 3];
    }
    u8::try_from(sum % 10).ok()
}

/// Date d'expiration dans une bande MRZ (passeport, carte d'identité, titre de séjour) :
/// naissance, contrôle, sexe, expiration, contrôle - les deux contrôles doivent être justes.
/// Tolère un caractère manqué ailleurs sur la ligne (la position est cherchée, pas supposée).
fn mrz_expiry(line: &str) -> Option<String> {
    let compact: Vec<u8> = line
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|b| b.to_ascii_uppercase())
        .collect();
    // Une bande MRZ : longue, sans minuscules. Les « < » ne sont pas exigés : la lecture
    // les manque souvent (« 9001011F3103120**4 »).
    if compact.len() < 20 || line.chars().any(char::is_lowercase) {
        return None;
    }
    let digit = |b: u8| b.is_ascii_digit();
    for k in 0..=compact.len() - 15 {
        let w = &compact[k..k + 15];
        let shape = w[..7].iter().all(|b| digit(*b))
            && matches!(w[7], b'M' | b'F' | b'<' | b'X')
            && w[8..].iter().all(|b| digit(*b));
        if !shape
            || check_digit(&w[..6]) != Some(w[6] - b'0')
            || check_digit(&w[8..14]) != Some(w[14] - b'0')
        {
            continue;
        }
        let two = |a: u8, b: u8| u32::from(a - b'0') * 10 + u32::from(b - b'0');
        let year = 2000 + two(w[8], w[9]);
        return iso(year, two(w[10], w[11]), two(w[12], w[13]));
    }
    None
}

const EXPIRY_LABELS: &[&str] = &[
    "expir",
    "expiry",
    "valable jusqu",
    "valid until",
    "valid thru",
    "fin de validite",
    "date de fin",
];
const OTHER_LABELS: &[&str] = &[
    "naissance",
    "birth",
    "delivr",
    "issue",
    "emission",
    "ne le",
    "nee le",
];

/// La date d'expiration d'un papier, d'après les lignes de texte lues dans le document.
/// Bande MRZ d'abord (contrôlée), puis la date écrite à côté d'une mention d'expiration
/// (sur la ligne ou la suivante), plus tardive que les dates de naissance et de délivrance ;
/// à défaut, la date la plus tardive du document, si le papier est reconnu.
pub fn expiry(lines: &[String], kind: Option<PaperKind>) -> Option<Expiry> {
    if let Some(date) = lines.iter().find_map(|l| mrz_expiry(l)) {
        return Some(Expiry {
            date,
            found: Found::Mrz,
        });
    }
    let folded: Vec<String> = lines.iter().map(|l| fold(l)).collect();
    // Dates d'une ligne après la mention, sinon celles de la ligne suivante.
    let labelled_line = |line: &str| {
        EXPIRY_LABELS
            .iter()
            .chain(OTHER_LABELS)
            .any(|l| line.contains(l))
    };
    // Dates après la mention ; sinon celles de la ligne suivante, si elle n'a pas sa propre
    // mention (une « date de délivrance » mal lue ne prend pas la date d'expiration en dessous).
    let after = |i: usize, label: &str| -> Vec<String> {
        let line = &folded[i];
        let start = line.find(label).map_or(0, |p| p + label.len());
        let here = dates_in(&line[start..]);
        if here.is_empty() {
            folded
                .get(i + 1)
                .filter(|next| !labelled_line(next))
                .map(|l| dates_in(l))
                .unwrap_or_default()
        } else {
            here
        }
    };
    let mut labelled = Vec::new();
    let mut others = Vec::new();
    for (i, line) in folded.iter().enumerate() {
        if let Some(label) = EXPIRY_LABELS.iter().find(|l| line.contains(*l)) {
            labelled.extend(after(i, label).into_iter().take(1));
        } else if let Some(label) = OTHER_LABELS.iter().find(|l| line.contains(*l)) {
            others.extend(after(i, label));
        }
    }
    let floor = others.iter().max().cloned().unwrap_or_default();
    let mut votes: Vec<(String, usize)> = Vec::new();
    for date in labelled.into_iter().filter(|d| *d > floor) {
        match votes.iter_mut().find(|(d, _)| *d == date) {
            Some((_, n)) => *n += 1,
            None => votes.push((date, 1)),
        }
    }
    // Le plus souvent lu ; à égalité, le plus tardif.
    if let Some((date, _)) = votes
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)))
    {
        return Some(Expiry {
            date,
            found: Found::Label,
        });
    }
    kind?;
    let mut all: Vec<String> = folded.iter().flat_map(|l| dates_in(l)).collect();
    all.sort();
    all.dedup();
    match all.as_slice() {
        [.., before, last] if before < last => Some(Expiry {
            date: last.clone(),
            found: Found::Latest,
        }),
        _ => None,
    }
}

/// Vrai pour une date ISO « AAAA-MM-JJ » qui existe.
pub fn valid_date(text: &str) -> bool {
    let mut parts = text.split('-').map(str::parse::<u32>);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(y)), Some(Ok(m)), Some(Ok(d)), None) if text.len() == 10 => {
            iso(y, m, d).as_deref() == Some(text)
        }
        _ => false,
    }
}

/// Mois d'avance du rappel : les délais de rendez-vous en mairie ou en préfecture se comptent
/// en semaines, et un titre de séjour se renouvelle entre le 4e et le 2e mois avant la fin.
const REMINDER_MONTHS: u32 = 4;

/// Date du rappel : quatre mois avant `expires` (jour ramené à la fin du mois si besoin), et
/// jamais avant `today`.
pub fn reminder(expires: &str, today: &str) -> Option<String> {
    if !valid_date(expires) {
        return None;
    }
    let y: u32 = expires[..4].parse().ok()?;
    let m: u32 = expires[5..7].parse().ok()?;
    let d: u32 = expires[8..].parse().ok()?;
    let (y, m) = if m > REMINDER_MONTHS {
        (y, m - REMINDER_MONTHS)
    } else {
        (y - 1, m + 12 - REMINDER_MONTHS)
    };
    let date = (1..=d).rev().find_map(|day| iso(y, m, day))?;
    Some(if date.as_str() < today {
        today.to_owned()
    } else {
        date
    })
}

/// Texte d'un champ iCalendar (RFC 5545 §3.3.11).
fn ics_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// Un évènement iCalendar d'une journée, le jour du rappel, avec une alerte à 9 h : ouvert,
/// il est proposé par Calendrier, qui demande dans quel calendrier l'ajouter.
pub fn calendar_event(kind: PaperKind, expires: &str, on: &str, file: &str, stamp: &str) -> String {
    let day = |iso: &str| iso.replace('-', "");
    let summary = ics_text(&format!("Renouveler : {}", kind.label()));
    let description = ics_text(&format!(
        "{} expire le {}. Document : {file}",
        kind.label(),
        day_month_year(expires)
    ));
    [
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".into(),
        "PRODID:-//Organizer//Mes papiers//FR".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{}-{}@organizer", day(expires), day(on)),
        format!("DTSTAMP:{stamp}"),
        format!("DTSTART;VALUE=DATE:{}", day(on)),
        format!("SUMMARY:{summary}"),
        format!("DESCRIPTION:{description}"),
        "BEGIN:VALARM".into(),
        "ACTION:DISPLAY".into(),
        "TRIGGER;RELATED=START:PT9H".into(),
        format!("DESCRIPTION:{summary}"),
        "END:VALARM".into(),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ]
    .join("\r\n")
        + "\r\n"
}

/// « 2031-03-12 » → « 12/03/2031 ».
fn day_month_year(iso: &str) -> String {
    match (iso.get(..4), iso.get(5..7), iso.get(8..10)) {
        (Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"),
        _ => iso.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn dates_are_read_in_their_usual_forms() {
        assert_eq!(dates_in("12 03 2031"), ["2031-03-12"]);
        assert_eq!(dates_in("valable jusqu'au : 01.02.2025"), ["2025-02-01"]);
        assert_eq!(dates_in("12 mars/mar 2031"), ["2031-03-12"]);
        assert_eq!(
            dates_in("le 3 aout 2029 et 29/02/2028"),
            ["2029-08-03", "2028-02-29"]
        );
        assert!(
            dates_in("30 02 2030").is_empty(),
            "le 30 février n'existe pas"
        );
        assert!(dates_in("12 03 203.").is_empty(), "année tronquée");
    }

    #[test]
    fn the_mrz_check_digits_are_verified() {
        // Exemple de l'OACI (Doc 9303) : naissance 74-08-12, expiration 2012-04-15.
        let line = "L898902C36UTO7408122F1204159ZE184226B<<<<<10";
        assert_eq!(mrz_expiry(line).as_deref(), Some("2012-04-15"));
        // Premier caractère manqué par la lecture : retrouvé quand même.
        assert_eq!(mrz_expiry(&line[1..]).as_deref(), Some("2012-04-15"));
        // Un chiffre mal lu : contrôle faux, rien n'est inventé.
        assert_eq!(
            mrz_expiry("L898902C36UTO7408122F1204169ZE184226B<<<<<10"),
            None
        );
        // Lu par Vision sur un vrai rendu : les « < » sont devenus « ** » ou ont disparu.
        assert_eq!(
            mrz_expiry("P1AB1234567R9001011F3103120**4").as_deref(),
            Some("2031-03-12")
        );
        assert_eq!(
            mrz_expiry("le 9001011F3103120 du texte"),
            None,
            "texte ordinaire"
        );
    }

    #[test]
    fn the_expiry_is_the_labelled_date_later_than_birth_and_issue() {
        let read = lines(
            "PASSEPORT / PASSPORT\n\
             Date de naissance / Date of birth : 01 01 1990\n\
             Date de délivrance / Date of issue : 13 03 2021\n\
             Date d'expiration / Date off expiry : 12 03 2021\n\
             Jate d'expiration / Date of expiry : 12 03 2031",
        );
        // Lecture réelle d'un passeport : la date de délivrance tronquée (« 13 05 ») ne prend
        // pas la date de la ligne suivante, qui a sa propre mention.
        let real = lines(
            "Date de naissance / Date of birth : 01 01 1990\n\
             Date de delivrance / Date of issue : 13 05\n\
             Date d'expiration / Date of expiry : 12 03 2031",
        );
        assert_eq!(
            expiry(&real, Some(PaperKind::Passport)),
            Some(Expiry {
                date: "2031-03-12".into(),
                found: Found::Label
            })
        );
        // « 12 03 2021 » (mal lu) est avant la délivrance : écarté.
        let found = expiry(&read, Some(PaperKind::Passport));
        assert_eq!(
            found,
            Some(Expiry {
                date: "2031-03-12".into(),
                found: Found::Label
            })
        );
        // Date sur la ligne suivant la mention (carte d'identité de 2021).
        let card =
            lines("CARTE NATIONALE D'IDENTITÉ\nDATE D'EXPIR.\n04 07 2031\nNÉ(E) LE\n15 05 1999");
        assert_eq!(
            expiry(&card, Some(PaperKind::IdentityCard)).map(|e| e.date),
            Some("2031-07-04".into())
        );
    }

    #[test]
    fn without_label_the_latest_date_is_offered_to_be_checked() {
        let read = lines("PERMIS DE CONDUIRE\n3. 15.05.1999\n4a. 02.09.2019\n4b. 01.09.2034");
        assert_eq!(
            expiry(&read, Some(PaperKind::DrivingLicence)),
            Some(Expiry {
                date: "2034-09-01".into(),
                found: Found::Latest
            })
        );
        assert_eq!(
            expiry(&read, None),
            None,
            "papier inconnu : pas de supposition"
        );
    }

    #[test]
    fn the_reminder_comes_four_months_ahead_and_never_in_the_past() {
        assert_eq!(
            reminder("2031-03-12", "2026-10-26").as_deref(),
            Some("2030-11-12")
        );
        assert_eq!(
            reminder("2031-06-30", "2026-10-26").as_deref(),
            Some("2031-02-28")
        );
        assert_eq!(
            reminder("2026-12-01", "2026-10-26").as_deref(),
            Some("2026-10-26")
        );
        assert_eq!(reminder("2031-02-30", "2026-10-26"), None);
        assert!(valid_date("2028-02-29") && !valid_date("2027-02-29") && !valid_date("2031-3-12"));
    }

    #[test]
    fn the_calendar_event_is_valid_icalendar() {
        let ics = calendar_event(
            PaperKind::Passport,
            "2031-03-12",
            "2030-11-12",
            "Passeport, Camille.pdf",
            "20261026T120000Z",
        );
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\n") && ics.ends_with("END:VCALENDAR\r\n"));
        assert!(ics.contains("DTSTART;VALUE=DATE:20301112\r\n"));
        assert!(ics.contains("SUMMARY:Renouveler : Passeport\r\n"));
        assert!(ics.contains("expire le 12/03/2031. Document : Passeport\\, Camille.pdf"));
    }

    #[test]
    fn papers_are_recognised_by_name_or_text() {
        assert_eq!(
            candidate(Path::new("/k/Documents/CNI_recto.jpg")),
            Some(PaperKind::IdentityCard)
        );
        assert_eq!(
            candidate(Path::new("/k/Documents/Passeport Camille.pdf")),
            Some(PaperKind::Passport)
        );
        assert_eq!(
            candidate(Path::new("/k/Documents/titre-de-séjour.heic")),
            Some(PaperKind::ResidencePermit)
        );
        assert_eq!(candidate(Path::new("/k/Documents/passeport.docx")), None);
        assert_eq!(candidate(Path::new("/k/Documents/scnice.pdf")), None);
        assert_eq!(
            kind_in("RÉPUBLIQUE FRANÇAISE PERMIS DE CONDUIRE"),
            Some(PaperKind::DrivingLicence)
        );
    }
}
