//! Un PDF minimal fait d'images JPEG, une par page (documents filigranés : le filigrane est
//! dans l'image, il ne s'enlève pas comme un calque). Écrit à la main : en-tête, objets, table
//! des renvois ; les JPEG sont inclus tels quels (filtre `DCTDecode`).

/// Une page : l'image JPEG, sa taille en pixels et la taille de la page en points (1/72 po).
#[derive(Debug, Clone, PartialEq)]
pub struct JpegPage {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub points: (f64, f64),
}

/// Le PDF des pages, dans l'ordre. Chaque image remplit sa page.
pub fn from_jpegs(pages: &[JpegPage]) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets: Vec<usize> = Vec::new();
    let object = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    // 1 : catalogue ; 2 : arbre des pages ; puis, par page : page, contenu, image.
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect();
    object(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    object(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .as_bytes(),
    );
    for (i, page) in pages.iter().enumerate() {
        let first = 3 + i * 3;
        let (w, h) = page.points;
        object(
            &mut out,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] \
                 /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>",
                first + 2,
                first + 1
            )
            .as_bytes(),
        );
        let content = format!("q {w:.2} 0 0 {h:.2} 0 0 cm /Im0 Do Q");
        object(
            &mut out,
            &mut offsets,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            )
            .as_bytes(),
        );
        let mut image = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            page.width,
            page.height,
            page.data.len()
        )
        .into_bytes();
        image.extend_from_slice(&page.data);
        image.extend_from_slice(b"\nendstream");
        object(&mut out, &mut offsets, &image);
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_object_is_where_the_cross_reference_table_says() {
        let page = |byte: u8| JpegPage {
            data: vec![0xFF, 0xD8, byte, 0xFF, 0xD9],
            width: 20,
            height: 10,
            points: (595.0, 297.5),
        };
        let pdf = from_jpegs(&[page(1), page(2)]);
        let text = String::from_utf8_lossy(&pdf);
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(text.contains("/Count 2"));
        assert!(text.contains("/MediaBox [0 0 595.00 297.50]"));
        assert!(text.ends_with("%%EOF\n"));
        // startxref pointe sur la table ; chaque entrée pointe sur « n 0 obj » (en octets :
        // l'en-tête contient des octets non UTF-8).
        let start: usize = text
            .rsplit("startxref\n")
            .next()
            .and_then(|t| t.lines().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        assert!(pdf[start..].starts_with(b"xref\n0 9\n"));
        let table = String::from_utf8_lossy(&pdf[start..]).into_owned();
        for (n, line) in table.lines().skip(3).take(8).enumerate() {
            let offset: usize = line[..10].parse().unwrap_or(usize::MAX);
            assert!(
                pdf[offset..].starts_with(format!("{} 0 obj", n + 1).as_bytes()),
                "objet {}",
                n + 1
            );
        }
    }
}
