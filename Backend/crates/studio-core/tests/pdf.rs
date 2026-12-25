//! PDFs through the program that reads them, as Taricha does it.
use base64::Engine;

#[test]
fn a_page_with_words_is_read() {
    let page = "BT /F1 12 Tf 20 100 Td (Bracket wall 8 mm) Tj ET";
    let mut pdf = format!("%PDF-1.4\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Count 1/Kids[3 0 R]>> endobj\n3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>> endobj\n4 0 obj <</Length {}>> stream\n{page}\nendstream endobj\n5 0 obj <</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>> endobj\n", page.len());
    let at: Vec<usize> = (1..6).map(|n| pdf.find(&format!("{n} 0 obj")).unwrap()).collect();
    let start = pdf.len();
    pdf += "xref\n0 6\n0000000000 65535 f \n";
    for a in at {
        pdf += &format!("{a:010} 00000 n \n");
    }
    pdf += &format!("trailer <</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF");
    let read = studio_core::pdf_text_apart(env!("CARGO_BIN_EXE_studio-core").as_ref(), base64::engine::general_purpose::STANDARD.encode(pdf));
    assert_eq!(read.unwrap(), "Bracket wall 8 mm");
}

/// Files made to end the app: endless nesting, pages that hold themselves.
#[test]
fn hostile_pdfs_only_give_an_error() {
    let deep = "[".repeat(2_000_000);
    let dicts = "<</A".repeat(500_000);
    let forms = "/F Do ".repeat(3);
    for body in [
        format!("1 0 obj {deep}\nendobj\n"), format!("1 0 obj {dicts}\nendobj\n"),
        "1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Count 1/Kids[2 0 R]/Parent 2 0 R>> endobj\n".into(),
        format!("1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Count 1/Kids[3 0 R]>> endobj\n3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]/Contents 4 0 R/Resources<</XObject<</F 5 0 R>>>>>> endobj\n4 0 obj <</Length 5>> stream\n/F Do\nendstream endobj\n5 0 obj <</Type/XObject/Subtype/Form/BBox[0 0 9 9]/Resources<</XObject<</F 5 0 R>>>>/Length {}>> stream\n{forms}\nendstream endobj\n", forms.len()),
    ] {
        let mut pdf = format!("%PDF-1.4\n{body}");
        let mut at = Vec::new();
        for n in 1..6 {
            at.extend(pdf.find(&format!("{n} 0 obj")));
        }
        let start = pdf.len();
        pdf += &format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1);
        for a in &at {
            pdf += &format!("{a:010} 00000 n \n");
        }
        pdf += &format!("trailer <</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF", at.len() + 1);
        let begin = std::time::Instant::now();
        let read = studio_core::pdf_text_apart(env!("CARGO_BIN_EXE_studio-core").as_ref(), base64::engine::general_purpose::STANDARD.encode(pdf));
        println!("{:?} after {:?}", read, begin.elapsed());
        assert!(read.is_err());
        assert!(begin.elapsed().as_secs() < 70);
    }
}
