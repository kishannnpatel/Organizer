//! État iCloud d'un élément, lu par Foundation (`NSURLIsUbiquitousItemKey`).
#![allow(unsafe_code)]

use std::path::Path;

use objc2_foundation::{NSArray, NSNumber, NSURL, NSURLIsUbiquitousItemKey};

pub fn is_ubiquitous(path: &Path) -> Option<bool> {
    let url = NSURL::from_file_path(path)?;
    // SAFETY: constante de Foundation (NSString statique), lue seulement.
    let key = unsafe { NSURLIsUbiquitousItemKey };
    let keys = NSArray::from_slice(&[key]);
    let values = url.resourceValuesForKeys_error(&keys).ok()?;
    let value = values.objectForKey(key)?;
    Some(value.downcast_ref::<NSNumber>()?.boolValue())
}
