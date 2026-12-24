# Catatan format preset

Dokumen ini memisahkan fakta yang sudah dicek dari hal yang belum terverifikasi. Tujuannya supaya parser tidak diam-diam mengarang perilaku format.

## Terverifikasi dari preset nyata

Contoh nyata yang tersedia di workspace adalah XML hasil inspeksi preset Vynz Lugu v3 pada 24 Desember 2026. Berkas aslinya tidak disalin ke repo ini.

Struktur yang teramati:

- Elemen root adalah `scene`.
- Atribut root mencakup `title`, `width`, `height`, `exportWidth`, `exportHeight`, `totalTime`, dan `fps`.
- Nilai contoh nyata: judul Vynz Lugu v3, resolusi 1080x1920, durasi 20599 ms, dan 60 FPS.
- Elemen `media` mendaftarkan aset dengan atribut `uri` dan `type`.
- Contoh nyata memiliki satu aset audio MPEG dan tiga aset gambar WebP.
- Elemen `audio` memiliki atribut `src`, `startTime`, dan `endTime`.
- Slot gambar muncul sebagai `shape` dengan `fillType="media"` dan `fillImage` yang menunjuk ke URI media.
- Tiga URI gambar unik dirujuk oleh 38 shape media. Karena itu jumlah slot dihitung dari URI unik, bukan jumlah shape.
- Ada scene bersarang untuk komposisi tambahan. Judul dan dimensi utama diambil dari scene pertama.
- Elemen animasi lain yang teramati antara lain `effect`, `transform`, `property`, `kf`, `text`, `nullobj`, dan `embedScene`.

Hasil yang diharapkan dari perintah inspect untuk contoh nyata:

- Judul: Vynz Lugu v3 dengan awalan nama kreator sesuai judul aslinya.
- Resolusi: 1080x1920.
- Durasi: 20,599 detik.
- FPS: 60.
- Slot media: 3.
- Audio: ada, 1 trek.

## Fixture sintetis

`fixtures/synthetic-preset.xml` dibuat sendiri untuk test. Fixture ini meniru struktur atribut yang teramati, tetapi bukan salinan preset nyata dan tidak membawa aset asli.

## Terverifikasi dari tautan share nyata

Dicek 24 Desember 2026 dengan tautan share preset Vynz Lugu v3 dan satu
contoh tautan alight.link publik:

- Tautan alight.link menjawab redirect 302 ke alight.page.link, lalu
  redirect lagi ke halaman alightcreative.com/am/share/u/<uid>/p/<pid>.
- Halaman share adalah HTML statis. Metadata publiknya ada di tag
  og:title dan og:description, contohnya judul preset dan keterangan
  "This Alight Motion package contains 1 project, total 596.6 kb."
- Halaman share tidak memuat tautan unduhan paket. Tombol Import Package
  menunjuk ke URL halaman itu sendiri dan dimaksudkan membuka aplikasi.
- Thumbnail publik dimuat dari Firebase Storage pada prefix
  share/u/<uid>/p/<pid>/ dengan token pada URL thumbnail.
- Objek meta.json pada prefix yang sama ada, tetapi menjawab 403 tanpa
  autentikasi. Daftar objek pada prefix itu juga menjawab 403.
- Kesimpulan: berkas paket di balik halaman share tidak bisa diunduh
  publik hanya dengan URL share. Mengambilnya membutuhkan autentikasi
  aplikasi, dan proyek ini tidak mengakali autentikasi tersebut.
- Jalur yang didukung tanpa layanan pihak ketiga: paket ZIP atau XML dari
  URL https publik langsung, paket ZIP atau XML lokal, dan gambar QR.
  Isi paket ZIP diekstrak di memori, project.xml diutamakan, lalu daftar
  aset ditampilkan saat inspect.

## Jalur tautan share lewat layanan am web

Dipelajari dari perilaku paket am-render 0.2.2 yang dikirim Aditya dan
diverifikasi langsung 24 Desember 2026 dengan tautan share preset Vynz
Lugu v3. Kode Rust di proyek ini ditulis sendiri, tidak menyalin kode
paket tersebut.

- Paket am-render menerima share URL pada loadPreset, lalu mengambil
  proyeknya dari layanan publik am web di https://am.zervida.my.id/.
- Endpoint yang teramati: GET /api/project-xml?url=<URL share terenkode>.
  Responsnya JSON berisi url, xml (XML proyek utuh), packageId, meta
  (judul, keterangan, thumbnail), projects, xmlName, dan media.
- Setiap entri media berisi name, size, mime, dan url unduhan relatif
  berbentuk /api/link/<packageId>/media/<nama>?user=<uid>.
- Contoh nyata menjawab HTTP 200 dengan JSON 128591 byte, XML 114075
  karakter, dan 5 entri media (1 audio, 3 gambar, 1 manifest).
- amrender-rs memakai endpoint yang sama untuk tautan alight.link,
  alight.page.link, dan halaman share alightcreative.com. Redirect
  tautan pendek diikuti dulu sampai halaman share, lalu URL share itu
  yang dikirim ke endpoint di atas.
- Ketergantungan dicatat apa adanya: jalur link bergantung pada layanan
  am web. Bila layanan itu menolak, berubah, atau mati, inspect tautan
  share gagal dengan pesan jelas. Jalur QR, XML, dan ZIP berdiri sendiri
  dan tidak memakai layanan tersebut.
- Diverifikasi lagi 24 Desember 2026 sesudah celah P0 dikerjakan:
  inspect tautan share Lugu v3 menampilkan ID paket, metadata paket,
  dan daftar project (1 project, nama berkas XML-nya berbentuk UUID
  dengan 114075 karakter) dengan tanda terpilih. `inspect --project`
  dengan nama berkas tanpa `.xml` menjawab preset yang sama persis:
  1080x1920, 60 FPS, 20,599 detik, 3 slot, 1 trek audio. Selector
  indeks numerik belum diuji hidup, hanya diteruskan apa adanya ke
  layanan sesuai dokumentasi publiknya, jadi basis indeksnya (mulai 0
  atau 1) belum terverifikasi dari contoh nyata.

## Cache resolusi tautan share

Dibangun dan diverifikasi 24 Desember 2026:

- Hasil resolusi tautan share disimpan sebagai JSON di folder cache,
  berisi XML proyek, packageId, xmlName, projects, meta, daftar aset
  (nama, ukuran, mime, URL), URL sumber, URL final, selector project,
  dan waktu simpan. Kunci berkasnya hash dari URL ternormalisasi plus
  selector, dan isi berkas diverifikasi ulang terhadap URL dan
  selector yang diminta supaya tabrakan hash tidak mengembalikan
  preset yang salah.
- TTL 24 jam, konservatif karena masa berlaku packageId dan URL media
  tidak terdokumentasi, sedangkan media terdokumentasi cache sehari.
  Lewat TTL resolusi diambil ulang. Bila pengambilan ulang gagal karena
  jaringan, 429, atau 502 sampai 504, cache lama dipakai dengan
  peringatan jelas. Error 400 dan 404 tidak ditutupi cache basi.
- Tulis cache atomik lewat berkas sementara lalu rename, berkas cache
  yang rusak atau terlalu besar diabaikan dan diambil ulang, error
  tidak pernah di-cache. Cache hanya untuk jalur tautan share,
  termasuk payload QR berisi tautan share.
- Byte aset di-cache terpisah berdasarkan ID paket, nama, dan ukuran.
  Prepare menyalin aset dari cache bila ukurannya persis sama dan
  menandainya `from_cache` di laporan dan manifest.
- Uji hidup hemat permintaan ke tautan share Lugu v3 dengan folder
  cache sementara: inspect pertama segar dari layanan, inspect kedua
  dari cache, lalu satu `--refresh` segar lagi. Ketiganya menjawab
  preset yang sama persis, 1080x1920, 60 FPS, 20,599 detik, 3 slot,
  1 trek audio.
- Perintah `cache stats` dan `cache prune` dibangun 24 Desember 2026.
  Tata letak yang dikenali: entri resolusi `link-<hash>.json` di root
  folder cache, aset `assets/<hash>-<nama aman>`, dan berkas sementara
  atomik `.<nama>.tmp-<pid>-<nanos>`. Hanya pola itu yang dihitung
  milik kita dan boleh dihapus, berkas asing serta symlink dilewati
  dan dilaporkan, symlink tidak pernah diikuti, folder cache tidak
  dihapus rekursif, dan folder root atau home persis ditolak. Prune
  bawaan menghapus entri lebih tua dari 7 hari supaya cache basi tetap
  jadi fallback gangguan layanan, dengan opsi `--older-than-days`,
  `--max-size-mb` tertua lebih dulu, `--all`, dan `--dry-run`.
  Berkas sementara yang masih di bawah 1 jam tidak dihapus karena
  bisa jadi penulisan sedang berjalan.
- Folder cache berisi XML preset dan URL aset, jadi jangan dibagikan
  sembarangan. Cache mengurangi panggilan ke layanan am web, bukan
  menghapus ketergantungan jalur link kepadanya.

## Jalur QR: terverifikasi sintetis, format nyata menunggu contoh

Dicek 24 Desember 2026. Tidak ditemukan contoh gambar QR 5MB Alight
Motion nyata di workspace, jadi format payload QR nyata belum
terverifikasi dan tidak dikarang di sini.

Yang sudah terverifikasi dengan fixture sintetis buatan sendiri
(fixtures/synthetic-qr.png, dibuat oleh examples/make_qr_fixture.rs):

- Gambar png, jpg, dan webp bisa dibuka, kode QR di dalamnya didekode
  menjadi payload teks.
- Payload XML preset langsung diparse dan diinspeksi.
- Payload URL https diteruskan ke jalur pengambil URL yang sudah ada.
- Payload base64 yang isinya ZIP paket atau XML preset diekstrak.
- Gambar tanpa QR, berkas bukan gambar, dan payload tidak dikenali
  masing-masing berhenti dengan error jelas. Error payload memuat
  cuplikan payload supaya format nyata bisa dipetakan.

Dugaan yang belum terverifikasi, jangan dianggap fakta format:

- Payload QR 5MB nyata mungkin berupa URL, teks terenkode, atau data
  biner terkompresi. Bentuk persisnya hanya bisa dipastikan dari contoh
  gambar QR nyata.
- QR nyata mungkin membawa data preset langsung di dalam gambar, atau
  hanya kunci untuk mengambil paket dari server. Keduanya belum dicek.

Cara memberi contoh nyata untuk uji berikutnya: kirim gambar QR preset
5MB dari Alight Motion apa adanya ke joko, utuh dan tidak terpotong,
lalu jalankan cargo run -- inspect pada berkas gambar itu dan catat
hasil atau cuplikan payload dari pesan errornya di dokumen ini.

## Belum terverifikasi

- Format payload QR 5MB Alight Motion yang sebenarnya, menunggu contoh
  gambar QR nyata dari Aditya.

- Isi meta.json dan nama berkas paket persisnya di storage, karena
  keduanya tertutup autentikasi aplikasi.
- Aturan lengkap menentukan slot yang boleh diganti pada semua jenis preset, termasuk layer tersembunyi, overlay luma, overlay chroma, watermark, video, dan media di scene bersarang.
- Makna persis efek yang ditafsirkan sebagai pendekatan (kedua belas
  jenis inventaris Lugu v3), efek di luar inventaris itu, serta mask
  dan teks. Blending dan urutan pass mengikuti perilaku asli dari
  bedah APK, kecuali semantik exclude, rumus subtract, divide, dan
  soft-overlay, serta mask selain clip teks dan clipping mask yang
  masih pendekatan. Easing memakai rumus asli dari bedah APK
  (docs/rea-alight-motion-apk.md tahap 2), kecuali badan smoothstep
  Step, simplex dan attenuation Random, serta remap skew dan pemaksaan
  ujung Cyclic yang masih pendekatan standar. Arah easing keyframe (melekat pada keyframe awal atau akhir segmen)
  belum terverifikasi; implementasi mengasumsikan melekat pada keyframe
  awal segmen.
- Ekstraksi aset dari paket ZIP lokal atau URL ZIP ke folder kerja.
- Kesamaan hasil render dengan Alight Motion. Render memakai timing,
  transformasi, tafsiran pendekatan efek inventaris, shape warna dan
  gradien, teks font sistem pengganti, serta blending dan urutan
  pass dari bedah APK, tanpa mask penuh atau efek lain preset.

## Keputusan parser tahap pertama

- Slot media adalah URI unik dari `shape` yang terlihat, dengan `fillType="media"` dan atribut `fillImage`.
- Audio dianggap ada bila ada elemen `audio` atau aset `media` bertipe `audio/*`.
- Parser membaca pohon elemen. Layer, timing, dan keyframe transformasi
  ditafsirkan sejak tahap ketujuh; elemen efek dan properti anaknya
  beserta keyframe propertinya dibaca sejak tahap kedelapan.
- Parser tidak memakai dependency eksternal supaya MVP mudah dibangun dan diaudit.

## Folder kerja, aset, dan ganti slot

Diverifikasi 24 Desember 2026 dengan tautan share preset Vynz Lugu v3:

- Perintah prepare mengunduh 5 dari 5 aset paket (1 audio MP3, 3 gambar
  WebP, 1 manifest teks) ke folder assets dengan ukuran persis seperti
  daftar aset layanan, menulis project.xml, dan menulis manifest.json.
- Slot dipetakan ke berkas aset dari nama dasar URI slot, contohnya URI
  amproj:11476..webp terpetakan ke assets/11476..webp. Tiga slot terbaca.
- Penggantian slot 1 dengan gambar uji buatan sendiri tervalidasi,
  tersalin ke replacements/slot-1.png, tercatat di manifest beserta
  dimensinya, dan tampil pada inspect --workdir.
- Frame statis dari gambar pengganti slot pertama menghasilkan PNG
  405x720 untuk target tinggi 720. Ini hanya crop tengah dan resize,
  bukan render scene Alight Motion.
- Batas unduhan: 64 MB per aset, 256 MB total. Nama berkas disanitasi
  menjadi basename aman dan didedupe. Aset gagal dicatat di manifest
  tanpa menghentikan aset lain.

## Render MP4 dasar

Diverifikasi 24 Desember 2026 dengan tautan share preset Vynz Lugu v3,
folder kerja hasil prepare, slot 1 diganti gambar uji buatan sendiri,
render build release pada tinggi 720 dan 30 FPS:

- Output MP4 406x720, 618 frame, durasi video 20,600 detik dan audio
  AAC 20,599 detik menurut ffprobe, codec video H.264, ukuran 1228972
  byte, waktu render terukur 17,2 detik di VM ini. Build debug jauh
  lebih lambat, jadi render memakai build release.
- Pembagian waktu: durasi preset dibagi rata ke 3 slot, tiap slot zoom
  perlahan dari 1,0 ke 1,08 dengan crop tengah menyempit, crossfade
  0,5 detik di akhir tiap segmen kecuali slot terakhir. Pembagian ini
  pendekatan, bukan data timing layer preset, karena semantik keyframe
  dan timing layer belum dipetakan.
- Audio preset di-mux apa adanya sebagai AAC dan dipotong ke durasi
  preset. Penggantian audio dan volume per layer belum ada.
- Error jelas bila ffmpeg tidak ditemukan (bisa diarahkan lewat
  AMRENDER_FFMPEG), folder kerja atau manifest tidak valid, berkas
  gambar slot hilang, atau ffmpeg gagal.
- Hasil ini tidak diklaim sama dengan hasil Alight Motion. Efek,
  transformasi, keyframe, teks, mask, dan blending belum ditiru.

## Layer, timing, dan keyframe

Diverifikasi 24 Desember 2026 dari XML preset Vynz Lugu v3:

- Layer adalah elemen shape, text, nullobj, embedScene, dan audio dengan
  atribut id, label, startTime, dan endTime dalam milidetik. Preset contoh
  memuat 58 layer: shape 43, text 8, nullobj 3, embedScene 3, audio 1,
  dengan 12 layer di scene bersarang di dalam embedScene.
- Layer media scene utama ada 38 shape fillType media yang berurutan
  mengikuti beat: slot 1 sebanyak 17 layer rentang 0 sampai 10415 ms,
  slot 2 sebanyak 11 layer rentang 10400 sampai 15632 ms, slot 3 sebanyak
  10 layer rentang 14566 sampai 18715 ms. Sesudah 18715 ms tidak ada layer
  media aktif; yang aktif shape gradien sampai 20515 ms.
- Atribut parent pada shape media menunjuk id nullobj. Tiga null object
  (Nol 1, Nol 2, Nol 3) membawa keyframe scale, rotation, dan location
  yang menggerakkan shape di bawahnya.
- Transformasi ditulis sebagai elemen transform berisi channel location
  (value x,y,z), scale (value x,y), rotation (value derajat), dan
  opacity (value 0..1). Channel dapat berupa nilai statis pada atribut
  value atau daftar elemen kf dengan atribut t, v, dan e opsional.
- Nilai t keyframe ternormalisasi terhadap durasi layer, umumnya 0..1,
  tetapi preset contoh juga memuat t di luar rentang itu pada sebagian
  shape slot 3, jadi interpolasi menahan nilai di luar keyframe terluar.
- Total keyframe transformasi preset contoh 89: location 6, scale 45,
  rotation 3, opacity 35. Total elemen kf 463, sisanya keyframe properti
  efek yang belum ditafsirkan.
- Easing e yang teramati antara lain cubicBezier dengan empat angka,
  elastic, reverse elastic, dan cyclic. Nama XML dan urutan parameter
  semua easing terkonfirmasi dari bedah APK: linear; cubicBezier p1x p1y
  p2x p2y; elastic stepLength attack decay magnitude; elasticStep
  stepLength magnitude; bounce firstStepLength bounciness; cyclic
  stepLength sharpness skew decay reserved; step stepLength smoothing;
  random frequency magnitude seed attenuation warp tilt; reverse diikuti
  easing dasar, plus varian lama elastic_steps, steps, reversed.
  Rumusnya diimplementasikan dari deskripsi perilaku di
  docs/rea-alight-motion-apk.md tahap 2.
- Properti size vec2 pada shape media bernilai 540x960 atau 540x959,5,
  setengah kanvas, dan efek tile terpasang pada hampir semua shape media.
  Geometri persisnya belum dipastikan, jadi render memperlakukan gambar
  slot menutupi penuh kanvas pada scale 1 sebagai pendekatan.

Asumsi yang belum terverifikasi, jangan dianggap fakta format:

- Easing e diasumsikan melekat pada keyframe awal segmen. Bila ternyata
  melekat pada keyframe akhir, kurva gerak bergeser satu segmen.
- Location bawaan layer tanpa channel location diasumsikan tengah kanvas,
  scale bawaan 1, rotation bawaan 0, opacity bawaan 1.
- Timing layer di scene bersarang adalah waktu lokal scene itu; render
  belum menggambar isi embedScene, jadi teks preset belum tampil.
- Shape warna dan gradien hanya digambar sebagai warna solid fillColor
  bila tidak ada layer media aktif, sebagai pendekatan ekor video.

Render tahap ini diverifikasi dengan preset yang sama, slot 1 diganti
gambar uji gradasi, build release tinggi 720 dan 30 FPS: output MP4
406x720, 618 frame, durasi video 20,600 detik dan audio AAC 20,599 detik
menurut ffprobe, ukuran 1375539 byte, waktu render terukur 19,1 detik.
Mode timing tercetak sebagai timing layer nyata dengan 38 layer media.
Hasil ini tidak diklaim sama dengan hasil Alight Motion.

## Efek teratas

Inventaris diverifikasi 24 Desember 2026 dari XML preset Vynz Lugu v3:
163 elemen efek dalam 12 jenis. Teratas tile 39, lalu oscillate3,
exposure, dan motionblur4 masing-masing 38, lift dan wavewarp2
masing-masing 2, dan fade, flip3, shake2, spin, swirl4, warpblur
masing-masing 1. Hampir semua efek teratas menempel pada 38 shape media
scene utama; satu tile tambahan pada shape warna, fade pada shape media
pertama, flip3 pada embedScene.

Struktur yang teramati:

- Elemen effect membawa atribut id dan locallyApplied. Anaknya elemen
  property dengan atribut name dan type, nilai statis pada atribut
  value, atau daftar elemen kf dengan t, v, dan e opsional, bentuk yang
  sama seperti channel transformasi.
- tile: properti scale, phase, mirror, vertoffs, angle. Pada preset
  contoh scale selalu 1, phase 0, angle 0, vertoffs false, mirror true
  pada 38 shape media dan false pada satu shape warna. Tanpa keyframe.
- oscillate3: properti angle, freq, mag, type, phase, direction. Angle
  berkeyframe 90 ke -90 derajat, mag berkeyframe 65 ke 0, freq selalu
  0,3, phase 0, type dan direction 0. Total keyframe 152.
- exposure: properti exposure, gamma, offset. Exposure berkeyframe
  antara 0 dan 0,2 dengan easing cubicBezier, gamma selalu 1, offset
  selalu 0. Total keyframe 112.
- motionblur4: properti tune, usePos, useScale, useAngle, semuanya
  statis true atau 1. Belum ditafsirkan; blur gerak temporal belum ada
  di renderer CPU tahap ini.
- fade: properti inTime 1,4 dan outTime 0 pada satu shape media,
  locallyApplied true. Satu-satunya efek contoh dengan locallyApplied
  true selain tidak ada; semantik persis atribut itu belum terverifikasi.

Tafsiran renderer tahap ini, semuanya pendekatan yang belum tentu sama
dengan Alight Motion:

- tile membungkus koordinat sumber berulang mengelilingi tengah gambar:
  diputar sebesar -angle, diskalakan 1/scale, digeser phase selebar
  gambar, lalu mirror memantulkan ubin tetangga dan tanpa mirror ubin
  diulang apa adanya. Properti vertoffs belum ditafsirkan.
- exposure dianggap stop EV: pengali cahaya 2^exposure, lalu pangkat
  1/gamma pada nilai ternormalisasi, lalu offset ditambahkan. Dihitung
  lewat tabel lookup 256 nilai per layer.
- oscillate3 dianggap menggeser layer sinusoidal sepanjang arah angle,
  amplitudo mag dalam piksel preset, frekuensi freq siklus per detik
  sejak layer mulai, phase fase awal dalam siklus. Properti type dan
  direction belum ditafsirkan.
- fade dianggap alpha naik linear selama inTime detik dan turun linear
  selama outTime detik.
- Efek yang belum ditafsirkan dilaporkan di output render beserta
  jumlahnya, bukan diam-diam diabaikan. Pada jalur pembagian rata tanpa
  timing, semua efek dilaporkan belum ditafsirkan karena tidak
  diterapkan.

Render tahap ini diverifikasi dengan preset yang sama, slot 1 diganti
gambar uji gradasi, build release tinggi 720 dan 30 FPS: output MP4
406x720, 618 frame, durasi video 20,600 detik dan audio AAC 20,599
detik menurut ffprobe, ukuran 2146144 byte, waktu render terukur 28,6
detik. Output render melaporkan efek ditafsirkan tile x39, exposure
x38, oscillate3 x38, fade x1, dan belum ditafsirkan motionblur4 x38,
lift x2, wavewarp2 x2, flip3 x1, shake2 x1, spin x1, swirl4 x1,
warpblur x1. Frame contoh dicek visual pada detik 1, 8, 12, 17, dan
19,5. Hasil ini tidak diklaim sama dengan hasil Alight Motion.

## Motion blur dan efek tersisa

Inventaris parameter diverifikasi 24 Desember 2026 dari XML preset Vynz
Lugu v3, efek yang sebelumnya belum ditafsirkan:

- motionblur4 x38 pada shape media: tune selalu 1, usePos, useScale,
  dan useAngle selalu true, tanpa keyframe.
- shake2 x1 pada shape media slot 2 (10400 sampai 10949 ms): mag
  berkeyframe 300 ke 0, freq 8,8 ke 0, seed 0,25 ke 0, angle 90,
  slack 0,25, zshake 0, evolution 0.
- warpblur x1 dan lift x2 pada shape warna, wavewarp2 x2 pada shape
  warna bernama efek, spin x1 dan swirl4 x1 pada shape gradien
  Rectangle 1, flip3 x1 pada embedScene teks. Layer-layer itu bukan
  layer media scene utama, jadi pada preset contoh efek-efek tersebut
  tidak mengubah gambar slot yang digambar renderer saat ini; isi
  embedScene, shape warna, dan gradien belum digambar sebagai konten
  scene. Tafsirannya tetap diimplementasikan untuk layer media.
- lift: fill selalu 0. wavewarp2: phase berkeyframe 0 ke 2, a1d 114
  atau 58,5, m1 10, m2 berkeyframe 0 ke 5 ke 0, a2d 90, damping 0.
  spin: rpm berkeyframe -200 ke 0. swirl4: radius 0,8, strength 0,05.
  flip3: angle 17, axis 287, crop 1, zdist 0, solid false, pencahayaan
  mati. warpblur: parr vec2 berkeyframe 0,0 ke 0,380, intensity
  berkeyframe 0 ke 0,15 ke 0, evolution 0 ke 6 ke 2, scale 0,6,
  stretch 1,5 dan 1, singleAxis true, octaves 5.

Tafsiran renderer tahap ini, semuanya pendekatan yang belum tentu sama
dengan Alight Motion:

- motionblur4 dianggap blur temporal: layer digambar sebagai rata-rata
  premultiplied sampel subframe sepanjang jendela shutter tune kali
  interval frame output. Jumlah sampel adaptif mengikuti besar gerak
  affine antar ujung jendela, 1 sampel untuk gerak di bawah 2 piksel
  output dan paling banyak 5 sampel, supaya render CPU tetap wajar.
  Channel transformasi yang usePos, useScale, atau useAngle-nya false
  dibekukan pada waktu tengah frame antar sampel.
- lift dianggap mengangkat titik hitam: out = in * (1 - fill) +
  255 * fill, lewat tabel lookup sesudah exposure.
- shake2 dianggap geseran derau deterministik gabungan sinus
  berfrekuensi freq siklus per detik, amplitudo mag piksel preset,
  arah utama angle, komponen tegak lurus diskalakan slack, seed
  menggeser fase. Evolution dan zshake belum ditafsirkan.
- spin dianggap rpm putaran per menit, sudut terakumulasi rpm * 6
  derajat per detik sejak layer mulai, keyframe rpm didekati nilai
  saat ini bukan integral persis.
- flip3 dianggap putaran 3D sebesar angle mengelilingi sumbu axis,
  komponen tegak lurus sumbu menyusut cos(angle). Crop, zdist, solid,
  dan pencahayaan belum ditafsirkan.
- wavewarp2 dianggap dua gelombang sinusoidal berperiode satu bentang
  kanvas, arah rambat a1d dan a2d, amplitudo m1 dan m2 piksel preset,
  fase phase siklus, geseran tegak lurus arah rambat. Damping dan
  screenSpace belum ditafsirkan.
- swirl4 dianggap putaran mengelilingi tengah sebesar strength putaran
  penuh di tengah, meluruh linear sampai nol pada jarak radius dari
  tengah dalam koordinat ternormalisasi.
- warpblur dianggap geseran pola sinusoidal mengikuti vektor parr
  diskalakan intensity, pola diskalakan scale dan stretch, fase
  digeser evolution dan seed, singleAxis menahan geseran pada sumbu
  parr terbesar, lalu tiga tap sepanjang parr dirata-rata sebagai blur.
  Octaves, direction, offs, dan screenSpace belum ditafsirkan.
- Efek di luar kedua belas jenis inventaris tetap dilaporkan belum
  ditafsirkan di output render beserta jumlahnya.

Render tahap ini diverifikasi dengan preset yang sama, slot 1 diganti
gambar uji gradasi, build release tinggi 720 dan 30 FPS: output MP4
406x720, 618 frame, durasi video 20,600 detik dan audio AAC 20,599
detik menurut ffprobe, ukuran 2579814 byte, waktu render terukur 32,4
detik, naik dari 28,6 detik tahap efek teratas karena sampel subframe
motion blur. Output render melaporkan kedua belas jenis efek
ditafsirkan dan efek belum ditafsirkan tidak ada. Hasil ini tidak
diklaim sama dengan hasil Alight Motion.

## Shape warna, gradien, dan teks

Inventaris diverifikasi 24 Desember 2026 dari XML preset Vynz Lugu v3:

- Layer non-media: 1 embedScene utama (2416 sampai 9699 ms) berisi 6
  teks dan 2 embedScene bersarang, masing-masing berisi 1 teks merah
  dan 1 shape warna blending mask. Total 8 teks: KAMU, KU TAHU, ASLIMU,
  SORRY, SORRYY, KU SUDAH, LUPAKAN, KAMU. Semua teks size 18, font
  imported?name=HeadingNowTrial-47Extrabold.ttf, wrapWidth 512, align
  center, location x 540 dan y 910, 960, atau 1010, scale 2,109375,
  opacity berkeyframe dengan easing cyclic, border size 7 berwarna
  hitam sampai abu, shadow offset 0,9. Dua teks mask membawa fillColor
  merah #ffff0000, teks lain tanpa fillColor dan tampil putih pada
  hasil render referensi.
- Shape gradien Rectangle 1 (18200 sampai 20515 ms): fillType gradient,
  fillColor #ff9dd4d8, size 100x100, scale 11,055, opacity berkeyframe
  0 ke 1 ke 0, efek swirl4 dan spin. Tidak ada elemen stop gradien di
  XML, jadi arah dan stop gradien asli belum terverifikasi.
- Shape warna scene utama ada 2: satu tanpa label (9150 sampai 11665
  ms, fillColor #ff9c7f89, size 100x100, scale 6,1875 dan 11, efek lift
  dan warpblur) dan satu berlabel efek bertag +yellow (9283 sampai
  12082 ms, fillColor #ffff4444, s .roundrect, size 637,49, cornerRadius
  25, location di luar kanvas, scale 5,46 dan -5,46, efek lift,
  wavewarp2 dua kali, dan tile tersembunyi). Keduanya tidak tampil
  sebagai blok warna solid pada hasil render referensi, jadi renderer
  memperlakukannya sebagai lapisan penyesuaian di atas media: efeknya
  diterapkan ke kanvas dan fill-nya tidak digambar solid. Ini
  pendekatan dari pengamatan, bukan semantik terverifikasi.
- Shape mask di scene bersarang: fillType color, blending mask,
  fillColor #ffdd6977, size 135x50, scale y berkeyframe 0 ke 1 ke 0.
  Renderer memakainya sebagai kotak clip teks di scene yang sama.
- Pemetaan waktu embedScene terverifikasi rasio 1:1: durasi embed sama
  persis dengan totalTime scene bersarangnya (7283, 1732, dan 1883 ms),
  jadi waktu lokal scene adalah waktu absolut dikurangi startTime
  embed, rekursif untuk embed di dalam embed.
- Geometri size ditafsirkan setengah bentang dari tengah shape,
  konsisten dengan size shape media 540x960 pada kanvas 1080x1920 dan
  size shape mask 135x50 yang membingkai teks.

Tafsiran renderer tahap ini, semuanya pendekatan:

- Shape warna digambar rect atau roundrect mengikuti timing, urutan
  tumpukan dokumen, affine transformasi dan efek, opacity, dan alpha
  fillColor. Gradien digambar dari fillColor di atas ke hitam di bawah
  karena stop aslinya tidak ada di XML.
- Teks digambar dengan font sistem pengganti karena font preset tidak
  ikut dalam paket, dan penggantiannya dicatat di output render.
  AMRENDER_FONT selalu dicoba pertama; bila berkasnya tidak ada,
  ekstensinya bukan .ttf/.otf, atau tidak bisa diparse, pencarian
  lanjut ke kandidat sistem per platform, bold sans didahulukan dan
  setiap kandidat diverifikasi parse sebelum dipilih. Berkas .ttc
  tidak dipilih. Windows memakai folder Fonts di bawah WINDIR atau
  SystemRoot (fallback C:\Windows\Fonts) dan folder font pengguna
  %LOCALAPPDATA%\Microsoft\Windows\Fonts dengan nama arialbd,
  segoeuib, calibrib, tahomabd, verdanab lalu regularnya. macOS memakai
  /System/Library/Fonts/Supplemental/, /Library/Fonts/, dan
  ~/Library/Fonts/ untuk Arial Bold, Verdana Bold, Tahoma Bold, lalu
  SFNS.ttf, lalu regularnya. Linux mempertahankan urutan lama Noto
  Sans Bold, DejaVu Sans Bold, Liberation Sans Bold, Noto Sans
  Regular, DejaVu Sans. Daftar Windows dan macOS teruji sebagai daftar
  kandidat dari test di Linux, belum teruji di mesin aslinya. Ukuran font efektif ditafsirkan size kali 4,0 piksel preset
  sebelum skala layer, faktor pendekatan dari pengamatan hasil render
  referensi. Bayangan, border, dan isi digambar berurutan, warna isi
  putih bila fillColor tidak ada. Rotasi glyph tidak ditiru.
- Isi embedScene digambar rekursif dengan affine embed sebagai prefix,
  termasuk efek flip3 pada embed teks bersarang.

Render tahap ini diverifikasi dengan preset yang sama, slot 1 diganti
gambar uji gradasi, build release tinggi 720 dan 30 FPS: output MP4
406x720, 618 frame, durasi video 20,600 detik dan audio AAC 20,599
detik menurut ffprobe, ukuran 2691024 byte, waktu render terukur 67,2
detik, naik dari 32,4 detik tahap motion blur karena lapisan
penyesuaian dan teks. Frame dicek visual pada detik 3 (teks KAMU),
8 (KU SUDAH dan LUPAKAN dengan teks mask merah mengintip, sama seperti
referensi), 10 (tanpa blok warna solid), dan 19,5 (ekor gradien gelap
berputar). Hasil ini tidak diklaim sama dengan hasil Alight Motion.

## Optimasi kecepatan render

Profil diukur 24 Desember 2026 pada preset Vynz Lugu v3 yang sama,
slot 1 gambar uji gradasi, build release tinggi 720 dan 30 FPS, 618
frame. Baseline sebelum optimasi terukur ulang 68,0 detik (tahap
sebelumnya mencatat 67,2 detik; VM ini CPU-nya berbagi sehingga angka
antar run bergerak). Penghitung profil per kategori di belakang
AMRENDER_PROFILE=1, akumulasi waktu thread penggambar, menunjukkan
media 40,35 detik, lapisan penyesuaian 32,76 detik (termasuk di dalam
shape 35,01 detik), teks 0,14 detik, dan tulis ke ffmpeg 0,93 detik.
Encoding ffmpeg berjalan sejajar dengan penggambaran frame dan bukan
bagian terberatnya.

Penyebab terberat yang terbukti dari profil dan kode: wavewarp_offset
membaca properti efek pada setiap piksel (pencarian properti dan
sampling channel yang mengalokasi Vec), LUT exposure dihitung ulang
256 pangkat pada setiap sampel layer termasuk sampel subframe motion
blur, sampling bilinear dan komposit memakai get_pixel ber-bounds
check, mask teks di-clone dari cache tiap frame, parent layer dicari
linear tiap sampel, dan seluruh frame digambar satu thread.

Optimasi yang diterapkan, semuanya tanpa mengubah matematika hasil:

- Parameter wavewarp2 dan swirl4 dihitung sekali per layer dan frame
  (WavewarpParams dan SwirlParams), jalur per piksel tinggal memakai
  angka terhitung.
- LUT exposure dan lift di-cache global menurut bit parameternya dan
  dibagikan sebagai Arc.
- TransformChannel::sample_components menyampel tiga komponen ke array
  tanpa alokasi; Effect::value_at dan values_at memakainya.
- sample_bilinear dan composite_pixel membaca dan menulis slice
  mentah gambar, wrap tile memakai sisa bagi biasa.
- Indeks parent layer dibangun sekali per render, draw_scene tidak
  lagi mengumpulkan Vec layer tiap frame, mask teks dan mask dilasi
  di-cache sebagai Arc.
- Frame digambar paralel per batch (thread dari available_parallelism
  dibatasi 8, AMRENDER_THREADS mengatur 1 sampai 16) dan ditulis
  berurutan ke ffmpeg. Hasil tiap frame tidak bergantung frame lain.

Hasil terukur sesudah optimasi pada preset dan pengaturan yang sama:
satu thread 40,4 detik dengan profil media 31,22 detik, lapisan
penyesuaian 6,66 detik, shape 8,03 detik, teks 0,14 detik, tulis
ffmpeg 0,62 detik; thread bawaan mesin ini (4) 35,3 detik pada render
contoh final. Terhadap baseline 68,0 detik itu percepatan sekitar
1,9 kali. Angka paralel dibatasi kuota CPU VM yang berbagi dan
ffmpeg yang juga memakai thread, jadi mesin dengan inti bebas lebih
banyak bisa memperoleh percepatan paralel yang lebih besar; itu belum
terverifikasi di sini.

Kesamaan visual dibuktikan, bukan diklaim: MP4 hasil optimasi
identik byte-per-byte dengan MP4 baseline sebelum optimasi (md5 sama,
ukuran sama 2691024 byte), dan framemd5 seluruh 618 frame video hasil
decode identik. ffprobe contoh final: video H.264 406x720, 30 FPS,
durasi 20,600 detik; audio AAC 20,599 detik. Contohnya disimpan
sebagai amrender-rs-lugu-v3-render-optimasi.mp4. Sisa jalur panas
terbesar adalah sampling media dengan sampel subframe motion blur;
optimasi lanjutan yang belum dikerjakan antara lain matematika f32
atau GPU, yang keduanya mengubah hasil numerik dan belum diputuskan.

## Blending dan urutan pass

Perilaku dari bedah APK tahap 2 (docs/rea-alight-motion-apk.md),
diimplementasikan 24 Desember 2026:

- Parser membaca atribut blending elemen jadi 29 mode resmi: normal,
  multiply, screen, mask, clipping-mask, exclude, diff, exclusion,
  lighten, darken, lighter-color, darker-color, color-burn,
  linear-burn, color-dodge, linear-dodge, overlay, soft-light,
  hard-light, soft-overlay, vivid-light, linear-light, pin-light,
  hue, saturation, color, luminance, subtract, divide. Id di luar
  daftar itu dipertahankan sebagai Unknown dengan id mentahnya.
  Inspect menampilkan inventarisnya, render melaporkan mode yang
  belum ditafsirkan (exclude dan Unknown) beserta jumlahnya, dan
  elemennya digambar normal, bukan hilang diam-diam.
- Urutan pass per elemen mengikuti aslinya: elemen hidden dilewati,
  transform kamera dan parenting masuk affine konten, jalur khusus
  membuka lapisan backing bila blending bukan normal, elemen
  berikutnya clipping mask, atau ada efek visual maupun dekorasi
  tepi dan opacity di bawah 1. Di dalam backing konten digambar
  opacity 1 beserta efek visualnya berurutan sesuai daftar, lalu
  opacity elemen diterapkan sesudah efek saat backing dikompositkan,
  dan hasilnya di-blend melawan komposisi di bawah. Bila opacity di
  bawah 1 dan ada efek blend, yang di-blend adalah hasil yang sudah
  dilemahkan opacity, sama seperti dua lapisan pada aplikasi asli.
  Screen di aplikasi asli tanpa backing store; di sini backing
  dipakai internal supaya rumus screen melawan komposisi bisa
  dihitung pada kanvas opak. Shape penyesuaian ber-efek comp selalu
  langsung ke komposisi di bawah, tidak pernah backing.
- Clipping mask adalah elemen berikutnya yang bertanda
  clipping-mask: digambar sesudah elemen dasar dan efeknya, alpha-nya
  memotong alpha backing elemen dasar, dan mask-nya sendiri tidak
  digambar. Beberapa clipping-mask berurutan memotong bertahap.
  Clipping-mask tanpa elemen dasar dilewati. Mode mask yang lama
  tetap dipakai sebagai kotak clip teks di scene yang sama dari
  pengamatan preset nyata, itu pendekatan terpisah.
- Rumus blend per piksel adalah rumus baku industri keluarga W3C
  yang ditulis sendiri, shader asli tidak disalin. Subtract, divide,
  dan soft-overlay memakai rumus sederhana yang dikenal umum dan
  ditandai pendekatan di kode karena belum terverifikasi terhadap
  shader aslinya. Semantik exclude belum diketahui.
- Verifikasi: unit test rumus tiap mode pada piksel contoh, opacity
  sesudah efek dan sesudah blend, clipping mask memotong layer di
  bawahnya, dan mode tak dikenal dilaporkan. Render ulang Lugu v3
  pengaturan contoh yang sama (406x720, 30 FPS, 618 frame) selesai
  36,1 detik. Preset itu hanya memuat blending mask dua kali dan
  tidak ada mode blend, jadi perubahan frame lawan render easing
  sebelumnya (388 dari 618 frame berbeda, identik pada 10,57 sampai
  18,07 detik) berasal dari urutan pass baru: teks ber-border dan
  shadow dengan opacity cyclic kini dikompositkan opacity sekali
  sesudah dekorasi tepi, dan elemen berefek dengan opacity di bawah
  1 lewat backing. Selisih rata-rata per kanal di bawah 1,3 dan
  terlokalisasi di wilayah teks dan ramp opacity, ditambah
  propagasi encode ulang H.264.

## Perintah doctor

`amrender-rs doctor [--cache-dir <folder>] [--online] [--json]`
mendiagnosis lingkungan lokal sesuai kebutuhan nyata program, bukan
daftar generik. Pemeriksaannya: versi program dan platform, ffmpeg
(dari AMRENDER_FFMPEG atau PATH) beserta versinya, encoder libx264
dan AAC yang benar-benar dipakai argumen render, dibaca dari keluaran
`ffmpeg -encoders` dengan pencocokan nama persis supaya libx264rgb
tidak dihitung sebagai libx264 dan aac_at tidak dihitung sebagai
aac, ffprobe (AMRENDER_FFPROBE atau PATH) untuk verifikasi hasil,
folder cache hasil resolusi yang sama dengan inspect dan prepare
beserta validasi keamanan, keberadaan, uji tulis berkas sementara
kecil milik doctor yang selalu dibersihkan, dan ringkasan statistik
isinya, font sistem pengganti yang dicari dengan cara yang sama
seperti renderer (font asli preset tidak diklaim tersedia), jumlah
core dan thread render termasuk validasi AMRENDER_THREADS, dan
folder sementara sistem.

Bawaan tanpa jaringan. `--online` menambah tepat satu permintaan GET
ke manifest CDN publik layanan am web
(https://am.zervida.my.id/cdn/manifest.json) dan melaporkan status
HTTP serta waktu respons, tanpa resolusi preset dan tanpa memukul
endpoint converter. Kegagalan online adalah peringatan, bukan
kegagalan kritis, karena jalur XML, ZIP, dan QR tetap jalan dan cache
resolusi yang ada tetap bisa dipakai, sedangkan inspect tautan share
tetap bergantung pada layanan itu.

Tiap pemeriksaan berstatus OK, PERINGATAN, atau GAGAL dengan saran
perbaikan konkret untuk yang tidak OK. Kode keluar 0 bila tidak ada
kegagalan kritis, peringatan saja tetap 0, dan 1 bila ada kegagalan
kritis seperti ffmpeg tidak ada atau encoder wajib hilang. `--json`
mengeluarkan hasil yang sama dengan field stabil name, status
(ok, warning, failed), detail, dan suggestion per pemeriksaan.
Doctor tidak memasang apa pun dan tidak menghapus isi cache, folder
cache yang belum ada dibuat lalu diuji tulisnya dan hal itu
dilaporkan apa adanya. Ruang disk bebas tidak diperiksa karena tidak
bisa didapat tanpa dependency tambahan dan tidak mau ditebak.

Terverifikasi 24 Desember 2026 di VM ini: doctor melaporkan 9 OK
tanpa jaringan (ffmpeg dan ffprobe 9.1, kedua encoder tersedia,
font Noto Sans Bold, 4 core), doctor --online menambah pemeriksaan
layanan yang menjawab HTTP 200, keluaran --json bisa diparse, dan
AMRENDER_FFMPEG yang menunjuk path tidak ada menghasilkan status
GAGAL dengan kode keluar 1.

## Prioritas efek Pak Ko Di dan audio MP4

Preset uji kedua, #Ryzenzkidss: Pak Ko Di (720x1280, 60 FPS, 15,049
detik, 3 slot, 32 layer, 137 elemen efek 17 jenis), render uji
pertama 406x720 30 FPS selesai 22,0 detik tetapi bisu dan ekornya
hitam. Temuan dan perbaikannya:

- Audio: elemen `audio` merujuk berkas MP4 bermime video/mp4 yang
  berisi trek AAC, sedangkan pemilihan berkas audio lama hanya
  menerima mime audio/* sehingga treknya dilewati. Sekarang aset yang
  dirujuk elemen audio XML diterima apa pun mime-nya, fallback mime
  audio/* tetap ada. Terverifikasi ffprobe render v2: trek AAC
  15,049 detik di samping video H.264.
- motionblur3 x15 dan motionblur2 x1: definisi resmi motionblur 1
  sampai 4 berparameter identik (tune, usePos, useScale, useAngle),
  versi lama deprecated. Semuanya dipetakan ke jalur sampel subframe
  motionblur4 yang sama. Perbedaan semantik antar versi di luar
  parameter itu belum diketahui, jadi pemetaan ini pendekatan.
- gaussianblur x9: strength keyframe 0,3 turun ke 0. Definisi resmi
  strength bawaan 0,15 rentang 0..2 dengan buffer downsample 2.
  Diimplementasikan sebagai pass pasca pada lapisan backing elemen:
  tiga box blur terpisah horizontal dan vertikal pada buffer
  premultiplied. PENDEKATAN: sigma dianggap strength kali 5 persen
  sisi terpendek output (strength 0,3 pada 406x720 memberi sigma
  sekitar 6 piksel), pemetaan persisnya belum terverifikasi.
- circularripple2 x9: frequency keyframe 8,5 ke 1,56, radius 0,8,
  strength keyframe 0,025 ke 0,005, phase 0, feather 0,1.
  Diimplementasikan sebagai pass pasca riak radial pada backing:
  geseran radial sinusoidal terhadap jarak dari pusat, amplitudo
  strength kali sisi terpendek, memudar smoothstep di tepi radius
  selebar feather. PENDEKATAN: tanda geseran, phase sebagai siklus,
  dan ruang koordinat jarak belum terverifikasi.
- fourcolorgradient x1 pada shape warna tanpa fillColor, size
  110x100, scale 1,35 dan 7,13, rotasi 0 ke 720 derajat, opacity
  ramp, aktif 13,05 sampai 14,949 detik. Warna hitam, putih, hitam,
  putih dengan offset bawaan resmi (0,-500), (500,-500), (500,0),
  (0,0), blend 0,496, alpha 0,95, blendMode 0 normal. Shape tanpa
  fillColor ber-efek ini sekarang digambar dengan dasar putih opak,
  warna titik lokal layer adalah rata-rata berbobot jarak terbalik
  keempat posisi warna berpangkat 2 kali blend, dicampur ke dasar
  sebesar alpha mengikuti blendMode (0 normal, 1 multiply, 2
  screen). PENDEKATAN: ruang koordinat posisi warna dianggap piksel
  preset dari tengah layer, belum terverifikasi. Ekor render v2 pada
  14,5 detik rata-rata brightness 44,3 lawan 0,0 pada render pertama,
  bar gradien abu berputar terlihat, tidak hitam lagi.
- Render v2 pengaturan contoh yang sama selesai 33,2 detik (naik
  dari 22,0 detik karena sampel subframe motionblur3 dan pass pasca
  blur serta riak), 452 frame, ukuran 3.440.388 byte. Efek ditafsirkan
  bertambah motionblur3, circularripple2, gaussianblur, motionblur2,
  dan fourcolorgradient. Yang masih belum ditafsirkan dari preset
  ini: wipe2 x5, pixelate2 x3, transform x3, lumakey3 x1, swing2 x1.
  Cek visual grid detik 1, 3, 5, 7, 9, 11, 13, 14,5: ghosting motion
  blur terlihat pada detik 11, blur kuat pada detik 13, riak halus
  pada segmen tile, ekor gradien berputar tidak hitam.

- Sisa efek preset Pak Ko Di diimplementasikan sesudah render v2:
  wipe2 x5 pada lima layer media yang sama, angle 90, feather 0,
  pita start/end berurutan 0..0,2 sampai 0,8..1, mulai bergantian
  4016 sampai 5416 ms dan selesai bersama 5982 ms. Ditafsirkan
  sebagai mask alpha pita: titik kanvas ternormalisasi diproyeksikan
  ke arah angle, alpha penuh hanya di antara start dan end, feather
  melembutkan kedua tepi smoothstep. Diterapkan sebagai pass pasca
  pada backing elemen, dan pada shape penyesuaian memask komposisi
  di bawahnya. PENDEKATAN: tanda arah angle dan ruang koordinat
  persisnya belum terverifikasi.
- pixelate2 x3 dan transform x3 pada tiga shape penyesuaian yang
  sama, aktif 5966..6765, 7900..8699, dan 11750..12549 ms, bersama
  tile dan lift fill 0, opacity shape memudar 1 ke 0. transform
  scale berkeyframe 1 ke 1,7, angle 0, maskToLayer false, alpha 1,
  fill 0, sample 1: ditafsirkan men-zoom komposisi di bawahnya
  mengelilingi tengah kanvas, offset piksel preset, alpha mencampur
  hasil ke asal, maskToLayer memotong alpha hasil ke alpha asal,
  sample 0 tetangga terdekat dan selain itu bilinear, fill mengisi
  luar sumber dengan warna tepi sebesar fill. pixelate2 size 25,
  vignette 1, stretch 1,1, angle 0, screenSpace false, threshold 0,
  saturation 0: sel sebesar size piksel preset kali rasio output
  dan stretch, digeser offset, diputar angle, warna sel sampel titik
  tengahnya. PENDEKATAN: vignette sebagai kekuatan campuran merata,
  threshold menjaga piksel lebih gelap dari ambang, saturation
  faktor 1+saturation, semantik fill dan screenSpace belum
  terverifikasi. Keduanya juga jalan sebagai pass pasca backing
  pada elemen biasa.
- Render v3 pengaturan contoh yang sama selesai 35,1 detik, 452
  frame, ukuran 3.269.460 byte, audio AAC utuh. Efek belum
  ditafsirkan dari preset ini tinggal lumakey3 x1 dan swing2 x1.
  Lawan v2: frame detik 1, 3, 11, 13, dan 14,5 identik; wilayah
  transisi wipe berubah besar (selisih rata-rata per kanal 29,4
  pada 4,5 detik, 12,6 pada 5 detik, 3,6 pada 5,5 detik) dan inset
  detik 5 kini tampil berstrip pita horizontal; segmen transform
  dan pixelate berubah 32,9 pada 6,3 detik, 34,7 pada 8,3 detik,
  dan 49,8 pada 12,1 detik, dengan fraksi piksel tetangga horizontal
  bernilai sama naik dari sekitar 0,29 menjadi 0,63 pada dua segmen
  pertama, tanda sel pixelate bekerja.
