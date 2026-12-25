# gloam

![Rust](https://img.shields.io/badge/Rust-2024-D97757) ![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-2A5E90) ![Lisensi](https://img.shields.io/badge/lisensi-proprietary-8A6F52)

Penasihat untuk Dota Underlords lawan bot. Lo yang main, gloam yang menjelaskan: jendela kecil di atas game berisi
langkah terbaik, petak tiap hero, peluang menang, dan alasannya.

gloam tidak mengklik apa pun. Ia menerima data dari fitur resmi game, Game State Integration (GSI): Underlords mengirim
status match ke alamat lokal di PC lo. Memori game tidak dibaca dan program game tidak diubah.

![Jendela gloam: saran dan papan posisi, peluang menang per hero, pilihan Underlord](docs/images/gloam.png)

*Match contoh, bukan match asli.*

> **Status:** belum pernah dijalankan dengan game asli, di Windows, atau di kartu NVIDIA. Lihat `docs/KNOWN-ISSUES.md`.

## Risiko akun

Steam Subscriber Agreement pasal 4.C melarang bot dan otomatisasi. gloam tidak mengotomatiskan apa pun, tetapi tidak ada
pernyataan dari Valve bahwa penasihat seperti ini diperbolehkan. **Keamanan akun tidak dijamin.** Batas yang dipasang:

- Hanya match lawan bot. Kalau ada orang lain di match, gloam menolak dan tidak memberi saran.
- Tidak ada fitur untuk menghindari deteksi.

## Mulai

Tidak ada installer: satu file `gloam.exe` untuk Windows 10 dan 11, 64-bit.

1. Jalankan `gloam.exe`. SmartScreen akan memperingatkan karena file ini belum ditandatangani.
2. Klik **Hubungkan Underlords**. gloam menambah satu file, `gamestate_integration_gloam.cfg`, ke folder cfg game.
   `gloam setup --remove` menghapusnya lagi.
3. Tutup lalu buka lagi Underlords, dengan mode **borderless** atau windowed. Pada fullscreen eksklusif, Windows bisa
   menyembunyikan jendela lain walaupun "Di atas game" menyala.
4. Mulai match lawan bot.

Kalau jendela tetap menunggu, tambahkan opsi peluncuran Steam `-gamestateintegration`.

## Kebutuhan sistem

| | Minimum | Disarankan |
| --- | --- | --- |
| Sistem | Windows 10 64-bit | Windows 11 64-bit |
| Prosesor | Intel Core i5 2,4 GHz atau setara | 6 core keluaran 2018 ke atas |
| RAM | 8 GB | 16 GB |
| GPU | Bawaan, dengan DirectX 12 atau Vulkan | NVIDIA GTX 1650 4 GB atau setara |
| Penyimpanan | 7 GB untuk game, 100 MB untuk gloam | SSD |
| Layar | 1920x1080 | 2560x1440, atau monitor kedua |

Prosesor dan penyimpanan minimum mengikuti [halaman Steam Underlords](https://store.steampowered.com/app/1046930/Dota_Underlords/).
Sisanya perkiraan wajar, belum diuji di berbagai PC. gloam sendiri memakai sekitar 160 MB RAM (terukur di Linux dengan GPU
software); 8 GB dibutuhkan untuk Windows, Steam dan game yang berjalan bersamaan.

## Isi jendela

| Bagian | Gunanya |
| --- | --- |
| Di atas game | Menyalakan atau mematikan always on top. Tersimpan, seperti juga ukuran (A-, A+), tema dan strategi. |
| Strategi | Seimbang, Ekonomi, Tempo, Upgrade. Mengubah urutan saran. |
| Shop | Klik hero untuk melihat peluang menang sebelum dan sesudah membelinya, petak terbaik, dan aliansinya. |
| Kartu saran | Terbaik di atas. Centang adalah alasan mendukung, silang adalah alasan menahan. |
| Atur posisi | Papan 8x4, A sampai H dan 1 (belakang) sampai 4 (depan). Garis menunjukkan perpindahan. |
| Lawan | Hero, aliansi, item dan incaran tiap bot, lawan berikutnya di atas. |

**Persen** baru muncul setelah 4 match terekam dan hanya kalau model lebih sering benar daripada aturan "papan termahal
menang" pada match yang tidak dipakai latihan. Model memperkirakan dari hero, bintang dan aliansi. Posisi dan item belum
dihitung.

## Perintah

```text
gloam                 buka jendela dan tunggu game
gloam demo            contoh match, tanpa game dan tanpa rekaman
gloam setup           sama dengan tombol Hubungkan (--remove untuk melepas)
gloam gpu             daftar GPU, kecepatannya, dan yang dipakai
gloam train           latih sekarang dari match yang terekam
```

Latihan berjalan sendiri di latar belakang setelah tiap ronde, di GPU PC yang membuka gloam: kartu terpisah kalau ada, kalau
tidak GPU bawaan. Rekaman ada di `%LOCALAPPDATA%\gloam`, tidak dikirim ke mana pun, dan tidak memuat nama atau nomor akun.

## Layout

```text
crates/gloam-core     data game, pembacaan status, saran, posisi, perkiraan
crates/gloam-learn    pemilihan GPU, rekaman, latihan
crates/gloam-desktop  jendela, ikon, penerima data game, setup
crates/gloam-cli      program `gloam`
xtask/                alat repo, dijalankan dengan `cargo xtask`; tidak ikut dirilis
```

Sumber angka game: `docs/GAME-DATA.md`. Yang belum terbukti: `docs/KNOWN-ISSUES.md`.

## Local checks (same as CI)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check        # cargo install cargo-deny --locked
cargo xtask license
cargo xtask guard
cargo xtask upstream
```

`cargo xtask package` builds, scans and zips a release locally. It publishes nothing.

## Language

The program in `crates/` and the tooling in `xtask/` are Rust. `cargo xtask guard` fails on other-language sources,
build scripts that call compilers, `-sys` dependencies and C bindings (a heuristic, not proof). An exception needs
written approval from the copyright holder and goes into `rust-guard-allow.toml`. See `docs/LANGUAGE-POLICY.md`.

## Notes

- `rust-version` in `Cargo.toml` is the oldest compiler CI checks; raise it only when you need to.
- `panic = "abort"` and `strip` in the release profile make smaller binaries but remove backtraces; change them
  if you need to debug release builds.
- Do not commit prices or rates, personal data of clients, or credentials, even if the repository is private.
- See `docs/TOOLS.md` before using rust-anything or REA, `docs/DISTRIBUTION.md` before publishing a release, and
  `docs/LANGUAGE-POLICY.md` before adding anything that is not Rust.

## License

Proprietary: DummVinci Proprietary License (Written Permission Required), see `LICENSE`. Any use needs prior written
permission from the copyright holder; ask through the contact listed on https://github.com/dummJo, and do not put
confidential data in public issues. A public repository is visible, not open source. Third-party dependencies keep
their own licenses. `cargo xtask license` (also run by the tests) fails if the license drifts to MIT.

Created from `dummJo/ferrule`.
