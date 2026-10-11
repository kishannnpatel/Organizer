/* Règles d'utilisation de l'Espace Photographe (docs/SPEC-photo.md §2.0).
   Le texte français est repris MOT POUR MOT de la spécification : un test le compare au
   document. Toute modification du texte augmente RULES_VERSION, et la même constante côté
   Rust (crates/core/src/photo/rules.rs, CURRENT_VERSION) : un test vérifie qu'elles sont égales.
   La version anglaise est une traduction. */
import type { Lang } from "./i18n.svelte";

/** Version des règles affichées. */
export const RULES_VERSION = 1;

export interface Rule {
  title: string;
  text: string;
}

export const RULES: Record<Lang, { title: string; rules: Rule[] }> = {
  fr: {
    title: "Règles d'utilisation de l'Espace Photographe",
    rules: [
      {
        title: "1. À quoi sert cet espace",
        text: "Il t'aide à importer, trier, noter et organiser tes photos et tes vidéos. Il te fait des suggestions (photos possiblement floues, yeux fermés, rafales), mais c'est toujours toi qui décides.",
      },
      {
        title: "2. Tes fichiers originaux",
        text: "Tes fichiers RAW, JPEG et vidéos ne sont jamais modifiés. Tes notes et tes choix sont enregistrés dans des fichiers à côté (XMP). Lors d'un import, les fichiers sont copiés : rien n'est jamais supprimé ni modifié sur ta carte mémoire.",
      },
      {
        title: "3. Rien n'est supprimé sans toi",
        text: "Aucune photo n'est rejetée ou supprimée automatiquement. Ce que tu rejettes va dans un dossier « Rejetées » ou dans la corbeille, après confirmation. Tout peut être annulé tant que tu n'as pas vidé la corbeille toi-même.",
      },
      {
        title: "4. Ton mot de passe",
        text: "Il verrouille cet espace : les miniatures, les analyses et tes séances sont chiffrées avec lui. Il n'existe aucun moyen de le récupérer si tu l'oublies. Tu pourras réinitialiser l'espace, ce qui efface les analyses, mais jamais tes photos.",
      },
      {
        title: "5. Ce que le mot de passe ne protège pas",
        text: "Tes photos restent des fichiers normaux dans leurs dossiers. Quelqu'un qui utilise ta session sur cet ordinateur peut les ouvrir avec le Finder. Pour les protéger vraiment, utilise une session à ton nom avec un mot de passe, et active le chiffrement du disque (FileVault sur Mac).",
      },
      {
        title: "6. Tes données restent chez toi",
        text: "Toute l'analyse est faite sur cet ordinateur. Aucune photo, miniature ou vidéo n'est envoyée sur Internet, même si l'IA en ligne est activée ailleurs dans Organizer. Tu peux voir et effacer les données de l'espace dans Réglages › Confidentialité.",
      },
      {
        title: "7. Les suggestions peuvent se tromper",
        text: "La détection du flou, des yeux fermés ou de l'exposition est automatique. Un flou volontaire peut être signalé, une photo ratée peut passer. Vérifie avant de rejeter.",
      },
      {
        title: "8. Tes sauvegardes",
        text: "Cet espace ne remplace pas une sauvegarde. Garde tes séances importantes à au moins deux endroits. L'espace te prévient quand une séance n'existe qu'à un seul endroit.",
      },
      {
        title: "9. Les personnes sur tes photos",
        text: "Une photo où l'on reconnaît une personne est une donnée personnelle. Respecte le droit à l'image des personnes que tu photographies, surtout avant de partager ou de publier.",
      },
      {
        title: "10. Usage personnel",
        text: "Cet espace est prévu pour ton usage personnel et ton activité de photographe. Tu restes responsable de ce que tu gardes, rejettes, exportes ou partages.",
      },
    ],
  },
  en: {
    title: "Terms of use of the Photographer Space",
    rules: [
      {
        title: "1. What this space is for",
        text: "It helps you import, sort, rate and organize your photos and videos. It makes suggestions (possibly blurry photos, closed eyes, bursts), but you always decide.",
      },
      {
        title: "2. Your original files",
        text: "Your RAW, JPEG and video files are never modified. Your ratings and choices are saved in files next to them (XMP). During an import, files are copied: nothing is ever deleted or modified on your memory card.",
      },
      {
        title: "3. Nothing is deleted without you",
        text: "No photo is rejected or deleted automatically. What you reject goes to a \"Rejected\" folder or to the Trash, after confirmation. Everything can be undone as long as you have not emptied the Trash yourself.",
      },
      {
        title: "4. Your password",
        text: "It locks this space: thumbnails, analyses and your sessions are encrypted with it. There is no way to recover it if you forget it. You will be able to reset the space, which erases the analyses, but never your photos.",
      },
      {
        title: "5. What the password does not protect",
        text: "Your photos remain normal files in their folders. Someone who uses your session on this computer can open them with the Finder. To really protect them, use a session in your name with a password, and turn on disk encryption (FileVault on Mac).",
      },
      {
        title: "6. Your data stays with you",
        text: "All analysis is done on this computer. No photo, thumbnail or video is sent over the Internet, even if the online AI is turned on elsewhere in Organizer. You can see and erase the space's data in Settings › Privacy.",
      },
      {
        title: "7. Suggestions can be wrong",
        text: "Detection of blur, closed eyes or exposure is automatic. Intentional blur may be flagged, a failed photo may get through. Check before rejecting.",
      },
      {
        title: "8. Your backups",
        text: "This space does not replace a backup. Keep your important sessions in at least two places. The space warns you when a session exists in only one place.",
      },
      {
        title: "9. The people in your photos",
        text: "A photo in which a person can be recognized is personal data. Respect the image rights of the people you photograph, especially before sharing or publishing.",
      },
      {
        title: "10. Personal use",
        text: "This space is intended for your personal use and your work as a photographer. You remain responsible for what you keep, reject, export or share.",
      },
    ],
  },
};
