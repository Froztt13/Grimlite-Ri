# Rust Performance Improvement Plan

Audit performa khusus kode Rust di workspace (di luar submodule `ruffle/`).
Setiap kelompok dikerjakan berurutan dan di-commit terpisah.

## Kelompok 1 — Hot path config, Smart Combat, dan snapshot pemain

**Masalah**
- `BotRunner::config()` meng-clone seluruh `BotConfig` (Vec commands/skills/quests/boosts/
  drops/items + String) pada loop runner, thread drops/boosts/quest, dan beberapa render UI.
- `SmartCombatStore::find_profile()` meng-clone `SmartClassProfile` setiap cast;
  `default_class_profiles()` mengalokasi seluruh preset tiap evaluasi;
  `normalize_aura_key()` / `normalize_counter_key()` mengalokasi `String` per lookup.
- `Bot::is_logged_in()` dan `CommandContext::is_alive_and_logged_in()` meng-clone
  `PlayerSnapshot` (4 String) berulang kali di loop combat/worker.

**Perubahan**
- Tambah `BotRunner::with_config`, `has_commands`, `command_count`; ganti clone config
  di loop panas dengan pembacaan guard singkat. `handle_drops` dipecah menjadi
  collect (di bawah guard) + execute (di luar guard) agar tidak memegang lock saat Flash call.
- Cache `default_class_profiles()` dalam `OnceLock` dan kembalikan `&'static [SmartClassProfile]`.
- Tambah `SmartCombatStore::with_profile` (tanpa clone), `CombatState::normalize_auras`,
  dan lookup aura/counter yang bebas alokasi untuk kasus ASCII (stack buffer + fallback).
- `cast_smart_skill` memakai `with_profile` dan menormalisasi key aura sekali setelah parse.
- Cerminkan `logged_in` di `AtomicBool` pada `GameState`; pakai `read_player` untuk
  field scalar di runner/command context.

**Verifikasi**: `cargo test -p grimlite_bot`, `cargo check -p grimlite_egui`.

## Kelompok 2 — Caching & virtualisasi UI Logs / Sniffer

**Masalah**
- `LogBuffer` meng-clone hingga 500 `String` setiap frame selama window Logs terbuka;
  filter juga mengalokasi ulang. Semua baris dirender tanpa virtualisasi.
- `CaptureProxy::snapshot()` meng-clone hingga 1000 `InterceptedPacket` tiap perubahan
  versi; UI Sniffer lalu menyalin lagi ke tuple `(String, String, String)` dan merender
  seluruh baris tanpa `show_rows`.

**Perubahan**
- Simpan baris log sebagai `Arc<str>`; tambah version counter dan snapshot `Arc` yang
  murah. API lama (`debug_lines`, dll.) tetap ada untuk kompatibilitas.
- `LogsWindow` cache hasil filter berdasarkan (versi, tab, filter) dan render dengan
  `ScrollArea::show_rows`.
- `CaptureProxy` menyimpan `Arc<InterceptedPacket>`; tambah `snapshot_arcs()`.
  `PacketsWindows` cache `Vec<Arc<InterceptedPacket>>`, cache daftar indeks terfilter,
  dan render dengan `show_rows`.

**Verifikasi**: `cargo test -p grimlite_bot`, `cargo test -p grimlite_egui` (test relevan),
`cargo check -p grimlite_egui`.

## Kelompok 3 — Parsing paket & capture pipeline

**Masalah**
- Satu paket JSON server di-parse ulang oleh `StatePacketInterceptor`, `AntiCounterHandler`,
  `AntiModHandler`, dan `SpecialPacketHandler`.
- `handle_xt_packet` mengalokasi `Vec<&str>` untuk setiap paket `%xt%`.
- Paket `ct` mengalokasi `username.to_lowercase()` setiap tick combat.
- `CaptureProxy::process` meng-clone `Vec<Arc<dyn Interceptor>>` tiap paket; `unpack`
  memakai pencarian linear 64 karakter per base64 char; `Stream::filter` memakai
  `drain` per paket (O(n²) untuk banyak paket per chunk) dan alokasi per paket.

**Perubahan**
- Tambah cache JSON lazy (`OnceCell<Option<Value>>`) pada `MessageInfo`; semua interceptor
  JSON memakai `message.parsed_json()` (tamper tetap berjalan setelah konsumen JSON).
- `handle_xt_packet` membaca field via iterator `split('%').nth(n)` tanpa koleksi Vec.
- Tambah `username_lower` di `GameState` (dengan urutan lock yang aman) untuk paket `ct`.
- `CaptureProxy::process` menahan read guard interceptor alih-alih clone Vec; `unpack`
  memakai lookup table `[u8; 256]`; `Stream::filter` memakai indeks scan + satu drain.

**Verifikasi**: `cargo test -p grimlite_bot`.

## Kelompok 4 — Flash action worker & GPU TextureView cache

**Masalah**
- `Bot::spawn_flash_action` membuat OS thread baru untuk setiap aksi Flash (termasuk
  callback anti-counter di tengah combat dan aksi UI).
- `GpuTextureTarget::get_next_texture` membuat `wgpu::TextureView` baru setiap frame.

**Perubahan**
- Ganti spawn-per-aksi dengan satu worker thread persisten + channel `mpsc` di `Bot`
  (worker memegang `Weak<Bot>`, keluar saat sender di-drop).
- Simpan `wgpu::TextureView` di `GpuTextureTarget` dan kembalikan `clone()` (refcount)
  tiap frame; dibuat ulang hanya saat `resize`.

**Verifikasi**: `cargo check -p grimlite_bot`, `cargo check -p grimlite_frontend --features wgpu`,
`cargo check -p grimlite-ri` (jika feasible di environment).

## Kelompok 5 — Cleanup prioritas rendah

**Masalah**
- `MaidPacketRouter::intercept` meng-clone seluruh `MaidConfig` untuk setiap paket masuk,
  bahkan sebelum cek `running` dan untuk paket yang tidak relevan.
- `MaidWindow::poll_quick_hotkeys` meng-clone `MaidConfig` tiap frame hanya untuk cek
  boolean `global_hotkey`.
- `GameState::cell_list` dedup O(n²) dengan alokasi berulang.

**Perubahan**
- Clone `MaidConfig` hanya di arm packet yang relevan (`uotls`, `exitArea`, `server`,
  `warning`, `ct`) setelah cek `running`.
- Tambah `MaidEngine::global_hotkey_enabled()` dan pakai di UI.
- `cell_list` memakai `HashSet` key lowercase untuk dedup O(n).

**Verifikasi**: `cargo test -p grimlite_bot`, `cargo check -p grimlite_egui`.
