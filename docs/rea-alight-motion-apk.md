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