# Peta API publik AM Runtime untuk amrender-rs

Dokumen ini memetakan kontrak API publik AM Runtime ke proyek Rust
clean-room amrender-rs. Isinya ringkasan perilaku yang tertulis di
dokumentasi publik, bukan salinan kode proprietary mereka. Bundle
`am-runtime.js` dan paket `am-render.tgz` tidak diunduh atau dibongkar
untuk menyusun dokumen ini.

- Sumber utama: https://am.zervida.my.id/runtime/docs.html
- Anchor yang relevan: `#browser-automation`, `#api-reference`,
  `#node-render`, dan bagian HTTP API di halaman yang sama.
- Tanggal akses: 24 Desember 2026.
- Keadaan amrender-rs yang dipetakan: isi repo pada tanggal yang sama,
  yaitu parser XML preset, perintah `inspect`, pengambil URL/ZIP/QR,
  jalur tautan share lewat layanan am web di `src/fetch.rs`, dan modul
  render yang masih berupa rencana ffmpeg dengan eksekusi stub.

Kesimpulan paling penting ada di bagian HTTP API: dokumentasi membuka
resolusi share link Alight Motion sebagai endpoint HTTP publik resmi,
termasuk untuk integrasi non-browser. Detailnya di bagian 1.3.

## 1. Ringkasan permukaan API publik

AM Runtime adalah library JavaScript proprietary untuk memuat, memutar,
dan merender project Alight Motion. Kontrak publiknya mencakup lifecycle
instance, pemuatan project, playback, media dan font, layer dan efek,
preview, serta ekspor PNG dan video. Ada tiga permukaan:

1. Browser runtime, dimuat sebagai classic script, merender ke canvas.
2. Paket Node.js `am-render`, untuk render batch, server, PNG, dan video.
3. HTTP API publik di `https://am.zervida.my.id/api/...`.

Semua waktu di API memakai milidetik. Render bersifat serial per
instance. Method yang mengubah project mengembalikan Promise dan
menunggu instance siap, getter mengembalikan nilai langsung.

### 1.1 Browser runtime

Distribusi dan entry point:

- Dimuat dari `https://am.zervida.my.id/cdn/am-runtime.js` sebagai
  classic script, tanpa bundler atau `type="module"`. Script memasang
  `window.AMPP`.
- Metadata distribusi publik ada di `/cdn/manifest.json`: versi, entry
  point, dan ukuran bundle.
- Distribusi tidak self-contained. Aset efek, shape, font, dan modul
  ekspor fallback dimuat otomatis sesuai scene, dan layanan AM tetap
  dibutuhkan untuk menyelesaikan share link serta media tertentu.
  Dokumentasi secara eksplisit melarang menyalin satu file JavaScript
  tanpa aset runtime yang menyertainya.
- Kompatibilitas: browser modern dengan WebGL 1 atau 2 (WebGL 2 dipakai
  bila tersedia), FontFace API, WebCodecs direkomendasikan untuk MP4.
  Canvas dan XML lintas origin memerlukan CORS yang benar. Autoplay
  audio dapat dibatasi sampai ada interaksi pengguna, visual tetap jalan.

Namespace dan opsi pembuatan instance:

| API | Keterangan |
| --- | --- |
| `window.AMPP.createAM(options?)` | Entry point yang disarankan. Instance baru dengan canvas, scene, playback, dan state sendiri. |
| `window.AMPP.AM` | Instance default untuk kompatibilitas API browser lama. |
| `window.AM` | Alias instance default, hanya jika global `AM` belum dipakai library lain. |
| opsi `attribution` | `boolean \| object`, default `true`. `false` menonaktifkan atribusi. Object mendukung `label`, `href`, dan `title`. Atribusi bawaan berbunyi "Powered by AM Preset Player" dan ditempatkan sebagai blok inline-flow, bukan overlay. |
| opsi `canvas` | `HTMLCanvasElement` yang sudah ada. Instance tidak menghapus canvas milik pemanggil saat `destroy()`. |

Lifecycle dan introspeksi:

| API | Return | Keterangan |
| --- | --- | --- |
| `apiVersion` | `string` | Versi kontrak API, saat ini `'1.0'`. |
| `canvasElement` | `HTMLCanvasElement` | Canvas milik instance. Drawing buffer mengikuti scene dan render resolution. |
| `attributionElement` | `HTMLAnchorElement \| null` | Elemen atribusi jika diaktifkan, dapat ditempatkan manual. |
| `mount(container, options?)` | instance | Menambahkan canvas ke container. Opsi `attribution: false` menyembunyikan atribusi untuk mount ini. |
| `waitReady(timeoutMs?)` | `Promise<State>` | Menunggu loading, media, atau render yang berjalan. Default timeout 60 detik. |
| `getState()` | `State` | Snapshot scene, waktu, status loading, audio, export, dan status destroyed. |
| `getCapabilities()` | `Capabilities` | API version, environment, daftar method, format output, dan dukungan playback. |
| `destroy()` | `void` | Menghentikan playback/audio, melepas media milik instance, mencabut object URL buatan runtime, melepas context, membersihkan canvas hasil mount dan atribusi. |
| `onLog(callback)` | fungsi unsubscribe | Berlangganan log runtime. |

Instance terpisah bukan proses terpisah: tiap `createAM()` punya canvas
dan state sendiri, tetapi semua berbagi halaman dan GPU context group
browser. Ekspor berat disarankan dijalankan serial dan jumlah instance
dibatasi.

Memuat dan memilih project:

| API | Parameter | Return | Keterangan |
| --- | --- | --- | --- |
| `loadPreset(input, projectName?)` | `string \| File \| Blob` | `Promise<State>` | Menerima XML string, URL XML, atau file. Share link AM diselesaikan API production yang mengirim CORS. Google Drive juga ditangani lewat layanan AM. |
| `getAvailableProjects()` | - | `ProjectChoice[]` | Daftar project dari paket share link AM, jika ada lebih dari satu. |
| `selectProject(name)` | `string` | `Promise<State>` | Memuat project lain dari share link AM yang sedang aktif. |
| `seek(timeMs)` | `number` | `Promise<State>` | Pindah waktu, menyiapkan frame media, lalu menggambar frame. |

Catatan batasan pemuatan: share link membutuhkan koneksi ke layanan
`am.zervida.my.id`; bila tidak terjangkau, gunakan URL XML langsung atau
`File`/`Blob`. Media relatif hanya dapat diselesaikan jika XML memiliki
URL sumber; XML dari `File`/`Blob` tidak memiliki base URL. Media atau
font yang hilang dapat mengubah hasil visual, dan `onLog()` perlu
diperiksa saat produksi.

Media dan font:

| API | Parameter | Return | Keterangan |
| --- | --- | --- | --- |
| `getMediaSlots()` | - | `MediaSlot[]` | Slot gambar/video beserta ID, nama, URL, preview, dan status replaceable. |
| `applyMedia(selector, input)` | slot, `string \| File \| Blob` | `Promise<object>` | Mengganti media pada slot tertentu. |
| `cropMedia(selector, rect)` | slot, `{x, y, w, h, pad?}` | `Promise<object>` | Crop ternormalisasi. `null` menghapus crop. |
| `setAudio(input)` | `string \| File \| Blob \| null` | `Promise<object>` | Mengganti audio project. `null` memulihkan audio sebelumnya. |
| `getAudioTracks()` | - | `Layer[]` | Layer audio atau layer media yang memiliki audio. |
| `loadFont(fontName, source)` | `string`, `string \| File \| Blob` | `Promise<object>` | Memuat font untuk layer teks. |
| `getFonts()` | - | `FontInfo[]` | Font yang dirujuk scene dan status loaded-nya. |

Layer dan efek:

| API | Parameter | Return | Keterangan |
| --- | --- | --- | --- |
| `getLayers()` | - | `Layer[]` | Layer aktif, termasuk key stabil, parent, timing, transform, dan efek. |
| `getLayer(selector)` | `number \| string` | `Layer` | Satu layer berdasarkan index, ID, atau key `@...`. |
| `getTextLayers()` | - | `Layer[]` | Layer bertipe teks. |
| `getEffects(selector)` | layer | `Effect[]` | Efek pada layer beserta index, ID, status, dan parameter. |
| `setText(selector, text)` | layer, `string` | `Promise<Layer>` | Mengganti isi layer teks. |
| `setLayerVisibility(selector, visible)` | layer, `boolean` | `Promise<Layer>` | Menampilkan atau menyembunyikan layer. |
| `setLayerVolume(selector, volume)` | layer, `0..1` | `Promise<Layer>` | Volume layer audio atau media. |
| `setLayerTransform(selector, values)` | layer, transform object | `Promise<Layer>` | Mendukung `location`, `scale`, `rotation`, dan `opacity`. |
| `setLayerTiming(selector, values)` | layer, timing object | `Promise<Layer>` | Mendukung `startTime`, `endTime`, `inTime`, `outTime`, dan `loop`. |
| `setEffectsEnabled(enabled)` | `boolean` | `Promise<boolean>` | Mengaktifkan atau mematikan seluruh efek scene. |
| `setEffectEnabled(selector, effect, enabled)` | layer, effect, `boolean` | `Promise<Layer>` | Mengaktifkan atau mematikan satu efek. |
| `setEffectParam(selector, effect, paramId, value)` | layer, effect, id, value | `Promise<Layer>` | Mengganti channel parameter dengan nilai konstan. |
| `addEffect(selector, id)` | layer, effect id | `Promise<Layer>` | Menambahkan efek yang tersedia di runtime. |
| `removeEffect(selector, effect)` | layer, effect | `Promise<Layer>` | Menghapus satu efek dari layer. |

Playback dan preview:

| API | Parameter | Return | Keterangan |
| --- | --- | --- | --- |
| `play()` | - | `State` | Memulai playback dengan `requestAnimationFrame`. Kembali ke awal jika sudah di akhir. |
| `pause()` | - | `State` | Menghentikan clock playback dan audio preview. |
| `setPreviewResolution(options)` | `number \| { resolution?, height? }` | `Promise<PreviewResolution>` | Mengubah drawing buffer preview tanpa mengubah ukuran project. Angka dan `resolution` berarti sisi pendek; `height` berarti tinggi eksplisit. |
| `getPreviewResolution()` | - | `PreviewResolution` | Ukuran preview aktif, sisi pendek, dan ukuran sumber project. Bentuk contoh: `{ width, height, shortSide, sourceWidth, sourceHeight }`. |
| `setPreviewVolume(volume)` | `0..1` | `State` | Volume audio playback preview. Tidak mengubah volume layer atau hasil ekspor. |
| `setPreviewMuted(muted)` | `boolean` | `State` | Membisukan atau mengaktifkan audio playback preview. |

Preview memakai timing project untuk audio layer dan video. Resolusi
preview dapat diturunkan untuk mengurangi biaya GPU tanpa mengubah
ukuran project atau output ekspor.

Bentuk `getState()` yang terdokumentasi:

```text
{
  apiVersion, isBusy, busyLabel, busyDetail,
  title, width, height, durationMs, fps, currentTimeMs,
  hasAudio, volume, muted,
  previewWidth, previewHeight,
  exporting, destroyed, availableProjects
}
```

Ekspor:

| API | Parameter | Return | Keterangan |
| --- | --- | --- | --- |
| `renderFrame(options?)` | render options | `Promise<FrameResult>` | Satu frame PNG. Default `base64` aktif. |
| `renderVideo(options?)` | render options | `Promise<VideoResult>` | Video via WebCodecs atau fallback yang tersedia. |
| `checkExportSupport(options?)` | render options | `Promise<Support>` | Mode encoder dan alasan jika ekspor tidak tersedia. Contoh pemakaian memeriksa `support.mode === 'none'` lalu membaca `support.reason`, dan opsi masukan contohnya `height`, `fps`, `needAudio`. |
| `cancelRender()` | - | `boolean` | `true` jika ada render yang dibatalkan, `false` jika tidak ada. |
| `getRenderProgress()` | - | `Progress` | Status terakhir: `idle`, `running`, `success`, `failed`, atau `cancelled`. Callback progres contohnya membaca `progress.progressPct`. |

Opsi `renderVideo()` di browser:

| Opsi | Default | Keterangan |
| --- | --- | --- |
| `fps` | `30` | Frame rate output, rentang 0 sampai 120. |
| `height` / `resolution` | `720` (sisi pendek) | Tinggi eksplisit atau target sisi pendek. Untuk scene portrait, `resolution: 720` menghasilkan lebar 720. Jika keduanya diberikan, `height` yang dipakai. |
| `startMs` / `durationMs` | awal scene / sisa durasi | Rentang ekspor dalam milidetik. |
| `quality` | `'medium'` | `'low'`, `'medium'`, `'high'`, atau faktor bitrate numerik. |
| `codec` | `'h264'` | `'h264'` atau `'h265'` sesuai dukungan browser. |
| `audio` | `true` | Menyertakan track audio scene jika tersedia. |
| `effects` | `true` | `false` melewati seluruh efek. |
| `signal` | - | `AbortSignal` untuk membatalkan ekspor. |
| `onProgress` | - | Callback progres render. |

Opsi `renderFrame()` di browser: `timeMs` (default playhead aktif),
`height`/`resolution` (default tinggi preview/runtime), `effects`
(default `true`), `base64` (default `true`, `false` menghindari string
data URL besar), `signal`, dan `onProgress`.

Hasil yang terdokumentasi: `renderFrame()` mengembalikan `blob`,
`blobUrl`, `width`, `height`, `sizeBytes`, dan `base64` kecuali jika
`base64: false`. `renderVideo()` contohnya mengembalikan `blobUrl`,
`type` (dipakai membedakan webm dan mp4), `sizeBytes`, dan `codec`.
Frame dan video memakai jalur rendering yang sama dengan preview.
`destroy()` mencabut object URL, jadi elemen yang memuat `blobUrl` harus
selesai memuat sebelum `destroy()`.

Otomasi browser dan CI:

- Runtime browser dapat dikendalikan Playwright, Puppeteer, atau CDP.
  Paket runtime tidak membawa framework testing; runner adalah dependency
  milik project test.
- Halaman harus berjalan lewat HTTP/HTTPS, bukan `file://`, dan runner
  harus mendukung WebGL, idealnya juga WebCodecs.
- Validasi yang disarankan: `loadPreset()` dulu, lalu `seek(timeMs)`
  atau `timeMs` pada `renderFrame()` agar waktu deterministik, ambil
  `frame.blob` untuk perbandingan byte atau decode PNG untuk perbandingan
  piksel. Hash SHA-256 berguna untuk regression test byte-identik,
  metrik piksel seperti MAE atau SSIM untuk perbandingan visual. Baseline
  stabil memakai XML/media lokal yang tidak bergantung pada fallback
  sample acak.
- Sinkronisasi memakai `getState()`, `waitReady()`, dan
  `getRenderProgress()`, bukan `setTimeout` tetap. Error ditangkap dari
  `pageerror` dan log runtime lewat `onLog()`. API diuji lewat
  `window.AMPP` dari halaman yang dikendalikan, bukan lewat DOM aplikasi,
  dan `getCapabilities().methods` dapat dipakai memeriksa kelengkapan
  method.
- Batasan headless: WebGL/WebCodecs dapat memakai software rendering
  atau codec berbeda dari browser pengguna, kebijakan autoplay audio
  tidak identik, dan ekspor yang membutuhkan modul eksternal perlu akses
  jaringan atau aset host.

Mini Player disebut sebagai contoh integrasi statis (menerima share link
atau URL XML, canvas, playback, seekbar, resolusi preview, volume, mute),
bukan API baru.

### 1.2 Node.js: paket am-render

Kebutuhan dan distribusi:

- Node.js 24 atau lebih baru.
- FFmpeg dan FFprobe dengan `libx264` dan AAC di `PATH`.
- Paket `am-render` versi 0.2.2 atau terbaru dari halaman unduhan,
  diunduh sebagai `https://am.zervida.my.id/downloads/am-render.tgz`
  lalu dipasang lokal dengan npm. Ada juga paket versi tetap
  `am-render-0.2.2.tgz`.
- Linux headless membutuhkan runtime EGL/GLES dan Mesa, dengan
  `EGL_PLATFORM=surfaceless` sebelum setup/render. Termux membutuhkan
  compiler dan Mesa, setup memakai `--backend android-system`.
- Perintah setup dan diagnosis: `npx am-render setup` dan
  `npx am-render doctor`. Doctor adalah titik awal diagnosis bila GLES,
  FFmpeg, atau backend gagal.
- Node bukan browser CDN. `am-render` dan `window.AMPP.createAM()`
  menyediakan kontrak project yang sama, tetapi lifecycle dan dependency
  prosesnya berbeda.

Lifecycle Node:

- Instance default diekspor sebagai `AM`, instance terpisah dibuat dengan
  `createAM()`, contohnya `createAM({ cacheDir: './render-cache' })`.
  Rendering tetap serial di dalam satu instance.
- `onLog(callback)` mengembalikan fungsi unsubscribe.
- Instance ditutup dengan `await am.close()`, bukan `destroy()`.
- Alur contoh: `loadPreset(...)`, lalu `renderVideo(...)` atau
  `renderFrame(...)`, lalu `close()` di blok `finally`.
- `loadPreset()` di Node menerima share URL Alight Motion, path XML
  lokal, dan URL XML. Kontrak project-nya sama dengan browser, jadi
  method project, media, layer, dan efek pada bagian 1.1 adalah kontrak
  bersama, kecuali `mount()`, `destroy()`, `play()`, dan `pause()` yang
  disebut sebagai method instance browser.

Opsi render Node yang terdokumentasi:

| Opsi | Keterangan |
| --- | --- |
| `outputFile` | Path output MP4 atau PNG. |
| `overwrite` | Izinkan penggantian file yang sudah ada. Tanpa ini, file yang sudah ada harus diganti namanya. |
| `height` / `resolution` | Tinggi eksplisit atau target sisi pendek. API default 720, CLI default 480. |
| `fps` | Frame rate video, maksimum 120. |
| `startMs` / `durationMs` | Potongan video. Tanpa ini seluruh project dirender. |
| `quality` | `low`, `medium`, atau `high`. Encoder dapat memakai kontrol kualitasnya sendiri. |
| `audio` / `effects` | `false` menonaktifkan audio atau efek pada render tersebut. |
| `signal` / `onProgress` | `AbortSignal` dan callback progres. |
| `encoder`, `crf`, `cq`, `preset`, `bitrateFactor` | Opsi encoder default JavaScript. Divalidasi dengan `checkExportSupport()`. |
| `logFile`, `saveReport`, `saveFrames`, `base64` | Output diagnostik dan format hasil tambahan. |
| `timeMs` | Waktu frame untuk `renderFrame()`, contohnya 1500. |

Hasil Node: `renderVideo()` memuat `outputFile`, dimensi, jumlah frame,
codec, dan report. Contoh membaca `result.outputFile` dan
`result.sizeBytes`. `renderFrame()` menyediakan PNG `buffer` dan dapat
menulis `outputFile`; contoh membaca `frame.width`, `frame.height`, dan
`frame.sizeBytes`.

CLI Node yang terdokumentasi lewat contoh:

```text
npx am-render 'YOUR_AM_SHARE_URL' -o output.mp4 --height 480 --fps 30 --verbose
npx am-render './project/project.xml' --frame 1500 -o frame.png
npx am-render 'YOUR_AM_SHARE_URL' -o test.mp4 --duration-ms 1000 --no-audio
npx am-render setup [--backend android-system]
npx am-render doctor
```

Flag lain yang disebut di teks: `--project` bila share link berisi
beberapa project, `--log-file` untuk log NDJSON, `--engine native` hanya
jika setup engine native sudah dijalankan, dan `--overwrite`. Daftar
flag CLI yang lengkap tidak terdokumentasi di halaman ini.

Batasan Node yang tertulis:

- Share link AM dan media paket membutuhkan akses jaringan. XML lokal
  harus tetap memiliki media pada path yang dirujuk.
- Media yang hilang dapat memakai sample publik. Log `[media fallback]`
  dan report media perlu diperiksa.
- Sumber audio yang hilang tidak diganti audio lain. Gunakan `--no-audio`
  bila project memang tidak memiliki audio yang dapat dipakai.
- Render yang dibatalkan atau gagal menolak promise dan membuang output
  yang tidak lengkap.
- Backend native adalah opsi terpisah. Report dan opsi encodernya dapat
  berbeda dari backend default.

### 1.3 HTTP API publik

Ini bagian paling relevan untuk jalur link amrender-rs. Dokumentasi
menyebut endpoint ini sebagai endpoint HTTP publik untuk pencarian media
dan font, Preset Finder, konversi link share 5MB menjadi XML, pengambilan
XML/media Google Drive, dan klaim Alight Motion Premium. Di bagian
browser juga tertulis eksplisit: untuk backend atau integrasi
non-browser, endpoint HTTP publiknya tersedia di bagian HTTP API. Jadi
klien Rust non-browser memang jalur yang dibuka dokumentasi, bukan
penyalahgunaan endpoint internal.

Konvensi umum:

- Base URL `https://am.zervida.my.id`, semua endpoint diawali `/api/`.
- Request JSON memakai `Content-Type: application/json`. Respons sukses
  berupa JSON, kecuali endpoint XML, media, font, dan stream video yang
  mengembalikan isi file atau biner.
- Error umumnya berbentuk `{ "error": "..." }` dengan status `400`
  (input tidak valid), `404` (tidak ditemukan atau kedaluwarsa), `413`
  (terlalu besar), `415` (format tidak didukung), `429` (rate limit),
  dan `502`/`503`/`504` (gangguan atau timeout sumber eksternal).
- Rate limit: banyak endpoint dibatasi 60 permintaan per menit per klien
  per endpoint, saran pencarian 120 per menit. Respons `429` dapat
  menyertakan header `Retry-After`.
- CORS `Access-Control-Allow-Origin: *` hanya diberikan untuk
  `/api/project-xml`, `/api/drive-xml`, `/api/drive-media`, `/api/tiktok`,
  `/api/link`, dan `/api/link/*`. Endpoint lain ditujukan untuk
  pemanggilan same-origin atau melalui backend sendiri.
- Endpoint media yang mendukung `Range: bytes=awal-akhir` menjawab `206
  Partial Content` dengan `Content-Range`, dan `416` untuk rentang di
  luar file.
- Sumber eksternal dapat berubah. Kegagalan sumber dapat muncul sebagai
  `429`, `502`, `503`, atau `504` dan harus ditangani aplikasi pemanggil.
- Tidak ada autentikasi, API key, atau token yang disebut untuk endpoint
  converter di bawah. Syarat lisensi atau ketentuan pemakaian API tidak
  tertulis di halaman ini, lihat bagian 4.

Converter 5MB ke XML, yaitu resolusi share link:

Alur yang terdokumentasi: link share berisi paket berisi satu atau
beberapa XML project dan media. Resolve link untuk mendapatkan
`packageId`, lalu ambil XML dan media. `GET /api/project-xml`
menggabungkan resolver dan pemilihan project dalam satu panggilan.

| Method dan path | Request | Response |
| --- | --- | --- |
| `POST /api/link` | Body JSON `{ link }` berisi share link Alight Motion, termasuk link pendek `alight.link`. | `{ packageId, meta, projects, files }`. `meta` berisi `title`, `description`, `thumb`, dan `projects`. `projects` berisi `{ name, title, characters }`. `files` berisi `{ name, size, xml, mime, url }`. |
| `GET /api/project-xml?url=&project=` | `url` wajib, berupa share link. `project` opsional: nama file, nama tanpa `.xml`, atau indeks numerik. Tanpa `project`, dipilih project yang cocok dengan metadata atau project pertama. | `{ url, xml, packageId, meta, projects, xmlName, media: [{ name, size, mime, url }] }`. `media` berisi file non-XML dan `xml` adalah XML project utuh. |
| `GET /api/link/:packageId/xml/:name` | Nama file XML dari respons sebelumnya. | Teks XML mentah dengan `Content-Type: application/xml`. |
| `GET /api/link/:packageId/media/:name?user=` | `user` opsional. Dokumentasi menyarankan memakai URL lengkap yang sudah disediakan di field `url`. Mendukung `Range`. | Stream file biner `200`/`206`/`416`, `Accept-Ranges: bytes`, `Cache-Control: public, max-age=86400`. Tanpa Range: `200`. |

Contoh bentuk respons `POST /api/link`: `files[].url` berbentuk
`/api/link/.../media/project.xml?user=...`, dan entri file XML ditandai
`xml: true` dengan `mime: 'application/xml'`. Contoh bentuk respons
`GET /api/project-xml`: `media[].url` berbentuk
`/api/link/.../media/image.png?user=...`, yaitu URL relatif terhadap base
URL layanan. Error converter: `400` link kosong atau tidak valid, `404`
package, XML, atau file media tidak ditemukan, `502` sumber gagal
diunduh. `/api/link`, `/api/project-xml`, dan `/api/link/*` mengirim
CORS `*`.

Dua hal yang perlu dicatat apa adanya:

- `POST /api/link` secara eksplisit menerima link pendek `alight.link`.
  Untuk `GET /api/project-xml`, dokumentasi hanya menulis `url` berupa
  share link, tanpa menyebut link pendek secara eksplisit. Perilaku
  amrender-rs sekarang, mengikuti redirect link pendek sampai halaman
  share lalu mengirim URL share itu ke `/api/project-xml`, adalah jalur
  yang paling sesuai bunyi dokumentasi.
- URL media di field `url` adalah URL yang disediakan layanan dan
  dokumentasi menyarankan memakainya apa adanya, termasuk query `user=`
  di dalamnya. Makna dan masa berlaku parameter `user` serta `packageId`
  tidak dijelaskan.

XML dari URL langsung dan Google Drive:

| Method dan path | Request | Response |
| --- | --- | --- |
| `GET /api/remote-xml?url=` | URL XML publik HTTPS pada port standar, redirect diikuti, maksimal 32 MB. Same-origin, tanpa CORS `*`. | `{ xml, name }`. Error `400` URL tidak aman/tidak valid atau timeout, `413` terlalu besar, `415` sumber bukan XML termasuk HTML, `502` gagal mengambil. |
| `GET /api/drive-xml?url=` | Link share file publik Google Drive (`/file/d/ID/view`, `/open?id=`, `/uc?id=`, atau ID file), maksimal 32 MB. CORS `*`. | `{ url, xml, name, size }`. Error `400` link/folder tidak valid, `403` file privat, `404` tidak ada, `413` terlalu besar, `415` isi bukan XML, `502` gangguan lain, `504` timeout Drive. |
| `GET /api/drive-media?url=&kind=audio\|video\|image&start=&end=` | Link Google Drive publik. `kind` default `audio`, `start`/`end` byte opsional, header `Range` lebih diprioritaskan. CORS `*`, batas 200 MB. | Stream media `200`/`206` dengan `Content-Type`, `Accept-Ranges: bytes`, `Content-Disposition: inline`, `Cache-Control: public, max-age=3600`. Range di luar file: `416`. Error `400`, `403`, `404`, `413`, `415`, `502`/`504`. |

Search media dan font:

| Method dan path | Request | Response |
| --- | --- | --- |
| `POST /api/media-search/:platform` | Body `{ query, type? }`. Platform `pinterest`, `bing-image`, atau `tiktok`. `type` `image` default atau `video`, `bing-image` hanya gambar. `query` wajib, maks 160 karakter. | `{ results: [{ id, title, thumbnail, kind }] }`. Token `id` berlaku sekitar 10 menit dan tidak membuka URL sumber langsung. |
| `GET /api/media-search/:platform/:id` | Tanpa body. | File biner attachment, `Cache-Control: no-store`, sekali pakai karena token dihapus setelah diunduh. Batas gambar 32 MB, video 150 MB. |
| `GET /api/media-search/:platform/:id/preview` | Hanya hasil `kind: 'video'`, mendukung `Range`. | Stream video `200`/`206`, `no-store`, tidak mengonsumsi token, batas 150 MB. |
| `GET /api/font-search?q=&source=` | `q` wajib maks 64 karakter. `source` default `all`, pilihan `dafont`, `fontspace`, `fontmeme`, `befonts`, `fontshut`, `azfonts`. Same-origin. | `{ query, source, fonts: [{ source, source_label, slug, title, summary, category, preview_image, license }], errors: [{ source, source_label, status, message }] }`. Bila semua sumber gagal dan tidak ada font: `429` atau `502` dengan field `error`, `query`, `source`, `fonts`, `errors`. |
| `GET /api/font-package?slug=&source=` | `slug` wajib, `source` default `dafont`. | `{ token, fonts: [{ index, name, size, format }] }`, format `ttf` atau `otf`, token berlaku sekitar 10 menit. |
| `GET /api/font-package/:token/:index` | Token dan indeks dari respons sebelumnya. | File biner `font/ttf` atau `font/otf`, `no-store`. |
| `GET /api/font-download?slug=&source=` | `slug` wajib, `source` default `dafont`. | File font sebagai attachment. |

Error search tambahan: `400` query kosong atau terlalu panjang, `404`
platform/token tidak dikenal atau kedaluwarsa, `415` MIME tidak
didukung, `413` melebihi batas, `502`/`504` sumber gagal atau timeout.
Error font lain: `400` slug/sumber tidak valid, `404` token/indeks tidak
ada atau kedaluwarsa, `415` paket tidak berisi file font.

Preset Finder:

Mencari video dari kata kunci atau URL TikTok/YouTube, lalu opsional
memeriksa deskripsi dan komentar untuk menemukan link preset Alight
Motion atau XML Google Drive. Respons JSON biasa atau stream
Server-Sent Events. Seluruh endpoint Finder same-origin tanpa CORS `*`,
rate limit umum 60 per menit per endpoint kecuali saran 120 per menit,
termasuk mode SSE.

| Method dan path | Request | Response |
| --- | --- | --- |
| `POST /api/preset-finder/search` | Body `{ query }`, wajib, maks 160 karakter, kata kunci atau URL TikTok/YouTube. `Accept: text/event-stream` atau `?stream=1` untuk SSE. | Objek berisi `videos`, `source`, `sources`, `cursor`, `has_more`, `degraded`, dan `description` bila ada satu video. Pencarian URL YouTube dapat langsung menyertakan `presetLinks`, `comments`, `youtube`. |
| `POST /api/preset-finder/resolve` | Body `{ video }`, objek video dari hasil search, butuh `source` dan `video_id`/`aweme_id`, untuk TikTok juga `author.unique_id`. Mendukung SSE. | JSON berisi `ok`, `found`, `presetLinks`, `description`, `commentsScanned`, `commentsAvailable`, dan `video_id` bila relevan. Mode SSE mengirim komentar dan hasil lengkap termasuk `comments`, `source`, `youtube`. |
| `GET /api/preset-finder/suggestions?q=` | Kata kunci saran maks 160 karakter. Kurang dari 2 karakter atau URL mengembalikan daftar kosong. | `{ query, suggestions: string[] }`, maks 8 saran, rate limit 120/menit, `429` mengembalikan `{ error, suggestions: [] }`. |
| `GET /api/preset-finder/recent?offset=&limit=&cursor=&seed=` | `offset` default 0, `limit` 1 sampai 50 default 10, `cursor` dan `seed` opsional. | Mode `found`: `{ videos, mode, searches, offset, limit, total, hasMore, updatedAt, seed, cursor }`. Fallback `searches`: `{ videos, mode, searches: [{ query, at, count }], updatedAt, hasMore: false }`. |
| `POST /api/preset-finder/link-meta` | Body `{ url }`, HTTPS tanpa kredensial, host Google Drive/Docs dan Alight Motion (`alight.link`, `alightcreative.com`). | Drive: `{ id, url, name, kind }`, kind `xml`, `audio`, `video`, atau `unknown`. Alight: `{ url, title, thumb, description, kind: '5mb' }`. |
| `GET /api/preset-finder/media-refresh?url=` alias `/api/preset-finder/favorite-media?url=` | URL video TikTok. | `{ video }` dengan URL media yang diperbarui. Error `400`, `404`, `502`. |
| `GET /api/preset-finder/audio-fallback?url=` | URL video TikTok. | `{ audio }`, URL trek audio dari video MP4 yang sama dengan pratinjau Finder, bukan trek musik terpisah. Error `400`, `502`. |
| `GET /api/youtube-audio?url=` | URL YouTube. | `{ audio, title }`. Error `400`, `404`, `502`. |
| `GET /api/tiktok?url=` | URL TikTok yang didukung. CORS `*`. | `{ url, media }`, media berupa URL media langsung. Error `400`, `502`. |

Bentuk ringkas hasil Finder: entri `videos[]` berisi `source`,
`aweme_id`, `video_id`, `title`, `description`, `cover`, `duration`,
`wmplay`, `play`, dan `author: { unique_id, nickname, avatar }`.
`presetLinks[]` berisi `{ type, url, audio }`, dengan `type` `5mb` untuk
share link Alight Motion atau `xml` untuk link Drive/XML, dan `audio`
berupa URL audio pendukung atau string kosong. Pada mode JSON field
`comments`, `source`, dan `youtube` dihilangkan; mode SSE
mengirimkannya di event `result`. Input tidak valid `400`, kegagalan
sumber `502` pada JSON atau event `error` pada SSE.

Format SSE Finder: `Content-Type: text/event-stream`, satu blok per
event dengan baris `event:` dan `data:` berisi JSON, berakhir setelah
event `result` atau `error`. Event-nya: `progress`
(`{ stage, message, live?, elapsedSeconds? }`), `partial`
(`{ source, videos, message }`), `comment` (`id`, `source`, `author`,
`text`, `likeCount`, `publishedAt`, `links`, `youtubeLinks`), `result`
(objek hasil akhir), dan `error` (`{ error }`).

Klaim Alight Motion Premium:

Dua tahap: minta link login ke email akun Alight Motion, lalu kirim link
dari email itu untuk klaim. Jika sesi email masih valid, tahap pertama
dapat langsung menghasilkan status `premium`.

| Method dan path | Request | Response |
| --- | --- | --- |
| `POST /api/amprem/link` | Body `{ email }`. | `200` `{ ok: true, status: 'link-sent', limits: { cooldownSeconds: 60, perHour: 5 } }` atau `{ ok: true, status: 'premium', order, limits }`. Error `400` kode `invalid-email`, `429` kode `cooldown`/`hourly`/`quota`/`upstream` dengan `retryAfterSeconds`, `limits`, `error` dan header `Retry-After`, atau `502`. |
| `POST /api/amprem/claim` | Body `{ email, link }`, link adalah URL login dari email. | `200` `{ ok: true, status: 'premium', order }` atau `{ ok: true, status: 'pending', why? }`. Error `400` email tidak valid, link kosong, atau login ditolak; error server tak terduga `5xx` berbentuk `{ error }`. |

Rate limit kirim link: 1 link per 60 detik dan maksimal 5 per jam per
email. Dokumentasi memperingatkan memakai email dan link milik sendiri,
layanan ini memanfaatkan alur login Alight Motion yang dapat berubah
kapan saja, dan link login atau kode verifikasi tidak boleh dibagikan.
Untuk amrender-rs bagian ini sebaiknya tidak ditiru sama sekali, lihat
bagian 3.

## 2. Tabel pemetaan ke amrender-rs

Status dibaca terhadap repo saat dokumen ini ditulis. "Sudah ada"
berarti perilaku setara sudah jalan, "sebagian" berarti fondasinya ada
tetapi belum setara kontrak publiknya, "belum" berarti belum ada.
Prioritas: P0 fondasi jalur link dan render, P1 dibutuhkan render yang
berguna, P2 pelengkap, P3 tidak ditiru atau tunda tanpa batas.

### 2.1 Pemuatan project dan resolusi link

| Kemampuan API publik | Padanan di amrender-rs | Status | Prioritas |
| --- | --- | --- | --- |
| `loadPreset` dari XML string | `parser::parse_preset_xml` | Sudah ada | P0 |
| `loadPreset` dari file XML lokal | `parser::parse_preset_file`, lewat `fetch::load_preset` | Sudah ada | P0 |
| `loadPreset` dari URL XML langsung | `fetch::fetch_preset` jalur `DirectFile` dan `preset_from_body` | Sudah ada | P0 |
| `loadPreset` dari share link AM | `fetch::fetch_preset` jalur `SharePage`/`ShortLink`, `fetch_via_am_web`, `preset_from_am_web_json` memakai `GET /api/project-xml` | Sudah ada, sesuai endpoint resmi | P0 |
| `POST /api/link` resolve paket | Belum ada klien POST. Usulan: `fetch::am_web::resolve_link(link) -> ResolvedPackage` | Belum | P1 |
| Pemilihan project: `loadPreset(input, projectName)`, `getAvailableProjects`, `selectProject`, CLI `--project`, query `project=` | Selesai 24 Des 2026: struct `ProjectChoice { name, title, characters }` dan `PackageMeta`, field `projects`, `package_id`, `xml_name`, `meta` pada `FetchedPreset`, opsi `inspect --project <nama\|nama tanpa .xml\|indeks>` dan `prepare --project ...` meneruskan query `project=` apa adanya. `inspect` menampilkan daftar project dan tanda [terpilih]. Terverifikasi hidup pada paket Lugu v3 (1 project) dengan selector nama tanpa `.xml` | Sudah ada | P0 |
| Ambil XML project lain: `GET /api/link/:packageId/xml/:name` | Usulan: `fetch::am_web::fetch_project_xml(package_id, name)` | Belum | P1 |
| Daftar media paket: `media[]` berisi `name`, `size`, `mime`, `url` | `PackageAsset` menyimpan `name`, `size_bytes`, `mime_type`, dan `url` | Sudah ada | P0 |
| Unduh media paket: `GET /api/link/:packageId/media/:name?user=` dengan Range | Perintah `prepare` mengunduh aset dari URL field `url` ke folder kerja `assets/` dengan nama berkas aman, batas 64 MB per aset dan 256 MB total, dan laporan per aset di manifest. Range belum ada, cache resolusi dan cache byte aset selesai 24 Des 2026 | Sudah ada sebagian | P0 |
| Error HTTP terstruktur `{ error }`, status 400/404/429/502, header `Retry-After` | Selesai 24 Des 2026: `fetch::download` membaca body error JSON `{ error }` dan header `Retry-After` menjadi `FetchError::HttpStatus`, jalur resolusi link memetakannya ke `FetchError::ServiceStatus`. Pesan membedakan 400, 404, 429 (rate limit dan `Retry-After`), dan 502 sampai 504. Berlaku juga untuk unduhan aset | Sudah ada | P0 |
| Rate limit 60 per menit per endpoint | Pesan 429 menyebut rate limit 60 per menit dan `Retry-After` bila ada, tanpa retry otomatis. Pembatas sisi klien belum ada, tetapi cache resolusi 24 jam dan cache byte aset mengurangi panggilan berulang | Sebagian | P1 |
| `GET /api/drive-xml`, `GET /api/drive-media` | Belum ada. Usulan bila dibutuhkan: `fetch::am_web::fetch_drive_xml(url)` dan unduhan media Drive, dengan label ketergantungan yang sama seperti jalur link | Belum | P2 |
| `GET /api/remote-xml` | Tidak perlu ditiru. amrender-rs sudah mengambil URL XML publik langsung sendiri, tanpa perantara layanan | Sudah ada padanannya | P3 |
| Paket ZIP lokal dan URL ZIP publik | `fetch::preset_from_zip`, di luar kontrak AM Runtime tetapi keunggulan jalur mandiri kita | Sudah ada | P0 |
| Gambar QR preset | `qr::decode_qr_image`, `qr::classify_payload`, `qr::preset_from_qr_payload`. Di luar kontrak AM Runtime, format payload nyata belum terverifikasi | Sebagian | P1 |
| Cache render: opsi Node `cacheDir` | Selesai 24 Des 2026: `src/cache.rs` menyimpan hasil resolusi tautan share (XML, package_id, xml_name, projects, meta, daftar aset, URL sumber dan final, selector, waktu simpan) dengan kunci URL ternormalisasi plus selector, TTL 24 jam, tulis atomik, verifikasi kunci di dalam berkas, dan fallback cache basi hanya untuk jaringan, 429, dan 502 sampai 504. Opsi CLI `--cache-dir`, `--no-cache`, `--refresh` pada inspect dan prepare, folder bawaan dari `AMRENDER_CACHE_DIR` atau folder cache pengguna. Byte aset juga di-cache berdasarkan ID paket, nama, dan ukuran, ditandai `from_cache` di laporan dan manifest. Terverifikasi hidup pada Lugu v3: segar, dari cache, lalu refresh, hasil preset sama persis. Ditambah 24 Des 2026: `cache stats` dan `cache prune` (bawaan lebih tua dari 7 hari supaya cache basi tetap jadi fallback, opsi `--older-than-days`, `--max-size-mb` tertua lebih dulu, `--all`, `--dry-run`), hanya berkas berpola nama cache sendiri yang dihapus, berkas asing dan symlink dilewati, folder root atau home persis ditolak | Sudah ada | P1 |

### 2.2 Model scene, media, layer, dan efek

| Kemampuan API publik | Padanan di amrender-rs | Status | Prioritas |
| --- | --- | --- | --- |
| `getState()` | `model::Preset` punya `title`, `width`, `height`, `duration_ms`, `fps`, dan `has_audio()`. Belum ada `currentTimeMs`, status busy/exporting, preview, dan `availableProjects`. Usulan: `Preset::state()` atau keluaran `inspect --json` berbentuk mirip State untuk kebutuhan CLI | Sebagian | P1 |
| `getCapabilities()`, `apiVersion` | Belum ada. Untuk CLI, padanan bergunanya adalah `amrender-rs --version` dan daftar kemampuan di `--help`. Usulan bila library dipakai program lain: konstanta versi kontrak sendiri | Belum | P2 |
| `waitReady()`, `onLog()` | Proses CLI sinkron, tidak ada loading asinkron. Padanan log: callback atau trait logger sederhana yang diteruskan ke fetch dan render, supaya peringatan seperti media hilang tidak diam | Sebagian | P2 |
| `seek(timeMs)` | Belum ada playhead. Padanan render: parameter `time_ms` pada render frame. Usulan: `scene::Scene::frame_at(time_ms)` | Belum | P0 |
| `getMediaSlots()` | `model::MediaSlot { uri, mime_type, reference_count, labels }` dari `parser::collect_media_slots`. Output `inspect` kini memberi ID stabil `slot-N` yang sama dengan nomor slot `replace`. Nama, URL/preview, dan status replaceable yang andal belum ada | Sebagian | P0 |
| `applyMedia(selector, input)` | CLI render menerima `--media a.jpg,b.jpg` sebagai daftar path, tetapi belum dipetakan ke slot dan belum divalidasi jumlahnya. Usulan: struct `MediaReplacement { slot_uri, source }` dan validasi terhadap `media_slots` | Sebagian | P0 |
| `cropMedia(selector, rect)` | Belum ada. Usulan: `CropRect { x, y, w, h, pad }` pada penggantian media, diterapkan renderer gambar | Belum | P2 |
| `setAudio(input)`, `getAudioTracks()` | `model::AudioTrack { source, start_ms, end_ms }` dan `Preset::has_audio()`. Belum ada penggantian audio, volume, dan pemetaan sumber audio ke berkas aset. Usulan: opsi CLI `--audio <berkas>` dan `--no-audio` | Sebagian | P1 |
| `loadFont`, `getFonts()` | Parser belum mencatat font yang dirujuk scene teks. Usulan: `model::FontRef { name, loaded }` dari elemen teks, lalu pemuatan berkas font lokal | Belum | P1 |
| `getLayers()`, `getLayer(selector)`, `getTextLayers()` | Parser masih memindai elemen secara datar menjadi hitungan elemen, tanpa hierarki, ID, parent, timing, transform, atau isi teks. Usulan: modul `scene` dengan pohon `Layer { id, key, parent, kind, timing, transform, effects, children }` | Belum | P0 |
| `setText`, `setLayerVisibility`, `setLayerVolume`, `setLayerTransform`, `setLayerTiming` | Belum ada model edit. Usulan: struct `SceneEdits` berisi operasi edit yang divalidasi sebelum render, bukan mutasi bebas | Belum | P2 |
| `getEffects`, `setEffectsEnabled`, `setEffectEnabled`, `setEffectParam`, `addEffect`, `removeEffect` | Elemen `effect` baru terhitung di `element_counts`. Usulan: `model::Effect { id, enabled, params }` pada layer, saklar global `effects: bool` pada opsi render lebih dulu, edit per efek belakangan | Belum | P1 |
| Keyframe dan easing di balik transform/efek | Belum ditafsirkan sama sekali. Ini inti renderer dan tidak dijelaskan formatnya oleh dokumentasi API publik, harus dipetakan dari XML preset nyata secara clean-room | Belum | P0 |
| `play()`, `pause()`, preview resolution/volume/mute | Khusus player browser. CLI tidak membutuhkan playback real-time. Padanan yang berguna hanya render frame pada waktu tertentu | Tidak ditiru | P3 |
| `mount()`, `destroy()`, `canvasElement`, attribution | Khusus DOM browser. Padanan lifecycle CLI: buka preset, render, tutup, tanpa atribusi paksa | Tidak ditiru | P3 |

### 2.3 Render dan ekspor

| Kemampuan API publik | Padanan di amrender-rs | Status | Prioritas |
| --- | --- | --- | --- |
| `renderFrame` PNG pada `timeMs` | Belum ada renderer frame. Usulan: `render::render_frame(preset, scene, options) -> FrameResult { width, height, size_bytes, png_bytes }` dan CLI `--frame <ms> -o frame.png` | Belum | P0 |
| `renderVideo` MP4 | `render::RenderPlan::from_preset` dan `ffmpeg_args` baru rencana, `execute()` masih `NotImplemented`. Rencana yang tertulis: frame RGBA mentah ke stdin ffmpeg | Sebagian | P0 |
| Opsi `height`/`resolution` sisi pendek | `RenderPlan` baru mendukung target height lewat `--res`, yang sebenarnya diperlakukan sebagai tinggi. Usulan: bedakan `height` eksplisit dan `resolution` sisi pendek persis seperti kontrak publik, `height` menang bila keduanya ada | Sebagian | P1 |
| Opsi `fps` maks 120, default API 30 dan CLI Node 480 untuk tinggi | `RenderPlan.fps` dari `--fps` atau FPS preset, belum ada validasi rentang. Default kita boleh beda, tetapi harus tertulis di `--help` | Sebagian | P1 |
| Opsi `startMs`/`durationMs` | Belum ada. Usulan: field pada `RenderOptions` dan flag `--start-ms`, `--duration-ms` | Belum | P1 |
| Opsi `quality`, `codec`, `encoder`, `crf`, `cq`, `preset`, `bitrateFactor` | `ffmpeg_args` mengunci `libx264` dan `yuv420p`. Usulan: petakan `quality` ke CRF ffmpeg yang terdokumentasi di kode kita sendiri, tunda opsi encoder eksotis | Sebagian | P2 |
| Opsi `audio` true/false | `RenderPlan.include_audio` ada, tetapi `ffmpeg_args` selalu memakai `-an` dan audio belum pernah dimux. Usulan: input audio kedua dari aset paket atau `--audio`, flag `--no-audio` | Sebagian | P0 |
| Opsi `effects` true/false | Belum ada renderer efek, jadi belum ada yang dimatikan. Saklar ini berguna untuk uji banding saat efek mulai diimplementasikan | Belum | P1 |
| `overwrite` dan perlindungan file output | `ffmpeg_args` selalu memakai `-y`, jadi file lama tertimpa diam-diam, berlawanan dengan kontrak publik. Usulan: gagal bila output ada dan `--overwrite` tidak diberikan | Sebagian, perlu dibalik | P0 |
| `onProgress`, `getRenderProgress`, `cancelRender`, `signal` | Belum ada. Usulan: callback progres `FnMut(Progress)` pada eksekusi render, token batal sederhana berbasis `AtomicBool`, status `idle/running/success/failed/cancelled` | Belum | P1 |
| Hasil render: `outputFile`, dimensi, jumlah frame, codec, report, `sizeBytes` | Belum ada struct hasil. Usulan: `RenderReport { output, width, height, fps, frame_count, codec, size_bytes, warnings }`, dicetak CLI dan opsional disimpan JSON | Belum | P1 |
| `logFile`, `saveReport`, `saveFrames`, `base64` | Belum ada. Yang berguna untuk kita: `--log-file` NDJSON dan `--save-frames` untuk debugging renderer. `base64` khusus kebutuhan browser/Node, lewati | Belum | P2 |
| `checkExportSupport` | Padanan CLI: perintah `doctor` memeriksa ffmpeg dan encoder `libx264` serta AAC dari daftar encoder ffmpeg, ffprobe, folder cache, font sistem, CPU dan thread render, dan folder sementara, dengan status OK, PERINGATAN, atau GAGAL plus saran perbaikan, keluaran `--json`, dan `--online` opsional satu permintaan ke manifest publik layanan. Kode keluar bukan nol hanya untuk kegagalan kritis. Tanpa EGL/GLES/Mesa karena renderer CPU murni | Sudah ada | P1 |
| `setup` dan backend native/GPU | Tidak ditiru. Keunggulan jalur Rust kita adalah tidak butuh setup backend grafis, selama renderer frame ditulis di CPU | Tidak ditiru | P3 |
| CLI Node: input posisi, `-o`, `--height`, `--fps`, `--frame`, `--duration-ms`, `--no-audio`, `--project`, `--log-file`, `--verbose`, `--overwrite` | CLI kita: `inspect <input>` dan `render <input> --media ... --res ... --fps ... --out ...`. Usulan: samakan nama flag yang masuk akal, `--out` boleh tetap dengan alias `-o` | Sebagian | P1 |
| Validasi deterministik: seek lalu PNG, hash, MAE/SSIM | Belum ada golden test frame. Usulan: fixture XML sintetis plus PNG acuan buatan sendiri, bandingkan piksel dengan toleransi, bukan meniru keluaran renderer mereka | Belum | P1 |

### 2.4 HTTP API di luar converter

| Kemampuan API publik | Padanan di amrender-rs | Status | Prioritas |
| --- | --- | --- | --- |
| Preset Finder search/resolve/suggestions/recent/link-meta | Di luar tujuan CLI render. Endpoint same-origin, bergantung TikTok/YouTube, dan hasilnya hanya mengantar ke share link yang sudah bisa kita resolve | Tidak ditiru | P3 |
| Media search Pinterest/Bing/TikTok | Di luar tujuan. Token sekali pakai dan batas ukuran besar tidak relevan untuk preset | Tidak ditiru | P3 |
| Font search/package/download | Mungkin berguna jauh nanti untuk font layer teks, tetapi endpoint same-origin dan lisensi font per hasil harus dihormati. Dahulukan font lokal dari pengguna | Tunda | P3 |
| `GET /api/tiktok`, `GET /api/youtube-audio`, audio fallback Finder | Di luar tujuan render preset | Tidak ditiru | P3 |
| Klaim Premium `POST /api/amprem/link` dan `/claim` | Menyentuh kredensial login email pengguna dan alur yang diakui dapat berubah kapan saja. Jangan pernah ditiru di amrender-rs | Tidak ditiru | P3 |

## 3. Rekomendasi urutan pengerjaan

Urutan berikut disusun kecil-kecil dan mengikuti keadaan proyek
sekarang: inspect dan jalur link sudah jalan, renderer belum ada sama
sekali. Jadi fondasi data dulu, baru piksel.

1. **Kunci kontrak converter dengan test fixture.** Buat fixture JSON
   sintetis berbentuk respons `GET /api/project-xml` dan `POST /api/link`
   sesuai dokumentasi, termasuk respons error `{ error }`. Test parsing
   tanpa jaringan. Ini melindungi kita bila layanan berubah bentuk.
2. **Lengkapi tipe hasil resolusi link.** Tambah `mime_type` dan `url`
   pada `PackageAsset`, serta `package_id`, `xml_name`, `projects`, dan
   metadata pada `FetchedPreset`. Tampilkan daftar project di `inspect`
   dan dukung `inspect --project <nama|indeks>` yang meneruskan query
   `project=` ke endpoint yang sama.
3. **Perbaiki pelaporan error layanan.** Baca body error JSON dan header
   `Retry-After`, bedakan 400, 404, 429, dan 502 dalam pesan CLI. Pesan
   429 harus menyebut rate limit 60 per menit. Jangan retry otomatis
   membabi buta.
4. **Materialisasi aset paket ke cache.** Selesai 24 Des 2026 dalam
   bentuk cache resolusi link TTL 24 jam plus cache byte aset
   berdasarkan ID paket, nama, dan ukuran, dengan opsi `--cache-dir`,
   `--no-cache`, dan `--refresh`. Aset dari cache ditandai di laporan
   prepare dan manifest. Pemetaan URI slot tetap lewat folder kerja
   hasil prepare seperti sebelumnya.
5. **Model scene berpohon.** Naikkan parser dari pemindaian datar menjadi
   pohon layer: ID, parent, jenis, timing, transform, isi teks, font
   yang dirujuk, dan daftar efek mentah. Tambah `inspect --layers` atau
   `inspect --json` supaya hasilnya bisa dicek tanpa renderer.
6. **Validasi penggantian media.** Petakan `--media` ke slot secara
   eksplisit, gagal dengan pesan jelas bila jumlah atau jenis media tidak
   cocok, dan dukung `--audio` serta `--no-audio`. Ini padanan
   `applyMedia` dan `setAudio` versi CLI.
7. **Renderer frame subset pertama.** Render satu frame PNG pada
   `timeMs` untuk subset yang paling sering muncul di preset nyata:
   shape media, shape warna, teks dasar, transform, dan keyframe
   interpolasi linear dulu. CLI `--frame <ms> -o frame.png`, lengkap
   dengan perlindungan overwrite. Golden test memakai fixture buatan
   sendiri.
8. **Video lewat ffmpeg.** Alirkan frame RGBA ke stdin ffmpeg sesuai
   rencana yang sudah tertulis di `render.rs`, mux audio, dukung
   `--start-ms`, `--duration-ms`, `--height` versus `--resolution`,
   progres, dan pembatalan. Output gagal atau dibatalkan harus membuang
   berkas tidak lengkap, meniru perilaku kontrak publik di titik ini.
9. **Perintah `doctor` versi kita. Selesai.** Memeriksa ffmpeg/ffprobe,
   `libx264`, AAC, folder cache, font sistem, CPU, dan folder
   sementara, dengan `--online` dan `--json` opsional. Tanpa EGL,
   GLES, atau Mesa.
10. **Efek bertahap berdasarkan frekuensi nyata.** Hitung efek yang
    paling sering muncul di preset yang benar-benar dipakai, implementasikan
    satu per satu dengan saklar `effects` untuk uji banding. Jangan
    mengejar paritas penuh yang bahkan dokumentasi mereka tidak janjikan.
11. **Opsional belakangan:** dukungan Drive XML/media lewat endpoint
    resmi bila ada kebutuhan nyata, crop media, dan edit teks/layer lewat
    `SceneEdits`. QR 5MB tetap menunggu contoh nyata dari Aditya, tidak
    bisa dimajukan dari dokumentasi ini.

Yang sebaiknya tidak ditiru, beserta konsekuensinya:

- **Ketergantungan tunggal pada layanan am.zervida.my.id.** Jalur link
  memang resmi menurut dokumentasi, tetapi tetap layanan pihak ketiga
  tanpa janji ketersediaan, versi, atau pemberitahuan perubahan yang
  tertulis. Konsekuensi bila layanan mati atau berubah: inspect dan
  render dari share link gagal. Mitigasinya sudah sebagian ada dan harus
  dijaga: jalur XML, ZIP, dan QR berdiri sendiri, hasil resolusi link
  di-cache, dan pesan error menyarankan ekspor XML/ZIP dari aplikasi.
  Label ketergantungan di README dan `--help` jangan dihapus.
- **Fallback media sample publik secara diam-diam.** Dokumentasi Node
  menyebut media hilang dapat memakai sample publik. Untuk kita, media
  hilang harus jadi peringatan keras atau error, bukan penggantian diam
  yang mengubah hasil render tanpa sepengetahuan pengguna.
- **Klaim Premium dan endpoint same-origin.** Finder, media search, dan
  font search ditujukan same-origin atau backend sendiri, dan klaim
  Premium menyentuh link login email. Semuanya di luar tujuan dan
  menambah risiko tanpa manfaat render.
- **Atribusi paksa, mount DOM, playback preview, dan setup backend
  grafis.** Itu kebutuhan player browser dan paket Node mereka, bukan
  CLI Rust. Menirunya hanya menambah permukaan yang harus dirawat.
- **Menyalin bundle atau paket mereka.** Dokumentasi melarang menyalin
  file JavaScript tanpa asetnya, library-nya proprietary, dan proyek ini
  clean-room. Yang kita pakai hanya kontrak publik dan endpoint resmi.

## 4. Batasan dan hal yang tidak terdokumentasi

Batasan yang tertulis di dokumentasi:

- Library-nya proprietary. Distribusi browser tidak self-contained dan
  bergantung pada aset CDN serta layanan AM untuk share link, Drive, dan
  TikTok audio.
- Share link membutuhkan koneksi ke `am.zervida.my.id`. Media relatif
  tanpa URL sumber tidak dapat diselesaikan. Media atau font yang hilang
  dapat mengubah hasil visual.
- Beberapa efek atau fitur AM dapat berbeda dari aplikasi asli.
  Dokumentasi tidak menjanjikan paritas untuk fitur yang belum tersedia
  di runtime.
- Ekspor video bergantung pada codec, WebCodecs, dan kebijakan browser
  di jalur browser, serta FFmpeg, EGL/GLES, dan Mesa di jalur Node.
  Hasil headless dapat berbeda dari browser pengguna.
- Semua instance browser berbagi halaman dan GPU. Render serial per
  instance.
- HTTP API dibatasi rate limit, umumnya 60 permintaan per menit per
  klien per endpoint. Sumber eksternal dapat berubah dan gagal sebagai
  429 atau 502/503/504.
- Di Node, media hilang dapat memakai sample publik, audio hilang tidak
  diganti, dan backend native dapat memberi report serta opsi encoder
  yang berbeda dari backend default.

Tidak terdokumentasi di halaman ini, jadi tidak boleh dikarang:

- Ketentuan lisensi atau syarat pemakaian HTTP API dan paket
  `am-render` untuk klien pihak ketiga, termasuk apakah pemakaian
  komersial atau redistribusi hasil resolusi diperbolehkan.
- Janji ketersediaan, versi API HTTP, kebijakan deprecation, dan masa
  berlaku `packageId` serta URL media termasuk parameter `user=`.
- Apakah `GET /api/project-xml` menerima link pendek `alight.link`
  langsung, karena yang disebut eksplisit menerima link pendek adalah
  `POST /api/link`.
- Batas ukuran paket share, XML, dan media pada endpoint converter.
  Batas 32 MB dan 200 MB yang tertulis hanya untuk endpoint XML
  langsung, Drive, dan search.
- Skema lengkap tipe `State` di luar contoh, serta skema `Capabilities`,
  `ProjectChoice`, `MediaSlot`, `Layer`, `Effect`, `FontInfo`,
  `PreviewResolution`, `Support`, `Progress`, `FrameResult`, dan
  `VideoResult` di luar field yang disebut contoh dan tabel.
- Semantik selector untuk slot, layer, dan efek di luar index, ID, dan
  key `@...`, termasuk aturan status replaceable pada slot media.
- Katalog ID efek yang tersedia untuk `addEffect`, nama dan satuan
  parameter tiap efek, serta perilaku `setEffectParam` terhadap keyframe
  parameter yang sudah ada.
- Opsi `createAM()` di Node selain `cacheDir` pada contoh, dan daftar
  flag CLI `am-render` yang lengkap beserta default dan kode keluarnya.
- Skema report render Node, pemetaan `quality` ke bitrate atau CRF,
  perilaku persis opsi `encoder`, `cq`, dan `bitrateFactor`, serta
  jaminan determinisme hasil render antar mesin dan backend.
- Format XML preset itu sendiri: hierarki layer, keyframe, easing,
  efek, mask, teks, dan blending tidak dijelaskan dokumentasi API ini.
  Bagian itu tetap harus dipetakan clean-room dari preset nyata dan
  dicatat di `docs/format-notes.md`.
- Format payload QR 5MB Alight Motion. Dokumentasi ini tidak
  menyebutkannya sama sekali.

## 5. Sumber

- AM Runtime Documentation, https://am.zervida.my.id/runtime/docs.html,
  diakses 24 Desember 2026. Bagian yang dipakai: Overview,
  Installation, Browser/CDN, Node.js/AM Render, Browser Automation dan
  CI, API Reference browser v1.0, HTTP API, Examples, dan
  Troubleshooting.
- Keadaan amrender-rs dibaca dari `README.md`, `docs/format-notes.md`,
  dan `src/*.rs` pada repo ini, 24 Desember 2026.

## 6. Pencarian sumber publik soal pengambilan paket, 24 Desember 2026 malam

Pencarian tambahan atas repo, dokumentasi, changelog, halaman unduhan,
dan tulisan publik soal am web dan am-render, khusus bagian resolusi
link dan pengambilan paket preset dari Alight Motion. Hanya sumber yang
dipublikasikan pemiliknya yang dibaca. Tidak ada upaya mengakali App
Check atau Play Integrity, mengekstrak kredensial, atau menyamar jadi
aplikasi.

Sumber publik yang ditemukan:

- Dokumentasi runtime dan HTTP API di
  https://am.zervida.my.id/runtime/docs.html, sudah dipetakan di
  bagian 1. Endpoint converter `POST /api/link` dan
  `GET /api/project-xml` adalah permukaan publiknya, tanpa penjelasan
  cara server mengambil paket dari Alight Motion.
- Halaman unduhan https://am.zervida.my.id/downloads/am-render.txt,
  quick start paket Node am-render 0.2.2. Menyebut project, media,
  engine publik, dan NanoVG terunduh otomatis, tanpa rincian
  pengambilan paket.
- Halaman tentang https://am.zervida.my.id/runtime/about.html,
  perjalanan AM Web sejak 13 September 2026, menyebut mesinnya
  reverse-engineered, tanpa rincian resolusi link.
- Repo publik https://github.com/adamnursetyawan3/amrender-skill,
  pembungkus CLI dan skill di atas am-render karya kukuh. Paket
  am-render.tgz di repo itu dinyatakan tidak tercakup lisensi MIT
  repo dan tunduk pada ketentuan pembuatnya.
- Situs induk https://zervida.my.id/ menyebut AM Web sebagai produk
  rendering preset di browser, tanpa rincian teknis pengambilan paket.
- Halaman modloader di domain yang sama menunjukkan pembuatnya juga
  memodifikasi APK Alight Motion, tetapi tidak menjelaskan jalur
  pengambilan paket server.

Kesimpulan: tidak ada source publik mesin am web atau am-render, dan
tidak ada publikasi soal cara server mereka mengambil paket dari balik
App Check Play Integrity. Yang dipublikasikan hanya kontrak endpoint
converter dan paket distribusi tertutup. Mekanisme pengambilan paket
tetap tertutup, jadi jalur link amrender-rs tetap bergantung layanan
mereka, dan jalur mandiri tetap XML, ZIP, dan QR unggahan pengguna.

## 7. Repo publik NimzzAI/render-alight-motion, 24 Desember 2026 malam

Repo publik https://github.com/NimzzAI/render-alight-motion dibaca
read-only, kodenya tidak dijalankan dan tidak disalin. Isinya aplikasi
web Vercel untuk preview dan ekspor preset Alight Motion dari link
share atau unggahan XML, dengan runtime parser dan renderer JavaScript
sendiri di folder `runtime` dan satu fungsi serverless di `api/am.js`.

Cara pengambilan paketnya berbeda dari am web. Ia tidak memanggil
layanan am web dan tidak memanggil fungsi callable Alight Motion.
Perilaku yang tertulis di kode publiknya:

- Link share diambil halamannya, lalu uid dan pid dibaca dari pola
  `/am/share/u/<uid>/p/<pid>`, termasuk sesudah redirect link pendek.
- Nama bucket Firebase Storage dibaca dari URL thumbnail pada halaman
  share, dengan bucket bawaan bila thumbnail tidak ditemukan. Token
  thumbnail tidak dipakai.
- Serverless function mencoba mendaftar objek Firebase Storage lewat
  REST tanpa autentikasi pada prefix `share/u/<uid>/p/<pid>/`, lalu
  mencoba mengunduh kandidat objek dari hasil daftar itu dan beberapa
  nama tebakan seperti package.zip, project.zip, optimized.zip,
  package, project.xml, dan project, juga tanpa autentikasi.
- Bila kandidat terbaca sebagai ZIP, project XML, gambar, dan audio
  diekstrak di server lalu dikirim ke browser sebagai JSON, media
  dalam base64. Bila XML polos, XML itu langsung dipakai. Video di
  dalam paket tidak diekstrak oleh jalur ini.
- Bila tidak ada kandidat yang terbaca, API mengembalikan error yang
  menyebut format mungkin berubah atau butuh auth, dan UI menyuruh
  pengguna mengunggah XML manual.

Batas bukti: keberhasilan jalur ini tidak diverifikasi dalam
pemeriksaan ini, dan kodenya sendiri mengantisipasi kegagalan auth.
Tidak ada kredensial, token, App Check, atau Play Integrity yang
dipakai atau diakali di kode publiknya; ia hanya mengandalkan
kemungkinan objek storage dapat didaftar dan dibaca tanpa autentikasi
pada prefix yang diturunkan dari link share publik. Karena itu repo
ini belum membuktikan jalur link mandiri yang andal untuk web
amrender-rs. Nilai praktisnya adalah hipotesis jalur langsung yang
perlu izin dan verifikasi tersendiri sebelum dipakai, sedangkan
jalur bersih yang sudah terbukti tetap XML, ZIP, dan QR unggahan
pengguna.

Uji jalur itu pada 24 Desember 2026 malam memakai link share publik
preset Pak Ko Di yang diberikan pemilik proyek, permintaan baca biasa
tanpa kredensial dan tanpa menjalankan kode repo tersebut:

- Halaman share: HTTP 200, 5.462 byte. Bucket terbaca dari URL
  thumbnail sebagai `alight-creative.appspot.com`, token thumbnail
  tidak dipakai dan tidak dicatat.
- Daftar objek prefix `share/u/<uid>/p/<pid>/` tanpa autentikasi:
  Firebase Storage REST menjawab HTTP 403 Permission denied, dan
  Google Cloud Storage JSON API menjawab HTTP 401, anonymous caller
  tidak punya `storage.objects.list`. Langkah daftar gagal.
- Unduh kandidat nama tebakan package.zip, project.zip,
  optimized.zip, package, project.xml, dan project pada prefix yang
  sama tanpa autentikasi: semuanya HTTP 404.
- Sebagai pembanding, objek thumbnail yang namanya memang tertulis
  di halaman share terbaca tanpa token, HTTP 200 image/jpeg. Jadi
  aturan storage mengizinkan baca objek yang namanya diketahui,
  tetapi tidak mengizinkan mendaftar isi prefix, dan nama objek
  paket preset ini bukan salah satu nama tebakan di atas.

Kesimpulan uji: jalur NimzzAI tidak berhasil mengambil paket preset
ini. Ia hanya akan bekerja bila daftar objek diizinkan atau nama
objek paket diketahui, dan keduanya tidak berlaku pada link yang
diuji. Untuk web amrender-rs, jalur link mandiri tetap belum
terbukti; jalur bersih yang terbukti tetap XML, ZIP, dan QR unggahan
pengguna, dan link share tetap bergantung layanan am web.

## 8. View-source halaman publik am web, 25 Desember 2026 dini hari

Atas usul Aditya, sumber yang memang disajikan publik ke browser
pengunjung diperiksa satu per satu secara read-only: halaman utama
(11.231 byte), halaman preset (214.359 byte), halaman converter XML
(50.919 byte), bundle preset ber-hash yang dirujuk halaman preset saat
pemeriksaan (537.470 byte, hash sudah berganti dari catatan lama),
`cloud-render.js` (24.298 byte), bundle runtime CDN
`am-runtime.js` (495.140 byte, versi 1.0.0 menurut manifest CDN),
app shell, boot PWA, dan service worker. Kode mereka tidak disalin,
tidak dijalankan, dan tidak ada kredensial atau token yang dicatat.

Fakta teramati:

- Di semua berkas di atas tidak ditemukan pola `firebase`,
  `firestore`, `firebasestorage`, `storage.googleapis`, `callable`,
  `requestProjectDownload`, `appcheck`, atau `appspot`. Browser
  pengunjung tidak memanggil Firebase, Firestore, atau fungsi callable
  Alight Motion secara langsung.
- Satu-satunya jalur link di sisi browser adalah endpoint server
  mereka sendiri. Halaman converter mengirim `POST /api/link` dengan
  body JSON `{ link }`. Bundle preset dan runtime CDN mengirim
  `GET /api/project-xml` dengan parameter `url` dan `project`
  opsional; kode pendek tanpa skema dilengkapi menjadi link
  `alight.link` sebelum dikirim. Runtime CDN mengirim permintaan itu
  dengan kredensial browser dimatikan, jadi resolusi link tidak
  bergantung sesi login pengunjung.
- Media paket sesudahnya diambil dari URL `/api/link/...` yang
  disediakan respons server. Runtime CDN menambahkan parameter
  `am_cache` bernilai penanda versi runtime pada URL media itu,
  tampaknya untuk cache busting.
- Endpoint lain yang dirujuk bundle preset semuanya same-origin di
  bawah `/api/`: auth, drive-xml dan drive-media, remote-xml, tiktok,
  youtube-audio, media-search, font-search dan font-package,
  preset-finder, effect dan shape bin/xml, sample-media, photo,
  audio-convert, dan support. `cloud-render.js` hanya merujuk
  `/api/cloud-render/*` dan `/api/auth/me`.
- Host eksternal yang dirujuk bundle hanya CDN jsdelivr untuk modul
  mediabunny ekspor, font Google, dan contoh placeholder link di UI.
  Kemunculan nama `alightcreative` di bundle preset adalah ID efek
  dan blending resmi di tabel data performa, bukan panggilan jaringan.

Dugaan yang konsisten dengan fakta di atas: seluruh pengambilan paket
dari Alight Motion terjadi di server mereka, di belakang
`/api/link` dan `/api/project-xml`. View-source tidak membuka langkah
itu, karena yang disajikan ke browser memang hanya klien endpoint
tersebut. Kesimpulan bagian 6 dan 7 tidak berubah: mekanisme server
melewati App Check tetap tertutup, jalur link tetap bergantung
layanan mereka, dan jalur mandiri tetap XML, ZIP, dan QR unggahan
pengguna.
