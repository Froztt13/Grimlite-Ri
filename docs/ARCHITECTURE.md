# Grimlite Ri — Architecture & Code Map

## Workspace Layout

| Path | Crate | Role |
|---|---|---|
| `ruffle/` | *(submodule)* | `Froztt13/ruffle-aqw` (branch `aqw`): synced directly from `ruffle-rs/ruffle` + AQW performance/compatibility patches (`wgpu-core`, `wgpu-hal`, `gc-arena`, `lyon_path`, `lyon_algorithms`, `egui-wgpu`, `vello_cpu`), disk-backed Vulkan `PipelineCache`, and `ruffle/render/software` (`vello_cpu` 2D CPU renderer + cross-frame `StripCache`). See `docs/RUFFLE_SYNC.md`. |
| `host/` | `grimlite_host` | AS3 host sources (`host/as3/grimlite/host/Main.as`, `host/as3/grimoire/...`) and SWF compiler via Ruffle's `asc.jar` → outputs `bot/assets/grimlite.swf`. |
| `bot/` | `grimlite_bot` | Core bot engine with no Ruffle or UI dependencies (unit-testable with a fake `FlashHost`). |
| `frontend/` | `grimlite_frontend` | Shared Ruffle ↔ `grimlite_bot` bridge (`CaptureNavigator`, `GrimliteExternalInterface`, `RuffleFlashHost`, `shared_http_cache`, and optional `wgpu` helpers `GpuBlit`, `GpuTextureTarget`, `TabPlayerGuard`). No `egui`, `winit`, or `rfd` dependencies. |
| `egui_ui/` | `grimlite_egui` | Cross-platform `egui` overlay and tool windows (`BotManagerWindow`, `MaidWindow`, `GameOptionsWindow`, `ToolsWindows`, mobile rail/layout, theme, command editor). |
| `app/` | `grimlite-ri` | Desktop binary (`winit` + `wgpu` Metal/DX12/Vulkan, automatic `ruffle_render_software` `vello_cpu` 2D CPU renderer + 64 MB `StripCache` on `DeviceType::Cpu` adapters, native `rfd` file dialogs) with multi-tab support. |
| `headless/` | `grimlite-headless` | Headless multi-account desktop client (`eframe` + Ruffle `NullRenderer`, 0% GPU, 2 FPS in-game). |
| `android/` | `grimlite_android` | Android runtime (`cdylib` via `android-activity` `GameActivity` + `wgpu` Vulkan/GLES or `vello_cpu` 2D + retained `egui` cache + native AAudio + dynamic ADPF API 31+ with frame-paced loop and memory-pressure management). |

## Key File Map

- **Core Bot Facade & Embedded Host SWF**: `bot/src/lib.rs` (`Bot`, `HOST_SWF`) and `bot/src/log.rs` (`LogBuffer`)
- **Bot Engine (`bot/src/engine/`)**:
  - `bot/src/engine/gbot.rs` — `.gbot` config/command definitions and JSON serialization (`BotConfig`, `BotCommand`, `StatementKind`, `from_gbot_json`, `to_gbot_json`)
  - `bot/src/engine/runner.rs` — `BotRunner` execution loop and variable/math resolver
  - `bot/src/engine/auto_attack.rs` — `AutoAttack` standalone combat/skill loop
  - `bot/src/engine/maid/` — Maid Remake support/follower engine (`config.rs`, `runner.rs`, `mod.rs`)
  - `bot/src/engine/options.rs` — `BotOptions`, `OptionsStore`, and `app_data_dir()`
- **Command Executors (`bot/src/commands/`, modularized after `Grimoire/Botting/Commands/`)**:
  - `bot/src/commands/mod.rs` — `CommandContext`, `execute_command` dispatcher, shared helpers
  - `bot/src/commands/combat.rs` — `Kill`, `KillFor`, `ShortHunt`, `QuestHunt`, `Attack`, `UseSkill`, `Rest`, `CancelTarget`, `SmartCombatState`
  - `bot/src/commands/map.rs` — `Join`, `MoveToCell`, `Walk`, `SetSpawn`, `Yulgar`, `ensure_in_map_and_cell`, `normalize_join_map`
  - `bot/src/commands/item.rs` — `GetDrop`, `LoadShop`, `Buy`, `Sell`, `Equip`, `BankTransfer`, `MapItem`, `Whitelist`
  - `bot/src/commands/quest.rs` — `AcceptQuest`, `CompleteQuest`
  - `bot/src/commands/misc.rs` — `Delay`, `Label`, `GotoLabel`, `Index`, `Packet`, `Int`, `SetVar`, `Log`, `Provoke`, `SetFPS`, `Stop`, `Restart`, `Blank`
  - `bot/src/commands/statements.rs` — `evaluate` (conditional `StatementKind` evaluators)
- **Game Interface & State (`bot/src/game/`)**:
  - `bot/src/game/host.rs` — `FlashHost` trait, `FlashArg`, `BotError`
  - `bot/src/game/flash.rs` — Typed `Flash` helper wrapper around `FlashHost`
  - `bot/src/game/state.rs` — `GameState`, `PlayerSnapshot`, `StatePacketInterceptor`
  - `bot/src/game/grabber.rs` — Shop/quest/inventory/map grabber helpers
- **Networking, Packet Interception & Boss/Maid Handlers (`bot/src/network/`)**:
  - `bot/src/network/capture.rs` — `CaptureProxy`, `Interceptor`, `MessageInfo`, `PacketSink`
  - `bot/src/network/tamper.rs` — `TamperEngine`
  - `bot/src/network/spammer.rs` — `PacketSpammer`
  - `bot/src/network/handlers/` — `AntiCounterHandler`, `AntiModHandler`, `SpecialHandlerManager` (boss mechanics: `astral_empyrean`, `colossal_vordred`, `dark_carnax`, `gramiel`, `queen_iona`, `ultra_dage`, `ultra_speaker`), and `maid/` (`MaidPacketRouter` for party, cell jumping, copy walk, join map, anims, warning messages)
- **Lua 5.4 Plugin Runtime (`bot/src/plugins/`)**:
  - `bot/src/plugins/mod.rs` & `bot/src/plugins/api.rs` — Cross-platform `mlua` (Lua 5.4) plugin manager with per-plugin worker threads and declarative `egui` UI nodes (see `docs/PLUGINS.md`)
- **Ruffle Bridge (`frontend/src/`)**:
  - `frontend/src/ruffle_host.rs` — `RuffleFlashHost`, `FlashCallRequest`, `answer_flash_call`
  - `frontend/src/capture.rs` — `CaptureNavigator` and `RuffleSocketSink` (socket capture & direct packet injection)
  - `frontend/src/external.rs` — `GrimliteExternalInterface`
  - `frontend/src/gpu.rs` — `TabPlayerGuard`, `GpuBlit`, `GpuTextureTarget`
- **Host SWF AS3 Sources (`host/as3/`)**:
  - `host/as3/grimlite/host/Main.as` — Host SWF entrypoint and `ExternalInterface` bridge
  - `host/as3/grimoire/` — `Caller.as`, `Externalizer.as`, `Root.as`, and `game/` (`AutoRelogin.as`, `Bank.as`, `Inventory.as`, `Player.as`, `Quests.as`, `Settings.as`, `Shops.as`, `TempInventory.as`, `World.as`)
- **UI Windows (`egui_ui/src/`)**:
  - `egui_ui/src/lib.rs` — `GrimliteUi` root overlay, `MobilePerfState` (`MobileGraphicsApi`, `MobileRenderPreset`, `MobileVectorQuality`), and tab bar actions
  - `egui_ui/src/bot_managers/` — Bot manager tabs (`bots.rs`, `combat.rs`, `explorer.rs`, `info.rs`, `item.rs`, `map.rs`, `misc.rs`, `misc2.rs`, `options.rs`, `quest.rs`, `skills.rs`)
  - `egui_ui/src/maid/mod.rs` — `MaidWindow`
  - `egui_ui/src/tools/` — `ToolsWindows` (`accounts.rs`, `cosmetics.rs`, `hotkeys.rs`, `loaders.rs`, `packets.rs`, `plugins.rs`, `travels.rs`)
  - `egui_ui/src/game_options.rs`, `egui_ui/src/command_editor.rs`, `egui_ui/src/mobile.rs`, `egui_ui/src/theme.rs`
- **Android Runtime (`android/`)**:
  - `android/src/lib.rs` — `GameActivity` engine loop, Vulkan-first `Auto` backend + crash sentinel (`vk_trial.flag`), single-thread GLES enforcement, zero-blit direct-to-swapchain fast path (Native + collapsed rail), retained `egui` primitive/GPU-buffer cache (`EguiCacheState`), `AndroidSoftwareTarget` (`vello_cpu` 24 MB `StripCache` + dirty-rect partial redraw), and multi-tab lifecycle
  - `android/src/audio.rs` — `AndroidAudioBackend`: native AAudio (API 26+) stereo output with automatic headset/Bluetooth disconnect recovery and Turu silent-mode pausing
  - `android/src/adpf.rs` — `AdpfSession`: runtime `dlsym` loader for Android ADPF (`APerformanceHintManager`, API 31+, `minSdk = 26` safe)
  - `android/app/src/main/java/com/grimlite/ri/MainActivity.kt` — `GameActivity` subclass, `STREAM_MUSIC` volume binding, SAF pickers, native IME bar, foreground service & APK updater

## Critical Threading Rules

1. **Ruffle `Player` runs only on its engine/main thread**: All `FlashHost::call` invocations from bot or plugin worker threads are marshaled onto the player's engine loop (`RuffleEvent::GrimliteFlashCall` on desktop `app/`, or `EngineMsg` on `headless/` and `android/`) and executed via `answer_flash_call` (`frontend/src/ruffle_host.rs`).
2. **The engine/UI thread must never call Flash synchronously**: `RuffleFlashHost::call` explicitly rejects calls originating from `engine_thread` to prevent deadlocks. UI actions (Fast Travel, Loaders, etc.) must always be dispatched asynchronously via `Bot::spawn_flash_action(...)`.
3. **Inbound `ExternalInterface` callbacks (`Bot::on_flash_call`) must be non-blocking**: They must not acquire blocking locks or call back into Flash synchronously during execution.
4. **Android OpenGL ES stays single-threaded**: When `wgpu::Backend::Gl` or `CPU 2D` is active on Android, `RUFFLE_RENDER_THREAD`, `RUFFLE_SHAPE_UPLOADS`, and `RUFFLE_GL_WARM_UP` are forced off so no secondary thread contests the EGL context; threaded command recording is enabled only on hardware Vulkan.
