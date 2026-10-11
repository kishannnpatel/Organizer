//! Vision (macOS) : visages et contour des yeux, détectés **sur cet ordinateur** (aucun
//! envoi). Tout le code `unsafe` de ce module appelle des méthodes documentées de Vision ;
//! les résultats sont copiés tout de suite dans des types Rust ordinaires.
#![allow(unsafe_code)]

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSData, NSDictionary};
use objc2_vision::{
    VNDetectFaceLandmarksRequest, VNFaceLandmarkRegion2D, VNImageRequestHandler, VNRequest,
};

use crate::Face;

/// Points d'une région (yeux…), normalisés au cadre du visage → normalisés à l'image, origine
/// en haut à gauche (Vision compte depuis le bas).
fn region_points(
    region: Option<Retained<VNFaceLandmarkRegion2D>>,
    face: (f64, f64, f64, f64),
) -> Vec<(f64, f64)> {
    let Some(region) = region else {
        return Vec::new();
    };
    let (fx, fy, fw, fh) = face;
    // SAFETY: méthodes de lecture de VNFaceLandmarkRegion2D ; `normalizedPoints` pointe sur
    // `pointCount` points valides tant que `region` vit (elle vit jusqu'à la fin de la fonction).
    unsafe {
        let count = region.pointCount();
        let points = region.normalizedPoints();
        if points.is_null() {
            return Vec::new();
        }
        (0..count)
            .map(|i| {
                let p = *points.add(i);
                (fx + p.x * fw, 1.0 - (fy + p.y * fh))
            })
            .collect()
    }
}

pub fn faces(jpeg: &[u8]) -> Result<Vec<Face>, String> {
    let data = NSData::with_bytes(jpeg);
    let options = NSDictionary::new();
    let handler = VNImageRequestHandler::initWithData_options(
        VNImageRequestHandler::alloc(),
        &data,
        &options,
    );
    // SAFETY: constructeur sans argument d'une requête Vision.
    let request = unsafe { VNDetectFaceLandmarksRequest::new() };
    let as_request: &VNRequest = &request;
    let requests = NSArray::from_slice(&[as_request]);
    handler.performRequests_error(&requests).map_err(|e| {
        format!(
            "analyse des visages impossible : {}",
            e.localizedDescription()
        )
    })?;
    // SAFETY: lecture des résultats d'une requête terminée.
    let Some(results) = (unsafe { request.results() }) else {
        return Ok(Vec::new());
    };
    let mut faces = Vec::new();
    for observation in results.iter() {
        // SAFETY: lectures sur une observation de visage renvoyée par Vision.
        let (bbox, landmarks) = unsafe { (observation.boundingBox(), observation.landmarks()) };
        let frame = (
            bbox.origin.x,
            bbox.origin.y,
            bbox.size.width,
            bbox.size.height,
        );
        let (left, right) = match &landmarks {
            // SAFETY: lectures des régions des yeux sur des repères renvoyés par Vision.
            Some(l) => unsafe { (l.leftEye(), l.rightEye()) },
            None => (None, None),
        };
        faces.push(Face {
            x: bbox.origin.x,
            y: 1.0 - (bbox.origin.y + bbox.size.height),
            w: bbox.size.width,
            h: bbox.size.height,
            left_eye: region_points(left, frame),
            right_eye: region_points(right, frame),
        });
    }
    Ok(faces)
}
