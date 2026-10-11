//! ImageIO (macOS) : le seul code `unsafe` de ce crate. Chaque appel est une fonction
//! documentée du système ; les dictionnaires d'options passés ont des clés `CFString` et des
//! valeurs `CFType`, comme ImageIO l'exige.
#![allow(unsafe_code)]

use std::path::Path;

use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType, CFURL,
};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageDestinationLossyCompressionQuality,
    kCGImagePropertyExifDateTimeOriginal, kCGImagePropertyExifDictionary,
    kCGImagePropertyExifExposureTime, kCGImagePropertyExifFNumber, kCGImagePropertyExifFocalLength,
    kCGImagePropertyExifISOSpeedRatings, kCGImagePropertyExifLensModel,
    kCGImagePropertyExifSubsecTimeOriginal, kCGImagePropertyOrientation,
    kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth, kCGImagePropertyTIFFDictionary,
    kCGImagePropertyTIFFMake, kCGImagePropertyTIFFModel,
    kCGImageSourceCreateThumbnailFromImageIfAbsent, kCGImageSourceCreateThumbnailWithTransform,
    kCGImageSourceShouldCache, kCGImageSourceThumbnailMaxPixelSize,
};

use crate::PhotoInfo;

type Dict = CFDictionary<CFString, CFType>;

fn source(path: &Path) -> Result<CFRetained<CGImageSource>, String> {
    let url = CFURL::from_file_path(path).ok_or("chemin illisible")?;
    // Pas de cache : l'image n'est lue que le temps de la demande.
    // SAFETY: les statiques ImageIO sont des CFString valides fournies par le système.
    let key: &CFString = unsafe { kCGImageSourceShouldCache };
    let no: &CFType = CFBoolean::new(false);
    let options = Dict::from_slices(&[key], &[no]);
    // SAFETY: `url` est un CFURL valide ; `options` a des clés CFString et des valeurs CFType.
    unsafe { CGImageSource::with_url(&url, Some(options.as_opaque())) }
        .ok_or_else(|| "format non reconnu par macOS".into())
}

pub fn preview_jpeg(path: &Path, max_px: u32, quality: f64) -> Result<Vec<u8>, String> {
    let source = source(path)?;
    let size = CFNumber::new_i32(i32::try_from(max_px).unwrap_or(i32::MAX));
    // SAFETY: statiques ImageIO, CFString valides.
    let keys: [&CFString; 3] = unsafe {
        [
            kCGImageSourceCreateThumbnailFromImageIfAbsent,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        ]
    };
    let values: [&CFType; 3] = [CFBoolean::new(true), CFBoolean::new(true), &size];
    let options = Dict::from_slices(&keys, &values);
    // SAFETY: `source` est valide ; options de miniature aux types attendus.
    let image = unsafe { source.thumbnail_at_index(0, Some(options.as_opaque())) }
        .ok_or("aperçu introuvable dans ce fichier")?;
    encode_jpeg(&image, quality)
}

/// Encode une image du système en JPEG (en mémoire, jamais sur le disque).
pub fn encode_jpeg(image: &objc2_core_graphics::CGImage, quality: f64) -> Result<Vec<u8>, String> {
    let data = CFMutableData::new(None, 0).ok_or("mémoire indisponible")?;
    let jpeg = CFString::from_static_str("public.jpeg");
    // SAFETY: `data` est un CFMutableData valide ; type uniforme « public.jpeg », une image.
    let destination = unsafe { CGImageDestination::with_data(&data, &jpeg, 1, None) }
        .ok_or("encodeur JPEG indisponible")?;
    let quality = CFNumber::new_f64(quality.clamp(0.1, 1.0));
    // SAFETY: statique ImageIO, CFString valide.
    let quality_key: &CFString = unsafe { kCGImageDestinationLossyCompressionQuality };
    let properties = Dict::from_slices(&[quality_key], &[&quality]);
    // SAFETY: `image` vient de ImageIO ; propriétés aux types attendus ; une seule image ajoutée.
    let finished = unsafe {
        destination.add_image(image, Some(properties.as_opaque()));
        destination.finalize()
    };
    if !finished {
        return Err("encodage JPEG impossible".into());
    }
    Ok(data.to_vec())
}

fn number(dict: &Dict, key: &CFString) -> Option<f64> {
    let value = dict.get(key)?;
    if let Some(number) = value.downcast_ref::<CFNumber>() {
        return number.as_f64();
    }
    // ISOSpeedRatings est une liste : on prend la première valeur.
    let array = value.downcast_ref::<objc2_core_foundation::CFArray>()?;
    if array.count() < 1 {
        return None;
    }
    // SAFETY: l'index 0 existe (tableau non vide, vérifié juste au-dessus).
    let first = unsafe { array.value_at_index(0) };
    // SAFETY: les éléments d'un tableau de propriétés ImageIO sont des objets CF valides.
    let first: &CFType = unsafe { first.cast::<CFType>().as_ref()? };
    first.downcast_ref::<CFNumber>()?.as_f64()
}

fn text(dict: &Dict, key: &CFString) -> Option<String> {
    let value = dict.get(key)?;
    let string = value.downcast_ref::<CFString>()?;
    let text = string.to_string();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn sub(dict: &Dict, key: &CFString) -> Option<CFRetained<Dict>> {
    let value = dict.get(key)?;
    let inner = value.downcast::<CFDictionary>().ok()?;
    // SAFETY: les dictionnaires de propriétés ImageIO ont des clés CFString.
    Some(unsafe { CFRetained::cast_unchecked::<Dict>(inner) })
}

pub fn photo_info(path: &Path) -> Result<PhotoInfo, String> {
    let source = source(path)?;
    // SAFETY: `source` est valide ; index 0, image principale ; pas d'options.
    let properties =
        unsafe { source.properties_at_index(0, None) }.ok_or("métadonnées illisibles")?;
    // SAFETY: les propriétés ImageIO ont des clés CFString.
    let properties = unsafe { CFRetained::cast_unchecked::<Dict>(properties) };
    // SAFETY: statiques ImageIO, CFString valides.
    let (exif_key, tiff_key) = unsafe {
        (
            kCGImagePropertyExifDictionary,
            kCGImagePropertyTIFFDictionary,
        )
    };
    let exif = sub(&properties, exif_key);
    let tiff = sub(&properties, tiff_key);
    let as_u32 = |v: Option<f64>| v.filter(|v| *v >= 0.0).map(|v| v as u32);
    // SAFETY: statiques ImageIO, CFString valides (lecture seule des clés).
    unsafe {
        Ok(PhotoInfo {
            width: as_u32(number(&properties, kCGImagePropertyPixelWidth)),
            height: as_u32(number(&properties, kCGImagePropertyPixelHeight)),
            orientation: as_u32(number(&properties, kCGImagePropertyOrientation)),
            taken: exif
                .as_deref()
                .and_then(|e| text(e, kCGImagePropertyExifDateTimeOriginal)),
            subsec: exif
                .as_deref()
                .and_then(|e| text(e, kCGImagePropertyExifSubsecTimeOriginal)),
            lens: exif
                .as_deref()
                .and_then(|e| text(e, kCGImagePropertyExifLensModel)),
            iso: exif
                .as_deref()
                .and_then(|e| number(e, kCGImagePropertyExifISOSpeedRatings)),
            exposure_secs: exif
                .as_deref()
                .and_then(|e| number(e, kCGImagePropertyExifExposureTime)),
            f_number: exif
                .as_deref()
                .and_then(|e| number(e, kCGImagePropertyExifFNumber)),
            focal_mm: exif
                .as_deref()
                .and_then(|e| number(e, kCGImagePropertyExifFocalLength)),
            make: tiff
                .as_deref()
                .and_then(|t| text(t, kCGImagePropertyTIFFMake)),
            model: tiff
                .as_deref()
                .and_then(|t| text(t, kCGImagePropertyTIFFModel)),
        })
    }
}
