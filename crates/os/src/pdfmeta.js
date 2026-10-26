// Propriétés d'un PDF pour « Envoyer sans traces », lancé par « osascript -l JavaScript ».
// « lire <pdf> » : une ligne « clé<TAB>valeur » par propriété (auteur, créateur…).
// « nettoyer <pdf> <sortie> » : écrit une copie sans aucune propriété. L'original n'est que lu.
ObjC.import('PDFKit');

function run(argv) {
  const mode = argv[0];
  const doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(argv[1]));
  if (doc.isNil()) throw new Error('document illisible');
  if (doc.isLocked) throw new Error('document protégé par un mot de passe');
  if (mode === 'lire') {
    const attrs = ObjC.deepUnwrap(doc.documentAttributes) || {};
    return Object.keys(attrs)
      .map((k) => k + '\t' + String(attrs[k]).replace(/\s+/g, ' '))
      .join('\n');
  }
  doc.documentAttributes = $.NSDictionary.dictionary;
  if (!doc.writeToFile(argv[2])) throw new Error('écriture impossible');
  return 'ok';
}
