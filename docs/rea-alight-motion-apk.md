# Bedah APK Alight Motion 5.0.273.1028425 (REA tahap 1)

Tanggal: 24 Desember 2026. Target: XAPK 200.436.253 byte dari unduhan publik
(alight-motion.id.download.it), versi 5.0.273.1028425, paket
com.alightcreative.motion.

Tujuan: memahami cara layanan preset bekerja untuk proyek clean-room
amrender-rs. Bukan menyalin kode. Tidak ada nilai kredensial, token, atau API
key yang dicatat di dokumen ini, hanya keberadaan dan perannya. APK tidak
dijalankan. Lisensi dan fitur berbayar tidak disentuh.

## Alat dan keterbatasan

Skill REA dibaca, termasuk referensi android-applications.md. Jalur resmi REA
untuk Android butuh server MCP REA plus JADX headless dan Java 17, yang tidak
tersedia di mesin ini (tidak ada `rea`, `jadx`, `apktool`, atau `java` di
PATH). Jadi tahap ini memakai alat standar: python3 (zipfile, regex atas
string DEX), unzip, strings. Konsekuensinya: temuan berasal dari inventaris
arsip, aset XML yang terbaca, nama kelas, dan string. Alur kontrol metode
belum dibaca, jadi hubungan antar kelas sebagian masih tafsiran. Nama kelas
inti scene dan importer tidak diobfuscate, yang sangat membantu.

## 1. Inventaris XAPK

Observasi. XAPK berisi 4 APK plus manifest.json:

| Berkas | Ukuran | Isi |
| --- | ---: | --- |
| com.alightcreative.motion.apk | 144.031.274 | APK dasar: 10 DEX (classes.dex sampai classes10.dex, total sekitar 76 MB), 2.382 res, 1.083 assets |
| config.arm64_v8a.apk | 53.360.271 | 16 library native arm64-v8a |
| config.xxhdpi.apk | 2.796.270 | drawable xxhdpi |
| config.en.apk | 246.169 | resources bahasa Inggris |

Manifest XAPK: min SDK 24, target SDK 36, split config.xxhdpi,
config.arm64_v8a, config.en.

Library native (arm64-v8a), yang relevan:

| Library | Ukuran | Peran teramati |
| --- | ---: | --- |
| libjavet-v8-android.v.4.1.4.so | 45.467.936 | Mesin JavaScript V8 lewat Javet. Ini yang menjalankan script efek dan shape. |
| libalight-giflib.so | 3.066.032 | GIF |
| libalight-nanovg.so | 314.024 | NanoVG, gambar vektor 2D di GPU |
| libnative-imagetranscoder.so, libstatic-webp.so, libgifimage.so | 0,3 sampai 0,6 MB | Transcode gambar, WebP, GIF |
| libpairipcore.so | 593.048 | Proteksi PairIP |
| sisanya | kecil | Crashlytics, AppLovin, filter, path AndroidX, datastore |

Tidak ada library render C++ besar milik Alight selain NanoVG dan giflib.
Tafsiran: mesin render utama ada di Kotlin di atas OpenGL ES, bukan native.
Ada paket com/alightcreative/gl/egl dan kelas SceneRenderingKt dengan
renderWithGpu. Shader bawaan ada sebagai aset teks di assets/shaders/
(solid, tex2d, checker, grid, points, nanovg_base, dan gradien linear,
radial, sweep, masing-masing juga varian tex2d_grad_*).

Aset penting:

- assets/effects/: 315 berkas XML definisi efek, 13 berkas preset efek,
  368 thumbnail, 4 tekstur resource. Lihat bagian 4.
- assets/shapes/: 20 XML definisi shape (rect, circle, star, pie, dan lain
  lain), pola yang sama dengan efek: params plus script.
- assets/shaders/: 25 shader frag/vert.
- assets/fontthumb/: thumbnail sekitar 190 font. Font aslinya diunduh dari
  alight-fonts.firebaseapp.com (host terlihat di string DEX), jadi font
  preset memang tidak ikut di paket, konsisten dengan temuan Lugu v3.
- assets/samplemedia/: media contoh.
- Sekitar 30 berkas assets bernama acak 16 karakter, isi biner berawalan
  IAP. Tafsiran: data terenkripsi atau terobfuscate untuk monetisasi, tidak
  relevan dan tidak dibedah lebih jauh.
- assets/injet/dist.zip dan assets/crisper/mnt.js: lapisan monetisasi
  Bending Spoons, tidak relevan.

## 2. Cara aplikasi mengambil paket preset dari link share

Observasi dari nama kelas, string, dan host:

- Link share berbentuk alight.link/<kode> dan bentuk lama
  alightcreative.com/am/share/u/<kode>. String "//alight.link/" dan
  "/am/share/u/" ada di DEX.
- Paket importer khusus: com/alightcreative/importer/projectpackage berisi
  ElementDownloadActivity, AlightLinkMetadataRequest/Response, dan
  RequestProjectDownloadRequest/Response. Keduanya berbentuk request dengan
  uid dan response dengan result, pola Firebase callable function.
- Nama callable function yang terlihat sebagai string:
  requestProjectDownload, makeAMProjectPackageId, registerAMProjectPackage.
  Host callable Firebase berbentuk https://<region>-<project>.cloudfunctions.net/<fungsi>
  (format string-nya ada di DEX). Nilai project dan region tidak dicatat di
  sini karena tidak dibutuhkan dan dekat dengan wilayah kredensial.
- Firebase Storage dipakai: host firebasestorage.googleapis.com dan kelas
  FirebaseStorage ada. Firestore juga dipakai, ada
  FirestoreSharedProjectInfo dan FirestoreCloudProjectPackage.
- Sisi unggah: com/alightcreative/export/projectpackage berisi
  ProjectPackageIDRequest/Response, RegisterAMProjectPackageRequest/Response,
  SharedProjectInfo, SharedProjectPackageInfo. Alurnya terlihat dari nama:
  minta ID paket, unggah paket, daftarkan paket, dapat link.
  BuildAndUploadProjectPackageResult(link=...) dan
  share_projectpkg_upload_complete menguatkan itu.
- Ada batas ukuran unduh untuk pengguna gratis:
  projectPackageFreeUserMaxDownloadSize.
- Firebase App Check dengan Play Integrity dipakai
  (firebaseappcheck.googleapis.com, exchangePlayIntegrityToken). Ini
  menjelaskan kenapa permintaan paket dari luar aplikasi ditolak 403 seperti
  yang kita alami: server memeriksa token integritas aplikasi, bukan cuma
  link-nya. Kita tidak menembus ini.
- Host lain yang relevan: alightcreative.com/appdata/am/ untuk data aplikasi
  (rekomendasi elemen, tutorial), alight-fonts.firebaseapp.com untuk font,
  guide.alightmotion.com/effects/ untuk dokumentasi efek.
- Lapisan akun dan langganan Bending Spoons (oracle, monopoly, pico, injet)
  terpisah dari jalur preset.

Tafsiran alur unduh: aplikasi menerima kode dari alight.link, memanggil
callable function metadata untuk judul dan thumbnail, lalu
requestProjectDownload untuk mendapat akses unduh paket dari Firebase
Storage, mengunduh paket berisi XML proyek dan media, lalu
downloadAndImportPackagedProject mengimpornya. Urutan persis dan isi payload
belum terverifikasi karena butuh dekompilasi metode.

Yang belum diketahui: nama callable function metadata yang persis, bentuk
payload request dan response, apakah unduhan paket berupa satu ZIP atau
berkas terpisah per media, dan masa berlaku URL unduhan.

## 3. Cara XML preset dibaca

Observasi:

- Parser memakai XmlPullParser (org.xmlpull.v1). Tanda tangan metode yang
  terlihat: readElement dengan XmlPullParser, SceneElementKt.elementReaders,
  ElementReader, MalformedXMLException, MalformedSceneException.
- Paket com/alightcreative/importer/xml berisi 30 kelas. Paket scene
  com/alightcreative/app/motion/scene adalah inti modelnya, sekitar 1.860
  kelas terujuk di bawah app/motion.
- Tipe elemen yang dikenali, dari kelas ElementTypeImpl:
  AudioElement, CameraElement, DrawingElement, NestedSceneElement,
  NullObjectElement, ShapeElement, TextElement. Tag XML yang terkonfirmasi
  sebagai string: embedScene, nullobj, shape, text, audio, camera, drawing,
  bookmark, kf, effect, transform, fill, stroke, gradient, stop.
- Serializer dan upgrader: SceneSerializerKt, SceneUpgraderKt,
  validateProjectPackageXML. Jadi format punya versi dan jalur migrasi.
- Properti yang bisa di-keyframe dimodelkan sebagai Keyable:
  KeyableFloat, KeyableVector2D/3D/4D, KeyableQuaternion, KeyableTransform,
  KeyableSolidColor, KeyableCompoundCubicBSpline, KeyableEdgeDecoration,
  plus Keyframe dan timemapping (TimeMapping, InterpolatedKeyframe,
  SpeedComputationKt). Ada ReTimingMethod dan RetimedScene untuk time
  remapping.
- Transform: lokasi, skala, rotasi, skew (AnimatorOfLocation, Scale, Rotate,
  Skew, Opacity, Gain, Thickness). Parenting: LayerParentingKt.
- Easing adalah kelas sendiri di com/alightcreative/app/motion/easing:
  LinearEasing, CubicBezierEasing, ElasticEasing, ElasticStepEasing,
  BounceEasing, CyclicEasing, StepEasing, RandomEasing, ReversedEasing,
  SplittableEasing. Nama XML yang terlihat: cubicBezier, elasticStep,
  bounceStart, bounceEnd, bounceBoth, basicElasticEase. Ini menjawab
  pertanyaan kita: elastic dan cyclic memang easing resmi, bukan tafsiran.
  Rumus persisnya belum dibaca, butuh dekompilasi.
- Fill: FillType, SolidColor, GradientFill, GradientType, Grad. Shader
  gradien ada tiga: linear, radial, sweep. Jadi gradien shape mendukung tiga
  tipe itu. Atribut stop ada sebagai string, konsisten dengan elemen stop
  untuk color stop yang tidak muncul di XML Lugu v3.
- Blending: BlendingMode, dan 24 efek internal blend.* (lihat bagian 4).
  Tafsiran: blending mode layer dijalankan sebagai pass efek internal
  melawan tekstur komposisi di bawahnya (parameter comp srcType="comp"),
  bukan sekadar glBlendFunc. Ini penting untuk renderer kita.
- Mask: EditCategory.ClippingMask, canBecomeClippingMaskParent/Child,
  clippingMaskIndicator, NestedSceneClippingKt. Jadi mask utama adalah
  clipping mask antar layer, ditambah efek matte (mattechoke, mattefringe,
  solidmatte, differencematte, lumakey).
- Efek visual: VisualEffect, VisualEffectParserKt, EffectType, ShaderInfo,
  ShaderGroup, EffectRenderPass, EffectAffinity. Parameter pengguna:
  UserParameter dengan tipe Spinner, Slider, Switch, Color, Point, Selector,
  Texture, XYZ, Orientation, Angle, HueDisc, HueRing, StaticText.
- Scripting: ACScript, ScriptExecutorKt, registerAlightMotionScriptMethods.
  Efek dan shape bisa membawa script JavaScript yang dijalankan V8. 44 dari
  315 efek membawa elemen script.

## 4. Daftar efek dan parameter

Observasi. 315 definisi efek XML di assets/effects/. Setiap berkas berisi id
efek, kategori, params (id, tipe, default, min, max), dan shader fragment
GLSL di dalam CDATA, sebagian plus script. 307 blok shader, 44 efek
berscript, 33 efek internal, 86 ditandai deprecated tapi tetap dikenali.

Kategori: distort 46, color 44, procedural 39, blur 30, 3d 26, transform 25,
drawing 18, matte 16, opacity 11, repeat 7, text 6, other 3, tanpa kategori
44 (termasuk blend internal).

Tipe parameter yang dipakai: spinner 1.279, texture 384, slider 285, switch
232, color 220, point 194, selector 188, xyz 40, orient 24.

Yang paling relevan untuk lubang kita:

- Blending: 24 efek internal com.alightcreative.blend.* yaitu colorburn,
  colordodge, colormultiply, color, darken, darkercolor, diff, divide,
  exclusion, hardlight, hue, lighten, lightercolor, linearburn, lineardodge,
  linearlight, luminance, overlay, pinlight, saturation, softlight,
  softoverlay, subtract, vividlight. Semuanya dua tekstur: inputImg
  (content) dan comp (komposisi di bawah). Rumus blend-nya ada di shader
  masing-masing, belum disalin dan tidak akan disalin; untuk renderer kita
  cukup tahu daftar mode dan bahwa semantiknya per piksel melawan komposisi.
- Gradien sebagai efek: gradientoverlay dan gradientoverlay2 (color1,
  color2, angle, offset, scale, alpha, gradType, blendMode),
  fourcolorgradient (4 warna plus 4 offset, blend, alpha, blendMode),
  gradientmap (color1, color2), contour-grad. Gradien sebagai fill shape
  terpisah: GradientFill dengan tipe linear, radial, sweep.
- Mask dan matte: mattechoke (choke, feather, invert), mattefringe,
  solidmatte (color, alpha, punchout, screenSpace), differencematte,
  lumakey 1 sampai 3, maskblur, feather.
- Efek yang sudah kita tafsirkan di Lugu v3 semuanya ada definisinya:
  tile, oscillate3, exposure, motionblur4, lift, wavewarp2, fade, flip3,
  shake2, spin, swirl4, warpblur. Parameter resminya bisa dicek dari berkas
  XML masing-masing untuk memvalidasi tafsiran kita, tanpa menyalin shader.

Daftar lengkap 315 efek beserta parameternya ada di lampiran bawah.

Catatan lisensi dan etika: definisi efek ini aset berhak cipta. Kita memakai
daftar id, kategori, dan nama parameter sebagai fakta format untuk
interoperabilitas. Shader GLSL dan script-nya tidak disalin ke amrender-rs;
implementasi efek kita tetap tulisan sendiri.

## 5. Mesin render

Observasi dan tafsiran:

- Render utama: Kotlin di atas OpenGL ES. Bukti: paket gl/egl,
  SceneRenderingKt.renderWithGpu, ShaderInfo dan EffectRenderPass,
  OpenGLOutOfMemoryException, shader aset teks, dan tidak adanya library
  render native besar selain NanoVG.
- NanoVG (libalight-nanovg.so plus shader nanovg_base) untuk gambar vektor
  dan teks, tafsiran dari nama dan shader-nya.
- V8 lewat Javet (45 MB, library terbesar) menjalankan script efek, shape,
  dan ACScript. Ini sebabnya sebagian efek tidak murni shader.
- Media: ExoPlayer/Media3 untuk video, transcoder gambar native, WebP dan
  GIF native. Ekspor video memakai encoder perangkat, ada
  device_capabilities.csv dan paket deviceinfo/codectest.
- PairIP melindungi aplikasi dari modifikasi. Tidak disentuh.

## Yang belum terjawab

1. Rumus persis easing elastic, cyclic, bounce, step, random. Butuh
   dekompilasi kelas easing.
2. Urutan pass render per elemen: kapan blending, clipping mask, dan efek
   dijalankan relatif terhadap transform dan opacity.
3. Payload persis callable function metadata dan requestProjectDownload,
   dan bentuk paket unduhan. Ini wilayah layanan mereka, kita cukup tahu
   garis besarnya dan tidak menembus App Check.
4. Semantik gradien fill: atribut persis GradientFill di XML proyek,
   termasuk stop dan posisi. Perlu contoh preset bergradien multi-stop atau
   dekompilasi GradientFillKt.
5. Perilaku script efek: API ACScript yang diekspos ke JavaScript.
6. Apakah adjustment layer memang konsep resmi atau perilaku shape berwarna
   dengan efek comp. Belum ditemukan kelas adjustment khusus.

Langkah berikutnya yang masuk akal: pasang Java dan JADX, lalu dekompilasi
terarah kelas easing, GradientFill, BlendingMode, dan SceneRenderingKt.
Itu menjawab 1, 2, dan 4 tanpa menyentuh wilayah kredensial.

## Tahap 2: dekompilasi terarah (24 Desember 2026)

Alat: Temurin OpenJDK 21.0.13.1 (JRE tarball resmi Adoptium, dipasang di
scratch karena apt lambat dan /tmp hanya 512 MB) dan JADX 1.5.2 (rilis resmi
GitHub skylot/jadx). Dekompilasi per kelas dari DEX yang memuat definisinya,
bukan seluruh APK. Rumus di bawah adalah deskripsi perilaku hasil bacaan,
bukan salinan kode. Berkas hasil dekompilasi tidak disimpan di repo.

### Rumus easing (observasi)

Semua easing menerima t ternormalisasi dan mengembalikan kemajuan. Nama
serialisasi XML dan urutan parameter terkonfirmasi dari serializeToString
tiap kelas dan parser EasingKt/EasingUtilsKt: linear; cubicBezier p1x p1y
p2x p2y; elastic stepLength attack decay magnitude; elasticStep stepLength
magnitude; bounce firstStepLength bounciness; cyclic stepLength sharpness
skew decay reserved; step stepLength smoothing; random frequency magnitude
seed attenuation warp tilt; reverse diikuti easing dasar. Varian nama lama
di parser: elastic_steps, steps, reversed.

- Linear: hasil = t.
- CubicBezier: kurva Bezier kubik baku dengan titik kontrol (p1x,p1y) dan
  (p2x,p2y), ujung (0,0) dan (1,1). Nilai x dicari dengan Newton-Raphson
  (8 iterasi, 24 di dekat ujung t<0,05 atau t>0,95), p1x dibatasi maks 0,95
  dan p2x min 0,05 saat penyelesaian. Bila p1x=p1y dan p2x=p2y hasilnya t.
  Untuk t negatif, ekstrapolasi linear memakai kemiringan di awal kurva.
  Preset: ease-in (0,42,0,1,1), ease-out (0,0,0,58,1), ease-in-out
  (0,42,0,0,58,1).
- Elastic (default stepLength 0,25, attack 1, decay 0,5, magnitude 1).
  Inti osilasi: E(t) = cos(pi t / max(stepLength,0,01)) dikali
  |1 - max(t,0,005)| pangkat (15 decay^2 + 1). Untuk t >= stepLength:
  hasil = 1 - magnitude E(t). Untuk t < stepLength, hasil adalah campuran
  (mix berbobot (t/stepLength)^3) antara kurva masuk
  (1-cos(pi t/stepLength))/2 dikali (1 - magnitude E(stepLength)) dan
  1 - magnitude E(t). Catatan observasi: parameter attack tidak dipakai di
  interpolate versi ini, hanya di handle editor; kemungkinan sisa format
  lama. Perlu verifikasi bila preset lama memakai attack bukan 1.
- ElasticStep (default 0,2 dan 0,5): tangga diskret selebar stepLength.
  Di bawah satu langkah pertama hasilnya 0. Di langkah ke-k, hasilnya
  k stepLength + stepLength (Elastic(u) - 1) dengan u posisi relatif dalam
  langkah, dan Elastic turunan bermagnitude m memakai stepLength
  0,5-0,45m, attack 1, decay 1-0,5m, magnitude 0,5+0,5(1-m).
- Bounce (default firstStepLength 0,3, bounciness 0,8): rangkaian parabola.
  Waktu digeser setengah langkah pertama. Langkah ke-k berlebar
  L bounciness^k dan tinggi bounciness^k; di dalam langkah, hasil =
  1 - h + h (2u-1)^2 dengan u posisi relatif dalam langkah, jadi menyentuh
  1-h di tengah langkah dan 1 di tepinya. Berhenti jadi 1 bila tinggi di
  bawah 0,005 atau langkah melewati ujung t=1. firstStepLength 0 berarti 1.
- Cyclic (default stepLength 2/7, sharpness 0, skew 0,5, decay 0,
  reserved 0): gelombang berulang tiap stepLength. Posisi dalam langkah
  di-remap oleh skew (paruh pertama gelombang dipadatkan atau direnggangkan
  menuju titik skew), lalu bentuk gelombang campuran antara kosinus
  1-(cos(2 pi t/stepLength)+1)/2 dan segitiga 1-|2u-1|, berbobot sharpness.
  Decay menarik hasil menuju garis t: hasil = g (1 - t decay) + t decay.
  Di dekat ujung, langkah terakhir yang tidak muat dipaksa 0 atau 1 agar
  berakhir bersih. Parameter reserved tidak dipakai.
- Step (default 0,25 dan 0): tangga selebar stepLength, transisi di akhir
  tiap langkah selebar smoothing kali stepLength memakai smoothstep
  (fungsi bantu vd.t, tafsiran smoothstep baku dari pola panggilannya,
  belum dibaca badannya). smoothing 0 berarti tangga keras.
- Random (default semua 0,5 kecuali tilt 0): hasil dasar t yang di-warp
  pangkat (warp di bawah 0,5 memperlambat awal, di atas 0,5 mempercepat,
  eksponen maks 6) lalu dicampur menuju 1-t sebesar tilt, ditambah derau
  simplex 2 oktaf: amplitudo (1-|2t-1|^3) kali (1-|1-magnitude|) kali
  [simplex(30 frequency t, 10 seed) + 0,5 simplex(60 frequency t,
  10 seed + 23453,234534)], diskalakan kuadrat faktor attenuation yang
  memudar ke salah satu ujung. Implementasi persis butuh simplex noise yang
  sama; untuk amrender-rs cukup simplex baku dengan benih sama, hasilnya
  mirip tapi tidak identik bit demi bit.
- Reversed: hasil = 1 - dasar(1-t). Ini pembungkus, jadi bounceStart dan
  sejenisnya di UI kemungkinan kombinasi reverse dan bounce, bukan kelas
  sendiri (nama bounceStart tidak ditemukan sebagai kelas; observasi
  negatif terbatas pada daftar kelas).

### Gradien fill (observasi)

GradientFill hanya punya lima medan: type (LINEAR, RADIAL, SWEEP),
startColor, endColor, startLocation, endLocation. Default LINEAR, hitam ke
putih, dari (0,0) ke (1,1). XML-nya elemen gradient dengan atribut type,
startColor, endColor, start, end; atribut hilang memakai default di atas.
Tidak ada elemen stop dan tidak ada gradien multi-stop pada fill shape:
hanya dua warna. String "stop" dari tahap 1 bukan bagian gradien fill.
Arah gradien ditentukan vektor start ke end dalam koordinat lokal elemen
(tafsiran dari default 0,0 ke 1,1 dan shader grad_linear/radial/sweep;
shader tidak disalin). Ini menjawab misteri Lugu v3: gradien tanpa atribut
berarti hitam ke putih diagonal, dan warna fill elemen menimpanya atau
bercampur, itu yang belum terverifikasi. FillType lengkap: NONE, COLOR,
MEDIA, GRADIENT, INTRINSIC.

### Blending dan urutan pass (observasi)

BlendingMode ada 29: normal, multiply, screen, mask, clipping-mask,
exclude, diff, exclusion, lighten, darken, lighter-color, darker-color,
color-burn, linear-burn, color-dodge, linear-dodge, overlay, soft-light,
hard-light, soft-overlay, vivid-light, linear-light, pin-light, hue,
saturation, color, luminance, subtract, divide. Tiap mode membawa id XML,
bendera usesBackingStore, dan id efek blend internal. Normal, screen, mask,
clipping-mask, dan exclude tidak memakai backing store dan tidak punya efek
blend; 24 mode lain memakai backing store dan dijalankan sebagai pass efek
blend.* melawan komposisi di bawah (comp). Multiply termasuk kelompok efek,
screen tidak.

Urutan pass per elemen dari SceneElementRenderingKt.renderWithEffectsInternal
(renderWithGpu sendiri gagal didekompilasi utuh oleh JADX, dibaca lewat mode
fallback untuk garis besarnya: kamera aktif, latar, elemen diurutkan sortByZ,
pemeriksaan backing store dan clipping mask sebelum menggambar):

1. Elemen hidden dilewati. Efek timequant, bila ada, mengkuantisasi waktu
   sebelum apa pun.
2. Transform dihitung dengan kamera dan parenting; opacity dibaca dari
   transform pada waktu itu.
3. Jalur khusus diambil bila blending bukan normal, atau elemen berikutnya
   adalah clipping mask, atau ada efek shader/dekorasi tepi dan opacity
   di bawah 1.
4. Pada jalur khusus, lapisan komposisi (backing) dibuka lebih dulu dengan
   efek blend mode sebagai satu-satunya efek dan opacity elemen diterapkan
   di lapisan itu; bila opacity di bawah 1 dan ada efek blend, dibuka dua
   lapisan: lapisan dalam dengan opacity, lapisan luar dengan efek blend
   dan opacity 0 (artinya penuh), supaya blend melawan komposisi memakai
   hasil yang sudah dilemahkan opacity.
5. Di dalam lapisan itu, efek visual elemen dijalankan sebagai pass shader
   berurutan sesuai visualEffectOrder, hanya efek tidak hidden yang punya
   shader group, parameter dievaluasi pada waktu elemen; dekorasi tepi
   (border, shadow) ikut dalam pass yang sama. Konten elemen digambar
   dengan opacity dipaksa 1, karena opacity sudah diterapkan di lapisan.
6. Clipping mask: elemen-elemen berikutnya yang bertanda clippingMask
   digambar satu per satu di dalam lapisan CLIPPING_MASK sesudah elemen
   dasar dan efeknya, masing-masing dengan renderWithEffects penuh.
   Jadi mask adalah layer sesudahnya yang menempel ke elemen di bawahnya,
   bukan properti elemen itu sendiri.
7. Jalur sederhana: tanpa blending dan opacity penuh, efek shader tetap
   satu lapisan pass; tanpa efek sama sekali, konten digambar langsung.

Konsekuensi buat amrender-rs: opacity diterapkan sesudah efek dan sebelum
atau bersama blend, bukan pada konten sebelum efek; urutan efek adalah
urutan daftar; clipping mask mengikat layer berikutnya.

### Adjustment layer (observasi negatif)

Tidak ada kelas, tipe elemen, atau string adjustment layer di seluruh DEX.
RenderEnvironmentAdj adalah pembungkus lingkungan render dengan override
waktu, bukan adjustment. Perilaku adjustment di preset berasal dari efek
berparameter comp (misalnya lift dengan comp dan fill) pada shape biasa:
efek membaca komposisi di bawahnya. Jadi perlakuan kita di Lugu v3, shape
berwarna dengan efek comp sebagai adjustment, konsisten dengan desain
aplikasi, bukan konsep resmi terpisah.

### Yang masih belum terjawab sesudah tahap 2

1. Badan fungsi smoothstep vd.t untuk Step smoothing, dan apakah attack
   Elastic dipakai jalur lain (misalnya upgrader format lama).
2. Interaksi warna fill elemen dengan gradien dua warna, dan ruang koordinat
   persis start/end gradien terhadap ukuran elemen.
3. Rumus per piksel 24 efek blend ada di shader aset; kita tahu daftar dan
   semantik comp-nya, rumus blend baku industri cukup untuk implementasi
   sendiri, verifikasi visual tetap perlu.
4. Simplex noise persis untuk RandomEasing dan efek berbenih lain.
5. renderWithGpu utuh: urutan kamera, fog, watermark, dan ekspor belum
   dibaca rinci karena JADX gagal pada metode itu; garis besarnya terbaca
   dari fallback.
6. API script ACScript, tetap belum dibedah.

## Tahap 3: locallyApplied dan geometri media (24 Desember 2026)

Pertanyaan awalnya: perbandingan render preset Pak Ko Di melawan hasil
layanan web menunjukkan selisih terbesar detik 0 sampai 6 (MAE 50
sampai 60), dan dugaan awalnya atribut locallyApplied=false pada tile
dan efek lain belum dihormati renderer kita. Bukti di bawah membantah
dugaan itu dan menunjuk sebab lain.

### locallyApplied adalah atribut warisan (observasi)

- Model efek saat ini, KeyableVisualEffectRef, memang menyimpan medan
  locallyApplied di samping renderGroup dan disabledRenderGroups.
  Serializer XML menulis atribut locallyApplied dari medan itu, dan
  parser XML membacanya kembali dengan bawaan false bila atribut tidak
  ada. Jadi atributnya dipertahankan round-trip.
- Pemindaian seluruh DEX untuk pemanggilan getter-nya dan akses medan
  langsungnya menunjukkan tidak ada pembaca lain: satu-satunya pemakai
  getter adalah serializer dan referensi properti sintetis untuk data
  class, akses medan langsung hanya di konstruktor, copy, component,
  getter, dan toString kelas itu sendiri. Jalur render elemen
  (renderWithEffectsInternal) menyaring efek dari shaderGroups definisi
  efek dan disabledRenderGroups, tanpa membaca locallyApplied.
- Kesimpulan: pada aplikasi versi 5.0.273.1028425 locallyApplied
  tidak memengaruhi render. Ini konsisten dengan inventaris preset
  nyata: hampir semua efek bernilai false, termasuk tile, oscillate3,
  dan exposure pada layer media Lugu v3 dan Pak Ko Di, sedangkan yang
  true hanya segelintir (fade di Lugu v3; lumakey3, satu tile, flip3,
  dan sebagian motionblur3 di Pak Ko Di) tanpa pola perilaku yang
  berbeda di hasil web. Renderer kita mengabaikannya sama seperti
  aplikasi, dan itu sekarang keputusan terverifikasi, bukan kelalaian.
- Definisi resmi tile: kategori distort, inputImg srcType content,
  overdraw true dengan max-overdraw 0,5. Jadi tile mengulang konten
  elemennya sendiri melewati batas elemen, bukan membaca komposisi di
  bawah. Efek berparameter comp adalah jalur adjustment yang sudah
  dicatat di tahap 2, bukan locallyApplied.

### Sebab selisih tile: geometri size media (observasi)

- Shape media Pak Ko Di berukuran size 540x960 pada kanvas 720x1280
  dengan skala transformasi 2/3. Size adalah setengah bentang shape
  dari tengahnya, jadi bentang penuhnya 1080x1920 dan skala efektif
  konten 2/3 kali 1080/720 sama dengan 1: foto tepat menutupi kanvas,
  sesuai hasil web foto tunggal.
- Renderer kita sebelumnya mengabaikan size pada layer media dan
  memperlakukan gambar slot menutupi penuh kanvas pada scale 1,
  sehingga skala 2/3 menyusutkan foto ke dua pertiga kanvas lalu tile
  mirror mengisi sisanya sebagai kaleidoskop. Di Lugu v3 size 540x960
  pada kanvas 1080x1920 memberi faktor tepat 1, jadi bug ini tidak
  terlihat di preset itu.
- Perbaikan: skala efektif konten media adalah skala transformasi
  kali (2 * size / dimensi preset) per sumbu, diterapkan pada kolom
  matriks affine supaya rotasi tetap mengelilingi tengah layer.
  Layer media tanpa properti size memakai faktor 1 seperti sebelumnya.

### Pengukuran sesudah perbaikan

Render Pak Ko Di 406x720 30 FPS diulang (v4, 34,4 detik) dan MAE
rata-rata selisih absolut per kanal melawan hasil web diukur ulang
pada detik kunci yang sama. Detik 3 turun 59,8 ke 7,6, detik 4,5
turun 54,7 ke 13,4, detik 5 turun 56,1 ke 8,2. Detik 1 tetap 51,3,
wilayah lumakey3 yang belum ditafsirkan (lowThreshold beranimasi 1 ke
0 pada awal layer) plus interpolasi skala. Detik 6,3 dan 8,3 tetap
sekitar 39, wilayah pixelate2 dan transform yang skalanya masih
pendekatan. Detik 11, 12,1, 13, dan 14,5 tidak berubah karena layer
media di sana ber-size 360x640 pada kanvas 720x1280, faktor geometri
tepat 1. Ekor fourcolorgradient detik 14,5 tetap meleset, hasil web
praktis hitam.

Render ulang Lugu v3 tidak regresi: faktor geometri semua layer
medianya 1 atau 0,9995, frame slot 2 dan 3 serta ekor gradien sama
secara visual dengan render blending sebelumnya (MAE sekitar 2,2 pada
detik 11 sampai 17, tanpa piksel berbeda di atas 30). Selisih besar
detik 0 sampai 10 terhadap render contoh lama karena slot 1 kali ini
aset bawaan preset, bukan gradasi sintetis contoh lama.

## Tahap 4: arah pelekatan easing keyframe (24 Desember 2026)

Pertanyaan: easing yang tertulis pada elemen keyframe XML mengatur segmen
sebelum keyframe itu atau sesudahnya. Implementasi amrender-rs sebelumnya
mengasumsikan easing keyframe awal segmen, dicatat belum terverifikasi.

Observasi dari dekompilasi terarah kelas keyframe dan interpolasi properti:

- Model keyframe menyimpan nilai, waktu, easing, dan smoothing; easing
  tidak pernah null, bawaannya linear. Atribut `e` yang tidak tertulis di
  XML berarti linear.
- Fungsi nilai properti pada suatu waktu mencari keyframe terdekat sebelum
  atau tepat pada waktu itu dan keyframe terdekat sesudah atau tepat pada
  waktu itu. Bila keduanya ada dan berbeda, progres segmen dihitung linear
  dari kedua waktu keyframe, lalu dibengkokkan oleh easing keyframe
  sesudah segmen, dan hasilnya dipakai menginterpolasi nilai keyframe
  sebelum ke nilai keyframe sesudah.
- Di luar keyframe terluar nilai ditahan: sebelum keyframe pertama nilai
  keyframe pertama, sesudah keyframe terakhir nilai keyframe terakhir.

Jadi easing melekat pada keyframe akhir segmen, mengatur segmen yang
menuju keyframe itu, bukan segmen sesudahnya. Asumsi lama kita terbalik.

Bukti pengukuran preset Pak Ko Di: layer pembuka scale berkeyframe
1,101736 pada t 0,000836 tanpa easing menuju 0,666667 pada t 0,321799
dengan easing cubicBezier 0,42 0 0 1, layer 0 sampai 5982 ms, jadi segmen
berakhir sekitar 1,925 detik. Dengan arah lama segmen itu linear; dengan
arah terbukti bobotnya mengikuti kurva tersebut. Sesudah perbaikan, MAE
render kita lawan hasil web turun di semua detik kunci: detik 0,2 dari
13,5 ke 2,5, detik 0,5 dari 43,8 ke 20,6, detik 1 dari 54,2 ke 7,1,
detik 1,5 dari 42,8 ke 6,5, detik 3 dari 7,4 ke 7,4, detik 5 dari 8,2
ke 7,5, detik 11 dari 27,6 ke 6,8, dan detik 14,5 dari 41,9 ke 8,3.
Dua wilayah terakhir ikut membaik karena segmen keyframe di sana juga
selama ini memakai easing keyframe yang salah.

## Tahap 5: sisa selisih detik 0,5 Pak Ko Di (24 Desember 2026)

Sesudah tahap 4, sisa selisih terbesar lawan hasil web adalah detik 0,5
sebesar 20,6, wilayah lumakey3 dan motionblur2 layer pembuka. Layer itu
juga membawa tile, swing2, dua oscillate3, dan fade ber-atribut
hidden=true. Tiga tersangka terbukti:

- Rumus feather lumakey per versi, dibaca dari berkas definisi efek di
  assets APK sebagai deskripsi perilaku, shader tidak disalin.
  lumakey3: luminansi adalah dot warna dengan bobot Rec.709 bila
  weighted atau bobot seragam sepertiga bila tidak; transisi bawah
  smoothstep selebar feather yang ujung atasnya
  lowThreshold*(1+feather)-0,001, transisi atas cerminannya dengan ujung
  bawah highThreshold*(1+feather)-feather+0,001. Jadi pita transisi
  bergeser naik sebesar lowThreshold*feather dari tafsiran lama
  [low-feather, low] berbobot Rec.601. Pada detik 0,5 lowThreshold
  sekitar 0,688 dan feather 0,05, pergeserannya sekitar 0,034, cocok
  dengan offset ambang hasil pemindaian frame web. lumakey2 memakai
  panjang vektor warna berbobot dan transisi berpusat di ambang;
  lumakey versi pertama smoothstep berpusat di threshold atas panjang
  vektor warna mentah.
- Efek hidden tidak pernah di-parse renderer: fade tersembunyi layer
  pembuka ikut diterapkan dan menggelapkan awal reveal. Tahap 2 sudah
  mencatat jalur render aplikasi hanya menjalankan efek tidak hidden.
  Atribut hidden sekarang dibaca parser dan efeknya dilewati di semua
  jalur render.
- Batas cubicBezier aplikasi tidak dipakai mesin web. Dekompilasi ulang
  kelas easing membuktikan aplikasi membatasi p1x maks 0,95 dan p2x min
  0,05 saat menyelesaikan kurva. Tetapi skala layer pembuka
  cubicBezier 0,42 0 0 1 pada hasil web sekitar 2 persen lebih kecil
  pada detik 0,5 sampai 0,6 dan menyatu di detik 1, persis selisih
  kurva tanpa batas p2x. Renderer melepas batas itu mengikuti
  referensi terukur; ini penyimpangan sadar dari aplikasi, bukan
  temuan bahwa aplikasi tidak membatasinya.

Motion blur bukan tersangka utama: mengaburkan frame referensi sebelum
lumakey dalam simulasi hanya menurunkan MAE di bawah 1 poin, dan geser
frame maupun geser posisi tidak menjelaskan selisihnya.

Sesudah ketiga perbaikan, render v7 pengaturan contoh yang sama
(406x720, 30 FPS) memberi MAE lawan hasil web, v6 ke v7, diukur pada
indeks frame round(detik*30): detik 0,2 turun 2,5 ke 1,8, detik 0,5
turun 20,6 ke 8,2, detik 1 naik tipis 7,1 ke 7,5, detik 1,5 naik 6,5
ke 7,3, detik 3 naik 7,4 ke 7,5, detik 5 naik 7,4 ke 7,5, detik 6,3
tetap sekitar 40,6, detik 8,3 tetap 46,6, detik 11 naik 6,8 ke 7,0,
detik 12,1 tetap 44,1, detik 13 tetap 17,1, detik 14,5 turun 8,3 ke
7,9. Kenaikan tipis di segmen lain adalah harga melepas batas
cubicBezier di segmen yang kurvanya memang berbatas di aplikasi.
Sisa selisih terbesar sekarang wilayah pixelate2 dan transform detik
6,3 sampai 12,1.

## Tahap 6: wilayah pixelate2 dan transform Pak Ko Di (24 Desember 2026)

Sesudah tahap 5, sisa selisih terbesar lawan hasil web adalah wilayah
pixelate2 dan transform: detik 6,3 sebesar 40,6, detik 8,3 sebesar
46,6, detik 12,1 sebesar 44,1, detik 13 sebesar 17,1. Tiga shape
penyesuaian di wilayah itu ber-efek tile, lift fill 0, transform scale
berkeyframe 1 ke 1,7, lalu pixelate2 size 25 vignette 1, dengan
opacity shape memudar 1 ke 0. Bersamaan aktif shape lift dan wavewarp2
dan layer media ber-gaussianblur, wavewarp2, dan circularripple2.
Tersangka terbukti dari berkas definisi efek resmi di assets APK,
dibaca sebagai deskripsi perilaku tanpa menyalin shader:

- lift adalah Copy Background, bukan pengangkat titik hitam. Inputnya
  konten elemen dan comp; keluarannya campuran comp yang dimask alpha
  konten dan konten sendiri sebesar fill. fill 0 berarti salinan latar
  termask alpha shape. Renderer lama menafsirkannya sebagai LUT
  pengangkat titik hitam dan menerapkan efek penyesuaian langsung ke
  kanvas.
- Opacity shape penyesuaian diabaikan renderer lama. Padahal opacity
  elemen diterapkan sesudah efek saat backing dikompositkan, jadi
  opacity memudar 1 ke 0 melemahkan seluruh hasil transform dan
  pixelate di atas gambar asal. Hasil lama zoom pixelate kekuatan
  penuh, hasil web campuran sekitar separuh kekuatan, terlihat dari
  fraksi piksel tetangga yang hampir sama 0,84 lawan 0,33 dan
  kecerahan lama lebih tinggi 10 sampai 16 poin.
- vignette pixelate2 bukan kekuatan campuran hasil pixelate. Hasil
  dicampur ke arah warna pangkat tiga yang dijepit 0,9 dan alpha
  pangkat tiga, sebesar vignette kali smoothstep jarak posisi dalam
  sel dari sudut sel, hanya bila size di atas 1,5. Itu grid gelap
  halus pada hasil web. threshold adalah ambang alpha hasil sampel,
  bukan luminansi; saturation menskalakan warna premultiplied dan
  alpha sebesar max(alpha, saturation)/alpha. Ukuran sel sudah benar:
  periode grid web terukur 14 piksel output, sama dengan size 25 kali
  rasio 406/720. Titik sampel mengikuti rumus kisi definisinya,
  bergeser setengah sel dari tengah sel geometris, kisi berpusat di
  tengah layer bila screenSpace false, offset per seribu koordinat
  ternormalisasi.
- transform: offset per lima ratus koordinat layer ternormalisasi
  dengan sumbu y terbalik, hasil dikali alpha, maskToLayer mengalikan
  hasil dengan alpha asal, dan fill mengompositkan warna asal kali
  fill di bawah hasil. Scale mengelilingi tengah layer sudah benar.

Perbaikan: shape penyesuaian sekarang digambar ke backing berisi
konten shape, lift menyalin comp termask alpha konten, efek berikutnya
bekerja berurutan pada backing, lalu backing dikompositkan dengan
opacity elemen. Pixelate2 dan transform mengikuti perilaku definisi
resminya di atas. Yang masih pendekatan: tengah layer pixelate dan
transform dianggap tengah kanvas, tanda putaran angle, dan lift pada
layer media masih memakai LUT lama karena jalur sampling media belum
punya akses comp.

Render v8 pengaturan contoh yang sama (406x720, 30 FPS, 452 frame,
35,6 detik, audio AAC utuh) memberi MAE lawan hasil web, v7 ke v8,
indeks frame round(detik*30): detik 0,2 tetap 1,8, detik 0,5 tetap
8,2, detik 1 tetap 7,5, detik 3 tetap 7,5, detik 5 tetap 7,5, detik
6,3 turun 40,6 ke 21,5, detik 8,3 turun 46,6 ke 27,0, detik 11 tetap
7,0, detik 12,1 turun 44,1 ke 27,7, detik 13 naik tipis 17,1 ke
17,5, detik 14,5 tetap 7,9. Kecerahan rata-rata wilayah itu sekarang
cocok dalam sekitar 2 poin. Sisa selisih wilayah pixelate dan
transform diduga dari fase kisi sel, wavewarp2 shape penyesuaian yang
bersamaan aktif, dan pendekatan gaussianblur serta circularripple2
layer media di bawahnya.


## Tahap 7: sisa wilayah pixelate Pak Ko Di, wavewarp2 (24 Desember 2026)

Sesudah tahap 6, sisa selisih wilayah pixelate dan transform adalah
detik 6,3 sebesar 21,5, detik 8,3 sebesar 27,0, detik 12,1 sebesar
27,7, detik 13 sebesar 17,5, sedangkan detik kunci lain 1,8 sampai
8,2. Sumbangan tersangka dipisahkan dengan varian diagnostik salinan
workdir yang efeknya disembunyikan, diukur lawan hasil web pada detik
yang sama. Tanpa semua wavewarp2 MAE turun ke 15,5, 20,1, 27,1, 12,9.
Tanpa wavewarp2 shape penyesuaian saja turun ke 18,7, 23,6, 24,4,
16,9. Tanpa gaussianblur dan circularripple2 nyaris tidak berubah,
21,3, 27,1, 27,6, 16,2. Tanpa pixelate2 dan transform memburuk ke
39,7, 42,7, 40,9, jadi kedua efek itu membantu. Fase kisi pixelate
sumbu x sudah sama antara kedua hasil, puncak gradien sama-sama di
modulo 14 yang sama dengan periode grid 14 piksel. Kesimpulan:
tersangka utama wavewarp2, bukan fase kisi pixelate.

Definisi resmi wavewarp2 di assets APK, dibaca sebagai deskripsi
perilaku tanpa menyalin shader: parameter m1 berlabel spacing bawaan
20, m2 berlabel magnitude bawaan 4, a1d arah rambat, a2d sudut warp
relatif terhadap a1d, phase, damping, dampingSpace, dampingOrigin,
screenSpace. Koordinat st adalah layerNorm atau screenNorm 0..1 sumbu
y ke atas. Proyeksi st ke arah rambat a1d dikali m1 yang dilemahkan
dampingSpace menjadi argumen sinus ditambah phase siklus. Titik
sampel digeser sepanjang arah mutlak a1d+a2d sebesar m2/100 kali
sinus itu, dilemahkan damping terhadap dampingOrigin. Jadi m1 adalah
frekuensi ruang dan m2 amplitudo persen ternormalisasi, kebalikan
tafsiran renderer lama yang menganggap m1 amplitudo piksel gelombang
pertama dan m2 amplitudo gelombang kedua berperiode satu bentang.
Selain itu layer media preset ini menumpuk dua wavewarp2, sedangkan
renderer lama menyimpannya sebagai satu nilai sehingga hanya yang
terakhir yang bekerja.

Dua definisi pendamping ikut diluruskan. circularripple2: centerPoint
bawaan titik asal, digeser per seribu dengan x terbalik relatif tengah
layer, sumbu y diskalakan rasio aspek layar sebelum jarak radial
dihitung, redaman smoothstep antara radius dalam dan luar yang
masing-masing berjarak radius*feather/2 dari radius, amplitudo
setengah strength, dan phase ditambahkan ke argumen sinus. Renderer
lama memakai pusat [0,5, 0,5], amplitudo strength penuh, tanda sinus
terbalik, dan redaman hanya di luar radius. gaussianblur: pass
horizontal dan vertikal pada buffer downsample 2, ukuran kernel per
sisi strength/2 * 1,14/12 * panjang diagonal ukuran preview dalam
piksel buffer, sigma kernel adalah kernel dibagi 2,146. Renderer lama
memakai sigma strength kali 5 persen sisi terpendek, sekitar separuh
nilai resminya pada output contoh.

Perbaikan: WavewarpParams mengikuti perilaku di atas, semua wavewarp2
bertumpuk diterapkan berurutan, st layerNorm media didekati koordinat
sumber ternormalisasi kanvas dan shape dari koordinat lokalnya,
screenSpace memakai koordinat piksel tujuan, sumbu y ternormalisasi
ke atas. CircularRippleParams dan sigma gaussianblur mengikuti rumus
resminya, tengah layer ripple dianggap tengah kanvas dan ukuran
preview blur dianggap ukuran output, keduanya pendekatan tersisa.

Render v9 pengaturan contoh yang sama (406x720, 30 FPS, audio AAC
utuh, efek dan blending belum ditafsirkan tidak ada) memberi MAE lawan
hasil web, v8 ke v9, indeks frame round(detik*30): detik 0,2 tetap
1,8, detik 0,5 tetap 8,2, detik 1 tetap 7,5, detik 3 tetap 7,5, detik
5 tetap 7,5, detik 6,3 turun 21,5 ke 8,5, detik 8,3 turun 27,0 ke
6,6, detik 11 tetap 7,0, detik 12,1 turun 27,7 ke 8,7, detik 13 turun
17,5 ke 8,2, detik 14,5 tetap 7,9. Wilayah pixelate sekarang setara
sisa preset. Selisih tersisa di kisaran 7 sampai 9 di hampir semua
detik kunci, belum dipisahkan antara encode, resolusi, dan perilaku
efek lain seperti oscillate3 dan motion blur.

## Tahap 8: outro fourcolorgradient Pak Ko Di (24 Desember 2026)

Sisa selisih outro sesudah tahap 7: detik 14,5 MAE 7,9 dengan
rata-rata kecerahan web 5,8 dan maks 22 melawan kita 7,4 dan maks 24,
detik 14 MAE 25,1, detik 13,5 MAE 61,0. Garis putih redup berputar
memang isi preset, hasil kita tampil sebagai batang keras sempit yang
terlalu terang sedangkan hasil web gradien lembut lebar.

Parameter presetnya: shape rect tanpa fillColor aktif 13,050 sampai
14,949 detik, size 110,086x100, lokasi tengah kanvas, skala
1,354x7,133, rotasi 0 ke 720 derajat, opacity 0 ke 1 pada progres
0,342 lalu ke 0. Efek berurutan tile mirror skala 1 phase 0 angle 0,
lalu fourcolorgradient warna hitam, putih, hitam, putih, offset
(0,-500), (500,-500), (500,0), offset4 absen, blend 0,496, alpha
0,95, blendMode normal.

Definisi resmi fourcolorgradient di assets APK, dibaca sebagai
deskripsi perilaku tanpa menyalin shader: koordinat gradien adalah
layerNorm, posisi warna offset dipetakan x/500 dan -y/500 sehingga
offset bawaan, termasuk offset4 (0,0) yang absen di preset, adalah
empat sudut layer. Tiap warna berbobot smoothstep dari satu
dikurangi jarak layerNorm ke posisinya. Pembilang memakai bobot
berpangkat 1/blend, penyebut jumlah bobot tanpa pangkat, alpha warna
ikut di pembilang lalu alpha gradien dipaksa 1, ada dither
sub-level. BlendMode normal memakai RGB gradien, multiply dan
screen melawan warna konten, hasil akhir dicampur ke konten sebesar
alpha efek. Definisi tile menandai dirinya overdraw dengan
max-overdraw 0,5 dan mengulang konten elemen melewati batas layer.

Tersangka dipisahkan dengan simulasi frame detik 14 dan 14,5:
rumus resmi di layerNorm tanpa batas dengan dasar putih memberi MAE
sekitar 0,6 sampai 0,7 sebelum encode, dasar hitam lebih buruk,
koordinat layerNorm terpotong 0..1 lebih buruk, dan cakupan sebatas
shape jauh lebih buruk. Jadi yang salah adalah ruang koordinat dan
bobot jarak tafsiran lama, jarak terbalik piksel preset berpangkat
2*blend, ditambah tile yang tidak diterapkan ke jalur shape warna
sehingga gradien terpotong di tepi shape. Warna dasar putih, alpha,
rotasi, dan opacity terbukti sudah benar.

Perbaikan: FourColorGradientParams mengikuti perilaku resmi di
layerNorm, shape ber-tile sebelum fourcolorgradient digambar ke
kotak pembatas layar shape tertransformasi yang diperluas 1,5 kali
sesuai max-overdraw 0,5, alpha konten sesudah tile dari pembungkusan
mirror atau berulang, skala, dan angle tile. PENDEKATAN tersisa:
geometri backing persis belum terbaca dari APK, perluasan kotak
pembatas 1,5 kali dikalibrasi dari frame web, dan dither sub-level
tidak ditiru.

Render v10 pengaturan contoh yang sama (406x720, 30 FPS, audio AAC
utuh, efek dan blending belum ditafsirkan tidak ada) memberi MAE
lawan hasil web, v9 ke v10, indeks frame round(detik*30): detik 0,5
tetap 8,11, detik 3 tetap 7,27, detik 6,3 tetap 8,39, detik 8,3
tetap 6,47, detik 11 tetap 6,77, detik 13 turun 8,10 ke 8,09, detik
13,5 turun 60,95 ke 4,22, detik 14 turun 25,09 ke 0,60, detik 14,5
turun 8,03 ke 0,19, detik 14,9 tetap 0,00. Rata-rata dan maks detik
14,5: web 5,83 dan 22, v10 5,87 dan 22. Outro sekarang wilayah
paling cocok di preset.

## Lampiran: 315 efek dan parameternya

Parameter inputImg dihilangkan dari tabel. Kategori internal berarti efek
tidak muncul di UI tapi dipakai mesin.

| Id efek | Kategori | Parameter |
| --- | --- | --- |
| com.alightcreative.effects.360-reorient-sphere | distort | orient, rotate |
| com.alightcreative.effects.bendwarp | distort | originType, amount, offset, oppositeType, highLimit, lowLimit |
| com.alightcreative.blend.colorburn | internal | comp |
| com.alightcreative.blend.colordodge | internal | comp |
| com.alightcreative.blend.colormultiply | internal | comp |
| com.alightcreative.blend.color | internal | comp |
| com.alightcreative.blend.darken | internal | comp |
| com.alightcreative.blend.darkercolor | internal | comp |
| com.alightcreative.blend.diff | internal | comp |
| com.alightcreative.blend.divide | internal | comp |
| com.alightcreative.blend.exclusion | internal | comp |
| com.alightcreative.blend.hardlight | internal | comp |
| com.alightcreative.blend.hue | internal | comp |
| com.alightcreative.blend.lighten | internal | comp |
| com.alightcreative.blend.lightercolor | internal | comp |
| com.alightcreative.blend.linearburn | internal | comp |
| com.alightcreative.blend.lineardodge | internal | comp |
| com.alightcreative.blend.linearlight | internal | comp |
| com.alightcreative.blend.luminance | internal | comp |
| com.alightcreative.blend.overlay | internal | comp |
| com.alightcreative.blend.pinlight | internal | comp |
| com.alightcreative.blend.saturation | internal | comp |
| com.alightcreative.blend.softlight | internal | comp |
| com.alightcreative.blend.softoverlay | internal | comp |
| com.alightcreative.blend.subtract | internal | comp |
| com.alightcreative.blend.vividlight | internal | comp |
| com.alightcreative.effects.blink | opacity | freq |
| com.alightcreative.effects.blink2 | opacity | freq |
| com.alightcreative.effects.blocknoise | procedural | size, stretch, amount, mono, freeze, extremes, position, overshoot |
| com.alightcreative.effects.blocknoise2 | procedural | size, stretch, amount, mono, freeze, extremes, position, overshoot, seed |
| com.alightcreative.effects.boxblur | blur | hblur, strength, iter |
| com.alightcreative.effects.boxblur2 | blur | hblur, strength, iter |
| com.alightcreative.effects.boxblur3 | blur | ds1, hblur, strength |
| com.alightcreative.effects.brightcont2 | color | brightness, contrast |
| com.alightcreative.effects.brightcont | color | brightness, contrast, brightness, contrast |
| com.alightcreative.effects.bumpmap | color | comp, bumpmap_a, bumpmap_b, imgNo, texNo, texColor, mirror, texScale, texStretch, texAngle, texCrop, texTwirl, texOffset, shadingType, lightIntensity, shine, spec, ambient, lightColor, shineColor, lightDir, lightDepth, height, smoothing, mask |
| com.alightcreative.effects.bumpmap2 | color | comp, bumpmap_a, bumpmap_b, imgNo, texNo, texColor, mirror, texScale, texStretch, texAngle, texCrop, texTwirl, texOffset, shadingType, lightIntensity, shine, spec, ambient, lightColor, shineColor, lightDir, lightDepth, height, smoothing, mask |
| com.alightcreative.effects.cartoon | color | strength, outline_color |
| com.alightcreative.effects.channelmap | internal | red, green, blue, alpha |
| com.alightcreative.effects.channelmaphsv | internal | hue, sat, val, alpha |
| com.alightcreative.effects.checker | procedural | position, amount, stretch, color, punchout, smoothing, angle, screenSpace |
| com.alightcreative.effects.checker2 | procedural | position, amount, stretch, color, punchout, smoothing, angle, screenSpace |
| com.alightcreative.effects.checkerdissolve | opacity | amount, size, stretch, seed, fade, offset |
| com.alightcreative.effects.checkerdissolve2 | opacity | amount, size, stretch, seed, fade, offset |
| com.alightcreative.effects.chromakey-adv | matte | c1active, c1mode, c1color, c1threshold, c1feather, c1luma, c2active, c2mode, c2color, c2threshold, c2feather, c2luma, c3active, c3mode, c3color, c3threshold, c3feather, c3luma, c4active, c4mode, c4color, c4threshold, c4feather, c4luma, showMask |
| com.alightcreative.effects.chromakey | matte | keyColor, threshold, feather, defringe, invert |
| com.alightcreative.effects.chromaticvortexblur | blur | centerPoint, strength, radius, colorAberration, centerChannel, mode |
| com.alightcreative.effects.chromaticzoomblur | blur | centerPoint, strength, adaptive |
| com.alightcreative.effects.circularripple | distort | centerPoint, frequency, strength, phase, radius, feather |
| com.alightcreative.effects.circularripple2 | distort | centerPoint, frequency, strength, phase, radius, feather |
| com.alightcreative.effects.clouds | procedural | color1, color2, offsx, offsy, parrx, parry, octaves, intensity, scale, defringe |
| com.alightcreative.effects.clouds2 | procedural | parr, offs, scale, stretch, scale, intensity, seed, color1, color2, octaves |
| com.alightcreative.effects.clouds3 | procedural | parr, offs, scale, stretch, scale, intensity, seed, color1, color2, octaves |
| com.alightcreative.effects.coloradj | color | brightness, contrast, saturation, vib, hue |
| com.alightcreative.effects.colorbalance | color | crLow, mgLow, ybLow, crMid, mgMid, ybMid, crHigh, mgHigh, ybHigh, fixLum |
| com.alightcreative.effects.colorhot | color |  |
| com.alightcreative.effects.colorhot2 | color | gamma |
| com.alightcreative.effects.colorize | color |  |
| com.alightcreative.effects.colortemperature | color | temperature, strength |
| com.alightcreative.effects.colortint | color |  |
| com.alightcreative.effects.colortune | color |  |
| com.alightcreative.effects.colortune2 | color |  |
| com.alightcreative.contourgrad | drawing | xDistBuf, color1, color2, width, offset, alpha, fill, fade |
| com.alightcreative.contour | drawing | xDistBuf, color, offset, width, alpha, fill, count, phase, fade |
| com.alightcreative.effects.contourstrips | procedural | blurBuf, amount, width, angle, thickness, phase, invert, lineColor, color1, color2, lightColor, lightAngle, strength, heightSource, maskToLayer |
| com.alightcreative.effects.counter | text | offset, scale |
| com.alightcreative.effects.cube | 3d | position, orient, angle, width, height, depth, crop, zdist, enableLight, lightIntensity, lightColor, light, lightDepth |
| com.alightcreative.effects.cube2 | 3d | orient, rotate, width, height, depth, texCrop, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth |
| com.alightcreative.effects.curl | distort | center, offset, radius, origin, curlFrom, curlDirection, stretch, circleAlpha, circleColor |
| com.alightcreative.effects.darkglow | color | strength, threshold, color, blend, alpha, downImg, hblur, vblur |
| com.alightcreative.effects.dblur | blur | strength, angle |
| com.alightcreative.effects.differencematte | matte | comp, threshold, feather, density, offset, mode, sampling |
| com.alightcreative.effects.diff | color | comp |
| com.alightcreative.effects.displacemaprad | distort | comp, offsAngle, offsRadius, typex, typey, edges, centerPoint, fromctr, invert |
| com.alightcreative.effects.displacemap | distort | comp, offs, type, edges, fromctr, invert |
| com.alightcreative.effects.displacemap2 | distort | comp, offs, typex, typey, edges, fromctr, invert |
| com.alightcreative.effects.displacemap3 | distort | comp, offs, typex, typey, edges, fromctr, invert |
| com.alightcreative.effects.dissolve | opacity | amount, seed |
| com.alightcreative.effects.dots | procedural | scale, phase, radius, feather, color, color2, density, position, fill, seed |
| com.alightcreative.effects.dots2 | procedural | scale, phase, radius, feather, color, color2, density, position, fill, alpha, blendMode, seed, slack |
| com.alightcreative.effects.drawing.progress | drawing | start, end |
| com.alightcreative.effects.repeat.echokf | other | seconds, count, alpha, mode |
| com.alightcreative.effects.edgeglow | drawing | edge, hblur, smoothing, threshold, invert, strength, spread, fillColor, blend, gamma, brightness, tintColor, tint |
| com.alightcreative.effects.electricedges | drawing | blurBuf, comp, strength, strength, distance, thickness, complexity, segments, distOffs, disort, color1, color2, alpha, glowAlpha, seed, evolution, fill, maskStrength, maskEvolution, maskScale, maskSeed, maskColor, renderContours, contourCount, contourOffset, contourAngle, blendMode |
| com.alightcreative.effects.energybeam | procedural | start, end, color1, color2, spread, alpha, glowAlpha, haloAlpha, haloSpread, color3, clip, progress, blur, blendMode, fstr, freq, vstr, vfreq, vphase, randness, evolution |
| com.alightcreative.effects.exposure | color | exposure, gamma, gamma, offset |
| com.alightcreative.effects.facemotion | transform |  |
| com.alightcreative.effects.fade | opacity | inTime, outTime |
| com.alightcreative.effects.fastboxblur | blur | ds1, ds2, hblur, strength, iter |
| com.alightcreative.effects.feather | opacity | ds1, ds2, hblur, strength, iter |
| com.alightcreative.effects.fillbehind | other | blurBuf, strength, feather, saturation, brightness, gamma, alpha, fgAlpha, tintColor, tintStrength, edgeColor, edgeStrength, scanLines, scanLineCount, fgOffset, fgScale, bgOffset, bgScale |
| com.alightcreative.effects.findedges-edgeglow | drawing | smoothing, threshold, invert |
| com.alightcreative.effects.findedges | drawing | smoothing, threshold, invert |
| com.alightcreative.effects.flicker | opacity | freq, mag, seed, basis |
| com.alightcreative.effects.flicker2 | opacity | freq, mag, seed, basis |
| com.alightcreative.effects.flip | 3d | angle, axis, crop, zdist, enableLight, lightIntensity, lightColor, light, lightDepth |
| com.alightcreative.effects.flip2 | 3d | angle, axis, crop, zdist, solid, solidColor, thickness, enableLight, lightIntensity, lightColor, light, lightDepth |
| com.alightcreative.effects.flip3 | 3d | angle, axis, pivot, crop, zdist, solid, solidColor, thickness, enableLight, lightIntensity, lightColor, shine, spec, ambient, lightDir, lightDepth |
| com.alightcreative.fourcolorgradient | color | color1, offset1, color2, offset2, color3, offset3, color4, offset4, blend, alpha, blendMode |
| com.alightcreative.effects.fractalwarp | distort | GAIN, LACUNARITY, AMP, SPEED, FREQ, LUMA |
| com.alightcreative.effects.fractalwarp2 | distort | mag, offsx, offsy, parrx, parry, octaves, intensity, scale, screenSpace, defringe |
| com.alightcreative.effects.fractalwarp3 | distort | offs, parr, mag, scale, intensity, offsx, offsy, parrx, parry, screenSpace, octaves, defringe |
| com.alightcreative.effects.fractalwarp4 | distort | offs, parr, mag, scale, intensity, screenSpace, octaves |
| com.alightcreative.effects.gaussianblur | blur | strength, downImg, hblur, vblur |
| com.alightcreative.effect.glass | distort | comp, xDistBuf, radius, angle_d, angle_s, color_d, color_s, intensity_d, intensity_s, elevation_d, elevation_s, spec, refract, fill |
| com.alightcreative.effect.glass2 | distort | comp, xDistBuf, radius, angle, elevation, intensity, color_d, color_s, refract, shine, spec, fill |
| com.alightcreative.inner-glow | drawing | xDistBuf, radius, alpha, hardness, color, blendMode, quality |
| com.alightcreative.glow | drawing | comp, xDistBuf, radius, alpha, hardness, color, blendMode, quality |
| com.alightcreative.effects.glowscan | drawing | hblur, threshold, radius, power, strength, fillColor, blend, fill, alpha |
| com.alightcreative.effects.gradientdisplace | distort | comp, strength, smoothing |
| com.alightcreative.gradientmap | color | color1, color2 |
| com.alightcreative.gradientoverlay | color | color1, color2, angle, offset, scale, alpha, gradType, blendMode |
| com.alightcreative.gradientoverlay2 | color | color1, color2, angle, offset, scale, alpha, gradType, blendMode |
| com.alightcreative.effects.grid | procedural | position, spacing, width, color, punchout, smoothing, screenSpace |
| com.alightcreative.effects.grid2 | procedural | position, spacing, width, color, punchout, smoothing, screenSpace |
| com.alightcreative.effect.growparts | transform | progress, depth |
| com.alightcreative.effects.grunge | procedural | blurBuf, grunge_a, grunge_b, strength, t1active, t1region, t1grain, t1scale, t1angle, t1offset, t1gamma, t1contrast, t1alpha, t1color, t1burn, t1spread, t1choke, t1invert, t1light, t1lightAngle, t1blendMode, t2active, t2region, t2grain, t2scale, t2angle, t2offset, t2gamma, t2contrast, t2alpha, t2color, t2burn, t2spread, t2choke, t2invert, t2light, t2lightAngle, t2blendMode, t3active, t3region, t3grain, t3scale, t3angle, t3offset, t3gamma, t3contrast, t3alpha, t3color, t3burn, t3spread, t3choke, t3invert, t3light, t3lightAngle, t3blendMode, t4active, t4region, t4grain, t4scale, t4angle, t4offset, t4gamma, t4contrast, t4alpha, t4color, t4burn, t4spread, t4choke, t4invert, t4light, t4lightAngle, t4blendMode, t5active, t5region, t5grain, t5scale, t5angle, t5offset, t5gamma, t5contrast, t5alpha, t5color, t5burn, t5spread, t5choke, t5invert, t5light, t5lightAngle, t5blendMode, t6active, t6region, t6grain, t6scale, t6angle, t6offset, t6gamma, t6contrast, t6alpha, t6color, t6burn, t6spread, t6choke, t6invert, t6light, t6lightAngle, t6blendMode, t7active, t7region, t7grain, t7scale, t7angle, t7offset, t7gamma, t7contrast, t7alpha, t7color, t7burn, t7spread, t7choke, t7invert, t7light, t7lightAngle, t7blendMode, t8active, t8region, t8grain, t8scale, t8angle, t8offset, t8gamma, t8contrast, t8alpha, t8color, t8burn, t8spread, t8choke, t8invert, t8light, t8lightAngle, t8blendMode, d1active, d1region, d1offset, d1fromctr, d1grain, d1scale, d1angle, d1toffset, d1gamma, d1contrast, d2active, d2region, d2offset, d2fromctr, d2grain, d2scale, d2angle, d2toffset, d2gamma, d2contrast, c1active, fillColor, fillColorBlend |
| com.alightcreative.effects.halftonedotscmyk | drawing | amount, strength, blackWeight, angle, phase |
| com.alightcreative.effects.halftonedots | drawing | amount, strength, angle, phase, color1, color2 |
| com.alightcreative.effects.halftonelines | drawing | amount, strength, angle, phase, color1, color2 |
| com.alightcreative.effects.hexarray | procedural | position, size, stretch, test, colorMode, color1, color2, color3, alpha, blendMode, alphaScale, copyAlpha, lineWidth, feather, angle, screenSpace |
| com.alightcreative.effects.hexrotate | distort | rotate, warpAngle, position, size, stretch, angle, screenSpace, twirl, seed, maskToLayer |
| com.alightcreative.effects.hexshift | distort | strength, position, size, stretch, angle, seed, screenSpace, maskToLayer |
| com.alightcreative.effects.hextile | distort | position, size, stretch, test, colorMode, color1, color2, color3, blendMode, alphaScale, copyAlpha, lineWidth, feather, angle, maskToLayer, texCrop, texTwirl, edges, screenSpace |
| com.alightcreative.effects.highlightshadow | color | highlights, shadows |
| com.alightcreative.effects.hueshift | color | hue, hue |
| com.alightcreative.effects.innerblur | blur | hblur, strength, iter |
| com.alightcreative.internal.border-center | internal | xDistBuf, b0size, b0color |
| com.alightcreative.internal.border-inside | internal | xDistBuf, b0size, b0color |
| com.alightcreative.internal.border-outside | internal | xDistBuf, b0size, b0color |
| com.alightcreative.internal.border-three | internal | xDistBuf, maxsize, b0size, b0color, b0direction, b1size, b1color, b1direction, b2size, b2color, b2direction |
| com.alightcreative.internal.border-two | internal | xDistBuf, maxsize, b0size, b0color, b0direction, b1size, b1color, b1direction |
| com.alightcreative.internal.border | internal | xDistBuf, maxsize, b0size, b0color, b0direction, b1size, b1color, b1direction, b2size, b2color, b2direction, b3size, b3color, b3direction, b4size, b4color, b4direction, b5size, b5color, b5direction, b6size, b6color, b6direction, b7size, b7color, b7direction, b8size, b8color, b8direction |
| com.alightcreative.internal.shadow | internal | downImg, hblur, sigma, sdx, sdy, color, alpha |
| com.alightcreative.effects.invert | color | invertRed, invertGreen, invertBlue |
| com.alightcreative.effects.irridescence | procedural | GAIN, LACUNARITY, AMP, SPEED, FREQ, LUMA |
| com.alightcreative.effects.irridescence2 | procedural | POS, FREQ, SMOOTHNESS, LACUNARITY, AMP, LUMA |
| com.alightcreative.effects.jitter | transform | angle, freq, mag, seed, slack, zjitter |
| com.alightcreative.effects.kaleidoscope | distort | rcount, centerPoint, offsetAngle, mirror |
| com.alightcreative.effects.layernormtest | color | f1, f2 |
| com.alightcreative.effects.lensblur | blur | strength, radius, cx, cy |
| com.alightcreative.effects.lensblur2 | blur | centerPoint, strength, radius, cx, cy |
| com.alightcreative.effects.lensflare | procedural | position, radius, brightness, shine, color, pointCount, alpha, blendMode |
| com.alightcreative.effects.lift | internal | comp, fill |
| com.alightcreative.effects.lightglow | color | strength, threshold, intensity, color, blend, halo, alpha, downImg, hblur, vblur |
| com.alightcreative.effects.lightning | procedural | start, end, evolution, seed, color1, color2, color3, limit, intensity, glow, core, alpha, count, octaves, smooth, blendMode |
| com.alightcreative.effects.longshadow | color | size, angle, color, alpha, solidity, fill, fade, fadeType |
| com.alightcreative.effects.longshadow2 | color | size, angle, color, alpha, solidity, fill, fade, fadeType |
| com.alightcreative.effects.lumakey | matte | threshold, feather, invert |
| com.alightcreative.effects.lumakey2 | matte | lowThreshold, highThreshold, feather, invert, weighted |
| com.alightcreative.effects.lumakey3 | matte | lowThreshold, highThreshold, feather, invert, weighted |
| com.alightcreative.effects.lumastamper | matte | color, clipLow, clipHigh, gamma, invert |
| com.alightcreative.effects.magnifybg | other | comp, scale, scaleMask, sample |
| com.alightcreative.effects.maskblur | blur | comp, hblur, strength, iter, channel |
| com.alightcreative.mattechoke | matte | xDistBuf, choke, feather, invert |
| com.alightcreative.effects.mattechoke | matte | xDistBuf, choke, feather, invert |
| com.alightcreative.effects.mattefringe | matte | xDistBuf, comp, thickness, feather, excludeColor1, threshold1, excludeColor2, threshold2, excludeColor3, threshold3 |
| com.alightcreative.effects.mirror | distort | centerPoint, strength, type, blendMode, alpha, offset, radius |
| com.alightcreative.effect.morphpath | transform | progress |
| com.alightcreative.effects.mosaic | blur | hblur, size, phase |
| com.alightcreative.effects.motionblur | blur | tune, usePos, useScale, useAngle |
| com.alightcreative.effects.motionblur2 | blur | tune, usePos, useScale, useAngle |
| com.alightcreative.effects.motionblur3 | blur | tune, usePos, useScale, useAngle |
| com.alightcreative.effects.motionblur4 | blur | tune, usePos, useScale, useAngle |
| com.alightcreative.effect.movealongpath | transform | progress, angle, tangent, inset, offset |
| com.alightcreative.effect.movealongpath2 | transform | progress, angle, tangent, inset, offset |
| com.alightcreative.effect.movealongpath3 | transform | progress, angle, tangent, inset, offset |
| com.alightcreative.effects.noise | procedural | amount, feather, overshoot, mono, clampRange, freeze, extremes, offsetx, offsety |
| com.alightcreative.effects.noise2 | procedural | amount, mono, freeze, extremes, position, overshoot |
| com.alightcreative.effects.noise3 | procedural | amount, mono, freeze, extremes, position, overshoot |
| com.alightcreative.effects.offset | transform | scale, offset, feather, mask |
| com.alightcreative.effects.ominodiff | procedural | angle, strength, steps, errorWeight, errorFalloff, palette, alpha, blendMode, color1, color2, color3, color4, color5, color6 |
| com.alightcreative.effects.ominoglass | distort | comp, blurBuf, surfBuf, strength, wrap, refraction, aberration, featureSize, samples, tintcolor, blend, shadingType, lightIntensity, lightShine, lightSpec, lightAmbient, lightColor, lightDir, lightDepth, useLumaHeight, roughness, roughnessScale, evolution, seed |
| com.alightcreative.effects.oscillate | transform | angle, freq, mag, type |
| com.alightcreative.effects.oscillate2 | transform | angle, freq, mag, type, phase |
| com.alightcreative.effects.oscillate3 | transform | direction, angle, freq, mag, type, phase |
| com.alightcreative.effects.outlinebad | internal | hdist, radius |
| com.alightcreative.effects.outlinebasic | internal | hdist, radius |
| com.alightcreative.effects.outline | internal | hdist, radius |
| com.alightcreative.effects.pagecurl | 3d | blurBuf, progress, radius, angle, alpha, strength, backColor, backAlpha, backBlendMode, shineColor, shineAlpha, shineSpec, shineBlendMode, dropShadowColor, dropShadowAlpha, softDropShadow, frontShadowColor, frontShadowAlpha, frontShadowBlendMode |
| com.alightcreative.effects.palettemap | color | palette, alpha, color1, color2, color3, color4, color5, color6, color7, color8, shades |
| com.alightcreative.effects.parenthelper | internal | scaleMode, rotateMode, scaleWeight, rotateWeight, autoRotate, radiusAdjust |
| com.alightcreative.effects.perlindisplace | transform | freq, mag, seed, basis |
| com.alightcreative.effects.pinchbulge | distort | centerPoint, strength, radius |
| com.alightcreative.effects.pinchbulge2 | distort | centerPoint, strength, radius |
| com.alightcreative.effects.pinchbulgeinside | distort | centerPoint, strength, radius, feather, gaussian |
| com.alightcreative.effects.pixelate | distort | size, stretch, offset, angle, vignette, screenSpace, threshold, saturation |
| com.alightcreative.effects.pixelate2 | distort | size, stretch, offset, angle, vignette, screenSpace, threshold, saturation |
| com.alightcreative.effects.polar | distort | angle, crop, feather, scale, radius, width, stretch, mirror, repeat, position |
| com.alightcreative.effects.posterize | color | stepCount, offset |
| com.alightcreative.effects.pulsate | transform | freq, minsize, maxsize, phase, type |
| com.alightcreative.effects.pulsate2 | transform | freq, minsize, maxsize, phase, type |
| com.alightcreative.effects.pulseopacity | opacity | freq, strength, phase, type |
| com.alightcreative.effects.pulseopacity2 | opacity | freq, strength, phase, type |
| com.alightcreative.effects.radialrays | procedural | position, pointCount, rayWidth, angle, color, alpha, blendMode, innerRadius, outerRadius, feather, radialFeather, bendStrength, bendFrequency, bendPhase |
| com.alightcreative.effects.radialshadow | color | light, size, color, alpha, solidity, fill, fade, lightIntensity, lightSize, lightColor, fadeType |
| com.alightcreative.effects.radialshadow2 | color | light, size, color, alpha, solidity, fill, fade, lightIntensity, lightSize, lightColor, fadeType, quality |
| com.alightcreative.effects.radialwipe | matte | progress, offset, start, end, centerPoint, feather, reverse, direction, repeatCount |
| com.alightcreative.effects.randomdisplace | transform | mag, evolution, seed, scatter, freq, mag, seed, basis |
| com.alightcreative.effects.rays | color | centerPoint, strength, intensity, threshold, thresholdColor, fillColor, blend, quality, offset |
| com.alightcreative.effects.repeat.grid | repeat | count, position, stagger, offset, angle, scale, alpha, fillColor, blend, colorAltCopies, start, end, phase, easeIn, easeOut, overlap, shape, invert, randomOrder, seed, timeShift |
| com.alightcreative.effects.repeat.line | repeat | count, position, offset, angle, scale, alpha, fillColor, blend, colorAltCopies, start, end, phase, easeIn, easeOut, overlap, shape, invert, randomOrder, seed, timeShift |
| com.alightcreative.effects.repeat.path | repeat | count, startPos, endPos, pathPhase, tangent, offset, angle, scale, alpha, fillColor, blend, colorAltCopies, start, end, phase, easeIn, easeOut, overlap, shape, invert, randomOrder, seed, timeShift |
| com.alightcreative.effects.repeat.radial | repeat | count, radius, orientation, startAngle, sweep, baseScale, offset, angle, scale, alpha, fillColor, blend, colorAltCopies, start, end, phase, easeIn, easeOut, overlap, shape, invert, randomOrder, seed, timeShift |
| com.alightcreative.effects.repeat.scatter | repeat | count, radius, evolution, scatterSeed, offset, angle, scale, alpha, fillColor, blend, colorAltCopies, start, end, phase, easeIn, easeOut, overlap, shape, invert, randomOrder, seed, timeShift |
| com.alightcreative.effects.repeat | repeat | count, time, offset, angle, scale, alpha |
| com.alightcreative.replacecolor | color | oldcolor, newcolor, threshold, feather, alpha, lockLuminance |
| com.alightcreative.effects.rgb-gamma | color | redGamma, greenGamma, blueGamma |
| com.alightcreative.effects.rgb-mixer | color | rmix, gmix, bmix, gamma, offset |
| com.alightcreative.effects.rgbsep | color | strength, angle, centerChannel, mode |
| com.alightcreative.effects.ribbon | procedural | amplitude, frequency, width, phase, offset, color, punchout, smoothing, tintColor, tint, angle |
| com.alightcreative.effects.ridges | procedural | parr, offs, evolution, scale, stretch, scale, intensity, seed, color1, color2, octaves |
| com.alightcreative.effects.ridges2 | procedural | parr, offs, evolution, scale, stretch, scale, intensity, seed, color1, color2, octaves |
| com.alightcreative.effects.roughenedges | drawing | parr, position, strength, evolution, direction, detail, stretch, scale, seed, screenSpace, octaves, offs |
| com.alightcreative.effects.box | 3d | orient, rotate, width, height, depth, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texStretch, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.cylinder | 3d | orient, rotate, radius, height, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.ellipsoid | 3d | orient, rotate, radius, squeeze, flatten, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.extrude | 3d | blurBuf, orient, rotate, widthRatio, heightRatio, depth, strength, normres, position, scale, interiorColor, interiorBlend, fadeColor, fadeBlend, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, MAX_ITER |
| com.alightcreative.effects.heart | 3d | orient, rotate, size, shape, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texCrop, texScale, texStretch, texAngle, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.heart2 | 3d | orient, rotate, size, shape, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texCrop, texScale, texStretch, texAngle, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.hexprism | 3d | position, orient, rotate, angle, radius, thickness, height, depth, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.hollowbox | 3d | orient, rotate, width, height, depth, thick, outset, smooth, position, scale, frontMode, frontAmount, frontOutset, topMode, topAmount, topOutset, leftMode, leftAmount, leftOutset, rightMode, rightAmount, rightOutset, backMode, backAmount, backOutset, bottomMode, bottomAmount, bottomOutset, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texStretch, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.octahedron | 3d | position, orient, rotate, angle, size, height, height, depth, crop, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texSqueeze, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.plus | 3d | position, orient, rotate, angle, size, ratio, depth, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texStretch, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.pyramid | 3d | orient, rotate, size, height, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texSqueeze, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.ring | 3d | orient, rotate, radius, thickness, height, smooth, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texStretch, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.starpoly | 3d | position, orient, rotate, angle, size, height, pointLength, height, depth, crop, smooth, position, scale, pointCount, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.starprism | 3d | orient, rotate, size, thickness, smooth, position, scale, pointCount, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texStretch, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.torus | 3d | orient, rotate, radius, thickness, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texRepeatX, texRepeatY, texAngle, texCrop, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.triprism | 3d | position, orient, angle, radius, thickness, height, depth, smooth, zdist, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texCrop, texScale, texStretch, texAngle, texTwirl, texOffset |
| com.alightcreative.effects.triprism2 | 3d | position, orient, angle, radius, thickness, height, depth, smooth, zdist, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texCrop, texScale, texStretch, texAngle, texTwirl, texOffset |
| com.alightcreative.effects.scaleassist | transform | axis, scale, damp |
| com.alightcreative.effects.shadow | internal | hdist, radius, sdx, sdy |
| com.alightcreative.effect.shakeparts | transform | magnitude, evolution |
| com.alightcreative.effects.shake | transform | mag, speed, evolution, seed, angle, slack |
| com.alightcreative.effects.shake2 | transform | mag, speed, freq, evolution, seed, angle, slack, zshake |
| com.alightcreative.effects.shapefield | repeat | pos, density, evolution, seed, scale, shapeSize, shapeAngle, sizeVariance, angleVariance, layerCount, fade, alpha, slack, blendMode, coloring, color1, color2, color3, lockLuminance, lockSaturation, interpHue |
| com.alightcreative.effects.sharpen | blur | strength, radius |
| com.alightcreative.effects.simplestars | procedural | starParallax, starDepth, starSize, starFeather, color, alpha, starCount, brightness, blendMode |
| com.alightcreative.effects.simplestars2 | procedural | starParallax, scale, starSize, starFeather, color, alpha, starCount, brightness, blendMode |
| com.alightcreative.internal.smoothbevel | drawing | xDistBuf, radius, angle_d, angle_s, color_d, color_s, intensity_d, intensity_s, elevation_d, elevation_s, spec |
| com.alightcreative.effects.smoothedges | drawing | hblur, hstreak, vstreak, strength, maskToLayer |
| com.alightcreative.effects.softglow | color | blurBuf, comp, strength, brightness, contrast, highlights, color, blend, alpha, outsideAlpha |
| com.alightcreative.solidcolor | color | color, alpha, blendMode |
| com.alightcreative.solidmatte | matte | color, alpha, punchout, screenSpace |
| com.alightcreative.spectralmap | color | phase, repeat, alpha, squeeze, saturation, redColor, greenColor, blueColor, smooth, reverse, scaleBrightness |
| com.alightcreative.effects.spherize | 3d | orient, repeatx, repeaty, scale, mirror, zdist, enableLight, lightIntensity, lightColor, lightDir, lightDepth, rot, oldcolor, newcolor, feather |
| com.alightcreative.effects.spherize2 | 3d | orient, rotate, radius, position, scale, shadingType, lightIntensity, shine, spec, ambient, lightColor, lightDir, lightDepth, mirror, texCrop, texScale, texStretch, texAngle, texTwirl, texOffset, MAX_ITER |
| com.alightcreative.effects.spill-cleanup | matte | blurImg, hstreak, vstreak, strength |
| com.alightcreative.effects.spin | transform | rpm |
| com.alightcreative.effects.spinblur | blur | angle, radius, cx, cy |
| com.alightcreative.effects.spinblur2 | blur | centerPoint, angle, radius, cx, cy |
| com.alightcreative.spotcolor | color | color, threshold, feather, saturation |
| com.alightcreative.spotcolor2 | color | color, threshold, feather, saturation, choke |
| com.alightcreative.effects.squeeze | distort | centerPoint, strength, radius |
| com.alightcreative.effects.star | procedural | position, radius, brightness, shine, color, pointCount, alpha, blendMode |
| com.alightcreative.effects.starfield | procedural | zoom, speed, darkmatter, brightness, green, blue, strength, userColor |
| com.alightcreative.effects.starfield2 | procedural | offset, zoom, speed, offsx, offsy, brightness, darkmatter, green, blue, strength, userColor |
| com.alightcreative.effects.starfield3 | procedural | offset, zoom, speed, offsx, offsy, brightness, darkmatter, green, blue, strength, userColor |
| com.alightcreative.effects.streaks | blur | strength, angle, alpha, bias, rmode, gmode, bmode, amode |
| com.alightcreative.effects.streaks-spin | blur | centerPoint, angle, alpha, bias, rmode, gmode, bmode, amode |
| com.alightcreative.effects.streaks-zoom | blur | centerPoint, strength, alpha, bias, adaptive, rmode, gmode, bmode, amode |
| com.alightcreative.effects.streakstrips | blur | amount, angle, phase, maskToLayer, alpha |
| com.alightcreative.effects.stretch | transform | scale, angle, contentOnly |
| com.alightcreative.effects.stretch2 | transform | scale, angle, contentOnly |
| com.alightcreative.effects.stretchsegment | distort | angle, stretch, offset, smooth |
| com.alightcreative.effects.stripes | procedural | amount, width, angle, phase, color, punchout, smoothing, screenSpace |
| com.alightcreative.effects.drawing.strokecolor | drawing | color |
| com.alightcreative.effects.drawing.stroketaper | drawing | start, end, squeeze |
| com.alightcreative.effects.swing | transform | freq, a1, a2, phase, type |
| com.alightcreative.effects.swing2 | transform | freq, a1, a2, phase, type |
| com.alightcreative.effects.swirl | distort | strength, radius |
| com.alightcreative.effects.swirl2 | distort | centerPoint, strength, radius |
| com.alightcreative.effects.swirl3 | distort | centerPoint, strength, radius |
| com.alightcreative.effects.swirl4 | distort | centerPoint, strength, radius |
| com.alightcreative.effects.test | internal | red, green, blue, strength, userColor |
| com.alightcreative.effects.test2 | internal | content |
| com.alightcreative.effects.test3 | internal |  |
| com.alightcreative.effects.testblur | internal | hblur, strength |
| com.alightcreative.effects.textspacing | text | letterspacing, linespacing |
| com.alightcreative.effects.texttransform | text | start, end, phase, component, anchor, offset, angle, scale, stretch, alpha, useFillColor, fillColor, easeIn, easeOut, overlap, shape, randomOrder, seed |
| com.alightcreative.effects.textprogress | text | start, end, cursor, blink |
| com.alightcreative.effects.textrand | text | amount, evo, seed, start, end, charset, preserveSpace |
| com.alightcreative.effects.threshold | color | threshold, feather, invert, blendMode |
| com.alightcreative.effects.tile | distort | scale, phase, mirror, vertoffs, angle |
| com.alightcreative.effects.tilerotate | distort | rotation, offset, position, amount, stretch, angle, strength, seed, screenSpace |
| com.alightcreative.effects.tilerotate2 | distort | rotation, offset, position, amount, stretch, angle, strength, seed, screenSpace |
| com.alightcreative.effects.tileshift | distort | strength, position, amount, stretch, angle, seed, screenSpace |
| com.alightcreative.effects.tileshift2 | distort | strength, position, amount, stretch, angle, seed, screenSpace |
| com.alightcreative.effects.timecode | text | rel, frames |
| com.alightcreative.effects.timequant | internal | stepsPerSecond |
| com.alightcreative.effects.transform | transform | scale, angle, offset, maskToLayer, alpha, fill, sample |
| com.alightcreative.effects.tunnel | 3d | center, phase, fogColor, fog, depth, twirl, wrap, crop, mirror |
| com.alightcreative.effects.turbulence | procedural | parr, offs, evolution, scale, stretch, scale, intensity, seed, color1, color2, octaves |
| com.alightcreative.effects.turbulence2 | procedural | parr, offs, evolution, scale, stretch, scale, intensity, seed, color1, color2, alpha, blendMode, bias, octaves |
| com.alightcreative.effects.turbulentdisplace | distort | parr, position, intensity, evolution, direction, scale, stretch, scale, seed, screenSpace, octaves, offs |
| com.alightcreative.effects.turbulentdisplace2 | distort | parr, position, intensity, evolution, direction, scale, stretch, scale, seed, singleAxis, screenSpace, octaves, offs |
| com.alightcreative.effects.turbulentdisplace3 | distort | parr, position, intensity, evolution, direction, scale, stretch, scale, seed, singleAxis, screenSpace, octaves, offs |
| com.alightcreative.effects.unsharpmask | blur | hblur, strength, amount, threshold, showMask |
| com.alightcreative.effects.satvib | color | brightness, contrast, saturation, vib, hue |
| com.alightcreative.effects.vignette | matte | scale, roundness, feather, strength, tint, overlaycolor, punchout |
| com.alightcreative.effects.volumetricclouds | procedural | camera, densityParam, seed, shadowColor, lightColor, fill, rgbanoise, octaves |
| com.alightcreative.effects.voronoi | procedural | scale, phase, lineWidth, color, color2, lineColor, density, seed |
| com.alightcreative.effects.voronoi2 | procedural | scale, phase, lineWidth, color, color2, lineColor, density, seed |
| com.alightcreative.effects.vortexblur | blur | centerPoint, strength, radius |
| com.alightcreative.effects.vrcombined | distort | orient, rotate, flatten, dist, w, h |
| com.alightcreative.effects.vrplayer | distort | orient, rotate, dist, aspectRatio, scale |
| com.alightcreative.effects.warpblur | blur | parr, position, intensity, evolution, direction, scale, stretch, scale, seed, singleAxis, screenSpace, octaves, offs |
| com.alightcreative.effects.wavewarp | distort | yspace, yamp, xspace, xamp, phase |
| com.alightcreative.effects.wavewarp2 | distort | phase, a1d, m1, m2, a2d, damping, dampingSpace, dampingOrigin, screenSpace |
| com.alightcreative.effects.wipe | matte | start, end, angle, feather |
| com.alightcreative.effects.wipe2 | matte | start, end, angle, feather |
| com.alightcreative.effects.zoomblur | blur | strength, radius, cx, cy, adaptive |
| com.alightcreative.effects.zoomblur2 | blur | centerPoint, strength, radius, cx, cy, adaptive |
| com.alightcreative.effects.zoomblur3 | blur | centerPoint, strength, radius, cx, cy, adaptive |