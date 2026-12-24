# amrender-rs

CLI Rust clean-room untuk membaca preset Alight Motion dan, pada tahap berikutnya, merendernya menjadi MP4 dengan media pilihan pengguna.

Proyek ini ditulis dari nol. Kode dan aset dari am-render, node_modules, dan am web tidak disalin ke sini. Perilaku yang dituju sederhana: inspeksi preset, kenali slot media yang bisa diganti, lalu render video.

## Status tahap ketujuh belas (prioritas efek Pak Ko Di dan audio MP4)

Sudah bisa:

- Membaca berkas `project.xml` preset Alight Motion.
- Menampilkan judul, resolusi, resolusi ekspor, durasi, FPS, jumlah scene, slot media unik, dan ada atau tidaknya audio.
- Menghitung slot media dari referensi `fillImage` unik pada shape dengan `fillType="media"`.
- Menyusun rencana render dan argumen ffmpeg dasar.
- Memakai preset dari tautan alight.link dan alight.page.link: redirect diikuti sampai halaman share, lalu XML proyek dan daftar medianya diambil lewat layanan publik am web (https://am.zervida.my.id/), layanan yang sama yang dipakai paket am-render, dan diinspeksi. Jadi preset link bisa dipakai, hanya saja pengambilan paketnya lewat layanan tersebut, bukan langsung dari Alight Motion.
- Mengunduh paket ZIP atau XML preset dari URL https publik langsung, mengekstrak XML proyek dan daftar asetnya di memori, lalu menginspeksinya. Paket ZIP lokal juga bisa diinspeksi.
- Menghormati proxy dari environment (HTTPS_PROXY dan sejenisnya) saat mengambil URL.
- Membaca gambar QR (png, jpg, webp) dan menginspeksi payload-nya bila payload berupa URL https, XML preset, atau base64 berisi paket ZIP atau XML.
- Perintah `prepare` mengunduh aset paket ke folder kerja (`assets/`), menulis `project.xml` dan `manifest.json`, dengan batas 64 MB per aset dan 256 MB total, nama berkas aman, dan laporan aset berhasil atau gagal.
- Ganti slot foto lewat `prepare --replace 1=foto.jpg` atau perintah `replace`: gambar divalidasi bisa dibaca, disalin ke `replacements/`, dan dicatat di manifest. `inspect --workdir <folder>` menampilkan slot yang sudah diganti.
- Perintah `frame --time-ms` merender PNG scene pada timestamp tertentu lewat jalur yang sama dengan video: timing, transformasi, efek, blending, shape, dan teks ikut dirender.
- Parser membaca layer dari XML preset: jenis (shape, text, nullobj, embedScene, audio), waktu mulai dan selesai, urutan tumpukan, parent null object, scene bersarang di dalam embedScene, rujukan media, dan keyframe transformasi location, scale, rotation, dan opacity. Interpolasi antar keyframe mengikuti easing yang tertulis (linear, cubicBezier, elastic, elasticStep, bounce, cyclic, step, random, reverse, dan varian nama lama elastic_steps, steps, reversed) dengan rumus asli dari bedah APK Alight Motion dan easing keyframe akhir segmen yang mengatur segmen menuju keyframe itu, lihat docs/rea-alight-motion-apk.md tahap 2 dan 4. Bagian yang belum terbaca di bedah itu memakai pendekatan standar yang ditandai di kode: badan smoothstep Step, simplex dan faktor attenuation Random, remap skew dan pemaksaan ujung Cyclic. `inspect` menampilkan jumlah layer per jenis, rentang waktu layer media per slot, dan jumlah keyframe transformasi.
- Perintah `render --workdir <folder>` merender MP4 dasar dari folder kerja hasil prepare. Bila project.xml memuat layer media dengan timing, render memakai rentang waktu layer nyata dan transformasi dasar yang diinterpolasi, termasuk transformasi parent. Bila timing tidak tersedia, render jatuh kembali ke pembagian rata antar slot dengan zoom perlahan dan crossfade, dan mode itu dicetak di output. Frame RGB24 di-pipe ke ffmpeg, encode H.264 yuv420p, trek audio preset di-mux sebagai AAC bila ada, termasuk aset yang dirujuk elemen audio XML apa pun mime-nya, misalnya berkas MP4 berisi trek AAC bermime video/mp4. Opsi `--height` dan `--fps` bisa diturunkan untuk uji cepat. Ini pendekatan jujur, bukan render scene Alight Motion.
- Hasil resolusi tautan share menyimpan ID paket, metadata paket, daftar project di dalam paket, dan nama XML yang terpilih. `inspect` menampilkan daftar project itu dengan tanda [terpilih], dan `inspect --project <nama berkas|nama tanpa .xml|indeks>` serta `prepare --project ...` memilih project lain di paket yang sama lewat query `project=` layanan am web. Tanpa opsi itu perilaku lama tidak berubah. Opsi `--project` pada berkas lokal atau URL berkas langsung ditolak dengan error jelas.
- Error HTTP dari layanan am web dilaporkan terstruktur: pesan dari body JSON `{ error }` dibaca, statusnya dibedakan (400 input tidak valid, 404 tidak ditemukan, 429 rate limit beserta header `Retry-After` bila ada, 502 sampai 504 gangguan layanan atau sumber). Jalur unduhan aset memakai pelaporan yang sama.
- Hasil resolusi tautan share di-cache 24 jam, dikunci dari URL ternormalisasi plus selector project, supaya inspect dan prepare berikutnya tidak memukul layanan am web lagi dan risiko kena rate limit 60 permintaan per menit turun. Output menyebutkan sumber resolusi: segar dari layanan, dari cache beserta umurnya, atau cache basi dengan peringatan bila pengambilan ulang gagal karena jaringan, 429, atau 502 sampai 504. Error 400 dan 404 tidak ditutupi cache basi. Byte aset paket juga di-cache berdasarkan ID paket, nama, dan ukuran, jadi prepare ulang menyalin aset dari cache dan menandainya di laporan serta manifest.
- Perintah `cache stats` menampilkan isi folder cache (jumlah dan ukuran entri resolusi, cache aset, entri tertua dan terbaru, berkas asing), dan `cache prune` membersihkannya. Prune bawaan menghapus entri lebih tua dari 7 hari, bukan 24 jam, karena cache basi masih berguna sebagai fallback saat layanan am web kena rate limit atau gangguan. Opsi `--older-than-days`, `--max-size-mb` (buang tertua lebih dulu), `--all`, dan `--dry-run` tersedia. Hanya berkas berpola nama cache kita sendiri yang dihapus, berkas asing dan symlink tidak disentuh, dan folder berbahaya seperti root atau folder home persis ditolak.
- Perintah `doctor` mendiagnosis lingkungan lokal untuk render: versi program dan platform, ffmpeg beserta encoder libx264 dan AAC yang benar-benar dipakai render, ffprobe, folder cache dan kemampuan tulisnya beserta ringkasan isinya, font sistem pengganti untuk teks, jumlah core dan thread render, dan folder sementara. Bawaan tanpa jaringan. `--online` menambah satu permintaan ringan ke manifest publik layanan am web, kegagalannya peringatan saja karena jalur XML, ZIP, dan QR tetap jalan. `--json` mengeluarkan hasil yang sama sebagai JSON. Kode keluar bukan nol hanya bila ada pemeriksaan kritis yang gagal, misalnya ffmpeg tidak ada atau encoder wajib hilang, peringatan saja tetap 0. Doctor tidak memasang apa pun dan tidak menghapus isi cache.
- Slot media di output `inspect` membawa ID stabil berbentuk `slot-1`, `slot-2`, dan seterusnya, sama dengan nomor slot yang dipakai `prepare --replace` dan perintah `replace`.
- Parser membaca layer non-media: shape warna dan gradien (fillColor, size, cornerRadius, jenis shape), teks (isi content, font, ukuran, wrapWidth, align, border, shadow), dan rantai embedScene pemilik tiap layer. `inspect` menampilkan inventaris layer non-media dan daftar teksnya. Renderer menggambar shape warna dan gradien sebagai konten scene mengikuti timing, urutan tumpukan, transformasi, opacity, dan efek yang sudah ditafsirkan, termasuk isi embedScene bersarang dengan pemetaan waktu lokalnya. Shape warna ber-efek penyesuaian di atas media diperlakukan sebagai lapisan penyesuaian. Teks digambar dengan font sistem pengganti per platform (lihat urutan pencarian font di bawah) dan penggantiannya dicatat di output render, karena font preset tidak ikut dalam paket.
- Render digambar paralel per batch frame (thread dari paralelisme mesin dibatasi 8, bisa diatur lewat AMRENDER_THREADS 1 sampai 16) dan ditulis berurutan ke ffmpeg. Parameter efek wavewarp2 dan swirl4 dihitung sekali per layer dan frame, LUT exposure dan lift di-cache menurut parameternya, sampling bilinear dan komposit piksel membaca slice mentah, channel transformasi disampel tanpa alokasi Vec, mask teks di-cache sebagai Arc, dan indeks parent layer dibangun sekali per render. AMRENDER_PROFILE=1 mencetak profil waktu per kategori (media, lapisan penyesuaian, shape, teks, tulis ffmpeg) di catatan render. Pada preset Lugu v3 720p 30 FPS waktu render turun dari 68,0 detik menjadi 35,3 detik dengan MP4 identik byte-per-byte.
- Parser membaca elemen `effect` dan properti anaknya beserta keyframe propertinya. `inspect` menampilkan inventaris efek teratas: ID, jumlah kemunculan, keyframe, jenis layer pemakai, dan nama properti. Renderer menafsirkan dua puluh enam jenis efek inventaris preset nyata sebagai pendekatan dengan parameter dan keyframe dari XML: tile, oscillate3, exposure, fade, motionblur4 (sampel subframe temporal adaptif), lift, wavewarp2 (m1 spacing frekuensi ruang, m2 magnitude persen ternormalisasi, arah geseran a1d+a2d, damping dan dampingSpace, mengikuti definisi resmi bedah APK, dua wavewarp bertumpuk diterapkan berurutan), flip3, shake2, spin, swirl4, warpblur, motionblur versi lama 1 sampai 3 (parameter resmi identik dengan motionblur4 menurut definisi efek bedah APK, dipetakan ke jalur subframe yang sama), gaussianblur (pass pasca tiga box blur pada lapisan backing elemen, sigma mengikuti rumus kernel definisi resmi dari diagonal output), circularripple2 (pass pasca riak radial pada backing mengikuti definisi resmi: centerPoint per seribu x terbalik, redaman smoothstep radius dalam-luar, amplitudo setengah strength, tengah layer dianggap tengah kanvas), fourcolorgradient (empat warna di koordinat layerNorm dengan bobot smoothstep definisi resmi, pembilang berpangkat 1/blend dan penyebut tanpa pangkat, tile overdraw shape digambar ke kotak pembatas layar diperluas 1,5 kali sebagai pendekatan backing), wipe2 (mask alpha pita start sampai end sepanjang angle dengan feather smoothstep, tanda arah dan ruang koordinat pendekatan), pixelate2 (sel size piksel preset dengan stretch, offset, dan angle, vignette penggelapan pangkat tiga menurut jarak dari sudut sel, threshold ambang alpha, dan saturation penskalaan warna dan alpha, mengikuti definisi resmi bedah APK), transform (scale, angle, dan offset per lima ratus mengelilingi tengah, alpha pengali hasil, maskToLayer, fill komposit warna asal, dan sample, mengikuti definisi resmi), lumakey versi 1 sampai 3 (matte luminansi dengan rumus feather per versi dari definisi resmi bedah APK: lumakey3 dot Rec.709 atau seragam dengan pita transisi bergeser lowThreshold*feather, lumakey2 dan versi pertama panjang vektor warna, invert), dan swing versi 1 dan 2 (ayunan rotasi sinusoidal di antara a1 dan a2 derajat sebesar freq siklus per detik, type segitiga dan kotak pendekatan), termasuk wipe2, pixelate2, transform, dan lumakey pada shape penyesuaian. Shape penyesuaian bekerja di backing berisi konten shape: lift adalah Copy Background yang menyalin komposisi di bawah termask alpha konten sebesar fill, efek berikutnya berurutan pada backing, dan opacity elemen diterapkan sesudah efek saat komposit, jadi opacity memudar melemahkan hasil penyesuaian. Dengan itu seluruh efek preset uji Pak Ko Di tertafsirkan dan output render melaporkan tidak ada efek belum ditafsirkan dari preset itu. Efek ber-atribut hidden dilewati renderer seperti jalur render aplikasi. Efek di luar inventaris itu yang belum ditafsirkan dilaporkan jelas di output render, bukan diam-diam diabaikan.
- Parser membaca atribut `blending` elemen jadi 29 mode resmi Alight Motion dari bedah APK (normal, multiply, screen, mask, clipping-mask, exclude, dan 24 mode pass efek lainnya), id tak dikenal dipertahankan apa adanya. `inspect` menampilkan inventaris blending beserta tanda belum ditafsirkan untuk exclude dan id tak dikenal. Renderer mengikuti urutan pass asli: elemen ber-blending bukan normal, elemen yang diikuti clipping mask, atau elemen berefek dengan opacity di bawah 1 digambar ke lapisan backing dengan konten opacity 1 beserta efek visualnya berurutan, clipping mask berikutnya memotong alpha backing sesudah elemen dasar dan efeknya, lalu opacity elemen diterapkan sesudah efek dan hasilnya di-blend melawan komposisi di bawah dengan rumus blend baku industri yang ditulis sendiri (multiply, screen, overlay, darken, lighten, color dodge dan burn, hard dan soft light, difference, exclusion, vivid, linear, dan pin light, hue, saturation, color, luminance, lighter dan darker color, subtract, divide, soft-overlay). Subtract, divide, dan soft-overlay masih pendekatan belum terverifikasi terhadap shader aslinya. Mode exclude dan id tak dikenal digambar normal dan dilaporkan belum ditafsirkan di output render.
- Geometri konten media mengikuti properti `size` shape sebagai setengah bentang dari tengahnya: skala efektif adalah skala transformasi kali 2 * size / dimensi preset per sumbu, jadi shape 540x960 berskala 2/3 pada kanvas 720x1280 tepat menutupi kanvas. Atribut `locallyApplied` pada elemen efek terbukti warisan format dari bedah APK tahap 3: aplikasi versi 5 mem-parsing dan menuliskannya kembali tetapi tidak membacanya di jalur render, jadi renderer mengabaikannya sama seperti aplikasi.

Belum bisa:

- Mengambil berkas paket langsung dari Alight Motion tanpa perantara. Preset link tetap bisa dipakai lewat layanan am web seperti tertulis di atas, tetapi halaman share Alight Motion sendiri hanya memuat metadata publik, sedangkan berkas paketnya membutuhkan autentikasi aplikasi Alight Motion, dan proyek ini tidak mengakali autentikasi tersebut. Bila layanan am web menolak atau sedang tidak tersedia dan tidak ada cache basi yang boleh dipakai, inspect tautan share berhenti dengan pesan jelas. Cache mengurangi panggilan ke layanan itu, bukan menghapus ketergantungannya. Jalur QR, XML, dan ZIP tidak bergantung pada layanan itu.
- Memastikan format payload QR 5MB Alight Motion yang sebenarnya. Belum ada contoh gambar QR nyata di workspace, jadi jalur QR baru teruji dengan fixture sintetis buatan sendiri. Payload yang tidak dikenali berhenti dengan error jelas yang memuat cuplikan payload untuk pemetaan berikutnya.
- Mengunduh aset dari paket ZIP lokal atau URL ZIP: daftar asetnya terbaca, tetapi berkas di dalam ZIP belum diekstrak ke folder kerja. Jalur unduh aset yang teruji adalah daftar aset hasil fetch tautan share.
- Merender seluruh efek dan mask Alight Motion yang sebenarnya. Render saat ini memakai timing, transformasi dasar, tafsiran pendekatan dua puluh enam jenis efek inventaris preset nyata, shape warna dan gradien, teks dengan font sistem pengganti, serta blending dan urutan pass mengikuti perilaku asli dari bedah APK, tetapi geometri layer di luar size setengah bentang media, stop gradien asli, font asli preset, rotasi glyph teks, efek di luar inventaris itu, mask selain clip mask teks dan clipping mask, mode exclude, dan rumus subtract, divide, serta soft-overlay yang masih pendekatan belum ditiru persis, jadi hasilnya tidak sama dengan hasil Alight Motion. Easing sudah memakai rumus asli dari bedah APK, kecuali bagian pendekatan yang disebut di atas.

## Cara menjalankan

Pastikan Rust dan Cargo tersedia. Di VM ini toolchain ada di `~/.cargo/bin`, jadi tambahkan ke PATH bila perintah `cargo` belum ditemukan:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Inspeksi fixture sintetis:

```bash
cargo run -- inspect fixtures/synthetic-preset.xml
```

Inspeksi XML preset nyata:

```bash
cargo run -- inspect /path/ke/project.xml
```

Inspeksi paket ZIP lokal atau URL paket publik:

```bash
cargo run -- inspect /path/ke/paket.zip
cargo run -- inspect https://contoh.com/paket-preset.zip
```

Inspeksi gambar QR preset:

```bash
cargo run -- inspect fixtures/synthetic-qr.png
cargo run -- inspect /path/ke/qr-preset-5mb.png
```

Fixture QR di atas sintetis dan berkas PNG-nya tidak ikut terbit di
repo ini; buat ulang dengan `cargo run --example make_qr_fixture`
sebelum menjalankan contoh inspect di atas. Untuk menguji QR 5MB nyata, kirim gambar QR
preset Alight Motion apa adanya (png, jpg, atau webp, jangan dipotong)
ke joko, lalu jalankan inspect pada berkas itu. Bila payload-nya belum
dikenali, pesan error memuat cuplikannya dan formatnya dipetakan dari
contoh nyata tersebut.

Inspeksi tautan share. Redirect diikuti sampai halaman share, lalu XML
proyek dan daftar medianya diambil lewat layanan publik am web:

```bash
cargo run -- inspect https://alight.link/kodepreset
```

Paket yang berisi lebih dari satu project bisa dipilih project-nya,
nama berkas, nama tanpa `.xml`, atau indeksnya diteruskan apa adanya
ke layanan am web:

```bash
cargo run -- inspect https://alight.link/kodepreset --project nama-project
cargo run -- prepare https://alight.link/kodepreset --workdir kerja --project 0
```

Cache resolusi tautan share aktif secara bawaan dengan TTL 24 jam.
Foldernya dipilih berurutan dari `--cache-dir`, variabel lingkungan
`AMRENDER_CACHE_DIR`, lalu folder cache pengguna (`~/.cache/amrender-rs`
di Linux, `~/Library/Caches/amrender-rs` di macOS,
`%LOCALAPPDATA%\amrender-rs\cache` di Windows), dengan folder sementara
sistem sebagai fallback bila folder pengguna tidak diketahui. Isi cache
memuat XML preset dan URL aset, jadi foldernya jangan dibagikan
sembarangan.

```bash
cargo run -- inspect https://alight.link/kodepreset --cache-dir folder-cache
cargo run -- inspect https://alight.link/kodepreset --no-cache
cargo run -- inspect https://alight.link/kodepreset --refresh
cargo run -- prepare https://alight.link/kodepreset --workdir kerja --refresh
```

`--no-cache` tidak membaca dan tidak menulis cache resolusi maupun
cache aset. `--refresh` memaksa ambil ulang dari layanan lalu
memperbarui cache, cache lama tetap jadi cadangan dengan peringatan
bila pengambilan ulang gagal karena gangguan sementara.


Melihat dan membersihkan cache:

```bash
cargo run -- cache stats
cargo run -- cache prune --dry-run
cargo run -- cache prune
cargo run -- cache prune --older-than-days 30 --max-size-mb 500
cargo run -- cache prune --all
cargo run -- cache stats --cache-dir folder-cache
```

`cache prune` tanpa opsi menghapus entri lebih tua dari 7 hari. Ambang
itu sengaja lebih lama dari TTL segar 24 jam, karena entri basi masih
jadi cadangan bila pengambilan ulang gagal karena jaringan, rate limit
429, atau gangguan layanan. `--dry-run` hanya menampilkan rencana.
Hanya berkas berpola nama cache amrender-rs sendiri di folder cache
dan subfolder `assets/` yang dihapus satu per satu, berkas asing dan
symlink dilewati dan dilaporkan, folder cache tidak pernah dihapus
rekursif. `--cache-dir` yang menunjuk root filesystem atau folder
home persis ditolak demi keamanan.

Memeriksa lingkungan lokal sebelum render:

```bash
cargo run -- doctor
cargo run -- doctor --online
cargo run -- doctor --json
cargo run -- doctor --cache-dir folder-cache
```

`doctor` tanpa opsi memeriksa semuanya secara lokal tanpa jaringan:
ffmpeg dan encoder libx264 serta AAC, ffprobe, folder cache, font
sistem pengganti, CPU dan thread render, dan folder sementara. Tiap
pemeriksaan berstatus OK, PERINGATAN, atau GAGAL, dan yang tidak OK
disertai saran perbaikan. Kode keluar bukan nol hanya bila ada
kegagalan kritis, peringatan saja tetap 0, jadi perintah ini aman
dipakai sebagai gerbang di skrip. `--online` menambah satu permintaan
ringan ke manifest publik layanan am web untuk memeriksa jalur tautan
share, tanpa melakukan resolusi preset. `--json` mengeluarkan hasil
yang sama sebagai JSON untuk diparse mesin.

Urutan pencarian font sistem pengganti untuk teks, varian bold sans
didahulukan dan setiap kandidat diverifikasi bisa diparse sebelum
dipilih. `AMRENDER_FONT` selalu pertama bila diatur; bila berkasnya
tidak ada, ekstensinya bukan .ttf/.otf, atau tidak bisa diparse,
pencarian lanjut ke kandidat sistem, tidak berhenti di situ. Berkas
koleksi .ttc tidak dipilih.

- Windows: folder `Fonts` di bawah `WINDIR` atau `SystemRoot`
  (fallback `C:\Windows\Fonts`), lalu folder font pengguna
  `%LOCALAPPDATA%\Microsoft\Windows\Fonts`. Nama berkas yang dicoba:
  arialbd, segoeuib, calibrib, tahomabd, verdanab, lalu varian
  regularnya arial, segoeui, calibri, tahoma, verdana, semuanya .ttf.
- macOS: `/System/Library/Fonts/Supplemental/`, `/Library/Fonts/`, dan
  `~/Library/Fonts/` untuk Arial Bold, Verdana Bold, Tahoma Bold, lalu
  `/System/Library/Fonts/SFNS.ttf`, lalu varian regularnya.
- Linux: Noto Sans Bold, DejaVu Sans Bold, Liberation Sans Bold, Noto
  Sans Regular, DejaVu Sans, urutan yang sama seperti sebelumnya.

Daftar kandidat Windows dan macOS teruji sebagai daftar dari test di
Linux, tetapi belum teruji di mesin Windows atau macOS sungguhan.
Doctor memakai pencarian yang sama dan melaporkan font yang akhirnya
dipakai sebagai font sistem pengganti, bukan font asli preset.

Menyiapkan folder kerja, mengganti slot, dan membuat frame statis:

```bash
cargo run -- prepare https://alight.link/kodepreset --workdir kerja --replace 1=foto.jpg
cargo run -- replace --workdir kerja --slot 2 --file foto2.jpg
cargo run -- inspect https://alight.link/kodepreset --workdir kerja
cargo run --release -- frame --workdir kerja --out frame.png --height 720 --time-ms 1500
```

Perintah `frame` memakai jalur scene yang sama dengan video: timing, transformasi,
efek, blending, shape, dan teks ikut dirender pada `--time-ms`.

Render satu langkah (butuh ffmpeg), workdir sementara dibuat dan dibersihkan otomatis:

```bash
cargo run --release -- render fixtures/visual-regression.xml --media foto.jpg --res 720 --fps 30 --out hasil.mp4
cargo run --release -- qr fixtures/synthetic-qr.png
```

`--media` dipetakan menurut urutan `slot-N` hasil inspect. Jalur ini memakai
opsi cache dan project yang sama dengan prepare. Slot video belum didukung.
Panduan agent CLI tersedia di `SKILL.md`.

Render MP4 dasar dari folder kerja hasil prepare (butuh ffmpeg):

```bash
cargo run --release -- render --workdir kerja --out hasil.mp4 --height 720 --fps 30
```

Build release disarankan untuk render, build debug jauh lebih lambat.
Jumlah thread penggambar frame mengikuti paralelisme mesin (maksimum 8)
dan bisa diatur lewat AMRENDER_THREADS, misalnya AMRENDER_THREADS=1
untuk render satu thread. AMRENDER_PROFILE=1 menambahkan profil waktu
per kategori ke catatan render.
Render posisi lama `render <project.xml>` hanya menampilkan rencana dan
mengarahkan ke alur prepare lalu render --workdir.

Bandingkan frame aktual dengan PNG referensi secara deterministik:

```bash
cargo run --example compare_frames -- actual.png reference.png --max-mae 8
cargo run --release --example benchmark_frame -- kerja 1000 720 20
```

Output JSON memuat `mae_rgba` serta `max_error`; perintah gagal bila MAE
melewati batas. Simpan fixture dan PNG referensi yang hak pakainya jelas di
luar `.gitignore`, lalu jalankan perintah ini dalam CI.

`benchmark_frame` menerima workdir, waktu milidetik, tinggi output, dan jumlah
iterasi. Pengukuran termasuk baca XML/media, render, encode PNG, dan I/O;
bukan FPS playback atau throughput render video. Fixture clean-room
`fixtures/visual-regression.xml` diuji oleh `tests/visual_regression.rs`:
frame timestamp sama harus identik, timestamp berbeda harus berubah.
Ini uji determinisme, bukan bukti kesamaan dengan Alight Motion.

## Test dan build

```bash
cargo test
cargo build
```

## Struktur proyek

```text
src/main.rs      CLI inspect dan render
src/lib.rs       pintu masuk library
src/model.rs     tipe data preset, layer, keyframe, dan efek
src/effects.rs   tafsiran efek inventaris preset nyata, termasuk motion blur
src/blend.rs     29 mode blending elemen dan rumus blend per piksel baku
src/parser.rs    parser XML preset berpohon tanpa dependency eksternal
src/fetch.rs     pengambil preset dari URL publik dan ekstraksi paket ZIP
src/cache.rs     cache resolusi tautan share, cache byte aset, statistik dan prune cache
src/doctor.rs    diagnosis lingkungan lokal: ffmpeg, encoder, ffprobe, cache, font, CPU
src/qr.rs        dekode gambar QR dan klasifikasi payload-nya
src/render.rs    render MP4 dari folder kerja, scene timing nyata atau pembagian rata
src/workspace.rs folder kerja, unduh aset, manifest, ganti slot, frame statis
fixtures/        fixture XML sintetis untuk test
tests/           integration test parser
docs/            catatan format dan batas verifikasi
```

## Catatan format

Parser XML sengaja kecil dan tidak memakai dependency eksternal. Pengambilan URL memakai ureq, ekstraksi ZIP memakai crate zip, dekode gambar memakai crate image, dekode QR memakai rqrr, dan raster teks memakai ab_glyph dengan font sistem. Ia membaca atribut elemen yang relevan untuk inspeksi, bukan seluruh semantik animasi Alight Motion. Detail bagian yang sudah terverifikasi dari preset nyata dan bagian yang masih perlu diuji ada di `docs/format-notes.md`.

## Lisensi

MIT.
