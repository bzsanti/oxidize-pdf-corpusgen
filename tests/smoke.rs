//! The single implemented cell, end to end.
//!
//! Assertions that hold against the published crate today: structure, and
//! byte-passthrough of the source DCT stream. Byte-determinism is a property
//! of the writer that oxidize-pdf does not yet expose (every save path
//! re-stamps ModDate at write time): the cross-run test is `#[ignore]`d and
//! links the upstream issue.

#[test]
fn jpeg_image_page_wraps_and_passes_through() {
    let jpeg = encode_fixture_jpeg();
    let cell = oxidize_pdf_corpusgen::cells::lookup("jpeg-image-page").expect("cell exists");
    let pdf = oxidize_pdf_corpusgen::cells::generate(cell, &jpeg).expect("generate");
    assert!(pdf.starts_with(b"%PDF"), "output is a PDF");
    assert!(
        String::from_utf8_lossy(&pdf).contains("/DCTDecode"),
        "the image must enter as a DCTDecode XObject"
    );
    assert!(
        oxidize_pdf_corpusgen::cells::embeds_source_verbatim(&pdf, &jpeg),
        "the encoded stream must be byte-passthrough of the source"
    );
}

#[test]
#[ignore = "blocked on oxidizePdf#962: save paths re-stamp ModDate with Utc::now(), so byte-identical regeneration is not yet reachable through the public API"]
fn regeneration_is_byte_deterministic() {
    let jpeg = encode_fixture_jpeg();
    let cell = oxidize_pdf_corpusgen::cells::lookup("jpeg-image-page").expect("cell exists");
    let a = oxidize_pdf_corpusgen::cells::generate(cell, &jpeg).expect("generate");
    let b = oxidize_pdf_corpusgen::cells::generate(cell, &jpeg).expect("regenerate");
    assert_eq!(a, b, "generation must be byte-deterministic");
}

fn encode_fixture_jpeg() -> Vec<u8> {
    let mut im = image::RgbImage::new(64, 48);
    for pixel in im.pixels_mut() {
        *pixel = image::Rgb([120, 160, 200]);
    }
    let img = image::DynamicImage::ImageRgb8(im);
    let mut buf = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut buf),
        image::ImageFormat::Jpeg,
    )
    .expect("encode fixture");
    buf
}
