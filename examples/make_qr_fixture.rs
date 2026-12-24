// Pembuat fixture QR sintetis untuk test offline.
// Jalankan: cargo run --example make_qr_fixture
// Hasil: fixtures/synthetic-qr.png berisi XML preset sintetis kecil.
// Ini BUKAN contoh QR 5MB Alight Motion nyata.
use std::io::Cursor;

fn main() {
    let payload = "<scene title=\"Preset QR Sintetis\" width=\"1080\" \
        height=\"1920\" totalTime=\"10000\" fps=\"30\"></scene>";
    let code = qrcode::QrCode::new(payload.as_bytes()).expect("payload fixture valid");
    let image = code
        .render::<image::Luma<u8>>()
        .min_dimensions(512, 512)
        .build();
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode PNG fixture");
    std::fs::write("fixtures/synthetic-qr.png", bytes.into_inner())
        .expect("tulis fixtures/synthetic-qr.png");
    println!("fixtures/synthetic-qr.png ditulis");
}
