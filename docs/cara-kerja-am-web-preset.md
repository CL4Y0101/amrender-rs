# Cara kerja halaman AM Preset Player (am web)

Penyelidikan read-only 24 Desember 2026 atas
https://am.zervida.my.id/runtime/preset.html, dari HTML halaman yang
dikirim Aditya, header aset publiknya, dokumentasi publik runtime, dan
peta API di `public-api-map.md`. Kode mereka tidak disalin, tidak ada
akun dibuat, tidak ada kredensial dicatat. Tiap bagian memisahkan
observasi, tafsiran, dan yang belum diketahui.

## 1. Aset yang dimuat halaman

Observasi dari HTML dan header respons:

| Aset | Ukuran | Peran |
| --- | --- | --- |
| `preset.html` | sekitar 209 KB, CSS inline sekitar 109 KB | Kerangka UI lengkap: panggung preview, tab Proyek/Media/Teks/Layer/Ekspor, timeline, dialog. Gaya dan struktur UI ditulis langsung di HTML, bukan berkas terpisah. `Cache-Control: no-store`. |
| `assets/preset-WQG2OWLC.js` | 527.462 byte | Bundle utama aplikasi halaman, nama ber-hash dan `immutable` setahun. Isinya logika UI plus mesin runtime yang menggambar preset. |
| `vendor/nanovg.umd.js` | 365.934 byte | NanoVG versi web, menggambar vektor dan teks di canvas. Sama seperti aplikasi Android yang memakai NanoVG native. |
| `cloud-render.js?v=3` | 24.298 byte | Jalur render cloud, terpisah dari bundle utama, tidak di-cache. |
| `/pwa/boot` | tidak terukur, koneksi ditutup saat HEAD | Boot PWA. Halaman punya manifest, ikon, dan mode aplikasi. |
| Cloudflare Web Analytics beacon | kecil | Analitik kunjungan, bukan bagian fungsi preset. |

Tidak ada worker, wasm, atau modul ES yang dirujuk langsung dari HTML.
Skrip dimuat sebagai classic script. Shader tidak dirujuk sebagai
berkas terpisah dari HTML, jadi kemungkinan besar tertanam di bundle
utama dan dimuat malas per efek dari aset runtime, sesuai dokumentasi
bahwa aset efek, shape, dan font dimuat otomatis sesuai scene.

Tafsiran: halaman ini aplikasi satu berkas HTML plus satu bundle
besar, pola yang memudahkan mereka memperbarui UI tanpa build pipeline
publik. Hash pada nama bundle dan cache immutable menunjukkan bundler
dipakai untuk JavaScript-nya, sedangkan HTML dan CSS dirawat manual.

## 2. Alur tempel link sampai preview jalan

Observasi dari UI, dokumentasi, dan endpoint yang sudah kita pakai:

1. Pengguna menempel link share, atau halaman dibuka dengan parameter
   `?alight=...`, atau mode simple/instant lewat `?mode=simple`.
   Sumber lain yang diterima UI: XML tempel langsung, berkas seret
   lepas (XML, foto, video, audio), Google Drive, TikTok, YouTube.
2. Link share diselesaikan server mereka lewat endpoint publik
   `/api/project-xml` atau `POST /api/link`, mengembalikan XML project,
   metadata paket, daftar project, dan daftar media dengan URL unduhan
   di `/api/link/:packageId/media/:name`. Ini jalur yang sama yang
   dipakai amrender-rs.
3. XML di-parse di browser, media paket diunduh dari server mereka,
   font yang dirujuk scene dimuat, lalu scene digambar ke canvas
   `#view` dan playback jalan dengan `requestAnimationFrame`.
4. Audio preview mengikuti timing layer, dapat dibatasi kebijakan
   autoplay browser sampai ada interaksi.

Yang belum diketahui: bagaimana server mereka mengambil paket dari
balik gerbang App Check Play Integrity Alight Motion. Dari bedah APK
kita tahu aplikasi resmi memakai Firebase callable
`requestProjectDownload` plus App Check, dan permintaan luar kena 403.
Cara layanan ini melewatinya tidak dipublikasikan dan tidak kita
selidiki lebih jauh.

## 3. Preview dan ekspor di browser

Observasi:

- Preview: canvas WebGL (WebGL2 bila tersedia, WebGL1 fallback),
  canvas debug terpisah di atasnya untuk mode debug visual, resolusi
  preview dapat diturunkan tanpa mengubah ukuran project. Timeline
  layer digambar dengan canvas penggaris plus DOM untuk blok layer.
- Ekspor video di browser memakai WebCodecs bila tersedia, fallback
  modul ekspor yang dimuat malas. Opsi terdokumentasi: fps sampai 120,
  tinggi atau sisi pendek, kualitas, codec h264/h265, audio, rentang
  waktu, progres, dan pembatalan.
- Ekspor frame PNG memakai jalur render yang sama dengan preview.
- Ada `cloud-render.js` terpisah dan UI menyebut ekspor butuh FFmpeg
  pada sebagian jalur, jadi sebagian ekspor dapat dialihkan ke server
  mereka. Rincian kapan jalur cloud dipilih belum diketahui dari luar.
- Penyimpanan lokal: PWA dengan manifest dan boot script. Apakah
  project atau media disimpan di IndexedDB belum teramati dari HTML,
  tidak ada rujukan langsungnya di markup.

Mode simple lawan biasa: mode simple menyembunyikan sebagian besar UI
dan menampilkan input link serta ganti media saja, diaktifkan lewat
parameter URL. Mode biasa membuka lima tab lengkap. Keduanya mesin
yang sama, beda permukaan UI.

## 4. Cara mengedit bekerja

Observasi dari UI dan API publik runtime:

- Ganti slot: `applyMedia` mengganti media slot, ada crop, remove
  background, upscale, enhance, dan AI editor di UI. Empat terakhir
  adalah layanan tambahan, bukan bagian mesin render.
- Edit teks: `setText` mengganti isi layer teks, cari font lewat
  endpoint font search same-origin.
- Timeline layer: daftar layer dengan blok waktu, keyframe, bookmark,
  buka grup embedScene, sembunyikan layer, panel info berisi efek dan
  parameternya, impor layer dari preset lain.
- API publik menyediakan mutasi state: visibility, volume, transform,
  timing, saklar efek, parameter efek, tambah dan hapus efek.

Tafsiran: perubahan disimpan sebagai state scene di memori runtime,
bukan ditulis balik ke XML asal, karena API-nya berbentuk mutasi
objek layer dan tidak ada endpoint simpan project yang terdokumentasi.
Ekspor membaca state yang sama. Apakah ada fitur simpan project ke
akun mereka belum diketahui, UI punya menu akun dan endpoint
`/api/auth/me` serta `/api/auth/logout` dirujuk di HTML, jadi ada
sistem akun, tetapi isinya tidak kita masuki.

## 5. Pembagian kerja browser, server, dan Alight Motion

- Browser pengguna: parse XML, seluruh preview, pengeditan, ekspor
  WebCodecs, dan sebagian besar beban GPU. Ini sebabnya preview
  mereka mulus di HP yang punya GPU, dan lambat di mesin kita yang
  memakai llvmpipe.
- Server mereka: resolusi link share dan penyediaan media paket,
  Drive XML/media, TikTok dan YouTube audio, Preset Finder, pencarian
  media dan font, akun, analitik, dan kemungkinan render cloud.
- Layanan Alight Motion: sumber paket preset dan font. Server mereka
  menjadi perantara yang mengambilnya, dengan cara yang tidak
  dipublikasikan.

Ketergantungan kritisnya satu: tanpa server mereka, link share tidak
bisa diselesaikan, sama seperti jalur link amrender-rs sekarang.
XML, ZIP, dan QR adalah jalur mandiri.

## 6. Pelajaran buat amrender-rs

Layak ditiru polanya nanti:

1. Mode simple terpisah dari mode lengkap. Pengguna awam cuma tempel
   link, ganti foto, ekspor. Ini keputusan UI terbaik mereka.
2. Satu mesin, banyak permukaan: CLI, browser, dan Node memakai
   kontrak project yang sama. Kita bisa meniru dengan inti Rust yang
   sama untuk CLI dan WebAssembly.
3. Preview resolusi rendah yang dapat diturunkan, ekspor resolusi
   penuh, jalur render yang sama untuk frame dan video.
4. State edit sebagai mutasi terstruktur atas model scene, bukan
   mengedit XML mentah.
5. Aset efek dimuat malas per scene, bukan semua di muka.

Tidak perlu ditiru:

1. Remove background, upscale, AI editor, pencarian media, Preset
   Finder, dan klaim Premium. Itu layanan tambahan di luar renderer.
2. Sistem akun untuk fungsi inti. Render preset tidak butuh login.
3. Ketergantungan tunggal pada server sendiri untuk link share tanpa
   jalur mandiri. Kita sudah punya XML, ZIP, dan QR sebagai cadangan,
   pertahankan.
4. HTML monolit 209 KB dengan CSS inline. Untuk UI kita, struktur
   komponen biasa lebih mudah dirawat.

## Yang belum diketahui

- Cara server mereka melewati App Check Alight Motion.
- Kapan ekspor dialihkan ke render cloud dan apa batasnya.
- Apakah project tersimpan di akun atau penyimpanan lokal browser.
- Isi persis bundle utama, termasuk shader dan urutan pass mereka,
  yang memang tidak kita bongkar.
