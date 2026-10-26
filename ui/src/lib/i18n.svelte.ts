/**
 * Traduction de l'interface : français (langue d'origine, les clés sont les phrases
 * françaises) ou anglais. Le choix est retenu sur cet ordinateur.
 *
 * - `t()` traduit un texte de l'interface ; `{nom}` est remplacé par la valeur donnée.
 * - `tb()` traduit un message venu du cœur Rust (raisons, détails, erreurs) : phrases connues
 *   et fragments, les chemins et les noms de fichiers restant tels quels.
 */

export type Lang = "fr" | "en";

function savedLang(): Lang {
  try {
    return globalThis.localStorage?.getItem("organizer-lang") === "en" ? "en" : "fr";
  } catch {
    return "fr";
  }
}

/** Langue courante (réactive). */
export const i18n = $state<{ lang: Lang }>({ lang: savedLang() });

/** Change de langue et retient le choix. */
export function setLang(lang: Lang): void {
  i18n.lang = lang;
  try {
    globalThis.localStorage?.setItem("organizer-lang", lang);
  } catch {
    // Stockage indisponible : le choix vaut pour cette session seulement.
  }
  if (typeof document !== "undefined") document.documentElement.lang = lang;
}

function fill(text: string, vars?: Record<string, string | number>): string {
  if (!vars) return text;
  return Object.entries(vars).reduce((s, [k, v]) => s.replaceAll(`{${k}}`, String(v)), text);
}

/** Texte de l'interface dans la langue courante. */
export function t(fr: string, vars?: Record<string, string | number>): string {
  return fill(i18n.lang === "en" ? (EN[fr] ?? fr) : fr, vars);
}

/** « 3 fichiers » / « 3 files ». */
export function pl(count: number, singular: string, plural = `${singular}s`): string {
  return `${count} ${t(count === 1 ? singular : plural)}`;
}

/** Nom affiché par le Finder français pour les dossiers principaux du compte. */
const FINDER_FR: Record<string, string> = {
  Desktop: "Bureau",
  Downloads: "Téléchargements",
  Pictures: "Images",
  Movies: "Vidéos",
  Music: "Musique",
};

/** « Desktop » s'appelle « Bureau » dans le Finder en français : même nom ici. */
export function folderLabel(name: string): string {
  return i18n.lang === "fr" ? (FINDER_FR[name] ?? name) : name;
}

/** Message du cœur Rust dans la langue courante. */
export function tb(text: string): string {
  if (i18n.lang === "fr" || !text) return text;
  const exact = EN_BACKEND[text] ?? EN[text];
  if (exact) return exact;
  let out = text;
  for (const [pattern, replacement] of EN_PATTERNS) out = out.replace(pattern, replacement);
  for (const [fr, en] of EN_FRAGMENTS) out = out.split(fr).join(en);
  return out;
}

/** Interface : phrase française → anglais. */
const EN: Record<string, string> = {
  // En-tête, menu, pages
  "Mon Mac": "My Mac",
  "Temp.": "Temp.",
  Ventilateur: "Fan",
  Batterie: "Battery",
  aucun: "none",
  " · manuel": " · manual",
  "Contrôle du Mac : ventilateur et santé": "Mac control: fan and health",
  Fichiers: "Files",
  Ranger: "Organize",
  Retrouver: "Find",
  "Faire le ménage": "Clean up",
  Réglages: "Settings",
  "Ranger un dossier": "Organize a folder",
  "Nouveaux fichiers": "New files",
  "Demander à l'IA": "Ask the AI",
  "Où sont mes fichiers": "Where are my files",
  Recherche: "Search",
  Doublons: "Duplicates",
  "Dossiers oubliés": "Forgotten folders",
  "Dossiers vides": "Empty folders",
  "Documents sensibles": "Sensitive documents",
  "Espace disque": "Disk space",
  "Règles et apprentissage": "Rules and learning",
  Bilan: "Summary",
  "Contrôle du Mac": "Mac control",
  "Tu vois où chaque fichier irait, tu décoches ce que tu veux garder, tu appliques. Tout s'annule.":
    "See where each file would go, untick what you want to keep, apply. Everything can be undone.",
  "Organizer surveille le dossier et te propose de ranger chaque fichier qui arrive.":
    "Organizer watches the folder and offers to file every new file that arrives.",
  "Où est un fichier, quel fichier contient une phrase, où sont tes applications.":
    "Where a file is, which file contains a sentence, where your applications are.",
  "La place actuelle de tout ce qu'Organizer a rangé, archivé, mis à la corbeille ou laissé en place.":
    "The current location of everything Organizer filed, archived, moved to the Trash or left in place.",
  "Par mots et par sens, dans les noms des fichiers du dossier.": "By words and meaning, in the names of the folder's files.",
  "Fichiers identiques octet par octet : on garde le plus ancien.": "Byte-for-byte identical files: the oldest one is kept.",
  "Rien ouvert depuis des mois ou des années : garder, archiver en .zip ou mettre à la corbeille.":
    "Nothing opened for months or years: keep, archive as .zip or move to the Trash.",
  "Organizer trouve tout seul, dans tout ton dossier personnel, les dossiers qui ont un nom mais rien dedans.":
    "Organizer finds by itself, in your whole home folder, the folders that have a name but nothing inside.",
  "IBAN, cartes bancaires et mots de passe qui traînent.": "IBANs, bank cards and passwords lying around.",
  "Ce qui prend de la place dans le dossier, mesuré.": "What takes up space in the folder, measured.",
  "Tes règles « si … alors ranger dans … » et ce qu'Organizer a appris de tes corrections.":
    "Your “if … then file in …” rules and what Organizer learned from your corrections.",
  "Ce qui a été rangé, archivé, mis à la corbeille ou annulé, mois par mois.":
    "What was filed, archived, trashed or undone, month by month.",
  "Ventilateur, températures, processeur, mémoire, batterie et disques - séparé du rangement.":
    "Fan, temperatures, processor, memory, battery and disks - separate from organizing.",
  Langue: "Language",
  // Dossier choisi, aperçu, rapport
  "Journal indisponible : {e}": "Journal unavailable: {e}",
  "Reprise après interruption": "Recovery after an interruption",
  "Un rangement avait été interrompu.": "An organizing run had been interrupted.",
  "déplacement terminé": "move completed",
  "déplacements terminés": "moves completed",
  proprement: "cleanly",
  Dossier: "Folder",
  "Dossier, par exemple /Users/toi/Bureau": "Folder, for example /Users/you/Desktop",
  "Chemin du dossier": "Folder path",
  "Choisir…": "Choose…",
  "Analyse…": "Analyzing…",
  "Aperçu du rangement": "Preview",
  "Inclure les sous-dossiers": "Include subfolders",
  "Le même dossier sert à toutes les pages.": "The same folder is used on every page.",
  "Création…": "Creating…",
  "Pas d'idée ? Créer un dossier de démo en désordre": "No idea? Create a messy demo folder",
  "Annulation…": "Undoing…",
  "Annuler le dernier rangement": "Undo last change",
  Aperçu: "Preview",
  fichier: "file",
  fichiers: "files",
  "{a} à ranger · {b} en place ·": "{a} to organize · {b} left in place ·",
  "élément laissé": "item",
  "éléments laissés": "items",
  "Rien à ranger ici : tout est déjà à sa place, ou protégé.": "Nothing to organize here: everything is already in place, or protected.",
  "Ranger {f}": "Organize {f}",
  corrigé: "corrected",
  "Pourquoi ?": "Why?",
  "politiques vérifiées": "policies checked",
  "Ranger plutôt dans": "File instead in",
  "(retenu comme exemple pour la prochaine fois)": "(remembered as an example for next time)",
  "Laissés en place ({n}) - et pourquoi": "Left in place ({n}) - and why",
  "fichier sélectionné": "file selected",
  "fichiers sélectionnés": "files selected",
  "Rangement…": "Organizing…",
  "Appliquer ({n})": "Apply ({n})",
  Résultat: "Result",
  "fichier rangé": "file organized",
  "fichiers rangés": "files organized",
  "élément revenu": "item back",
  "éléments revenus": "items back",
  "{n} à leur place": "{n} in their place",
  "{n} à sa place": "{n} in its place",
  "Où sont tes fichiers maintenant": "Where your files are now",
  "(racine)": "(root)",
  "Montrer dans le Finder": "Show in Finder",
  "Applications ({n})": "Applications ({n})",
  "Organizer ne déplace jamais une application : elles sont restées ici.": "Organizer never moves an application: they stayed here.",
  Montrer: "Show",
  "Laissés à leur place ({n}) - et pourquoi": "Left in their place ({n}) - and why",
  "Dossiers gardés car non vides : {d}": "Folders kept because not empty: {d}",
  "Tout reste retrouvable plus tard dans « Où sont mes fichiers », ou en demandant à l'IA.":
    "Everything can be found later in “Where are my files”, or by asking the AI.",
  "Annuler ce rangement": "Undo this change",
  // Résultat d'actions
  "action effectuée": "action done",
  "actions effectuées": "actions done",
  "Lot important : confirme une seconde fois pour mettre ces éléments à la corbeille.":
    "Large batch: confirm a second time to move these items to the Trash.",
  "Je confirme une seconde fois": "I confirm a second time",
  "Tout s'annule avec « Annuler le dernier rangement ».": "Everything can be undone with “Undo last change”.",
  // Assistant
  "Où est ma facture EDF ?": "Where is my EDF invoice?",
  "Quel fichier contient « code wifi » ?": "Which file contains “code wifi”?",
  "Où sont mes applications ?": "Where are my applications?",
  "Où est passé contrat.docx ?": "Where did contrat.docx go?",
  "dossier choisi": "chosen folder",
  contenu: "content",
  historique: "history",
  "laissé en place": "left in place",
  "Réglages enregistrés.": "Settings saved.",
  "Clé oubliée.": "Key forgotten.",
  "Où est… ? Quel fichier contient « … » ?": "Where is…? Which file contains “…”?",
  "Question à l'assistant": "Question for the assistant",
  "Je cherche…": "Searching…",
  Demander: "Ask",
  "Exemples de questions": "Example questions",
  "Moteur :": "Engine:",
  "- ta question et des chemins de fichiers sont envoyés à Anthropic, jamais leur contenu. Il ne peut rien déplacer ni supprimer.":
    "- your question and file paths are sent to Anthropic, never their content. It cannot move or delete anything.",
  local: "local",
  "- rien ne sort de ton ordinateur. Branche Claude avec ta propre clé pour des questions plus libres.":
    "- nothing leaves your computer. Connect Claude with your own key for freer questions.",
  "Fermer les réglages": "Close settings",
  "Réglages de l'IA": "AI settings",
  "Réglages de l'assistant": "Assistant settings",
  "Brancher Claude (facultatif)": "Connect Claude (optional)",
  "Chaque personne qui installe Organizer utilise sa propre clé, créée sur console.anthropic.com. Elle reste sur cet ordinateur, rangée dans : {l}.":
    "Everyone who installs Organizer uses their own key, created on console.anthropic.com. It stays on this computer, stored in: {l}.",
  "Clé actuelle : {k}": "Current key: {k}",
  "lue dans ANTHROPIC_API_KEY": "read from ANTHROPIC_API_KEY",
  "Clé d'API Anthropic": "Anthropic API key",
  Modèle: "Model",
  "J'accepte que ma question et les chemins des fichiers trouvés soient envoyés à Anthropic pour répondre (jamais leur contenu).":
    "I agree that my question and the paths of the files found are sent to Anthropic to answer (never their content).",
  Enregistrer: "Save",
  "Oublier la clé": "Forget the key",
  "moteur local": "local engine",
  // Historique
  "dans la corbeille": "in the Trash",
  "Filtrer : facture, .app, Captures…": "Filter: invoice, .app, Screenshots…",
  "Filtrer l'historique": "Filter the history",
  Actualiser: "Refresh",
  "Chaque fichier rangé, archivé, mis à la corbeille ou laissé en place, avec sa place actuelle. Calculé à partir du journal, jamais estimé.":
    "Every file filed, archived, trashed or left in place, with its current location. Computed from the journal, never estimated.",
  "Organizer ne déplace jamais une application : elle est restée là où elle était.":
    "Organizer never moves an application: it stayed where it was.",
  "Fichiers rangés ({n})": "Files organized ({n})",
  "Rien pour l'instant : range un dossier depuis l'onglet Ranger.": "Nothing yet: organize a folder from the Organize page.",
  // Ventilateur et santé
  "Automatique : le Mac décide. Manuel : tu choisis la vitesse avec le curseur.":
    "Automatic: the Mac decides. Manual: you choose the speed with the slider.",
  "Santé de la machine": "Machine health",
  "Températures, processeur, mémoire, batterie et disques.": "Temperatures, processor, memory, battery and disks.",
  "Vitesse appliquée. Le Mac reprend la main dès que tu quittes l'application.":
    "Speed applied. The Mac takes back control as soon as you quit the app.",
  "Mode automatique : le Mac gère le ventilateur.": "Automatic mode: the Mac manages the fan.",
  "Lecture des ventilateurs…": "Reading the fans…",
  "Ce Mac n'a pas de ventilateur.": "This Mac has no fan.",
  "Les températures sont dans la partie Santé.": "Temperatures are in the Health section.",
  Mode: "Mode",
  Automatique: "Automatic",
  "(le Mac décide)": "(the Mac decides)",
  Manuel: "Manual",
  "(tu fixes la vitesse)": "(you set the speed)",
  "Ventilateur {n}": "Fan {n}",
  manuel: "manual",
  automatique: "automatic",
  "tr/min": "rpm",
  "minimum {a} · maximum {b}": "minimum {a} · maximum {b}",
  " · consigne {c}": " · target {c}",
  "Vitesse voulue :": "Wanted speed:",
  "Vitesse du ventilateur {n}": "Speed of fan {n}",
  "En attente du mot de passe…": "Waiting for the password…",
  "Appliquer cette vitesse": "Apply this speed",
  "Rendre la main au Mac": "Give control back to the Mac",
  "Garde-fous : la vitesse reste entre le minimum et le maximum du constructeur ; retour automatique à la fermeture de l'app, si elle plante ou se fige, et au-delà de 95 °C.":
    "Safeguards: the speed stays between the manufacturer's minimum and maximum; back to automatic when the app quits, crashes or freezes, and above 95 °C.",
  "Mesurer maintenant": "Measure now",
  "Alerte au-delà de": "Alert above",
  "Lecture seule : rien n'est écrit dans le matériel. Mise à jour toutes les 5 secondes.":
    "Read-only: nothing is written to the hardware. Updated every 5 seconds.",
  "{n} capteur(s) au-dessus de {t} °C. Applications les plus gourmandes : {p}": "{n} sensor(s) above {t} °C. Most demanding apps: {p}",
  Charge: "Load",
  Processeur: "Processor",
  Mémoire: "Memory",
  "charge {c} % · santé {h} % de la capacité d'origine · {y} cycles": "charge {c} % · health {h} % of original capacity · {y} cycles",
  "Températures ({n} capteurs)": "Temperatures ({n} sensors)",
  "Ce système n'expose aucun capteur de température.": "This system exposes no temperature sensor.",
  Disques: "Disks",
  "{s} libres": "{s} free",
  // Nettoyage
  "Chercher les doublons": "Find duplicates",
  "Aucun doublon exact.": "No exact duplicates.",
  groupe: "group",
  groupes: "groups",
  "{s} récupérables (contenu identique octet par octet)": "{s} recoverable (byte-for-byte identical content)",
  "On garde": "Keeping",
  "(le plus ancien)": "(the oldest)",
  "corbeille :": "trash:",
  "gardé :": "kept:",
  "Copie protégée : {p}": "Protected copy: {p}",
  "Mettre les copies à la corbeille": "Move the copies to the Trash",
  "Les politiques s'appliquent : rien de récent, aucune photo, aucun papier administratif.":
    "Policies apply: nothing recent, no photos, no administrative papers.",
  "Recherche dans ton dossier personnel…": "Searching your home folder…",
  "Chercher à nouveau": "Search again",
  "Organizer parcourt tout ton dossier personnel (Bureau, Documents, Téléchargements…) et trouve lui-même les dossiers vides : rien dedans, ou seulement des sous-dossiers vides et le .DS_Store du Finder. Jamais dans la Bibliothèque, un dossier caché, un dépôt git ou des dépendances.":
    "Organizer goes through your whole home folder (Desktop, Documents, Downloads…) and finds empty folders by itself: nothing inside, or only empty subfolders and Finder's .DS_Store. Never in the Library, a hidden folder, a git repository or dependencies.",
  "Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.":
    "Search stopped after one minute: here is what was found so far.",
  "Aucun dossier vide.": "No empty folder.",
  "dossier vide trouvé": "empty folder found",
  "dossiers vides trouvés": "empty folders found",
  dans: "in",
  "modifié le {d}": "modified on {d}",
  "Mettre {p} à la corbeille": "Move {p} to the Trash",
  "Mettre à la corbeille ({n})": "Move to Trash ({n})",
  "Corbeille seulement, jamais de suppression définitive : restaurables avec « Annuler le dernier rangement ».":
    "Trash only, never permanent deletion: restorable with “Undo last change”.",
  "Rien ouvert depuis": "Nothing opened for",
  mois: "months",
  "1 mois": "1 month",
  an: "year",
  ans: "years",
  "Chercher les dossiers oubliés": "Find forgotten folders",
  "Aucun dossier oublié ici.": "No forgotten folder here.",
  "dernière utilisation {d}": "last used {d}",
  "source : {s}": "source: {s}",
  " · contient des documents protégés : jamais de corbeille": " · contains protected documents: never to the Trash",
  Garder: "Keep",
  "Archiver (.zip)": "Archive (.zip)",
  Corbeille: "Trash",
  "Appliquer mes choix": "Apply my choices",
  "Chercher les documents sensibles": "Find sensitive documents",
  "Détection 100 % locale : IBAN (clé de contrôle), cartes (Luhn), mots de passe et clés d'API. Rien ne quitte la machine.":
    "100 % local detection: IBAN (check digits), cards (Luhn), passwords and API keys. Nothing leaves the machine.",
  "Aucun document sensible qui traîne.": "No sensitive document lying around.",
  "Ranger dans « Documents sensibles »": "File in “Documents sensibles”",
  "Mesurer l'espace": "Measure space",
  "{s} mesurés": "{s} measured",
  "Par type": "By type",
  "Plus gros dossiers": "Largest folders",
  "Plus gros fichiers": "Largest files",
  // Nouveaux fichiers, recherche, règles, bilan
  "Arrêter la surveillance": "Stop watching",
  "Surveiller ce dossier": "Watch this folder",
  "Surveillance active : {r}": "Watching: {r}",
  "Chaque nouveau fichier (téléchargement, capture…) est signalé avec sa destination.":
    "Every new file (download, screenshot…) is reported with its destination.",
  "nouveau fichier": "new file",
  "nouveaux fichiers": "new files",
  Laisser: "Leave",
  "Tout ranger": "Organize all",
  "En attente de nouveaux fichiers…": "Waiting for new files…",
  "la facture d'énergie de mars": "the March energy bill",
  Chercher: "Search",
  "Recherche locale par mots et rapprochements de sens (énergie → électricité, EDF…). Aucune requête réseau.":
    "Local search by words and related meanings (energy → electricity, EDF…). No network request.",
  "Rien trouvé.": "Nothing found.",
  "Mes règles": "My rules",
  "Elles passent avant tout le reste. Teste-les avec « Aperçu du rangement ».": "They come before everything else. Test them with “Preview”.",
  "si le nom contient… (ex. cours)": "if the name contains… (e.g. course)",
  "Mot du nom": "Word in the name",
  "et l'extension est… (ex. pdf)": "and the extension is… (e.g. pdf)",
  Extension: "Extension",
  "alors ranger dans… (ex. Cours IUT)": "then file in… (e.g. University)",
  "Ajouter la règle": "Add the rule",
  "Aucune règle pour l'instant.": "No rule yet.",
  "nom contient « {w} »": "name contains “{w}”",
  " et ": " and ",
  "extension .{e}": "extension .{e}",
  Retirer: "Remove",
  "Ce que j'ai appris de tes corrections ({n})": "What I learned from your corrections ({n})",
  exemple: "example",
  exemples: "examples",
  "Quand tu corriges une destination, le fichier devient un exemple. Les fichiers qui lui ressemblent (mêmes mots dans le nom) iront au même endroit. Aucune IA, aucun réentraînement : tout reste ici, consultable et effaçable.":
    "When you correct a destination, the file becomes an example. Files that look like it (same words in the name) will go to the same place. No AI, no retraining: everything stays here, visible and erasable.",
  Oublier: "Forget",
  "Chiffres calculés à partir du journal des actions, jamais estimés.": "Figures computed from the action journal, never estimated.",
  "Rien n'a encore été rangé.": "Nothing has been organized yet.",
  "{a} rangés · {b} archivés · {c} mis à la corbeille · {d} annulés": "{a} filed · {b} archived · {c} trashed · {d} undone",
  "Ouvrir {p}": "Open {p}",
  // Suggestions
  Suggestions: "Suggestions",
  "Ranger {d}": "Organize {d}",
  "fichier en vrac": "loose file",
  "fichiers en vrac": "loose files",
  "Recherche dans {d}.": "Searching in {d}.",
  "Suggestions trouvées toutes seules dans tes dossiers habituels : {d}.": "Suggestions found automatically in your usual folders: {d}.",
  "Chercher dans un autre dossier…": "Search another folder…",
  "Revenir aux suggestions": "Back to suggestions",
  "Recherche des doublons…": "Looking for duplicates…",
  "Suggestions : {n} en double": "Suggestions: {n} duplicated",
  "Recherche des documents sensibles…": "Looking for sensitive documents…",
  "Détection 100 % locale : IBAN (clé de contrôle), cartes (Luhn), mots de passe et clés d'API, et les noms qui trahissent un RIB, une pièce d'identité, des impôts ou une fiche de paie. Rien ne quitte la machine.":
    "100 % local detection: IBAN (check digits), cards (Luhn), passwords and API keys, and names that give away bank details, an ID, taxes or a payslip. Nothing leaves the machine.",
  "Suggestions : {n} à mettre à l'abri": "Suggestions: {n} to put somewhere safe",
  document: "document",
  documents: "documents",
  "Ranger dans « {d} »": "File in “{d}”",
  "Recherche des dossiers oubliés…": "Looking for forgotten folders…",
  "Suggestions : {n} à archiver": "Suggestions: {n} to archive",
  dossier: "folder",
  dossiers: "folders",
  "Les fichiers en double dans tes dossiers, trouvés tout seuls : on garde le plus ancien, les copies vont à la corbeille.":
    "Duplicate files in your folders, found automatically: the oldest is kept, the copies go to the Trash.",
  "Les dossiers que tu n'as pas ouverts depuis longtemps, trouvés tout seuls : garder, archiver en .zip ou mettre à la corbeille.":
    "Folders you have not opened for a long time, found automatically: keep, archive as .zip or move to the Trash.",
  "RIB, pièces d'identité, impôts, fiches de paie, mots de passe qui traînent, trouvés tout seuls et mis à l'abri d'un clic.":
    "Bank details, IDs, taxes, payslips, passwords lying around, found automatically and put away in one click.",
  "Par mots et par sens, dans les noms des fichiers de tes dossiers habituels ou d'un dossier choisi.":
    "By words and meaning, in the file names of your usual folders or of a chosen folder.",
  "Bureau, Documents, Téléchargements…": "Desktop, Documents, Downloads…",
  "Surveiller les Téléchargements": "Watch Downloads",
  "Annulé : {n} à leur place.": "Undone: {n} in their place.",
  "Annulé : {n} à sa place.": "Undone: {n} in its place.",
  Annuler: "Undo",
  "Tout revient à sa place, la corbeille comprise.": "Everything goes back, the Trash included.",
  Confirmation: "Confirmation",
  "Mettre {n} élément(s) à la corbeille ? Tout reste restaurable avec « Annuler ».": "Move {n} item(s) to the Trash? Everything stays restorable with “Undo”.",
  "Mettre {n} élément(s) à la corbeille et en archiver {a} ? Tout reste restaurable avec « Annuler ».":
    "Move {n} item(s) to the Trash and archive {a}? Everything stays restorable with “Undo”.",
  "Oui, à la corbeille": "Yes, to the Trash",
  Non: "No",
  "Mettre à la corbeille": "Move to Trash",
  "Dossier à mettre à la corbeille": "Folder to move to the Trash",
  "Dossier à ranger": "Folder to organize",
  "Mettre « {p} » à la corbeille ? Tout reste restaurable avec « Annuler ».": "Move “{p}” to the Trash? Everything stays restorable with “Undo”.",
  "Mettre un dossier de mon choix à la corbeille…": "Move a folder of my choice to the Trash…",
  "Choisir pour tous": "Choose for all",
  "Tout :": "All:",
  // Confidentialité
  Confidentialité: "Privacy",
  "Ce que l'application garde sur cet ordinateur, et comment tout effacer.": "What the app keeps on this computer, and how to erase it all.",
  "Ce qui sort de ton ordinateur": "What leaves your computer",
  "Rien n'est envoyé à l'auteur de l'application, ni à aucun serveur : il n'y en a pas.": "Nothing is sent to the app's author or to any server: there is none.",
  "Seule exception : si tu branches Claude avec ta clé et coches l'accord, ta question et des chemins de fichiers partent chez Anthropic (États-Unis). Jamais le contenu d'un fichier, et un document sensible n'est même pas nommé.":
    "Only exception: if you connect Claude with your key and tick the consent box, your question and file paths go to Anthropic (United States). Never a file's content, and a sensitive document is not even named.",
  "Tes droits (RGPD)": "Your rights (GDPR)",
  "Responsable du traitement :": "Data controller:",
  "personne d'autre que toi. L'auteur d'Organizer ne reçoit aucune donnée : pas de compte, pas de serveur, pas de statistiques, pas de cookies, pas de publicité.":
    "nobody but you. Organizer's author receives no data: no account, no server, no analytics, no cookies, no ads.",
  "Finalité et minimisation :": "Purpose and minimisation:",
  "l'app ne garde que ce qu'il faut pour annuler un rangement, dire où sont tes fichiers et retenir tes règles. Jamais le contenu de tes fichiers.":
    "the app keeps only what it needs to undo organizing, tell where your files are and remember your rules. Never your files' content.",
  "Durée de conservation :": "Retention:",
  "tant que tu ne l'effaces pas ; tout part avec le bouton ci-dessous, ou en supprimant l'application et son dossier.":
    "until you erase it; everything goes with the button below, or by deleting the app and its folder.",
  "Accès (art. 15) :": "Access (art. 15):",
  "la liste ci-dessus montre tout ce qui est gardé.": "the list above shows everything that is kept.",
  "Portabilité (art. 20) :": "Portability (art. 20):",
  "« Exporter mes données » crée un fichier JSON lisible avec tout cela (sauf la clé, jamais exportée).":
    "\"Export my data\" creates a readable JSON file with all of it (except the key, never exported).",
  "Effacement (art. 17) :": "Erasure (art. 17):",
  "« Effacer mes données » efface tout, tout de suite.": "\"Erase my data\" erases everything, right away.",
  "Consentement (art. 7) :": "Consent (art. 7):",
  "l'envoi à Claude n'a lieu qu'avec ton accord explicite, que tu retires ici en un clic. Anthropic traite alors ces données selon ses propres conditions, comme destinataire choisi par toi (transfert hors UE).":
    "sending to Claude only happens with your explicit consent, which you withdraw here in one click. Anthropic then processes this data under its own terms, as a recipient you chose (transfer outside the EU).",
  "Exporter mes données": "Export my data",
  "Retirer mon accord d'envoi à Claude": "Withdraw my consent to send to Claude",
  "Où enregistrer l'export de tes données": "Where to save the export of your data",
  "Export créé :": "Export created:",
  "Accord retiré : plus rien ne part chez Claude. L'IA locale reste disponible.": "Consent withdrawn: nothing goes to Claude anymore. The local AI stays available.",
  "Dossier introuvable.": "Folder not found.",
  "Les questions posées à l'IA et ses réponses ne sont enregistrées nulle part.": "Questions asked to the AI and its answers are stored nowhere.",
  "Ce que l'application garde sur cet ordinateur": "What the app keeps on this computer",
  "Dossier :": "Folder:",
  enregistrée: "saved",
  vide: "empty",
  "Tout est effacé. Tes fichiers rangés n'ont pas bougé.": "Everything is erased. Your organized files did not move.",
  "Tes fichiers rangés n'ont pas bougé.": "Your organized files did not move.",
  "Effacer l'historique, les rapports, les règles, les réglages de l'IA et la clé ? Les rangements passés ne pourront plus être annulés. Tes fichiers ne bougent pas.":
    "Erase the history, reports, rules, AI settings and key? Past organizing can no longer be undone. Your files do not move.",
  "Oui, tout effacer": "Yes, erase everything",
  "Effacer mes données": "Erase my data",
  // Sélection en un clic (Doublons, Dossiers vides)
  Sélection: "Selection",
  "{n} sélectionné(s) sur {total}": "{n} selected out of {total}",
  "Tout sélectionner": "Select all",
  "Tout désélectionner": "Deselect all",
  sauvegarde: "backup",
  // Espace disque
  "Quels dossiers prennent de la place : mesuré tout seul dans ton dossier personnel ; clique un dossier pour voir ce qu'il contient, ou choisis-en un autre.":
    "Which folders take up space: measured automatically in your home folder; click a folder to see what it contains, or choose another one.",
  "Dossier mesuré": "Measured folder",
  "Dossier personnel": "Home folder",
  "↑ Dossier parent": "↑ Parent folder",
  "Choisir un dossier…": "Choose a folder…",
  "Mesure de {p}… (un gros dossier peut prendre quelques secondes)": "Measuring {p}… (a big folder can take a few seconds)",
  "dans {p}": "in {p}",
  "mesure arrêtée au bout de 40 s : tailles minimales": "measurement stopped after 40 s: minimum sizes",
  "Carte de l'espace occupé": "Map of the space used",
  "{l} - cliquer pour voir ce qu'il contient": "{l} - click to see what it contains",
  "{l} - cliquer pour le montrer dans le Finder": "{l} - click to show it in the Finder",
  "autre élément": "other item",
  "autres éléments": "other items",
  "Vieux téléchargements": "Old downloads",
  "Ce qui traîne dans tes téléchargements sans avoir servi depuis longtemps : installeurs déjà passés, archives déjà ouvertes, téléchargements jamais terminés.":
    "What lies around in your downloads without having been used for a long time: installers already run, archives already opened, downloads never finished.",
  "Téléchargements inachevés": "Unfinished downloads",
  "jamais terminés (.crdownload, .part…)": "never finished (.crdownload, .part…)",
  Installeurs: "Installers",
  "images disque et paquets (.dmg, .pkg…), en général déjà installés": "disk images and packages (.dmg, .pkg…), usually already installed",
  Archives: "Archives",
  "fichiers compressés (.zip, .rar…), en général déjà ouverts": "compressed files (.zip, .rar…), usually already opened",
  Dossiers: "Folders",
  "souvent une archive déjà décompressée : à vérifier avant de jeter": "often an archive already extracted: check before throwing away",
  "Autres fichiers": "Other files",
  "documents, images, vidéos… : à choisir toi-même": "documents, images, videos…: your choice",
  "Dans {d}.": "In {d}.",
  "Recherche des vieux téléchargements…": "Looking for old downloads…",
  "Rien de vieux dans les téléchargements.": "Nothing old in the downloads.",
  "Suggestions : {n} · {s} récupérables": "Suggestions: {n} · {s} recoverable",
  "élément choisi": "item chosen",
  "éléments choisis": "items chosen",
  "Corbeille seulement, jamais de suppression définitive : tout revient avec « Annuler ». Les politiques s'appliquent : rien de récent, aucune photo, aucun papier administratif.":
    "Trash only, never a permanent deletion: everything comes back with “Undo”. Policies apply: nothing recent, no photos, no administrative papers.",
  "Le seuil doit être compris entre 1 mois et 10 ans.": "The threshold must be between 1 month and 10 years.",
  "Aucun dossier Téléchargements trouvé.": "No Downloads folder found.",
  "Versions d'un même fichier": "Versions of the same file",
  "Versions d'un même fichier : {n}": "Versions of the same file: {n}",
  "Même nom à une marque de copie près (« (1) », « copie »), mais contenu différent : on garde la plus récente. Rien n'est coché d'office : coche les anciennes versions dont tu n'as plus besoin.":
    "Same name up to a copy mark (“(1)”, “copy”), but different content: the newest is kept. Nothing is ticked for you: tick the old versions you no longer need.",
  "(la plus récente, {d})": "(the newest, {d})",
  "ancienne :": "old:",
  "Mettre les anciennes versions à la corbeille": "Move the old versions to the Trash",
  "Fermer le panneau": "Close the panel",
  "Demander à l'IA (⌘K)": "Ask the AI (⌘K)",
  "Demande-moi où est un fichier, quel fichier contient une phrase, ou où sont tes applications.":
    "Ask me where a file is, which file contains a sentence, or where your applications are.",
  "Cherche dans {d}, puis dans l'historique.": "Searches {d}, then the history.",
  "Cherche dans tes dossiers habituels et dans l'historique.": "Searches your usual folders and the history.",
  "Effacer la conversation": "Clear the conversation",
  "Reprendre mon travail": "Resume my work",
  "Ce sur quoi tu as travaillé ces derniers jours, séance par séance. Un clic rouvre tous les documents d'une séance.":
    "What you worked on in the last days, session by session. One click reopens every document of a session.",
  "Sur les": "Over the",
  "dernier jour": "last day",
  "derniers jours": "last days",
  "D'après les dates de modification des fichiers de tes dossiers habituels. Rien n'est déplacé ici.":
    "Based on the modification dates of the files in your usual folders. Nothing is moved here.",
  "Recherche de tes séances de travail…": "Looking for your work sessions…",
  "Aucun fichier modifié sur cette période.": "No file modified over this period.",
  "Aujourd'hui": "Today",
  Hier: "Yesterday",
  "Ouvrir {n} fichiers ?": "Open {n} files?",
  "Oui, tout rouvrir": "Yes, reopen everything",
  "Tout rouvrir ({n})": "Reopen all ({n})",
  "autre fichier": "other file",
  "autres fichiers": "other files",
  "Séance rouverte : chaque document s'ouvre dans son application.": "Session reopened: each document opens in its application.",
  "La période doit être comprise entre 1 et 90 jours.": "The period must be between 1 and 90 days.",
  "Constituer un dossier": "Put together a file",
  "Les pièces d'une démarche (dossier de location…) retrouvées sur ton Mac, puis copiées dans un dossier prêt à envoyer. Tes fichiers ne bougent pas.":
    "The documents for a formality (rental application…) found on your Mac, then copied into a folder ready to send. Your files do not move.",
  Démarche: "Formality",
  "Dossier de location": "Rental application",
  "Dossier sur mesure": "Custom file",
  "Pièces qu'un bailleur peut demander (décret n° 2015-1437 du 5 novembre 2015).":
    "Documents a French landlord may ask for (decree no. 2015-1437 of 5 November 2015).",
  "Les pièces les plus souvent demandées ; décoche celles qu'on ne te demande pas.":
    "The documents most often asked for; untick those you are not asked for.",
  "Recherche des pièces sur ton Mac…": "Looking for the documents on your Mac…",
  "Dossier créé": "File created",
  "Dossier créé :": "File created:",
  "{r} sur {n} complètes": "{r} of {n} complete",
  "{n} à compléter": "{n} to complete",
  pièce: "document",
  pièces: "documents",
  introuvable: "not found",
  introuvables: "not found",
  "non jointe": "not attached",
  "{n} sur {w}": "{n} of {w}",
  complète: "complete",
  "Introuvable sur ce Mac : scanne-le ou télécharge-le, puis « Chercher à nouveau ».":
    "Not found on this Mac: scan or download it, then “Search again”.",
  "Joindre {p}": "Attach {p}",
  "autre document": "other document",
  "autres documents": "other documents",
  "Créer le dossier sur le Bureau ({n})": "Create the folder on the Desktop ({n})",
  "Des copies, numérotées et nommées d'après la pièce : tes fichiers ne bougent pas. Tout reste sur ton Mac ; « Annuler » retire les copies.":
    "Copies, numbered and named after the document: your files do not move. Everything stays on your Mac; “Undo” removes the copies.",
  "Pièce d'identité": "ID document",
  "carte d'identité, passeport, permis de conduire ou titre de séjour": "ID card, passport, driving licence or residence permit",
  "Justificatif de domicile": "Proof of address",
  "3 dernières quittances de loyer, attestation d'hébergement ou dernier avis de taxe foncière":
    "last 3 rent receipts, accommodation certificate or last property tax notice",
  "quittance de loyer ou facture récente d'électricité, de gaz, d'eau ou d'internet": "rent receipt or recent electricity, gas, water or internet bill",
  "Situation professionnelle": "Work or studies",
  "contrat de travail, attestation de l'employeur, certificat de scolarité ou carte d'étudiant":
    "employment contract, employer certificate, school certificate or student card",
  "Bulletins de salaire": "Payslips",
  "les 3 derniers": "the last 3",
  "Avis d'imposition": "Tax notice",
  "le dernier": "the last one",
  RIB: "Bank details (RIB)",
  "relevé d'identité bancaire": "bank account details",
  "Sécurité sociale": "Social security",
  "attestation de droits ou carte Vitale": "rights certificate or Vitale card",
  "Aucun document choisi.": "No document chosen.",
  "Démarche inconnue.": "Unknown formality.",
  "Pose ta question": "Ask your question",
  "Annulé : {d}.": "Undone: {d}.",
  "fichier créé mis à la corbeille": "created file moved to the Trash",
  "fichiers créés mis à la corbeille": "created files moved to the Trash",
  "rien à remettre": "nothing to put back",
  "Le PDF téléchargé sur le site de la CAF": "The PDF downloaded from irs.gov",
  "Chercher par": "Search by",
  "Par nom": "By name",
  "Par site d'origine": "By source website",
  "caf, impots.gouv.fr, ameli…": "irs.gov, bank, university…",
  "Site d'origine": "Source website",
  "macOS note l'adresse d'où vient chaque fichier téléchargé avec un navigateur. Organizer la lit dans l'index Spotlight, pour tout le Mac ; rien ne part sur le réseau.":
    "macOS records the address each file downloaded with a browser came from. Organizer reads it in the Spotlight index, for the whole Mac; nothing goes over the network.",
  "Tape le nom ou l'adresse du site, par exemple « caf » ou « impots.gouv.fr ».": "Type the name or address of the website, for example “irs.gov”.",
  Sauvegarde: "Backup",
  "Ce que tu perdrais": "What you would lose",
  "Ce que tu perdrais demain": "What you would lose tomorrow",
  "Les fichiers qui n'existent que sur ce Mac : ni dans iCloud, ni dans une sauvegarde Time Machine. Et ce qu'il faut vérifier avant de vendre, donner ou faire réparer le Mac.":
    "The files that exist only on this Mac: neither in iCloud nor in a Time Machine backup. And what to check before selling, giving away or repairing the Mac.",
  "Je regarde ce qui est sauvegardé…": "Checking what is backed up…",
  "État des sauvegardes": "Backup status",
  "Pas configuré : en dehors d'iCloud, rien n'est sauvegardé. Branche un disque, puis Réglages Système › Général › Time Machine.":
    "Not set up: outside iCloud, nothing is backed up. Plug in a drive, then System Settings › General › Time Machine.",
  "Configuré sur « {d} », mais aucune sauvegarde terminée connue.": "Set up on “{d}”, but no finished backup is known.",
  "Dernière sauvegarde le {d} (il y a {n}) sur « {s} ».": "Last backup on {d} ({n} ago) on “{s}”.",
  "Synchronisés avec iCloud : {d}.": "Synced with iCloud: {d}.",
  "Aucun dossier habituel n'est synchronisé avec iCloud.": "No usual folder is synced with iCloud.",
  "Tout ce qui compte dans tes dossiers habituels est sauvegardé ou dans iCloud.": "Everything that matters in your usual folders is backed up or in iCloud.",
  "Si ton Mac tombait en panne aujourd'hui, tu perdrais {n} ({s}).": "If your Mac broke down today, you would lose {n} ({s}).",
  "Fichiers modifiés depuis la dernière sauvegarde, hors iCloud. Les installeurs et téléchargements inachevés ne comptent pas.":
    "Files modified since the last backup, outside iCloud. Installers and unfinished downloads do not count.",
  "Fichiers hors iCloud, sans aucune sauvegarde. Les installeurs et téléchargements inachevés ne comptent pas.":
    "Files outside iCloud, with no backup at all. Installers and unfinished downloads do not count.",
  "Les plus récents": "Most recent",
  "Voir les {n} plus récents": "See the {n} most recent",
  "Avant de vendre, donner ou faire réparer ce Mac": "Before selling, giving away or repairing this Mac",
  "Sauvegarder.": "Back up.",
  "C'est fait : rien n'existe que sur ce Mac.": "Done: nothing exists only on this Mac.",
  "{n} n'existent que sur ce Mac : lance une sauvegarde Time Machine ou copie-les ailleurs.": "{n} exist only on this Mac: run a Time Machine backup or copy them elsewhere.",
  "Repérer les documents sensibles.": "Find the sensitive documents.",
  "RIB, pièces d'identité, fiches de paie et mots de passe qui traînent.": "Bank details, IDs, payslips and passwords lying around.",
  "Les voir": "See them",
  "Effacer le Mac.": "Erase the Mac.",
  "Réglages Système › Général › Transférer ou réinitialiser › Effacer contenu et réglages : macOS efface tout et déconnecte ton compte Apple. À ne faire qu'une fois la sauvegarde vérifiée.":
    "System Settings › General › Transfer or Reset › Erase All Content and Settings: macOS erases everything and signs out of your Apple Account. Only once the backup is checked.",
  "Je regarde…": "Checking…",
  "Vérifier à nouveau": "Check again",
  jour: "day",
  jours: "days",
  "iCloud sur ce Mac": "iCloud on this Mac",
  "Ce qui n'est que dans iCloud et ne s'ouvre pas sans réseau. Coche ce dont tu auras besoin, Organizer le télécharge sur ce Mac.":
    "What is only in iCloud and does not open without a network. Tick what you will need, Organizer downloads it to this Mac.",
  "Je regarde ce qui n'est que dans iCloud…": "Checking what is only in iCloud…",
  "Téléchargement demandé pour {n}": "Download requested for {n}",
  "Il continue en tâche de fond, comme depuis le Finder. Pour libérer la place ensuite : clic droit dans le Finder › Supprimer le téléchargement.":
    "It continues in the background, as from the Finder. To free the space later: right-click in the Finder › Remove Download.",
  "iCloud Drive n'est pas activé sur ce Mac.": "iCloud Drive is not turned on on this Mac.",
  "Tout est sur ce Mac : rien ne reste seulement dans iCloud ({d}).": "Everything is on this Mac: nothing is left only in iCloud ({d}).",
  "{n} ({s}) ne sont que dans iCloud : sans réseau, ils ne s'ouvrent pas.": "{n} ({s}) are only in iCloud: without a network, they do not open.",
  "Avant un trajet sans réseau, coche ce dont tu auras besoin. Dans {d}.": "Before a trip without network, tick what you will need. In {d}.",
  "Télécharger {p}": "Download {p}",
  "Télécharger sur ce Mac ({n} · {s})": "Download to this Mac ({n} · {s})",
  "Ce dossier est vide.": "This folder is empty.",
  "Voir ce qui prend de la place dans {p}": "See what takes up space in {p}",
  caché: "hidden",
  "non mesuré": "not measured",
  protégé: "protected",
  "Données des applications ou photothèque : macOS les protège, Organizer n'y entre pas.":
    "App data or photo library: macOS protects them, Organizer does not go inside.",
  Finder: "Finder",
  "Détail par type et plus gros fichiers": "Breakdown by type and largest files",
  "Lecture seule : rien n'est déplacé ni supprimé ici.": "Read-only: nothing is moved or deleted here.",
  // Apparence
  Apparence: "Appearance",
  "Thème, couleur principale, police et taille du texte de l'application.": "Theme, main color, font and text size of the app.",
  Thème: "Theme",
  "Comme le Mac": "Like the Mac",
  "suit le réglage clair / sombre du système": "follows the system light / dark setting",
  Clair: "Light",
  "fond clair, texte foncé": "light background, dark text",
  Sombre: "Dark",
  "fond foncé, reposant le soir": "dark background, easy on the eyes at night",
  "Couleur principale": "Main color",
  "Boutons, liens, menu actif et coin « Mon Mac ».": "Buttons, links, active menu item and the “My Mac” corner.",
  "Cobalt (d'origine)": "Cobalt (original)",
  Émeraude: "Emerald",
  Violet: "Violet",
  Ambre: "Amber",
  Rose: "Pink",
  Graphite: "Graphite",
  "Police du texte": "Text font",
  "D'origine (Inter, Space Grotesk)": "Original (Inter, Space Grotesk)",
  "Système (San Francisco)": "System (San Francisco)",
  Arrondie: "Rounded",
  Avenir: "Avenir",
  "À empattements (New York, Georgia)": "Serif (New York, Georgia)",
  "Très lisible (Verdana)": "Very legible (Verdana)",
  "Machine à écrire (monospace)": "Typewriter (monospace)",
  "Ranger, retrouver, faire le ménage - 0123456789": "Organize, find, clean up - 0123456789",
  "Taille du texte": "Text size",
  Petit: "Small",
  Normal: "Normal",
  Grand: "Large",
  "Très grand": "Extra large",
  "Revenir aux réglages d'origine": "Back to the original settings",
  "Chaque choix s'applique tout de suite et reste retenu sur cet ordinateur.": "Each choice applies immediately and is remembered on this computer.",
};

/** Messages exacts du cœur. */
const EN_BACKEND: Record<string, string> = {
  "chemins, tailles et dates des fichiers rangés, archivés ou mis à la corbeille (pour annuler et pour « Où sont mes fichiers ») ; jamais leur contenu":
    "paths, sizes and dates of files organized, archived or trashed (to undo and for “Where are my files”); never their content",
  "ce qui a été laissé en place lors des rangements, et pourquoi": "what was left in place when organizing, and why",
  "tes règles et les corrections que tu as faites": "your rules and the corrections you made",
  "le modèle Claude choisi et ton accord d'envoi": "the chosen Claude model and your consent",
  "ta clé d'API, si tu l'as enregistrée": "your API key, if you saved it",
  "Trousseau macOS": "macOS Keychain",
  "Gestionnaire d'identification Windows": "Windows Credential Manager",
  "fichier privé": "private file",
  "dossier principal de ton compte : jamais à la corbeille": "main folder of your account: never to the Trash",
  "Aucun dossier habituel (Bureau, Documents, Téléchargements…) trouvé.": "No usual folder (Desktop, Documents, Downloads…) found.",
  "Choisis d'abord un dossier.": "Choose a folder first.",
  "Indique un chemin complet, par exemple /Users/toi/Téléchargements.": "Enter a full path, for example /Users/you/Downloads.",
  "Aucun fichier sélectionné.": "No file selected.",
  "Aucun élément sélectionné.": "No item selected.",
  "Cet aperçu n'est plus valable : relance l'analyse.": "This preview is no longer valid: run the analysis again.",
  "Aucun rangement à annuler.": "Nothing to undo.",
  "Ce fichier n'existe plus à cet endroit.": "This file is no longer at this location.",
  "Tape ce que tu cherches.": "Type what you are looking for.",
  "Pose ta question, par exemple : où est ma facture EDF ?": "Ask your question, for example: where is my EDF invoice?",
  "Pilotable : le Mac demandera ton mot de passe administrateur.": "Controllable: the Mac will ask for your administrator password.",
  "Ce Mac n'a pas de ventilateur.": "This Mac has no fan.",
  "Ventilateurs visibles mais pas pilotables sur ce modèle.": "Fans visible but not controllable on this model.",
  "Mode manuel actif : retour automatique à la fermeture, si l'app se fige, ou au-delà de 95 °C.":
    "Manual mode on: back to automatic when the app quits, if it freezes, or above 95 °C.",
  "Automatique : le Mac décide. Le mode manuel reste disponible sans redemander le mot de passe tant qu'Organizer est ouvert.":
    "Automatic: the Mac decides. Manual mode stays available without asking the password again while Organizer is open.",
  "Mot de passe annulé : le ventilateur reste en automatique.": "Password cancelled: the fan stays automatic.",
  "dernière ouverture": "last opened",
  "date de modification (dernière ouverture indisponible)": "modification date (last opened unavailable)",
  "IBAN valide (clé de contrôle vérifiée)": "valid IBAN (check digits verified)",
  "numéro de carte valide (Luhn)": "valid card number (Luhn)",
  "mot de passe ou clé d'API": "password or API key",
  "mis à la corbeille": "moved to the Trash",
  "dans le dossier choisi": "in the chosen folder",
  "trouvé par Spotlight": "found by Spotlight",
  "application, dans le dossier choisi (jamais déplacée)": "application, in the chosen folder (never moved)",
  rangé: "filed",
  "remis en place": "back in place",
  corbeille: "trash",
  archivé: "archived",
  "laissé en place": "left in place",
  règle: "rule",
  "ta règle": "your rule",
  ressemblance: "similarity",
};

/** Phrases à trous du cœur (assistant, historique, rapports). */
const EN_PATTERNS: [RegExp, string][] = [
  [/^(\d+) fichiers? contien(?:t|nent) « (.+) » :$/, "$1 file(s) contain “$2”:"],
  [
    /^Je n'ai trouvé « (.+) » dans aucun fichier lisible\. Je lis les textes, CSV, JSON, Word, Excel, PowerPoint et OpenDocument ; les PDF et les images passent par Spotlight sur macOS\./,
    "I found “$1” in no readable file. I read text, CSV, JSON, Word, Excel, PowerPoint and OpenDocument files; PDFs and images go through Spotlight on macOS.",
  ],
  [
    /^(\d+) applications? trouvées? : Organizer ne déplace jamais une application, elle reste là où elle était\. Les applications installées sont dans \/Applications\./,
    "$1 application(s) found: Organizer never moves an application, it stays where it was. Installed applications are in /Applications.",
  ],
  [
    /^Aucune application \(\.app\) dans le dossier choisi ni dans tes rangements\. Les applications installées sont dans \/Applications\./,
    "No application (.app) in the chosen folder or in your organizing history. Installed applications are in /Applications.",
  ],
  [/^« (.+) » est ici : (.+) \((.+)\)\.$/, "“$1” is here: $2 ($3)."],
  [/^Le plus probable : (.+?)\.( (\d+) autres? pistes? aussi :)?$/, "Most likely: $1.$2"],
  [/ (\d+) autres? pistes? aussi :/, " $1 other lead(s) too:"],
  [
    /^Je n'ai rien trouvé pour « (.+) », ni dans le dossier choisi, ni dans l'historique des rangements\./,
    "I found nothing for “$1”, neither in the chosen folder nor in the organizing history.",
  ],
  [/ Choisis un dossier en haut de la fenêtre pour que je cherche aussi dedans\./, " Choose a folder at the top so I can search it too."],
  [/^rangé le (\S+) - il était dans (.+)$/, "filed on $1 - it was in $2"],
  [/^remis à sa place d'origine le (\S+) \(annulation\)/, "put back in its original place on $1 (undo)"],
  [/^mis à la corbeille le (\S+) - restaurable depuis la corbeille tant qu'elle n'est pas vidée/, "moved to the Trash on $1 - restorable from the Trash until it is emptied"],
  [/^dossier archivé le (\S+) dans (.+)$/, "folder archived on $1 in $2"],
  [/^laissé en place le (\S+) : /, "left in place on $1: "],
  [/^application laissée en place lors du rangement du (\S+)$/, "application left in place during the run of $1"],
  [/^contient : « (.+) »$/, "contains: “$1”"],
  [/^contient « (.+) » d'après Spotlight$/, "contains “$1” according to Spotlight"],
  [/^rangé dans (.+)$/, "filed in $1"],
  [/^archivé dans (.+) \((\d+) fichiers vérifiés\)$/, "archived in $1 ($2 files verified)"],
  [/^pertinence (\d+)$/, "relevance $1"],
  [/^clé Claude \((.+)\)$/, "Claude key ($1)"],
  [/^(.+), d'après le nom du fichier$/, "$1, judging by the file name"],
  [/^Dossier introuvable : /, "Folder not found: "],
  [
    /^(.+) pilote déjà le ventilateur : quitte-le (?:avant de passer en manuel ici|d'abord), sinon les deux se disputeraient la consigne\./,
    "$1 is already controlling the fan: quit it first, otherwise both would fight over the target speed.",
  ],
  [/^lot important \((\d+) éléments, (\d+) Mo\) : seconde confirmation requise$/, "large batch ($1 items, $2 MB): second confirmation required"],
  [/^modifié il y a moins de (\d+) jours, jamais à la corbeille : /, "modified less than $1 days ago, never to the Trash: "],
  [/^modifié il y a moins de (\d+) jours, jamais à la corbeille$/, "modified less than $1 days ago, never to the Trash"],
  [/^introuvable : déplacé, renommé ou supprimé entre-temps$/, "not found: moved, renamed or deleted in the meantime"],
  [/^copié dans (.+)$/, "copied to $1"],
  [/^téléchargé depuis (.+)$/, "downloaded from $1"],
  [/^(\d+) fichiers? téléchargés? depuis « (.+) », du plus récent au plus ancien :$/, "$1 file(s) downloaded from “$2”, newest first:"],
  [/^Aucun fichier téléchargé depuis « (.+) » d'après Spotlight\..*$/, "No file downloaded from “$1” according to Spotlight. The system records the source website of files downloaded with a browser; a file copied or received otherwise has none."],
  [
    /^Tout est effacé sauf la clé Claude, que le trousseau n'a pas laissé retirer \((.+)\)\. Plus rien ne part chez Claude \(accord retiré\)\. Pour retirer la clé : Trousseaux d'accès, élément « fr\.kishanpatel\.organizer »\.$/,
    "Everything is erased except the Claude key, which the keychain did not let us remove ($1). Nothing goes to Claude any more (consent withdrawn). To remove the key: Keychain Access, item “fr.kishanpatel.organizer”.",
  ],
];

/** Fragments récurrents (raisons des politiques, zones interdites…). */
const EN_FRAGMENTS: [string, string][] = [
  ["Trousseau macOS", "macOS Keychain"],
  ["Gestionnaire d'identification Windows", "Windows Credential Manager"],
  ["fichier privé", "private file"],
  [" - n'y est plus : il a été déplacé depuis, en dehors d'Organizer", " - no longer there: it was moved since, outside Organizer"],
  ["application : Organizer ne déplace jamais une application, elle reste ici", "application: Organizer never moves an application, it stays here"],
  ["décoché par toi : reste à sa place", "unticked by you: stays in place"],
  ["paquet macOS (application, document ou image disque)", "macOS package (application, document or disk image)"],
  ["configuration ou données d'applications", "application configuration or data"],
  ["bibliothèque Photos ou Musique", "Photos or Music library"],
  ["fichier ou dossier caché", "hidden file or folder"],
  ["dossier des applications", "applications folder"],
  ["dossier système", "system folder"],
  ["dépôt git", "git repository"],
  ["dossier node_modules", "node_modules folder"],
  ["environnement virtuel", "virtual environment"],
  ["exclu par l'utilisateur", "excluded by the user"],
  ["chemin non résolu (relatif ou avec ..)", "unresolved path (relative or with ..)"],
  ["lien symbolique (jamais suivi)", "symbolic link (never followed)"],
  ["pas un fichier ordinaire", "not a regular file"],
  ["destination interdite : ", "forbidden destination: "],
  ["dossier de destination inutilisable : ", "unusable destination folder: "],
  ["hors du dossier organisé : ", "outside the organized folder: "],
  ["photos ou vidéos personnelles", "personal photos or videos"],
  ["papiers administratifs", "administrative papers"],
  ["code source", "source code"],
  ["sauvegarde", "backup"],
  ["pièce d'identité", "ID document"],
  ["fiche de paie", "payslip"],
  ["mots de passe", "passwords"],
  ["impôts", "taxes"],
  ["santé", "health"],
  [", jamais à la corbeille : ", ", never to the Trash: "],
  [", jamais à la corbeille", ", never to the Trash"],
  ["aperçu non validé", "preview not validated"],
  ["déjà à cet endroit", "already there"],
  ["téléchargement demandé", "download requested"],
  ["hors d'iCloud Drive", "outside iCloud Drive"],
  ["déjà sur ce Mac", "already on this Mac"],
  ["un client MCP ne peut pas faire exécuter", "an MCP client cannot execute anything"],
  ["protégé par une de tes politiques : ", "protected by one of your policies: "],
  ["une autre action du même lot touche cet élément : ", "another action in the same batch touches this item: "],
  [" - proposé à la place : archiver", " - suggested instead: archive"],
  ["le fichier a changé depuis l'aperçu", "the file changed since the preview"],
  ["le fichier n'est plus là", "the file is no longer there"],
  ["changé depuis l'aperçu", "changed since the preview"],
  ["corbeille indisponible : ", "trash unavailable: "],
  ["archivage impossible : ", "archiving impossible: "],
  [" ne peut pas être organisé : ", " cannot be organized: "],
  [" n'est pas un dossier", " is not a folder"],
  ["impossible de lire ", "cannot read "],
  ["illisible : ", "unreadable: "],
];
