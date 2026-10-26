// Filigrane d'Organizer, lancé par « osascript -l JavaScript » (JavaScript for Automation).
// Entrées : document (PDF ou image), dossier de sortie, texte du filigrane. Chaque page est
// dessinée dans une image, fond blanc, le texte répété en biais par-dessus, puis écrite en
// JPEG (page-0.jpg, page-1.jpg…). Sortie standard : « largeur hauteur points_l points_h »
// par page. Le document d'origine n'est que lu.

ObjC.import('AppKit');
ObjC.import('PDFKit');

// Page dessinée dans une image de `w` x `h` pixels, fond blanc, puis le filigrane par-dessus.
function render(w, h, paint, text) {
  const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(null, w, h, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
  const ctx = $.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep);
  $.NSGraphicsContext.saveGraphicsState;
  $.NSGraphicsContext.setCurrentContext(ctx);
  $.NSColor.whiteColor.setFill;
  $.NSRectFill($.NSMakeRect(0, 0, w, h));
  $.NSGraphicsContext.saveGraphicsState;
  paint();
  $.NSGraphicsContext.restoreGraphicsState;
  const size = Math.max(14, Math.round(Math.min(w, h) / 26));
  const attrs = $.NSMutableDictionary.dictionary;
  attrs.setObjectForKey($.NSFont.boldSystemFontOfSize(size), $.NSFontAttributeName);
  attrs.setObjectForKey($.NSColor.colorWithSRGBRedGreenBlueAlpha(0.25, 0.25, 0.3, 0.38), $.NSForegroundColorAttributeName);
  const line = $.NSString.alloc.initWithUTF8String(text + '      ');
  const width = line.sizeWithAttributes(attrs).width;
  const turn = $.NSAffineTransform.transform;
  turn.translateXByYBy(w / 2, h / 2);
  turn.rotateByDegrees(30);
  turn.concat;
  const span = Math.sqrt(w * w + h * h) / 2 + width;
  let row = 0;
  for (let y = -span; y < span; y += size * 3.4) {
    const shift = (row++ % 2) * width / 2;
    for (let x = -span - shift; x < span; x += width) {
      line.drawAtPointWithAttributes($.NSMakePoint(x, y), attrs);
    }
  }
  $.NSGraphicsContext.restoreGraphicsState;
  return rep;
}

function run(argv) {
  const input = argv[0], output = argv[1], text = argv[2];
  const url = $.NSURL.fileURLWithPath(input);
  const pages = [];
  const pdf = $.PDFDocument.alloc.initWithURL(url);
  if (!pdf.isNil() && pdf.pageCount > 0) {
    for (let i = 0; i < pdf.pageCount; i++) {
      const page = pdf.pageAtIndex(i);
      const box = page.boundsForBox($.kPDFDisplayBoxMediaBox);
      const quarter = page.rotation % 180 !== 0;
      const pw = quarter ? box.size.height : box.size.width;
      const ph = quarter ? box.size.width : box.size.height;
      const scale = Math.min(2400 / Math.max(pw, ph), 4);
      const w = Math.round(pw * scale), h = Math.round(ph * scale);
      pages.push({ points: [pw, ph], rep: render(w, h, () => {
        const zoom = $.NSAffineTransform.transform;
        zoom.scaleBy(scale);
        zoom.concat;
        page.drawWithBoxToContext($.kPDFDisplayBoxMediaBox, $.NSGraphicsContext.currentContext.CGContext);
      }, text) });
    }
  } else {
    const image = $.NSImage.alloc.initWithContentsOfURL(url);
    if (image.isNil()) throw new Error('document illisible');
    const best = image.representations.objectAtIndex(0);
    let pw = best.pixelsWide, ph = best.pixelsHigh;
    if (!(pw > 0 && ph > 0)) { pw = image.size.width; ph = image.size.height; }
    const scale = Math.min(1, 2400 / Math.max(pw, ph));
    const w = Math.round(pw * scale), h = Math.round(ph * scale);
    pages.push({ points: [595, 595 * h / w], rep: render(w, h, () => {
      image.drawInRectFromRectOperationFraction($.NSMakeRect(0, 0, w, h), $.NSZeroRect, $.NSCompositingOperationSourceOver, 1);
    }, text) });
  }
  // Une image JPEG par page, assemblées en PDF par Organizer.
  const sizes = pages.map((p, i) => {
    const jpeg = p.rep.representationUsingTypeProperties($.NSBitmapImageFileTypeJPEG, $.NSDictionary.dictionaryWithObjectForKey($.NSNumber.numberWithDouble(0.82), $.NSImageCompressionFactor));
    if (jpeg.isNil() || !jpeg.writeToFileAtomically(output + '/page-' + i + '.jpg', true)) throw new Error('écriture impossible');
    return [p.rep.pixelsWide, p.rep.pixelsHigh, p.points[0], p.points[1]].join(' ');
  });
  return sizes.join("\n");
}
