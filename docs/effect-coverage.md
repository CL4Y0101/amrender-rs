# Cakupan efek clean-room

Tanggal inventaris: 24 Desember 2026.

Sumber bukti:

- APK milik/berizin: `D:\rea-analysis\com.alightcreative.motion.apk`, metadata `assets/effects/*.xml`.
- Corpus tujuh tautan share yang diberikan pengguna untuk pengujian.
- Implementasi aktif: `src/effects.rs::INTERPRETED_EFFECT_IDS`.

Batas: metadata definisi membuktikan ID, tipe parameter, default yang tertulis,
kategori, shader group, dan susunan pass eksplisit. Metadata tidak membuktikan
rumus shader/native. Implementasi tanpa rumus terverifikasi diberi komentar
`PENDEKATAN` dan harus divalidasi dengan frame referensi berizin.

## Inventaris

- 315 definisi efek unik terkonfirmasi.
- 2.699 deklarasi parameter aktif.
- 307 definisi memiliki elemen shader.
- 44 definisi memiliki script.
- 49 definisi memiliki container pass eksplisit, total 115 pass.
- 33 internal, 86 deprecated.

Katalog lama di `rea-alight-motion-apk.md` adalah inventaris awal dan dapat
memuat deklarasi XML yang dikomentari. Untuk schema live, parse elemen aktif
langsung dari APK; komentar bukan parameter runtime.

## Baseline corpus

Sebelum batch cakupan baru:

- 1.296 instans efek, 43 ID unik.
- 153 instans dari 22 ID di luar allowlist.
- 140 instans non-hidden di luar allowlist.

Setelah implementasi awal `randomdisplace`, `oscillate`, `hueshift`, `satvib`,
`solidcolor`, `zoomblur3`, `lensblur2`, `sharpen`, `mirror`, dan `dblur`, gap
yang masih dilaporkan corpus adalah:

| Instans | ID |
| ---: | --- |
| 7 | `com.alightcreative.effects.turbulentdisplace` |
| 6 | `com.alightcreative.effects.colorbalance` |
| 6 | `com.alightcreative.effects.colorize` |
| 5 | `com.alightcreative.effects.repeat.scatter` |
| 5 | `com.alightcreative.effects.colorhot` |
| 3 | `com.alightcreative.effects.rgbsep` |
| 3 | `com.alightcreative.effects.squeeze` |
| 3 | `com.alightcreative.effects.displacemap3` |
| 2 | `com.alightcreative.effects.blink2` |
| 2 | `com.alightcreative.effects.glowscan` |
| 1 | `com.alightcreative.effects.offset` |
| 1 | `com.alightcreative.effects.vignette` |
| 1 | `com.alightcreative.effects.fractalwarp4` |
| 1 | `com.alightcreative.effects.brightcont2` |

`colorbalance` dan `blink2` pada pengukuran awal hanya muncul sebagai efek
hidden; tetap boleh diimplementasikan, tetapi tidak menaikkan cakupan visual
frame corpus saat ini.

## Bukti paritas yang tersedia

- Referensi: `D:\rea-analysis\web-frame-1s.png` (web runtime, bukan AM Android).
- Workdir: `D:\rea-analysis\rust-work`.
- Timestamp: 1.000 ms, resolusi 720x1280.
- Baseline terukur: MAE RGBA 4,357031; error maksimum 198.
- Test lokal: `tests/parity_test.rs`, ambang MAE < 5,0.

Test ini dilewati bila artefak lokal tidak tersedia. Ia membuktikan satu frame
terhadap web runtime saja; bukan klaim seluruh preset atau seluruh engine setara.

## Aturan status

- **Terdokumentasi**: kontrak publik menyebut perilaku.
- **Terkonfirmasi metadata**: ID/parameter/default/pass ditemukan pada aset APK.
- **Terverifikasi visual**: frame dibandingkan terhadap referensi berizin pada
  waktu/resolusi tetap.
- **Pendekatan**: implementasi clean-room masuk akal, rumus asli belum terbukti.
- **Belum ditafsirkan**: renderer harus melaporkan ID; tidak boleh diam-diam
  menganggapnya berhasil.

## Pembaruan 25 Desember 2026

Gelombang efek berikutnya menambah 34 tipe (glow, inner-glow, darkglow,
chromaticzoomblur, chromaticvortexblur, vortexblur, rgbsep, boxblur family,
vignette, brightcont family, coloradj, invert, posterize, blink family,
flicker family, dan alias versi lama), sehingga total terinterpretasi
70 dari 315. Beberapa ID pada tabel gap corpus di atas (rgbsep, blink2,
vignette, brightcont2, turbulentdisplace) kini terinterpretasi sebagai
pendekatan; skala parameternya belum terkalibrasi terhadap frame referensi.
