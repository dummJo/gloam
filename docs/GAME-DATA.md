# Asal data game

Semua angka ada di `crates/gloam-core/data/underlords.toml`, untuk build 543 (7 Desember 2021).

| Data | Sumber |
| --- | --- |
| Hero, aliansi, item, harga, ekonomi, Underlord, bot | `SteamDatabase/GameTracking-Underlords`, commit 5243942 |
| Nama dan arti kolom GSI | `johannes-t-e/dota-underlords_game-state-interface`, commit ed98e94 |

Repo kedua tidak punya lisensi. Hanya fakta tentang format yang dipakai; tidak ada kode yang disalin.

## Penilaian gloam sendiri, bukan data game

- `wants`, `against` dan `style` pada item dan hero, serta `role` pada Underlord.
- Semua bobot di `advise.rs` dan `board.rs`. Itu aturan praktis, belum diukur di game asli.
- Ikon di `crates/gloam-desktop/data/icons.toml`: gambar orisinal, bukan aset Valve.

Kalau game diperbarui, sesuaikan data dan nomor `build`. Model dari build lain tidak dipakai.
