import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/** Identité du cœur Rust, telle que renvoyée par la commande `app_info`. */
export interface AppInfo {
  core_name: string;
  core_version: string;
}

/** Un élément affiché : chemin relatif et explication. */
export interface Item {
  path: string;
  detail: string;
}

/** Un déplacement proposé par l'aperçu. */
export interface MoveRow {
  index: number;
  stage: string;
  from: string;
  to: string;
  folder: string;
  why: string;
  size: number;
}

/** Aperçu d'un dossier : rien n'a encore bougé. */
export interface Preview {
  id: number;
  root: string;
  moves: MoveRow[];
  blocked: Item[];
  skipped: Item[];
}

/** Bilan d'un rangement ou d'une annulation, constaté sur le disque. */
export interface Outcome {
  /** Racine du rangement (chemin complet) ; vide pour une annulation. */
  root: string;
  moved: Item[];
  failed: Item[];
  refused: Item[];
  /** Laissés à leur place, avec la raison (applications, dépôts git, décochés…). */
  left: Item[];
  kept_dirs: string[];
  /** Mis à la corbeille par une annulation : copies et archives que l'action avait créées. */
  removed?: string[];
}

/** État au démarrage : reprise éventuelle d'un rangement interrompu. */
export interface Startup {
  journal_error: string | null;
  recovered: Item[];
  attention: Item[];
}

/** Résultat d'un appel au cœur : les erreurs remontent en valeur, jamais en exception. */
export type Result<T> = { ok: true; value: T } | { ok: false; error: string };

async function call<T>(command: string, args?: Record<string, unknown>): Promise<Result<T>> {
  try {
    return { ok: true, value: await invoke<T>(command, args) };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

/** Demande au cœur son identité. */
export const fetchAppInfo = () => call<AppInfo>("app_info");
/** Reprend un rangement interrompu, s'il y en a un. */
export const startup = () => call<Startup>("startup");
/** Analyse `root` et calcule l'aperçu, sans rien modifier. */
export const preview = (root: string, recursive: boolean) =>
  call<Preview>("preview", { root, recursive });
/** Applique l'aperçu `id`, limité aux lignes `keep`, avec les dossiers corrigés à la main. */
export const apply = (id: number, keep: number[], overrides: [number, string][] = []) =>
  call<Outcome>("apply", { id, keep, overrides });
/** Annule le dernier rangement. */
export const undo = () => call<Outcome>("undo");
/** Crée un dossier de démonstration en désordre et renvoie son chemin. */
export const createDemo = () => call<string>("create_demo");

/** Ouvre le sélecteur de dossier du système ; `null` si l'utilisateur annule. */
/** Choisir des fichiers (plusieurs à la fois). */
export async function pickFiles(title: string): Promise<Result<string[]>> {
  try {
    const chosen = await open({ directory: false, multiple: true, title });
    return { ok: true, value: Array.isArray(chosen) ? chosen : typeof chosen === "string" ? [chosen] : [] };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

export async function pickFolder(title = "Dossier à ranger"): Promise<Result<string | null>> {
  try {
    const chosen = await open({ directory: true, multiple: false, title });
    return { ok: true, value: typeof chosen === "string" ? chosen : null };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

/** Sous-dossier oublié. */
export interface ForgottenRow {
  path: string;
  last_used: string;
  source: string;
  files: number;
  bytes: number;
  protected: boolean;
}

/** Groupe de doublons exacts. */
export interface DuplicateRow {
  keep: string;
  copies: string[];
  size: number;
  /** Copies que les politiques refuseraient de jeter, avec la raison : jamais cochées. */
  refused: Item[];
}

/** Une version d'un fichier, datée et mesurée. */
export interface VersionItem {
  path: string;
  modified: string;
  size: number;
  /** Raison pour laquelle les politiques la garderaient, s'il y en a une. */
  refused: string | null;
}

/** Versions d'un même fichier au contenu différent : la plus récente et les autres. */
export interface VersionRow {
  newest: VersionItem;
  older: VersionItem[];
}

/** Versions d'un même fichier (`root` absent : tous les dossiers habituels). */
export const versions = (root: string | null) => call<Found<VersionRow>>("versions", { root });

/** Espace disque mesuré. */
export interface Disk {
  total: number;
  files: number;
  largest_files: [string, number][];
  largest_folders: [string, number][];
  by_type: [string, number][];
}

/** Action demandée sur un élément d'une analyse. */
export interface ActRequest {
  kind: "trash" | "archive" | "move";
  path: string;
  to?: string;
}

/** Bilan d'actions, après revue des politiques. */
export interface ActResult {
  done: Item[];
  failed: Item[];
  refused: Item[];
  needs_second_confirmation: boolean;
}

/** Suggestions d'une analyse de ménage : où elle a cherché, ce qu'elle a trouvé. */
export interface Found<T> {
  /** Dossier de référence : les chemins des suggestions sont relatifs à lui. */
  root: string;
  /** Dossiers parcourus. */
  scope: string[];
  /** Faux si la recherche a été arrêtée au bout du temps imparti. */
  complete: boolean;
  rows: T[];
}

/** Dossiers dont rien n'a servi depuis `months` mois (`root` absent : dossiers habituels). */
export const forgotten = (root: string | null, months: number) =>
  call<Found<ForgottenRow>>("forgotten", { root, months });

/** Un vieil élément des téléchargements. */
export interface OldDownloadRow {
  path: string;
  kind: "installer" | "archive" | "unfinished" | "folder" | "other";
  bytes: number;
  last_used: string;
  source: string;
  /** Raison pour laquelle les politiques le garderaient, s'il y en a une. */
  refused: string | null;
}

/** Ce qui traîne dans les téléchargements sans avoir servi depuis `months` mois. */
export const oldDownloads = (months: number) => call<Found<OldDownloadRow>>("old_downloads", { months });

/** Un fichier d'une séance de travail. */
export interface SessionFile {
  /** Chemin complet. */
  path: string;
  /** Chemin depuis le dossier personnel. */
  shown: string;
  /** Date de modification, en secondes depuis 1970. */
  modified: number;
}

/** Une séance de travail : des fichiers modifiés à la suite, sans longue pause. */
export interface WorkSession {
  start: number;
  end: number;
  files: SessionFile[];
}

/** Séances de travail des `days` derniers jours. */
export const workSessions = (days: number) => call<Found<WorkSession>>("work_sessions", { days });

/** Un document qui peut servir de pièce (chemin depuis le dossier personnel). */
export interface KitCandidate {
  path: string;
  modified: string;
  size: number;
}

/** Une pièce d'une démarche et les documents trouvés pour elle, du plus récent au plus ancien. */
export interface KitPiece {
  id: string;
  label: string;
  hint: string;
  wanted: number;
  candidates: KitCandidate[];
}

/** Une démarche (dossier de location…) et ses pièces. */
export interface KitFound {
  root: string;
  kits: { id: string; title: string }[];
  id: string;
  title: string;
  source: string;
  pieces: KitPiece[];
}

/** Le dossier constitué et ce qui y a été copié. */
export interface KitBuilt {
  folder: string;
  result: ActResult;
}

/** Les pièces de la démarche `kit`, cherchées sur le Mac. */
export const kitFind = (kit: string) => call<KitFound>("kit_find", { kit });
/** Copie les documents choisis dans un dossier neuf sur le Bureau. */
export const kitBuild = (kit: string, picks: [string, string[]][], watermark: string | null = null) =>
  call<KitBuilt>("kit_build", { kit, picks, watermark });

/** Un fichier qui n'existe que sur ce Mac. */
export interface RiskFile {
  path: string;
  shown: string;
  modified: number;
  size: number;
}

/** Sauvegarde : Time Machine, iCloud, et ce qui serait perdu aujourd'hui. */
export interface BackupStatus {
  destinations: string[];
  last_backup: number | null;
  in_icloud: string[];
  count: number;
  bytes: number;
  folders: { name: string; count: number; bytes: number }[];
  recent: RiskFile[];
  complete: boolean;
}

/** Ce que tu perdrais si ton Mac tombait en panne aujourd'hui. */
export const backupStatus = () => call<BackupStatus>("backup_status");

/** Fichiers restés dans iCloud (sans données sur ce Mac). */
export interface CloudStatus {
  places: string[];
  files: { path: string; shown: string; size: number }[];
  bytes: number;
  complete: boolean;
}

/** Téléchargements demandés à iCloud, et refus. */
export interface DownloadResult {
  started: Item[];
  failed: Item[];
}

/** Ce qui n'est que dans iCloud. */
export const icloudStatus = () => call<CloudStatus>("icloud_status");
/** Demande à iCloud de télécharger ces fichiers sur ce Mac. */
export const icloudDownload = (paths: string[]) => call<DownloadResult>("icloud_download", { paths });

/** Un disque externe branché. */
export interface PluggedDisk {
  mount: string;
  name: string;
  uuid: string;
  protocol: string;
  total: number | null;
  /** Date du catalogue de ce disque, s'il en a un. */
  catalogued: number | null;
}

/** Un disque catalogué, branché ou non. */
export interface DiskCatalog {
  uuid: string;
  name: string;
  at_unix: number;
  count: number;
  bytes: number;
  complete: boolean;
  plugged: boolean;
}

export interface DisksStatus {
  plugged: PluggedDisk[];
  catalogs: DiskCatalog[];
}

/** Un fichier trouvé dans le catalogue d'un disque. */
export interface DiskHit {
  disk: string;
  uuid: string;
  path: string;
  size: number;
  modified: number;
  /** Chemin complet si le disque est branché. */
  full: string | null;
}

/** Disques externes branchés et disques catalogués. */
export const disksStatus = () => call<DisksStatus>("disks_status");
/** Note les noms, tailles et dates des fichiers du disque branché `uuid`. */
export const diskCatalog = (uuid: string) => call<DisksStatus>("disk_catalog", { uuid });
/** Oublie le catalogue du disque `uuid` (le disque n'est pas touché). */
export const diskForget = (uuid: string) => call<DisksStatus>("disk_forget", { uuid });
/** Cherche dans les catalogues de tous les disques, branchés ou non. */
export const diskSearch = (query: string) => call<DiskHit[]>("disk_search", { query });

/** Une pièce d'identité trouvée et sa date d'expiration. */
export interface Paper {
  path: string;
  shown: string;
  kind: string | null;
  /** « 2031-03-12 » */
  expires: string | null;
  /** D'où vient la date : bande MRZ, mention, date la plus tardive, saisie. */
  found: "mrz" | "label" | "latest" | "typed" | null;
  /** Le document a été lu (sinon : à la prochaine recherche). */
  read: boolean;
}

export interface Papers {
  at_unix: number | null;
  complete: boolean;
  papers: Paper[];
}

/** Papiers trouvés lors de la dernière recherche. */
export const papersStatus = () => call<Papers>("papers_status");
/** Cherche les pièces d'identité et lit leur date d'expiration sur ce Mac. */
export const papersScan = () => call<Papers>("papers_scan");
/** Date d'expiration tapée à la main (`null` : l'effacer). */
export const paperSetDate = (path: string, date: string | null) => call<Papers>("paper_set_date", { path, date });
/** Ouvre dans Calendrier un rappel quatre mois avant l'expiration. */
export const paperReminder = (path: string) => call<null>("paper_reminder", { path });

/** Ce qu'un fichier dit de son auteur sans qu'on le voie. */
export interface Trace {
  path: string;
  shown: string;
  found: string[];
  /** Pourquoi il ne peut pas être nettoyé. */
  error: string | null;
}

export interface Cleaned {
  folder: string;
  result: ActResult;
}

/** Ce que ces fichiers disent de leur auteur. Lecture seule. */
export const tracesInspect = (paths: string[]) => call<Trace[]>("traces_inspect", { paths });
/** Copies sans traces de ces fichiers, dans un dossier neuf sur le Bureau. */
export const tracesClean = (paths: string[]) => call<Cleaned>("traces_clean", { paths });

/** Un emplacement connu des « Données système », mesuré si macOS le permet. */
export interface SystemPlace {
  id: string;
  label: string;
  path: string;
  bytes: number | null;
  files: number | null;
  complete: boolean;
  advice: string;
}

/** Ce que macOS range dans « Données système », mesuré dans le dossier personnel. */
export const systemData = () => call<{ places: SystemPlace[]; snapshots: number | null }>("system_data");

/** Dossier vide (chemin relatif au dossier choisi). */
export interface EmptyRow {
  path: string;
  modified: string;
}

/** Résultat de la recherche des dossiers vides dans tout le dossier personnel. */
export interface EmptyScan {
  root: string;
  folders: EmptyRow[];
  complete: boolean;
}

/** Tous les dossiers vides du dossier personnel, trouvés par l'application. */
export const emptyFolders = () => call<EmptyScan>("empty_folders");
/** Doublons exacts (`root` absent : tous les dossiers habituels ensemble). */
export const duplicates = (root: string | null) => call<Found<DuplicateRow>>("duplicates", { root });
/** Documents sensibles qui traînent (`root` absent : dossiers habituels). */
export const sensitive = (root: string | null) => call<Found<Item>>("sensitive", { root });

/** Dossier habituel avec des fichiers en vrac à ranger. */
export interface TidyRow {
  path: string;
  name: string;
  files: number;
}

/** Dossiers habituels à ranger, du plus encombré au moins. */
export const tidySuggestions = () => call<TidyRow[]>("tidy_suggestions");
/** Ce qui occupe la place. */
export const disk = (root: string) => call<Disk>("disk", { root });
/** Recherche par mots (`root` absent : dossiers habituels). */
export const search = (root: string | null, query: string) => call<Found<Item>>("search", { root, query });

/** Fichiers téléchargés depuis un site (adresse notée par macOS au téléchargement). */
export const searchOrigin = (site: string) => call<Found<Item>>("search_origin", { site });

/** Dossier personnel et téléchargements. */
export interface Places {
  home: string;
  downloads: string | null;
}

/** Où sont le dossier personnel et les téléchargements. */
export const places = () => call<Places>("places");
/** Exécute des actions (revue des politiques côté cœur). */
export const act = (root: string, actions: ActRequest[], twice: boolean) =>
  call<ActResult>("act", { root, actions, twice });

/** Santé de la machine (lecture seule). */
export interface Health {
  sensors: [string, number][];
  cpu_percent: number;
  memory_used: number;
  memory_total: number;
  top_processes: [string, number][];
  batteries: [number, number, number | null][];
  disks: [string, number, number][];
}

/** Mesure l'état de la machine. */
export const health = () => call<Health>("health");

/** Fichier arrivé dans le dossier surveillé. */
export interface NewFile {
  path: string;
  to: string;
}

/** Surveille les nouveaux fichiers du dossier. */
export const watchStart = (root: string) => call<null>("watch_start", { root });
/** Arrête la surveillance. */
export const watchStop = () => call<null>("watch_stop");

/** Règles « si … alors … » et exemples appris. */
export interface Learning {
  rules: [string | null, string | null, string][];
  examples: [string, string][];
}

/** Ce que l'organisateur a appris. */
export const learningGet = () => call<Learning>("learning_get");
/** Ajoute une règle. */
export const ruleAdd = (nameContains: string, extension: string, folder: string) =>
  call<Learning>("rule_add", {
    nameContains: nameContains.trim() || null,
    extension: extension.trim() || null,
    folder,
  });
/** Retire une règle. */
export const ruleRemove = (index: number) => call<Learning>("rule_remove", { index });
/** Oublie un exemple. */
export const exampleRemove = (index: number) => call<Learning>("example_remove", { index });

/** Bilan d'un mois, calculé à partir du journal. */
export interface Month {
  month: string;
  moved: number;
  trashed: number;
  archived: number;
  undone: number;
}

/** Bilan mois par mois. */
export const summary = () => call<Month[]>("summary");

/** Une trouvaille de l'assistant (chemin complet). */
export interface Finding {
  path: string;
  name: string;
  detail: string;
  source: "folder" | "content" | "history" | "left_in_place" | "spotlight";
}

/** Réponse de l'assistant. */
export interface Answer {
  text: string;
  /** « local » ou le modèle Claude utilisé. */
  engine: string;
  findings: Finding[];
  /** Message à afficher avant la réponse (ex. Claude injoignable, repli local). */
  note: string | null;
}

/** Réglages de l'assistant ; la clé n'en sort jamais, seulement sa fin. */
export interface AssistantSettings {
  model: string;
  models: string[];
  consent: boolean;
  key_hint: string | null;
  key_from_env: boolean;
  /** Où la clé est rangée (« Trousseau macOS »…). */
  key_location: string;
}

/** Pose une question sur l'emplacement ou le contenu des fichiers (lecture seule). */
export const ask = (root: string, question: string) =>
  call<Answer>("ask", { root: root.trim() || null, question });
/** Réglages de l'assistant. */
export const assistantSettings = () => call<AssistantSettings>("assistant_settings");
/** Enregistre modèle, accord et, si fournie, une nouvelle clé. */
export const assistantConfigure = (model: string, consent: boolean, key: string) =>
  call<AssistantSettings>("assistant_configure", { model, consent, key: key.trim() || null });
/** Oublie la clé enregistrée. */
export const assistantForgetKey = () => call<AssistantSettings>("assistant_forget_key");

/** Une ligne de l'historique : où est passé un élément. */
export interface HistoryRow {
  name: string;
  original: string;
  now: string | null;
  status: string;
  detail: string;
  date: string;
  still_there: boolean;
}

/** Historique complet : éléments touchés et éléments laissés en place. */
export interface History {
  moved: HistoryRow[];
  left: HistoryRow[];
}

/** Où sont passés les fichiers. */
export const history = () => call<History>("history");
/** Montre un fichier dans le Finder. */
export const reveal = (path: string) => call<null>("reveal", { path });

/** Un ventilateur (tours par minute). */
export interface Fan {
  id: number;
  actual: number;
  min: number;
  max: number;
  target: number | null;
  manual: boolean;
}

/** État des ventilateurs. */
export interface Fans {
  fans: Fan[];
  controllable: boolean;
  reason: string;
  session: boolean;
  /** Au moins un ventilateur en manuel (le helper peut rester connecté en automatique). */
  manual: boolean;
  conflicts: string[];
}

/** Lit les ventilateurs. */
export const fansRead = () => call<Fans>("fans_read");
/** Mode manuel : fixe la vitesse (mot de passe administrateur la première fois). */
export const fansSet = (fan: number, rpm: number) => call<Fans>("fans_set", { fan, rpm });
/** Rend la main au mode automatique. */
export const fansAuto = () => call<Fans>("fans_auto");

/** Coup d'œil permanent sur le Mac (coin « Mon Mac »). */
export interface Glance {
  celsius: number | null;
  battery: number | null;
  fans: Fan[];
  manual: boolean;
}

/** Température, batterie et ventilateurs, en lecture seule. */
export const macGlance = () => call<Glance>("mac_glance");

/** Ouvre un dossier ou un document ; un programme est seulement montré dans le Finder. */
export const openPath = (path: string) => call<null>("open_path", { path });

/** Un élément d'un dossier et la place qu'il occupe. */
export interface SpaceRow {
  name: string;
  path: string;
  bytes: number;
  files: number;
  is_dir: boolean;
  hidden: boolean;
  complete: boolean;
  /** Zone protégée par macOS (Bibliothèque, photothèque) : pas mesurée. */
  protected: boolean;
}

/** Ce qui prend de la place dans un dossier. */
export interface Space {
  path: string;
  parent: string | null;
  home: string;
  total: number;
  entries: SpaceRow[];
  complete: boolean;
}

/** Mesure la place prise par chaque élément de `path` (dossier personnel par défaut). */
export const space = (path: string | null) => call<Space>("space", { path });

/** Une donnée gardée par l'application, sur cet ordinateur. */
export interface StoredItem {
  name: string;
  what: string;
  bytes: number;
  present: boolean;
}

/** Ce que l'application garde, et où. */
export interface Privacy {
  folder: string;
  items: StoredItem[];
  /** Ce qui n'a pas pu être effacé, et pourquoi (le reste l'a été). */
  warning?: string | null;
}

/** Ce que l'application garde sur cet ordinateur. */
export const privacyOverview = () => call<Privacy>("privacy_overview");
/** Efface tout ce que l'application garde (les fichiers rangés ne bougent pas). */
export const eraseMyData = () => call<Privacy>("erase_my_data");
export const exportMyData = (folder: string) => call<string>("export_my_data", { folder });
