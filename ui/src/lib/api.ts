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
}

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
}

/** Ce que l'application garde sur cet ordinateur. */
export const privacyOverview = () => call<Privacy>("privacy_overview");
/** Efface tout ce que l'application garde (les fichiers rangés ne bougent pas). */
export const eraseMyData = () => call<Privacy>("erase_my_data");
export const exportMyData = (folder: string) => call<string>("export_my_data", { folder });

/** Espace Photographe : état des règles d'utilisation (version en vigueur, acceptation). */
export interface PhotoRulesStatus {
  version: number;
  accepted: { version: number; date: string } | null;
  needs: boolean;
}
/** Lit l'état des règles ; ne crée rien sur le disque. */
export const photoRulesStatus = () => call<PhotoRulesStatus>("photo_rules_status");
/** Enregistre l'acceptation des règles affichées (version et date seulement). */
export const photoRulesAccept = (version: number) => call<PhotoRulesStatus>("photo_rules_accept", { version });

/** Espace Photographe : règles, mot de passe et verrou. La clé ne quitte jamais Rust. */
export interface PhotoStatus {
  rules: PhotoRulesStatus;
  has_password: boolean;
  unlocked: boolean;
  /** Secondes à attendre avant un nouvel essai, après plusieurs échecs. */
  wait_secs: number;
  failures: number;
  min_chars: number;
  /** Verrouillage automatique, en minutes (connu une fois déverrouillé). */
  auto_lock_minutes: number | null;
}
export const photoStatus = () => call<PhotoStatus>("photo_status");
/** Crée le mot de passe (12 caractères minimum) ; l'espace est alors déverrouillé. */
export const photoCreate = (password: string, confirm: string) => call<PhotoStatus>("photo_create", { password, confirm });
export const photoUnlock = (password: string) => call<PhotoStatus>("photo_unlock", { password });
export const photoLock = () => call<PhotoStatus>("photo_lock");
/** Signe d'activité : repousse le verrouillage automatique. */
export const photoTouch = () => call<null>("photo_touch");
export const photoSetAutoLock = (minutes: number) => call<PhotoStatus>("photo_set_auto_lock", { minutes });
/** Mot de passe oublié : détruit le coffre chiffré, ne touche à aucune photo. */
export const photoReset = () => call<PhotoStatus>("photo_reset");

/** Carte d'appareil photo branchée (dossier DCIM). */
export interface PhotoCard {
  root: string;
  name: string;
}
export interface ImportPlan {
  source: string;
  dest: string;
  to_copy: number;
  already: number;
  bytes: number;
  raws: number;
  images: number;
  videos: number;
  folders: string[];
}
export interface ImportReport {
  copied: number;
  bytes: number;
  already: number;
  errors: [string, string][];
  folders: string[];
}
/** Décalage du fuseau local (minutes) : les dossiers de séance portent la date locale. */
const utcOffsetMinutes = () => -new Date().getTimezoneOffset();
export const photoCards = () => call<PhotoCard[]>("photo_cards");
export const photoImportDest = () => call<string>("photo_import_dest");
export const photoSetImportDest = (dest: string) => call<string>("photo_set_import_dest", { dest });
/** Aperçu de l'import : rien n'est copié. */
export const photoImportPlan = (source: string, session: string) =>
  call<ImportPlan>("photo_import_plan", { source, session, utcOffsetMinutes: utcOffsetMinutes() });
/** Copie vérifiée par empreinte ; la carte n'est jamais modifiée. */
export const photoImportRun = (source: string, session: string) =>
  call<ImportReport>("photo_import_run", { source, session, utcOffsetMinutes: utcOffsetMinutes() });

/** Marques de tri d'une photo (gardées chiffrées, puis écrites en XMP). */
export interface Mark {
  choice: "Undecided" | "Keep" | "Reject";
  stars: number;
  label: "Red" | "Yellow" | "Green" | "Blue" | null;
}
/** Une photo de la séance : un fichier, ou une paire RAW + JPEG (`members`) traitée comme un tout. */
export interface MediaItem {
  path: string;
  name: string;
  kind: "Raw" | "Image" | "Video";
  size: number;
  modified: number;
  members: string[];
  mark: Mark;
}
export interface Library {
  folder: string;
  items: MediaItem[];
  /** Séances détectées (plus de 2 h sans photo = nouvelle séance) : chemins des photos. */
  sessions: string[][];
}
/** Ce que l'appareil a noté à la prise de vue. */
export interface PhotoInfo {
  width: number | null;
  height: number | null;
  taken: string | null;
  camera: string | null;
  lens: string | null;
  iso: number | null;
  exposure: string | null;
  f_number: number | null;
  focal_mm: number | null;
}
export const photoRecent = () => call<string[]>("photo_recent");
export const photoLibrary = (folder: string) => call<Library>("photo_library", { folder });
/** Aperçu `data:` (miniature « mini » ou grande image « grand »), mis en cache chiffré. */
export const photoPreview = (path: string, size: "mini" | "grand") => call<string>("photo_preview", { path, size });
export const photoInfo = (path: string) => call<PhotoInfo>("photo_info", { path });
/** Analyse d'une photo : suggestions seulement, jamais de rejet automatique. */
export interface Analysis {
  width: number;
  height: number;
  sharpness: { score: number; zone: "Eyes" | "Face" | "Detailed"; rect: { x: number; y: number; w: number; h: number } };
  faces: number;
  dhash: number;
  taken: number | null;
  /** Part des pixels cramés (≥ 250) ou bouchés (≤ 5), et histogramme en 64 classes. */
  exposure: { clipped_high: number; clipped_low: number; histogram: number[] } | null;
  eyes_closed: boolean;
}
export interface SessionAnalysis {
  blur_threshold: number;
  highlight_limit: number;
  shadow_limit: number;
  items: { path: string; analysis: Analysis }[];
  /** Rafales : photos proches dans le temps et à l'image, avec la meilleure suggérée. */
  bursts: { members: string[]; best: string }[];
  /** Vidéos : durée, résolution, cadence et format, par chemin. */
  videos: Record<string, VideoMeta>;
  short_clip_secs: number;
  video_duplicates: string[][];
}
export interface VideoMeta {
  duration_secs: number | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  codec: string | null;
}
/** Quatre images d'une vidéo pour l'aperçu au survol (cache chiffré). */
export const photoVideoFrames = (path: string) => call<string[]>("photo_video_frames", { path });
/** Rejets suggérés (aperçu, rien ne change) : flou, yeux fermés, clip très court. */
export const photoSuggestedRejects = (folder: string) => call<{ members: string[]; reasons: string[] }[]>("photo_suggested_rejects", { folder });
/** Accepte les rejets suggérés en un lot (un « garder » n'est jamais écrasé). */
export const photoAcceptSuggestions = (folder: string) => call<number>("photo_accept_suggestions", { folder });
export const photoUndoSuggestions = (folder: string) => call<null>("photo_undo_suggestions", { folder });
/** Déplacements vers `Rejetées/` (avec JPEG et XMP), à passer ensuite à `act`. */
export const photoRejectMoves = (folder: string) => call<{ path: string; to: string }[]>("photo_reject_moves", { folder });
/** Emplacements de sauvegarde déclarés (disque externe, NAS, dossier synchronisé). */
export const photoBackups = () => call<string[]>("photo_backups");
export const photoSetBackup = (path: string, present: boolean) => call<string[]>("photo_set_backup", { path, present });
/** Bilan des sauvegardes d'une séance (tout est seulement lu). */
export interface BackupReport {
  total: number;
  backed_up: number;
  only_here: string[];
  unverifiable: number;
  complete: boolean;
  single_copy: boolean;
  backups: number;
}
export const photoBackupCheck = (folder: string) => call<BackupReport>("photo_backup_check", { folder });
/** Aperçu de l'export : combien de fichiers, et combien ne sont pas des JPEG (GPS gardé). */
export const photoExportPlan = (folder: string, selection: "kept" | "stars", minStars: number) =>
  call<{ files: number; bytes: number; not_jpeg: number }>("photo_export_plan", { folder, selection, minStars });
/** Copie la sélection vers la livraison (copies relues, GPS retiré des JPEG si demandé). */
export const photoExportRun = (folder: string, selection: "kept" | "stars", minStars: number, dest: string, stripGps: boolean) =>
  call<{ copied: number; gps_removed: number; gps_kept: number; errors: [string, string][]; dest: string }>("photo_export_run", {
    folder,
    selection,
    minStars,
    dest,
    stripGps,
  });
export const photoAnalysis = (folder: string) => call<SessionAnalysis>("photo_analysis", { folder });
/** Analyse la séance (aperçu, visages par Vision, netteté), sur cet ordinateur. */
export const photoAnalyze = (folder: string) => call<SessionAnalysis>("photo_analyze", { folder });
export const photoSetBlurThreshold = (threshold: number) => call<number>("photo_set_blur_threshold", { threshold });
/** Aperçu de l'écriture des notes en XMP (rien n'est écrit). */
export const photoXmpPlan = (folder: string) => call<{ creates: number; updates: number; files: string[] }>("photo_xmp_plan", { folder });
/** Écrit les XMP (à côté des photos, jamais dedans) ; l'ancien contenu est noté au journal. */
export const photoXmpWrite = (folder: string) => call<{ created: number; updated: number; skipped: number }>("photo_xmp_write", { folder });
/** Annule la dernière écriture XMP (anciens contenus rétablis, fichiers créés à la corbeille). */
export const photoXmpUndo = () => call<number>("photo_xmp_undo");
/** Touche de tri (P, X, U, 0-5, 6-9) appliquée à tous les fichiers d'une photo. */
export const photoMark = (folder: string, members: string[], key: string) => call<Mark>("photo_mark", { folder, members, key });
