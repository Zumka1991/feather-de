# Хронология разработки Пёрышка

**[🇬🇧 Read in English (кратко, по выпускам)](CHANGELOG.en.md)** · **[← На главную](README.ru.md)**

Новые записи добавляются сверху. Формат: дата → что сделано → почему → как проверено.

## 2026-12-01 — Схема расположения мониторов

- В «Дисплеях» миниатюры отражают логические координаты выходов. По номеру на миниатюре можно найти имя монитора и основной выход в списке под схемой. Для выбранного экрана выделяется его сторона относительно основного. Занятые позиции отмечаются в панели.
- При перемещении среднего экрана в цепочке из трёх оставшиеся экраны сохраняют доступную для указателя общую границу. В оконном сценарии проверены все четыре направления, выбор средней миниатюры, занятые позиции и восстановление схемы после перезапуска.

## 2026-12-01 — Выбор, поворот и отключение дисплеев

- В «Системных настройках → Дисплеи» каждому подключённому экрану соответствует миниатюра. Для выбранного экрана доступны поворот на 0°, 90°, 180° и 270°, отключение и повторное включение. Ориентация и состояние сохраняются по разъёму.
- При отключении основного экрана рабочий стол переходит на оставшийся. Если отсоединить единственный активный экран, Пёрышко пытается временно включить другой подключённый выход. Его можно оставить включённым через настройки.
- Для локальной проверки добавлен режим `--windowed --virtual-displays` с двумя виртуальными выходами и подключаемым третьим. Раздел открывается при запуске с `FEATHER_DEBUG_OPEN=settings-displays`.
- Во вложенной release-сессии прошли поворот, выключение, повторное включение, hotplug и восстановление. Сверены 14 соседних разделов в двух темах и трёх масштабах. В сравнении 84 кадров отличались только показания часов. В двух прогонах с переносом окон пик RssAnon составил 51 612 и 52 264 КиБ, простой — 1 и 0 тиков за 5 с. Время сцены и GL в части интервалов выше 1 мс. Физическая проверка DRM остаётся открытой.

## 2026-11-27 — Выпуск 0.26.9 (Gemini/agy)

- **Устранены фризы рабочего стола при свёрнутой игре (WoW) и множестве открытых окон (квота cgroup v2, приоритет GPU/CPU композитора, `xdg_toplevel::State::Suspended`, App Nap и отсечение CSD-окон):**
  - В `game_mode` исправлена квота `cpu.max` свёрнутой игры на валидную для Linux CFS (`"1000 12000"`, ~8,3 % одного ядра — прежнее `"750 5000"` отклонялось ядром с `EINVAL`), добавлен универсальный App Nap (`cpu.idle = 1`, `cpu.max = max`) для скрытых/перекрытых окон с мягкой защитой `memory.low` для активного окна и исключение лаунчера `Battle.net`.
  - Композитор получил высокий приоритет GPU (`EGL_IMG_context_priority` → `ContextPriority::High` в DRM) и CPU (`nice = -11` через `rtkit` для главного потока и потоков Mesa `:cs0`/`:gl0`/`:gdrv0`, со сбросом `nice = 0` для запускаемых программ).
  - Реализовано состояние `xdg_toplevel::State::Suspended` (xdg-shell v6), починено отсечение перекрытых развёрнутых CSD-окон и подповерхностей Chromium/Electron (`view.offset`, обрезка по экрану), а коммиты скрытых окон больше не будят цикл рендеринга. Проверено пользователем в DRM; новых зависимостей пакета нет.

## 2026-11-26 — Устранены фризы рабочего стола при свёрнутой игре (WoW) и большом числе открытых программ (Gemini/agy)

- **Исправлено квотирование cgroup v2 (`cpu.max`), добавлены высокий приоритет GPU/CPU композитора, `xdg_toplevel::State::Suspended`, App Nap с мягкой защитой `memory.low` и починено отсечение перекрытых CSD-окон** (`src/game_mode.rs`, `src/drm_backend.rs`, `src/render.rs`, `src/window.rs`, `src/handlers.rs`, `src/main.rs`, `src/power.rs`, `crates/feather-ui/src/process.rs`, `docs/GAMING.md`, `docs/ROADMAP.md`):
  - **Почему фризили приложения при свёрнутом World of Warcraft и множестве открытых окон:**
    1. В `src/game_mode.rs` константа `UNFOCUSED_GAME_CPU_MAX = "750 5000"` была меньше минимальной квоты Linux CFS bandwidth control (`1000` мкс): ядро возвращало `EINVAL`, ошибка молча игнорировалась, и у `.scope` игры `cpu.max` оставался `max 100000` (`nr_periods = 0`, `nr_throttled = 0`) — свёрнутый WoW продолжал нагружать RX 580 до 70–100 %. При переходе между `cpu.idle = 1` ролями запись неединичного `cpu.weight` также возвращала `EINVAL`.
    2. В `src/drm_backend.rs` создавался `EGLContext::new` со средним GPU-приоритетом (в общей очереди позади 3D-команд игры, из-за чего `e.sync.wait()` блокировал `render_drm` до 31–36 мс), а главный поток `feather-de` и Mesa `:cs0` работали с обычным `nice = 0` и вытеснялись Chrome/Telegram/WoW (спайки `CPU-буферы` 20–58 мс).
    3. `window_opaque_rects` терял `view.offset` у подповерхностей Chromium/Electron, а `window_occluded_by` расширял `bounds` развёрнутого CSD-окна его вылезающими тенями под Dock/за край экрана, из-за чего развёрнутый Chrome не отсекал развёрнутый Telegram позади себя (Telegram потреблял 43,5 % CPU + 70 мс/с GPU и будил `feather-de` на 15,5 % CPU + 90 мс/с GPU).
    4. Композитор нигде не отправлял `xdg_toplevel::State::Suspended` скрытым/свёрнутым/перекрытым окнам, а `CompositorHandler::commit` (и `AcquireBlocker`) безусловно ставили `self.needs_redraw = true` даже на коммитах невидимых окон.
  - **Что сделано:**
    - **Исправлен `game_mode.rs` + App Nap + `memory.low`:** `UNFOCUSED_GAME_CPU_MAX` переведён на валидную квоту ядра `"1000 12000"` (~8,3 % одного ядра, период 12 мс; проверено на живом ядре Linux 7.0: `nr_periods = 13, nr_throttled = 5`), добавлено логирование ошибок записи cgroup и исправлен порядок `cpu.idle = 1` без `EINVAL` на `cpu.weight`. Добавлены исключение лаунчера `Battle.net` (`is_launcher_title`), универсальная роль App Nap `ScopeRole::BackgroundHiddenApp` (`cpu.idle = 1`, `cpu.max = max` — не тормозит фоновые сборки/загрузки на свободных ядрах, но мгновенно уступает активному окну, с исключением активного звука и VPN) и мягкая защита памяти `memory.low` для активного окна / активной игры.
    - **Приоритет композитора (GPU + CPU):** в `src/drm_backend.rs` включён `EGLContext::new_with_priority(..., ContextPriority::High)` (`EGL_IMG_context_priority`) с безопасным фолбэком; при старте DRM/standalone сессии однократный поток `feather-rtkit` запрашивает `nice = -11` через `org.freedesktop.RealtimeKit1::MakeThreadHighPriority` для главного потока и потоков Mesa `:cs0`/`:gl0`/`:gdrv0` (без `RLIMIT_RTTIME` / риска `SIGKILL`), а `feather_ui::process::new_session` сбрасывает `setpriority(PRIO_PROCESS, 0, 0)` в `pre_exec`, чтобы запускаемые программы всегда стартовали с `nice = 0`.
    - **Протокол `xdg_toplevel::State::Suspended` (xdg-shell v6):** добавлены `ManagedWindow::set_suspended`, `sync_immediate_suspended_states` и `sync_window_visibility_states` — свёрнутые, перекрытые, находящиеся на других столах и скрытые блокировкой/гашением окна получают `Suspended` (и атомарно снимают его в одном `configure` вместе с `Activated` при возврате), не затрагивая несмапленные, анимируемые, PiP и окна Ларвиса.
    - **Починено отсечение CSD-окон и убраны холостые пробуждения:** в `window_opaque_rects` исправлен сдвиг `view.offset` подповерхностей, поддержаны встроенные окна и `maybe_fill_maximized_opaque` (≤ 2 % округления/фасок углов, без ложных срабатываний на полупрозрачных терминалах); в `window_occluded_by` `bounds` развёрнутых окон не расширяется тенями и обрезается по `view`; в `CompositorHandler::commit` и `AcquireBlocker` коммиты скрытых/перекрытых окон больше не выставляют `needs_redraw = true`, ограничиваясь 1 Гц `schedule_hidden_frame_callbacks`.
  - **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений; тесты `feather-ui` (27/27) и `feather-de` (294/294, включая `all_cpu_max_quotas_respect_linux_cfs_minimum`, `plans_roles_for_focused_alt_tabbed_game_and_app_nap`, `maximized_opaque_fill_and_viewport_clipping_cull_hidden_csd_windows`); живой тест квотирования cgroup v2 (`1000 12000` → реальный `nr_throttled`); сквозные проверки `FEATHER_DEBUG_SWITCHER=1`, `WAYLAND_DEBUG=1` + `FEATHER_DEBUG_FRAMES` (чистая последовательность `[] → [Activated] → [] → [Suspended] → [Activated]` без дребезга) и замер бюджетов SPEC §2 (`idle_ticks_5s = 0`, `RssAnon = 34 712` КиБ ≈ 33,90 МиБ).

## 2026-11-26 — Выпуск 0.26.8 (Gemini/agy)

- **Исправлен уход новых окон и модальных диалогов назад (`xdg_foreign` v2, `xdg_wm_dialog_v1`, портал выбора файлов и защита `xdg_activation_v1`):**
  - Включены протоколы `xdg_foreign` v2 (`zxdg_exporter_v2` / `zxdg_importer_v2`) и `xdg_wm_dialog_v1`: нативные GTK3-диалоги Electron/Chromium (VS Code, Antigravity, Chrome, Brave) и диалоги `feather-files --file-picker` теперь привязываются к родительскому окну, открываются строго по центру поверх него и не перекрываются при клике или переключении.
  - В `xdg_activation_v1` добавлена защита от перехвата фокуса устаревшей самоактивацией клиента поверх нового окна или активного диалога; при запуске программ из Dock/Launchpad/Spotlight передаётся доверенный `XDG_ACTIVATION_TOKEN`.
  - Дочерние и модальные диалоги исключены из `window_memory`, `Tile`/`Tape` и плиток Подложки, не скрываются при зуме плитки и синхронно сворачиваются/восстанавливаются вместе с родителем. Новых зависимостей пакета нет.

## 2026-11-26 — Исправлен уход новых окон и диалогов назад (`xdg_foreign` v2, `xdg_wm_dialog_v1` и защита `xdg_activation_v1`) (Gemini/agy)

- **Новые и модальные диалоги (VS Code, Electron/Chromium, GTK3/4, Qt и диалог выбора файла `feather-files`) больше не уходят за родительское окно и не «подвешивают» программу** (`src/main.rs`, `src/handlers.rs`, `src/window.rs`, `src/window_memory.rs`, `src/space_layout.rs`, `src/scratch.rs`, `src/input.rs`, `src/pip.rs`, `src/apps.rs`, `src/foreign_toplevel.rs`, `src/file_portal.rs`, `crates/feather-ui/src/picker.rs`, `files/src/main.rs`):
  - **Почему окна уходили назад (как диалог VS Code `code` 584×197 позади развёрнутого `com.microsoft.VSCode`):**
    1. В композиторе не были объявлены протоколы `xdg_foreign` v2 (`zxdg_exporter_v2` / `zxdg_importer_v2`) и `xdg_wm_dialog_v1`: Electron/Chromium (VS Code, Antigravity, Chrome, Brave) открывают нативные диалоги GTK3 через отдельное Wayland-подключение и связывают их с главным окном именно через `zxdg_exporter_v2` → `gdk_wayland_window_set_transient_for_exported`. Без этого у диалога было `parent = None`, и он легко перекрывался родителем, блокируя клики по приложению.
    2. `XdgActivationHandler::request_activation` без проверок поднимал окно при любом токене: асинхронный `win.focus()` главного окна Electron/VS Code (токен выпущен до появления диалога) мог прийти через миллисекунды после `newly_mapped` нового окна/диалога и мгновенно увести новое окно назад.
    3. Портал выбора файлов (`src/file_portal.rs`) отбрасывал `parent_window` (`wayland:<handle>`), а `feather-files --file-picker` не привязывался к родителю; кроме того, `XdgShellHandler::parent_changed` не обрабатывался, `window_memory` мог запоминать и восстанавливать состояние диалогов (в т. ч. `scratch = 1`), `set_scratch_open(true)` в `newly_mapped` сдвигал индекс `idx`, а `is_hidden_by_zoom` скрывал плавающие диалоги на увеличенной плитке `Tile`/`Подложка`.
  - **Что сделано:**
    - Включены протоколы `zxdg_exporter_v2` / `zxdg_importer_v2` (`XdgForeignState`) и `xdg_wm_dialog_v1` (`XdgDialogState`), добавлены обработчики `XdgShellHandler::parent_changed` и `XdgDialogHandler::modal_changed`.
    - Через `file_portal.rs` → `feather_ui::picker::Config::parent_wayland` → `files/src/main.rs` передаётся `wayland:<handle>`: диалоги открытия/сохранения `feather-files --file-picker` привязываются к вызывающему окну через `zxdg_importer_v2.set_parent_of` и `xdg_dialog_v1.set_modal`.
    - `keep_child_dialogs_above_parents()` теперь поддерживает инвариант «дочерний/модальный диалог всегда выше своего родителя» для всех окон (включая цепочки и родительский фоновый стек, не перебивая постороннее верхнее окно), центрирует новые диалоги строго над родителем на его мониторе и рабочем столе, исключает диалоги из `window_memory`, `Tile`/`Tape` и BSP-плитки Подложки, а все пути сворачивания/разворачивания (`Cmd+M`, Dock, меню, `foreign_toplevel`, клик по родителю) синхронизируют дочерние диалоги.
    - В `XdgActivationHandler::request_activation` добавлен фильтр `should_honor_activation`: внешние токены композитора (запуск из Dock/Launchpad/Spotlight/уведомлений/трея) и передача фокуса между приложениями работают как раньше, а устаревшая самоактивация клиента (токен старше нового верхнего окна, попытка перекрыть активный диалог или фоновая самоактивация без input-serial поверх только что открытого окна) отклоняется. При запуске программ через `LaunchApp` передаётся доверенный `XDG_ACTIVATION_TOKEN`.
    - Исправлен устаревший индекс `idx` после `set_scratch_open(true)` в `handle_toplevel_commit` и видимость плавающих диалогов при зуме плитки в `space_layout.rs` / `scratch.rs`.
  - **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений; модульные тесты `feather-de` (22/22, включая `dialog_stack_tests` и `activation_tests`), `feather-files` (48/48) и `feather-ui` (27/27); проверка Wayland-реестра на живом вложенном композиторе (`zxdg_exporter_v2`, `zxdg_importer_v2`, `xdg_wm_dialog_v1`, `xdg_activation_v1` объявлены) и замер бюджетов SPEC §2 (`idle_ticks_5s = 0`, `RssAnon = 34 484` КиБ ≈ 33,7 МиБ).

## 2026-11-26 — Выпуск 0.26.7 (Gemini/agy)

- **Исправлен захват экрана в OBS Studio (портал ScreenCast + zero-copy 4K PipeWire) и защита модальных диалогов:**
  - В портале `org.freedesktop.impl.portal.desktop.feather` выставлено строчное D-Bus свойство `version` (вместо `Version`), благодаря чему `xdg-desktop-portal` корректно отдаёт `AvailableCursorModes = 3` и больше не отклоняет `SelectSources` в OBS ошибкой `Unavailable cursor mode 1`; при входе в сессию устаревший `--file-portal` обновляется автоматически.
  - В PipeWire-стриме экрана (`pw_cast`) свойство `SPA_PARAM_BUFFERS_dataType` переведено на `SPA_CHOICE_Flags` (устраняет `error alloc buffers: Invalid argument (-22)` в OBS), а рендер переведён на zero-copy передачу GPU PBO в поток PipeWire (`0` байт копий `Vec<u8>` в главном потоке и `0` байт дополнительной кучи `RssAnon`) с backpressure `in_flight`, дедупликацией по монитору и плавным темпом `30 к/с` на 4K (`60 к/с` до 1440p).
  - Видимые дочерние модальные окна (`xdg_toplevel.set_parent`, например «Подтвердить удаление» в OBS) теперь всегда держатся поверх активного родителя, сворачиваются вместе с ним и автоматически возвращаются при клике по Dock или кнопке закрытия родителя. Проверено пользователем в DRM; новых зависимостей пакета нет.

## 2026-11-26 — Исправлен захват экрана в OBS, zero-copy 4K PipeWire и модальные диалоги (Gemini/agy)

- **Починен захват экрана в OBS через `xdg-desktop-portal` / PipeWire, убраны лаги и рост памяти при 4K-стриме и защищены дочерние модальные окна** (`src/file_portal.rs`, `src/pw_cast.rs`, `src/main.rs`, `src/handlers.rs`, `src/input.rs`):
  - **Почему OBS показывал чёрный экран, затем тормозил на 4K и переставал нажиматься:**
    1. В `src/file_portal.rs` свойство `version` экспортировалось как `Version` вместо строчного `version`, из-за чего `xdg-desktop-portal` выставлял `AvailableCursorModes = 0` и отклонял `SelectSources` OBS ошибкой `InvalidArgument: Unavailable cursor mode 1`.
    2. В `src/pw_cast.rs` свойство `SPA_PARAM_BUFFERS_dataType` передавалось как `Value::Int(6)` вместо `SPA_CHOICE_Flags`, из-за чего PipeWire не пересекал его с маской OBS (`Int 14`) и обрывал поток ошибкой `error alloc buffers: Invalid argument (-22)`.
    3. После старта 4K-стрима `cast_flush()` выделял `33 МБ` `Vec<u8>` и копировал его на главном потоке без backpressure при `READBACK_DELAY = 3 мс`, что давало `79 %` CPU, `99,7 МБ` `RssAnon` и задержки ввода `libinput` до `64 мс`.
    4. Дочерний модальный диалог Qt (например, «Подтвердить удаление» в OBS) мог уйти под родительское окно при клике или остаться свёрнутым, полностью блокируя клики и закрытие родителя.
  - **Что сделано:**
    - В `src/file_portal.rs` задано строчное `#[zbus(property, name = "version")]` на `ScreenCastPortal`, `ScreenshotPortal` и `PortalSession`, а в `session_start` добавлено автообновление устаревшего `--file-portal` и `xdg-desktop-portal.service`.
    - В `src/pw_cast.rs` `SPA_PARAM_BUFFERS_dataType` переведён на `ChoiceEnum::Flags` (двойная буферизация `1..=3`), `Vec<u8>`-копии на главном потоке заменены на zero-copy `Arc<CastFrame>` (передача `GlesMapping` прямо в поток `feather-pipewire`, `0` Б `RssAnon`), добавлены backpressure `in_flight` + `FromPw::FrameDone`, дедупликация рендера для потоков одного монитора, `READBACK_DELAY = 10 мс` и адаптивный лимит `30 к/с` для 4K CPU readback (`60 к/с` до 1440p).
    - В `src/main.rs`, `src/handlers.rs` и `src/input.rs` добавлены `keep_child_dialogs_above_parents` и `restore_minimized_child_dialogs`: видимые дочерние диалоги (`xdg_toplevel.set_parent`) всегда держатся поверх активного родителя, сворачиваются вместе с ним и восстанавливаются при клике по иконке в Dock или кнопке закрытия заблокированного родителя; при `newly_mapped` сбрасывается `minimized`.
  - **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений; тесты `file_portal::tests::portal_screencast_exposes_lowercase_version_and_suv_restore_data` и `pw_cast::tests::params_serialize`; проверка `spa_pod_filter` с точными pod-ами OBS; живой захват 4K-кадра через `org.freedesktop.portal.ScreenCast` + PipeWire (`3840×2160` RGBA).

## 2026-11-26 — Выпуск 0.26.6 (Gemini/agy)

- **ASMR-озвучивание набора текста в «Системных настройках → Клавиатура» (6 студийных наборов реальных свитчей на PipeWire):**
  - В раздел «Клавиатура» добавлен блок «Озвучивание набора» с тумблером, выбором из 6 студийных профилей реальных свитчей (`Everglide Oreo`, `Crystal Purple`, `Topre Hybrid PBT`, `Cherry MX Brown PBT`, `Cherry MX Blue PBT`, `Печатная машинка`), плавным ползунком громкости (`0–100 %`), кнопкой «Прослушать» и галочкой «Отключать в играх» (выключена по умолчанию).
  - 60 студийных записей (`48 кГц`, 16-бит PCM, MIT Mechvibes / Tickeys) вшиты в read-only `.rodata` (`386 КиБ`, `0` байт дополнительной кучи `RssAnon`), рендерятся 24-голосным полифоническим микшером со стереопанорамой, lock-free SPSC-подачей в RT-поток PipeWire (`buffer.requested()`, без мьютекса и обрезки буфера) и автопаузой (`0 %` CPU в простое).
  - Умная тишина автоматически отключает озвучку на экране блокировки, в диалогах пароля, при захвате горячих клавиш и автоповторе, при этом режим «Не беспокоить» не глушит собственный набор. Новых зависимостей пакета нет.

## 2026-11-26 — ASMR-озвучивание набора текста в разделе «Клавиатура» (Gemini/agy)

- **В «Системных настройках → Клавиатура» добавлен блок «Озвучивание набора» с 6 студийными наборами реальных свитчей на PipeWire** (`src/typing_sound.rs`, `src/typing_packs.pcm`, `src/system_settings.rs`, `src/settings.rs`, `src/input.rs`, `src/session_lock.rs`, `src/main.rs`, `src/controls.rs`, `src/spotlight.rs`, `crates/feather-ui/src/translations.tsv`, `packaging/build-deb.sh`, `docs/SPEC.md`, `docs/ROADMAP.md`):
  - **Зачем:** дать живой студийный ASMR-отклик механических и электроёмкостных клавиатур при печати без синтетического «треска», без внешних файлов, без спавна процессов на нажатие и без нарушения бюджетов композитора (`0 %` CPU в простое, `0` байт дополнительной кучи `RssAnon`).
  - **Что сделано:**
    - **6 студийных звуковых профилей реальных свитчей (`48 кГц`, 16-бит PCM в `.rodata`, MIT Mechvibes / Tickeys):** `Everglide Oreo` (`oreo`, по умолчанию — сочный кремовый кастом), `Crystal Purple` (`purple`), `Topre Hybrid PBT` (`topre`), `Cherry MX Brown PBT` (`brown`), `Cherry MX Blue PBT` (`blue`) и `Печатная машинка` (`typewriter`). Для каждого набора вшиты отдельные студийные записи `KeyA/S/D/F/J/K`, стабилизированного `Space`, `Enter`, `Backspace` и `Modifier` с подрезкой ведущей тишины строго по переходу через ноль (`0` мс задержки атаки, `0` байт в `RssAnon`).
    - **Управление в настройках:** тумблер `Звук при наборе текста`, выпадающий выбор из 6 профилей, плавный ползунок громкости (`0–100 %`), кнопка `Прослушать` (живая фраза из 8 нажатий с пробелом и `Enter`) и переключатель `Отключать в играх` (`keyboard_typing_mute_games`, по умолчанию выключен — звук работает и в играх, но отключается галочкой).
    - **24-голосный полифонический микшер на PipeWire (`buffer.requested()`, wait-free SPSC-кольцо) и `0 %` CPU в простое:** естественное наложение студийных записей с микро-вариацией скорости `±1,5 %`, лёгкой стереопанорамой по ряду клавиатуры и каскадированием суб-опросных аккордов USB. Нажатия передаются в RT-поток PipeWire напрямую через lock-free SPSC-кольцо без мьютекса, рендер строго соблюдает `buffer.requested()` (`256`/`512` сэмплов, без обрезки по `maxsize` = `12 288`), поток прогревается при разблокировке, держит звуковую карту бодрой 120 с после ввода и встаёт на паузу (`INACTIVE`, `0` тиков CPU) в простое.
    - **Умная тишина:** автоотключение на экране блокировки, в диалогах пароля (`polkit` и Wi‑Fi), при захвате горячих клавиш и при автоповторе зажатой клавиши (при этом режим «Не беспокоить» не глушит собственный набор пользователя); переводы интерфейса на 6 языков и сохранение в `settings.conf`.
  - **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений; модульные тесты `feather-ui` (27/27) и `feather-de` (включая `typing_sound::tests`, `settings::tests::keyboard_typing_sound_preferences_round_trip_and_validate` и `system_settings::tests::keyboard_typing_sound_controls_slider_and_profile_menu`); живой прогон на PipeWire `1.6.2` (`requested = 512` при `maxsize = 49 152` байт); визуальные снимки `Page::Keyboard` в светлой и тёмной темах при ×2; профильный прогон с активным `feather-keysound` в PipeWire (`idle_ticks_5s = 0`, `RssAnon = 29228` КиБ ≈ 28,54 МиБ, 60 студийных сэмплов `386` КиБ в `.rodata`).

## 2026-11-25 — Выпуск 0.26.5 (Gemini/agy)

- **Игровой режим и экономия фона (`Alt+Tab` без просадок до 10 FPS, автозаглушение свёрнутой игры и отсечение перекрытых окон):**
  - При `Alt+Tab` из полноэкранной игры (например, World of Warcraft в 4K) на рабочий стол игра автоматически сворачивается с сохранением 2‑го места в `Alt+Tab`, её звук временно приглушается в PipeWire (и мгновенно включается обратно без задержки при возврате), а фоновая нагрузка ограничивается 5‑мс микроквантами `cpu.max = "750 5000"` без разрыва сетевых соединений — браузер, видео и интерфейс работают на плавных 60 FPS.
  - Пока игра активна в фокусе, она получает максимальный приоритет CPU (`cpu.weight = 1000`), а фоновые программы уводятся в `SCHED_IDLE` с ограничением CPU (с исключением голосовых чатов, музыки, связанных браузерных GPU/видеодекодерных групп и VPN-туннелей).
  - Полностью закрытые за верхним непрозрачным окном развёрнутые и плавающие окна теперь отсекаются из рендера и размытия Liquid Glass и переходят с 60 Гц на 1 Гц `wl_surface.frame`, ускоряя рабочий стол даже без запущенных игр.
  - Переключатель «Игровой режим и экономия фона» доступен в «Системных настройках → Экран блокировки и энергосбережение». Новых зависимостей пакета нет.

## 2026-11-25 — Игровой режим, плавные 60 FPS после Alt+Tab из игры и ограничение фоновых процессов (Gemini/agy)

- **Устранены просадки до ~10 FPS на рабочем столе после `Alt+Tab` из тяжёлых 3D-игр (World of Warcraft и др.) и добавлено ограничение фоновых программ во время активной игры** (`src/game_mode.rs`, `src/render.rs`, `src/main.rs`, `src/apps.rs`, `src/window.rs`, `src/input.rs`, `src/handlers.rs`, `src/settings.rs`, `src/system_settings.rs`, `src/debug_checks.rs`, `crates/feather-ui/src/translations.tsv`):
  - **Почему падал FPS:**
    1. При переключении по `Alt+Tab` из полноэкранного `World of Warcraft` (`3840×2160`) в развёрнутое окно (`Chrome`, `Telegram`, `Antigravity` с отступами под меню-бар и Dock) полноэкранная игра оставалась неминимизированной позади окна, продолжала композироваться в 4K на каждом кадре, получала 60‑Гц `wl_surface.frame` и вызывала 5 проходов Dual-Kawase размытия Liquid Glass под панелями на каждом кадре.
    2. При наложении нескольких развёрнутых окон друг на друга `build_world_scene` и `build_world_snap` останавливали обход только на `fullscreen`, отрисовывая все перекрытые окна позади верхнего и раздавая им 60‑Гц frame callbacks.
    3. В XWayland без VSync (`IMMEDIATE`/`MAILBOX`) DXVK/VKD3D продолжал загружать GPU на 100 % даже без фокуса, а во время самой игры фоновые программы (например, `Telegram` с ~72 % CPU) конкурировали с игрой за ресурсы.
  - **Что сделано:**
    - **Автосворачивание вытесненного полноэкранного окна с сохранением 2‑го слота в `Alt+Tab`:** при переходе фокуса на другое приложение того же монитора и рабочего стола полноэкранное окно плавно сворачивается (`auto_minimized = true`), прекращая 4K-композицию и размытие, но остаётся вторым в очереди `Alt+Tab` и возвращается сразу в полный экран одним нажатием `Alt+Tab` или кликом в Dock (корректно обходя служебное окно Proton «Окно Wayland» и общий `steam_app_default` у Battle.net).
    - **Отсечение полностью перекрытых непрозрачных окон (`render::window_occluded_by`):** окна, целиком закрытые непрозрачными областями верхних окон (`RendererSurfaceState::opaque_regions` за вычетом скруглённых углов), пропускаются в `build_world_scene` и `build_world_snap`, сразу переходя на фоновый интервал 1 Гц `wl_surface.frame`.
    - **Изоляция программ в `app.slice/*.scope`, спящий воркер `feather-gamemode` и автозаглушение звука свёрнутой игры:** запускаемые программы стартуют в отдельных `systemd --user --scope --slice=app.slice` (включая все ранние дочерние процессы Zygote/GPU/Wine). Неблокирующий поток `feather-gamemode` (0 % CPU в простое, ленивый старт, сопоставление X11 `_NET_WM_PID`, `pipewire.sec.pid` для `srt-bwrap`/Proton и общих `sid` дочерних видеодекодеров Chromium/Electron) при активной игре выдаёт её `.scope` высший приоритет (`cpu.weight=1000`, `cpu.max=max`) и переводит неактивные программы (за исключением активных аудиопотоков голосовых чатов/музыки/видео и VPN/туннелей) в `SCHED_IDLE` с 10‑мс микроквантом `cpu.max="3500 10000"`, а при уходе из игры по `Alt+Tab` автоматически заглушает звук свёрнутой игры (`set-sink-input-mute` с мгновенным возвратом при фокусе) и переводит её `.scope` на короткий 5‑мс микроквант `cpu.max="750 5000"` (`cpu.idle=1`, `cpu.weight=1`) без накопления звуковой задержки и без разрыва сетевых соединений.
    - В «Системные настройки → Экран блокировки и энергосбережение» добавлен переключатель «Игровой режим и экономия фона» (`game_mode` в `settings.conf`, переводы на 6 языков).
- **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений, тесты `feather-ui` (27/27) и `feather-de` (`game_mode::tests`, `render::tests::opaque_occlusion_*`, `settings::tests`), сквозной сценарий `FEATHER_DEBUG_SWITCHER=1` (`fullscreen game auto-minimize & MRU restore: ok`) и `bench/game-check.py --mode fullscreen` (`0` тиков CPU за 5 с в простое, `RssAnon` пик `31540` КиБ ≈ 30,80 МиБ).

## 2026-11-25 — Выпуск 0.26.4 (Gemini/agy)

- **Сворачивание окон прямо в значок программы в Dock (включено по умолчанию):** свёрнутые окна
  больше не растягивают Dock дублирующимися иконками справа у Корзины — они плавно улетают в
  значок своей программы и отмечаются под ним тёплым янтарным колечком в тон жёлтой кнопки
  светофора. Переключатель доступен в «Системных настройках → Рабочий стол и Dock» и по ПКМ на
  плашке Dock или Корзине; в ПКМ-меню приложения при нескольких свёрнутых окнах появился пункт
  «Развернуть все окна».
- Новых зависимостей пакета нет.

## 2026-11-25 — Сворачивание окон прямо в значок программы в Dock (Gemini/agy)

- **Опция «Сворачивать окна в значок программы» (`dock_minimize_to_app`, включена по умолчанию)** (`src/theme.rs`, `src/settings.rs`, `src/shell.rs`, `src/main.rs`, `src/render.rs`, `src/system_settings.rs`, `src/debug_checks.rs`, `crates/feather-ui/src/translations.tsv`):
  - **Что сделано:** вместо добавления дублирующегося значка справа у Корзины свёрнутые окна плавно улетают пружиной прямо в слот иконки своей программы в Dock (`minimized_target` через `window_dock_targets`, включая боковой и автоскрываемый Dock).
  - **Визуальный индикатор в стиле macOS Tahoe:** под значком программы видимые окна отмечаются обычной точкой `●`, а свёрнутые — янтарным колечком `○` в тон жёлтой кнопки светофора (`Palette::dock_dot_minimized`, при смешанном наборе гарантируется отображение обоих состояний).
  - **Удобное управление:** добавлены переключатель на странице «Системные настройки → Рабочий стол и Dock», быстрый переключатель `Сворачивать в значок программы` и пункт `Настройки Dock…` в ПКМ-меню фона Dock и Корзины, пункт `Развернуть все окна` в ПКМ-меню значка программы (при ≥ 2 свёрнутых окнах), единая активация `activate_app` при клике по `DockTarget::Window`, сохранение `dock_minimize_to_app` в `settings.conf` и переводы на все 6 языков.
- **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений, модульные тесты `feather-ui` (26 тестов) и `feather-de` (273 теста, включая `shell::tests::minimize_into_app_icon_targets_app_slot_and_paints_amber_dots` и `settings::tests`), вложенный визуальный и профильный прогон (`0` тиков CPU за 5 с в простое, `RssAnon` ≤ 60 МБ).

## 2026-11-25 — Выпуск 0.26.3 (Gemini/agy)

- **Скрытый за полноэкранной игрой Dock больше не перехватывает ПКМ и другие клики мыши:**
  исправлена ошибка, из-за которой нажатие ПКМ (или СКМ) в нижней части экрана во время
  полноэкранной игры (например, World of Warcraft) открывало контекстное меню невидимого Dock
  прямо поверх игры. Заодно закрыты смежные случаи со всплывающими уведомлениями, служебным
  окном Proton, `pointer_locked()`, активными углами и лишней перерисовкой скрытого Dock при
  движении курсора внизу экрана.
- Новых зависимостей пакета нет.

## 2026-11-25 — Исправление контекстного меню и кликов по скрытому Dock в полноэкранных играх (Gemini/agy)

- **Скрытый за полноэкранной игрой Dock больше не перехватывает ПКМ, СКМ и ЛКМ** (`src/input.rs`, `src/render.rs`, `src/shell.rs`, `src/handlers.rs`, `src/layer_shell.rs`, `src/main.rs`):
  - **Почему ломалось:** в `FeatherCompositor::on_pointer_button` клик ЛКМ по Dock отсекался проверкой `!fullscreen_top`, но ветки **ПКМ** (`BTN_RIGHT` — контекстное меню значка и фона Dock) и **СКМ** (`0x112` — запуск второй копии приложения) проверяли только `!self.shell.scratch_open` без учёта полноэкранного окна. Поэтому при нажатии ПКМ в нижней области экрана в игре (например, World of Warcraft) прямо поверх игры вылезало контекстное меню невидимого Dock, а следующий клик ЛКМ попадал уже в открывшееся меню. Кроме того, при показе любого баннера уведомления (`!toasts.is_empty()`) `has_visible_overlay()` включал обработку кликов по скрытому Dock и скрытому меню-бару даже для ЛКМ, а безымянное служебное окно Proton (`steam_app_default` / «Окно Wayland») и окно PiP не фильтровались при определении верхнего полноэкранного окна в `render.rs` и `shell_takes_pointer`.
  - **Что сделано:**
    - Выделены общие предикаты `render::top_window_on` (с пропуском `pip` и служебного окна Proton `is_auxiliary_game_window`), `topbar_interactive()` и `dock_interactive()`, совпадающие с условиями отрисовки сцены.
    - ПКМ, СКМ, ЛКМ (`handle_pointer_click_visible`), наведение (`update_pointer_hover_visible` — убрана лишняя CPU-перерисовка скрытого Dock при движении мыши внизу экрана в игре), автоскрытие Dock (`dock_autohide_motion`), активные углы (`hot_corners`), прокрутка трея и `shell_takes_pointer` теперь учитывают фактическую видимость строки меню и Dock; всплывающий баннер уведомления принимает клик только по своей карточке, не оживляя скрытые панели.
    - При активном `pointer_locked()` нажатия кнопок мыши доставляются напрямую в захваченную поверхность игры, при входе окна в `fullscreen` сбрасываются открытое `dock_menu` и ховер Dock, а `Super+ЛКМ`/`Super+ПКМ` не двигают и не ресайзят полноэкранное окно.
- **Проверено:** `cargo build --release --workspace` без ошибок и предупреждений; модульные тесты `feather-de` (включая новые `render::tests::top_window_on_skips_pip_and_proton_auxiliary_helper` и `shell::tests::hidden_topbar_and_dock_ignore_clicks_and_hover_even_with_toast`); сквозные сценарии `bench/game-check.py` в режимах `fullscreen` (доставка ПКМ `button 3`, СКМ `button 2` и ЛКМ с баннером `button 1` в X11-окно игры прямо по координатам значка Dock: `0` тиков CPU за 5 с, `RssAnon` пик `30524` КиБ ≈ 29,81 МиБ), `pointer` (`0` тиков/5 с, `37520` КиБ) и `x11` (`0` тиков/5 с, `34972` КиБ). Установлен пакет `.deb` в систему; проверка в живой DRM-сессии — после перезахода пользователя.

## 2026-11-21 — Выпуск 0.26.2 (Gemini/agy)

- **Мониторы на разных видеокартах (гибридная графика AMD + NVIDIA, [#3](https://github.com/Zumka1991/feather-de/issues/3)):**
  каждая вторая видеокарта теперь работает со своим EGL/GLES-рендерером и нативным swapchain
  вместо рендера основной картой в чужой VRAM. Устранены `SIGABRT` (`amdgpu: The CS has been
  rejected (-12)`) при AMD основной + NVIDIA второй и `NoSupportedRendererFormat` при обратном
  порядке; кадр передаётся через проверенное GPU DMA-BUF копирование (`GL_TEXTURE_EXTERNAL_OES` +
  native fence) с автоматическим откатом на CPU-копирование прямоугольников повреждений
  (`FEATHER_MULTIGPU_COPY=auto|dma|cpu`).
- Новых зависимостей пакета нет.

## 2026-11-21 — Мониторы на второй видеокарте: свой EGL-рендерер, GPU DMA-BUF и CPU-копирование ([#3](https://github.com/Zumka1991/feather-de/issues/3)) (Gemini/agy)

- **Устранены вылет `SIGABRT` (`amdgpu: The CS has been rejected (-12)`) и чёрный экран на гибридной графике AMD + NVIDIA** (`src/drm_backend.rs`, `src/render.rs`, `src/system_settings.rs`, `src/power.rs`, `Cargo.toml`):
  - **Почему ломалось (по диагностическим логам [#3](https://github.com/Zumka1991/feather-de/issues/3)):**
    1. В режиме AMD основная + NVIDIA вторая `open_secondary()` создавал буфер на NVIDIA и проверял только `amd_renderer.bind(&mut d)` без отправки командного потока (CS); при инициализации `HDMI-A-1` первый же `glClear` + `dri_create_fence_fd` отправлял чужой VRAM-буфер NVIDIA в `amdgpu_cs_ioctl`, ядро возвращало `-ENOMEM (-12)`, и Mesa завершала процесс через `abort()`.
    2. В обратном режиме NVIDIA основная + AMD вторая `open_secondary()` брал `dmabuf_render_formats().filter(Linear)`, но NVIDIA выставляет `Modifier::Linear` с флагом `external_only = EGL_TRUE` (только чтение через `GL_TEXTURE_EXTERNAL_OES`, не рендер), из-за чего список форматов был пуст и `eDP-2` падал с `Frame(NoSupportedRendererFormat)`.
  - **Что сделано:**
    - Каждая вторая видеокарта с EGL/GLES теперь открывает **собственный `GlesRenderer` и собственный нативный `DrmOutputManager` / `GbmAllocator`** со своими форматами и модификаторами (`SCANOUT | RENDERING`), поэтому ни один выход больше не заставляет основную карту рисовать в чужой VRAM и не требует `Modifier::Linear` для сканирования на второй карте.
    - Включены фичи Smithay `backend_gbm_has_create_with_modifiers2` и `backend_gbm_has_fd_for_plane` для корректного выделения буферов с явными модификаторами и флагами (`RENDERING` без лишнего `SCANOUT` для промежуточного буфера).
    - Реализован `SecondaryBridge` с двумя режимами передачи (`FEATHER_MULTIGPU_COPY=auto|dma|cpu`):
      1. **`DmaCopy` (без CPU-копирования):** основная карта рисует сцену (с `OutputDamageTracker`) в *свой* линейный `Dmabuf` и передаёт нативный fence (`EGL_ANDROID_native_fence_sync`); вторая карта импортирует его как текстуру (`GL_TEXTURE_2D` или `GL_TEXTURE_EXTERNAL_OES` на NVIDIA), синхронизируется на GPU (`eglWaitSync`) и блитует в свой swapchain. При открытии карты выполняется сквозная проба 64×64 (две цветные половины — проверка валидности `EGLImage`, порядка каналов и ориентации Y).
      2. **`CpuCopy` (копирование прямоугольников повреждений):** включается автоматически, если нет общих явных модификаторов, при `nvidia-drm` основной → не-NVIDIA второй (защита от `amdgpu` CS `-12`), если проба DMA-BUF не прошла, при ошибке `DmaCopy` в рантайме (мгновенный откат на том же кадре) или по `FEATHER_MULTIGPU_COPY=cpu`. Копируются только объединённые прямоугольники повреждений (≤ 4 или общий bounding box) в постоянную текстуру второй карты.
    - Смена режима дисплея (`DrmBackend::set_head_mode`), сброс при DPMS/VT (`Head::reset_bridge`), порядок уничтожения полей `DrmBackend` (`heads` до `extra`/`renderer`/`gbm`) и `wp_presentation` (состояния элементов с основного прохода) приведены в соответствие с новой схемой.
- **Проверено:** `cargo build --release` без ошибок и предупреждений; `dbus-run-session -- cargo test --release --bin feather-de` — **270 тестов прошли**, включая 8 тестов `drm_backend::tests` (выбор стратегий AMD↔NVIDIA, защита от `nvidia-drm → amdgpu`, схлопывание damage-прямоугольников, детекция чёрного/перевёрнутого/RB-перепутанного кадра и реальный двухконтекстный headless GLES/GBM-тест `headless_two_context_dma_probe_and_cpu_patch_roundtrip` на `/dev/dri/renderD128`). Проверка на физическом ноутбуке с двумя GPU остаётся за автором [#3](https://github.com/Zumka1991/feather-de/issues/3).

## 2026-11-21 — Выпуск 0.26.1 (Gemini/agy)

- **Bluetooth-наушники и аксессуары сохраняют сопряжение после перезагрузки:** добавлен штатный
  системный агент сопряжения `org.bluez.Agent1` (`/org/feather/BluetoothAgent`), а на включённом
  адаптере автоматически активируются `Pairable = true` (`Bondable`) и `Connectable = true`.
  Теперь BlueZ сохраняет постоянный ключ связи (`Bonded = true`) на диск вместо временной
  сессионной пары, а уже сопряжённые наушники подключаются после перезагрузки без «Забыть» и
  повторного сопряжения (в том числе сами при открытии кейса).
- Новых зависимостей пакета нет.

## 2026-11-21 — Bluetooth: сохранение сопряжения наушников между перезагрузками (Gemini/agy)

- **Штатный агент сопряжения `org.bluez.Agent1` и режим `Bondable`:** в фоновом потоке
  `feather-bluetooth` (`src/controls/bluetooth.rs`) экспортирован объект
  `/org/feather/BluetoothAgent` (`DisplayYesNo`) и добавлена регистрация в
  `org.bluez.AgentManager1` (`RegisterAgent` + `RequestDefaultAgent`, включая повторную
  регистрацию при перезапуске `bluetoothd`). Агент принимает вызовы только от владельца
  `org.bluez` и подтверждает запросы сопряжения/авторизации строго для выбранного пользователем
  устройства (`ConnectBluetooth`) или уже запомненных доверенных аксессуаров, отклоняя чужие
  входящие запросы.
- **`Pairable = true` и `Connectable = true` на работающем адаптере:** при старте, включении
  Bluetooth и перед вызовом `Device1.Pair()` на адаптере включаются `Connectable = true`
  (приём входящего подключения от наушников при открытии кейса) и `Pairable = true`
  (`MGMT_OP_SET_BONDABLE = 1`). Таймаут D-Bus вызовов в `feather-bluetooth` увеличен с 5 с до
  25 с, чтобы покрывать полный HCI Page Scan (5,12 с) и SSP-рукопожатие без преждевременного
  обрыва (кнопка «Отменить» по-прежнему прерывает попытку мгновенно).
- **Почему ломалось:** в BlueZ 5.85 по умолчанию `AlwaysPairable = false`; без зарегистрированного
  `Agent1` и при `Pairable = false` (`HCI_BONDABLE = 0`) сопряжение проходило во временном
  режиме `No Bonding` (`Paired: yes`, но `Bonded: no` — `Trusted = true` сохранялся на диск, а
  ключ `LinkKey` — нет). После перезагрузки ПК наушники оставались в списке «Мои устройства»,
  но теряли ключ и требовали «Забыть» и повторного сопряжения. Также учтено свойство `Bonded`
  (`BtDevice::has_bond`) в `src/system_settings.rs` и `src/control_panel.rs` и добавлен перевод
  ошибки отклонённого ключа на 6 языков (`crates/feather-ui/src/translations.tsv`).
- **Проверено:** `cargo build --release --workspace` без предупреждений, модульные тесты
  `feather-ui` (26 тестов) и `feather-de` (`bluetooth`, включая новый реентерабельный тест
  `private_bus_registers_agent_enables_bondable_and_persists_bond`, и `system_settings::tests`),
  а также сквозной прогон `bench/bluetooth-settings-check.py` (`peak_rss_anon_mb = 50,83` МиБ,
  `steady_rss_anon_mb = 40,65` МиБ, `0` тиков CPU за `5,01 с`, `bonded = true`).

## 2026-11-20 — Выпуск 0.26.0 (Gemini/agy)

- **Создание папок в диалоге выбора файла и папки:** внизу слева появилась кнопка «Новая папка»
  (также доступна по `Ctrl+Shift+N` и через ПКМ по пустому месту) с модальной шторкой в стиле
  macOS Tahoe и автоматическим переходом внутрь созданной папки — удобно при создании проектов
  в IDE и сохранении файлов.
- **Плавный «Просмотр» без фризов (ускорение в 18–23 раза):** серфинг мышкой по увеличенному
  изображению переведён на быстрый целочисленный/SSE2 сэмплер видимой области с инкрементальным
  сдвигом буфера и кэшем скруглённых углов окна (`114–129 мс` → `3–6 мс` на 2880×1800 ×2).
  Добавлены зум в точку под курсором (`Ctrl + колёсико`, двойной клик), 2D-прокрутка трекпадом
  и навигация стрелками.
- **Диагностика запуска DRM на гибридной графике:** `FEATHER_DRM_DEVICE` позволяет явно выбрать
  видеокарту (в т. ч. из `/dev/dri/by-path`), а в лог пишутся этапы инициализации перед
  обращением к драйверу.
- Новых зависимостей пакета нет.

## 2026-11-20 — Ускорение просмотрщика изображений и PDF в 20–35 раз, плавное панорамирование (Gemini/agy)

- **Устранены фризы при движении мышью по увеличенному изображению** (`preview/src/canvas.rs`,
  `preview/src/app.rs`, `preview/src/main.rs`): раньше каждый сдвиг мыши аллоцировал
  полноэкранную маску `tiny_skia::Mask::new(pw, ph)`, растеризовал полноэкранные `fill_rrect`
  / `stroke_rrect` (включая тени и рамку за пределами окна), рисовал шахматную подложку до
  21 600 вызовами `fill_rect` и прогонял общий аффинный `draw_pixmap` — на окне 2880×1800
  (×2) кадр занимал **114–129 мс** (~8 FPS).
- **Быстрый рендер видимой области и кэш углов:** скругление и обводка окна переведены на
  кэшированный уголок `O(corner_px²)` без аллокаций на кадр; фон и тень рисуются только во
  внешних полях вокруг изображения; масштабирование переведено на separable 14-bit integer
  bilinear с SSE2 (`_mm_madd_epi16`) и кэшем 2 строк, инкрементальным сдвигом буфера при
  панорамировании (`PanCache`, освобождается при выходе в «По окну») и быстрым nearest с
  `copy_within` при зуме ≥ 200 %. Координаты округляются до физического пикселя (без
  двухпиксельных рывков на HiDPI).
- **Удобство навигации:** зум в точку под курсором при `Ctrl + колёсико` и двойном клике,
  двухосевая прокрутка трекпадом (`horizontal + vertical`), панорамирование стрелками
  клавиатуры, немедленный `conn.flush()` после `commit` и отсутствие холостых перерисовок
  при простом движении/клике курсора по холсту.
- **Замеры (2880×1800, ×2, фото 2560×1440):** `paint` ускорен со **114,0–127,7 мс** до
  **5,6–6,0 мс** (зум 100 %–150 %, билинейный) и со **73,1–86,5 мс** до **3,0–4,7 мс**
  (зум 200 %–300 %). Проверено `cargo build --release --workspace` без предупреждений,
  модульными и попиксельными тестами `feather-preview` (`inc_pm == fresh_pm` бит в бит).

## 2026-11-20 — Диалог выбора файла и папки: создание новой папки (Gemini/agy)

- **Кнопка «Новая папка» и модальная шторка в стиле macOS Tahoe:** в нижней панели
  диалога (`files/src/picker.rs`, `files/src/app.rs`) слева появилась кнопка с
  векторным значком папки со знаком `+` и подписью «Новая папка» (а также подсветка
  при наведении для всех кнопок и строк панели).
- **Все привычные способы вызова:** создание папки работает по кнопке «Новая папка»,
  по сочетанию `Ctrl+Shift+N` (включая режим «Сохранить» при фокусе в поле имени)
  и через компактное контекстное меню по ПКМ на пустом месте (новая папка, скрытые
  файлы, вид и сортировка).
- **Шторка и удобный переход:** модальная шторка предлагает уникальное выделенное
  имя («Новая папка» / «New Folder»), проверяет недопустимые символы, дубликаты и
  права записи с красной подсказкой без закрытия шторки, не создаёт пустых папок при
  отмене (`Esc`), а после создания автоматически переходит внутрь новой папки —
  удобно сразу выбирать её для нового проекта или сохранять в неё файл. Добавлены
  переводы на все 6 языков (`crates/feather-ui/src/translations.tsv`).
- **Проверено:** `cargo build --release --workspace` без предупреждений,
  `cargo test --release -p feather-ui -p feather-files` (75 тестов, включая новый
  `picker_new_folder_button_shortcut_menu_validation_and_navigation`), визуальная
  проверка снимков светлой и тёмной темы при ×2.

## 2026-11-19 — Диагностика чёрного экрана при старте DRM (Codex)

- `FEATHER_DRM_DEVICE` позволяет выбрать DRM-карту текущего seat, в том числе
  по стабильному пути из `/dev/dri/by-path`. С `FEATHER_SINGLE_GPU=1` можно
  проверить каждую карту отдельно.
- Журнал показывает карту и этап инициализации перед обращением к драйверу.
  Скрипт запуска из дерева исходников записывает и возвращает код ошибки.
- Повторный запуск на ноутбуке AMD/NVIDIA из [#3](https://github.com/Zumka1991/feather-de/issues/3)
  и восстановление экрана входа требуют проверки на этой машине.

## 2026-11-18 — Выпуск 0.25.2 (Claude)

- **Диалог выбора файла в тёмной теме:** кнопка «Отмена», поле имени, строка типа
  файлов и choices больше не белые на белом — фон берётся из темы, текст читается.
- **Сортировка в диалоге:** строка «Сортировка» в нижней панели переключает имя,
  дату, размер и тип и направление (дата — сначала новые, размер — сначала крупные);
  папки остаются сверху.
- Новых зависимостей пакета нет.

## 2026-11-18 — Диалог выбора файла: сортировка и читаемая «Отмена» (Claude)

- **«Отмена» была белой на белом** в тёмной теме: фон кнопки был зашит светлым
  (`rgba(235, 235, 241, 255)`), а текст берётся из темы. Теперь фон —
  `colors::control()`, как у остальных нейтральных кнопок; так же исправлены поле
  имени, строка фильтра и choices.
- **Сортировка прямо в диалоге:** в нижней панели появилась строка
  «Сортировка: Имя ↑/↓». Щелчок переключает имя, дату, размер и тип и направление
  (дата — сначала новые, размер — сначала крупные). В самом «Файлах» по-прежнему
  работают меню «Упорядочить» и заголовки колонок.
- Проверено: `cargo test --release -p feather-files` (47 тестов) и рендер тёмной
  темы — пиксель «Отмены» тёмный, снимки `/tmp/feather-inputs/files-picker-dark-*.png`.

## 2026-11-16 — Выпуск 0.25.1 (Claude)

- **Установка по-английски.** Команда `curl … | bash`, установщик для Arch, `setup-desktop` и
  подсказки после установки пишут по-английски; при русской локали (`LANG=ru_*`) — по-русски, как раньше.
- **Описание пакетов** (`apt show feather-de`, pacman) и названия программ в меню приложений —
  английские по умолчанию, русские остаются для русской локали. Сеанс входа называется
  «Feather (direct DRM/KMS output)» (по-русски — «Пёрышко (прямой вывод DRM/KMS)»).
- **`featherctl`** — справка и сообщения по-английски (команды не изменились).
- Новых зависимостей пакета нет.

## 2026-11-16 — Английские версии документов (Claude)

- **GitHub для иностранцев:** `README.md` теперь английский, русский — `README.ru.md`, переключатель
  в обе стороны. Описание репозитория английское. Страница установки на GitHub Pages
  (`publish-apt.sh`) английская, русская — `ru.html`; обновится со следующим выпуском.
- **Новые файлы:** `CHANGELOG.en.md` (краткая английская история всех 59 выпусков; полный
  русский журнал остаётся здесь), `docs/SPEC.en.md`, `docs/ROADMAP.en.md` — полные переводы.
  В русских оригиналах вверху ссылка на английскую версию.
- Правило для выпусков (`.claude/skills/release`): запись выпуска добавляется и в `CHANGELOG.en.md`.
- Остальные `docs/*.md` (отчёты проверок, API и др.) пока только по-русски.

## 2026-11-16 — Выпуск 0.25.0 (Claude)

- **Интерфейс по умолчанию на английском**, и English стоит первым в списке языков (первый
  запуск и Системные настройки). Уже сохранённый язык не меняется.
- **Файловый менеджер, Системные настройки и оболочка переведены полнее:** «Вырезать»,
  «Открыть с помощью…», меню вида и сортировки, диалоги, статусы («Cut: 3 items», «Copying “a”
  to “b”»), размеры и десятичные точки, обои, клавиатура, уведомления, ошибки сети,
  календарь. Пункты меню с галочкой тоже переводятся.
- Остаются по-русски только консольная утилита `featherctl`, демонстрационный текст редактора
  и журнальные сообщения.

## 2026-11-16 — Английский по умолчанию и перевод остатков русского (Claude)

- **Язык по умолчанию — English, и он первый в списках** (первый запуск, Системные настройки →
  Язык и регион). `Lang::En` теперь значение 0: так «язык не задан» в общих настройках даёт
  английский. Сохранённый выбор пользователя не меняется. Регион по умолчанию остался прежним.
- **Файловый менеджер:** не переводились «Вырезать», «Открыть с помощью…», «Свойства папки»,
  «Скрытые файлы», «Значки», «Список», «Упорядочить», «Дата изменения», диалоги закрытия и
  удаления, статусы отмены. Всё добавлено в `translations.tsv`.
- **Пункты меню с галочкой** («✓ Имя») не переводились: строка искалась в таблице целиком.
  Теперь `tr` переводит текст после «✓ ».
- **Составные сообщения** («Вырезано: 3 объекта», «Не удалось распаковать: …», «Копирование
  «a» в «b»», «1,5 МБ из 3,0 МБ — осталось около 40 с») переведены шаблонами с `{}`.
  Счётчики «N объектов/окон/ядер» теперь строятся по языку (`items_count`, `windows_count`,
  `cores_count`), единицы «КБ/МБ/ГБ» и «ГГц» — через `tr_static`, десятичный разделитель —
  по языку (`decimal_comma`: точка в английском и китайском).
- **Системные настройки и оболочка:** обои, клавиатура, уведомления, звук, ошибки сети,
  календарь (месяцы и дни недели), «Полноэкранный режим», «Скорость анимаций» и др.
- **Тесты:** тесты со строками на русском теперь сами выставляют русский язык. Новые тесты
  на перевод меню, галочек и составных сообщений.
- **Не сделано:** `featherctl` (консольная утилита, справка и сообщения только по-русски),
  демонстрационный текст в текстовом редакторе, поисковые слова в Spotlight, журнальные
  сообщения (логи).
- **Проверка:** `cargo test --workspace` — зелёный трижды подряд; один раз упал
  `screencast::…recorder_worker_keeps_the_clock_on_the_hardware_path` (59 кадров вместо 60:
  тайминг записи, к языку не относится: без этих правок он падает так же, 2 запуска из 3).
  Вживую в английском интерфейсе не смотрел.

## 2026-11-15 — Выпуск 0.24.2 (Claude)

- **Белые значки в строке меню на тёмной теме.** В тёмном оформлении строка меню теперь
  всегда тёмная, а текст и значки — белые, какие бы обои ни стояли. Раньше под светлым небом
  они становились чёрными. В светлом оформлении ничего не изменилось.

## 2026-11-15 — Строка меню в тёмной теме: всегда белые значки (Claude)

- **Что:** в тёмном оформлении строка меню всегда тёмная, с белым текстом и значками —
  независимо от обоев. Под светлым небом вуаль просто плотнее (до 0.85), чтобы белый текст
  читался. В светлом оформлении всё по-прежнему: полярность выбирается по обоям.
- **Почему:** на тёмной теме под ярким небом значки были чёрными и смотрелись чужеродно
  рядом с тёмными окнами и Доком — просьба пользователя. Раньше полярность была одинаковой в
  обеих темах (так требовал тест), теперь это намеренно изменено.
- **Проверено:** `cargo build --release`, `cargo test --release --workspace`; тест
  `smart_bar_contrast_…` теперь требует для тёмной темы белый текст с контрастом ≥ 4.5 на
  всех встроенных обоях; вложенный запуск `--windowed` с `FEATHER_DEBUG_INPUT_ONLY=1` на
  «Горном озере», снимок строки меню просмотрен. Свои (не встроенные) обои на снимке не
  проверялись.

## 2026-11-15 — Выпуск 0.24.1 (Claude)

- **Док в тёмной теме стал выразительнее.** Плитки под значками Chrome, Firefox, Telegram и
  подобных теперь темнее стекла Дока и с ярким бликом по кромке, сами значки на них крупнее.
  Квадратные иконки скругляются, как все остальные. Под значками появилась мягкая тень, а
  тёмное стекло Дока чуть прозрачнее.

## 2026-11-15 — Док в тёмной теме: выразительные значки (Claude)

- **Что:** в тёмной теме нейтральная плитка под «неформатными» значками (Chrome, Firefox,
  Telegram…) стала темнее стекла Дока (градиент 60→24 вместо 78→56) и получила более яркий
  блик по кромке; сам значок на плитке крупнее (76 % вместо 72 %, в обеих темах). Квадратные
  картинки-плитки теперь обрезаются по сквирклу, а не стоят в Доке с острыми углами; в
  тёмной теме у них тоже тонкий блик. Под каждым значком Дока — мягкая контактная тень (два
  плоских слоя, без размытия; у Корзины её нет). Тёмное стекло Дока чуть прозрачнее, с более
  яркой верхней кромкой.
- **Почему:** на тёмном Доке серые плитки сливались с полкой, значки выглядели блёкло, а
  квадратные иконки выбивались из ряда — просьба пользователя сделать «как на macOS».
- **Проверено:** `cargo build --release`; тесты `icons::` (5, включая новый
  `square_icons_are_cut_to_the_squircle`); вложенный запуск `--windowed` с
  `FEATHER_DEBUG_INPUT_ONLY=1` и копией настроек, снимок Дока слева в тёмной теме просмотрен
  глазами. Светлая тема и Док снизу на снимке не проверялись.

## 2026-11-15 — Выпуск 0.24.0 (Claude)

- **Полная тишина в «Не беспокоить».** В Системных настройках → Уведомления новый
  переключатель «Срочные уведомления». Выключите его — и при «Не беспокоить» не всплывёт ни
  один баннер, даже срочный: всё тихо соберётся в центре уведомлений. По умолчанию он
  включён, поведение прежнее.

## 2026-11-15 — «Не беспокоить» может глушить и срочные уведомления (Claude)

- **Что:** в Системных настройках → Уведомления новый переключатель «Срочные уведомления —
  пробиваются через „Не беспокоить“» (по умолчанию включён, как раньше). Выключенный: при
  «Не беспокоить» даже уведомления с `urgency=2` не показывают баннер, а тихо ложатся в
  центр уведомлений. Подпись «Не беспокоить» меняется на «…без баннеров». Хранится в
  `settings.conf` как `dnd_urgent`.
- **Почему:** пользователь включил «Не беспокоить», а баннеры всё равно появлялись — часть
  программ помечает срочным всё подряд. Отдельный режим в Пункте управления не заводили,
  чтобы не перегружать интерфейс: месяц в панели и плитка остаются одни.
- **Проверено:** `cargo build --release`; `cargo test --release -p feather-de` — 262 теста,
  в том числе расширенные проверки баннеров при «Не беспокоить» и сохранения настройки.

## 2026-11-15 — Выпуск 0.23.1 (Claude)

- **Arch Linux: одна команда ставит всё.** `curl -fsSL https://zumka1991.github.io/feather-de/install.sh | bash`
  теперь работает и на Arch и производных (раньше останавливалась на «Нужен apt»). Вместе с
  Пёрышком ставятся набор программ (Firefox, LibreOffice, видео, музыка, печать, кодеки,
  Flatpak для «Магазина»), локали интерфейса, а на системе без экрана входа — экран входа
  Пёрышка. Только Пёрышко: `… | bash -s -- --minimal`. У кого уже стоит — запустите команду
  ещё раз, она доставит недостающее.
- **Konsole и Dolphin рядом с Пёрышком.** На системе с KDE они больше не сливаются с
  «Терминалом» и «Файлами» Пёрышка: видны в Launchpad отдельными программами, их окна не
  приписываются нашим.

## 2026-11-15 — Установка на Arch одной общей командой, Konsole и Dolphin рядом с Пёрышком (Claude)

- **Что:** `curl -fsSL https://zumka1991.github.io/feather-de/install.sh | bash` теперь работает
  и на Arch: `packaging/get.sh` на системе с pacman без apt запускает `arch/install.sh`
  (`packaging/get-arch.sh`) с теми же параметрами. Установщик для Arch ставит всё сразу, как
  на Ubuntu: набор программ (`DESKTOP_SET`: Firefox, LibreOffice, видео, музыка, печать, кодеки,
  Flatpak для «Магазина», GVFS, шрифты), локали интерфейса, включает службы Bluetooth, CUPS
  и Avahi, а на системе без экрана входа — greetd с экраном входа Пёрышка. Параметры
  `--minimal`, `--tuigreet`, `--greetd`, `--no-greetd`. В реестре приложений «Терминал» и
  «Файлы» больше не числят псевдонимами `org.kde.konsole` и `org.kde.dolphin`, когда рядом
  стоят свои программы.
- **Почему:** у пользователя Пёрышка на CachyOS с KDE установка «вышла кривой». Общая команда
  с сайта на Arch останавливалась на «Нужен apt», а `arch/install.sh` ставил только пакет без
  программ и экрана входа. На системе с KDE Konsole и Dolphin сливались с «Терминалом» и
  «Файлами» Пёрышка: пропадали из Launchpad, их окна приписывались нашим программам.
- **Проверка:** ВМ QEMU/KVM с Arch, поставленным с официального ISO 2026.11.01 (`pacstrap`,
  без рабочего стола). Общая команда с локальными `get.sh`/`get-arch.sh`
  (`FEATHER_ARCH_INSTALLER`): код 0, 165 → 646 пакетов, после перезагрузки greetd поднял
  экран входа Пёрышка (`feather-de --drm --standalone --login`, сеанс greeter на tty7). С
  установленными `konsole` и `dolphin`: на 0.23.0 в `featherctl app list` их нет (33 записи),
  с исправленной сборкой — отдельные записи (35). Новый тест
  `own_terminal_does_not_swallow_konsole_on_kde`. На CachyOS и с настоящим SDDM не проверено.
- **Замечено, не исправлено:** сразу после выпуска установка на Arch минут десять падает с
  «failed retrieving file … .sig»: база репозитория ещё отдаётся из кэша Pages со старой
  версией, а её файл уже удалён (в `arch/` хранится только текущий пакет).

## 2026-11-15 — Выпуск 0.23.0 (Claude)

- **Мониторы на второй видеокарте.** Монитор, подключённый к другой видеокарте (гибридный
  ноутбук с HDMI на дискретной карте, док-станция), теперь определяется и работает как
  обычный экран. На железе с двумя картами пока не проверено; если что-то пошло не так,
  `FEATHER_SINGLE_GPU=1` возвращает прежнее поведение.
- **Раскладка «Русская — машинопись»** в «Системные настройки → Клавиатура → Добавить
  источник ввода».

## 2026-11-15 — Мониторы на второй видеокарте (Claude)

- **Что:** DRM-бэкенд открывает все видеокарты seat, а не только основную; разъёмы второй
  карты становятся обычными выходами. Кадр собирает основной рендерер в линейный буфер,
  общий для двух карт (два способа, выбор пробным буфером). Горячее подключение карты,
  VT, vblank и ночная гамма учитывают устройство выхода. `FEATHER_SINGLE_GPU=1` — как раньше.
- **Почему:** у пользователя Пёрышка не определялся второй монитор; вероятная причина —
  он подключён к другой видеокарте. Подробности — [docs/MONITORS.md](docs/MONITORS.md).
- **Проверка:** `cargo build --release` без предупреждений; `dbus-run-session -- cargo test
  --release -p feather-de` — 261 прошёл. **На железе не проверено** (здесь одна видеокарта),
  DRM-сессия не запускалась.

## 2026-11-15 — Раскладка «Русская — машинопись» (Claude)

- **Что:** в «Системные настройки → Клавиатура → Добавить источник ввода» появилась
  «Русская — машинопись» (XKB `ru`, вариант `typewriter`). Идентификатор источника
  `ru(typewriter)` разбирается в пару раскладка/вариант и при запуске, и при смене настроек.
- **Почему:** просьба пользователя; раньше источники были только без вариантов.
- **Проверка:** `cargo build --release`; тесты `settings::` (21 прошёл), новый
  `typewriter_is_a_variant_of_the_russian_layout` — разбор, компиляция keymap, чтение из файла
  настроек. В живой сессии с клавиатуры не проверялось.

## 2026-11-14 — Выпуск 0.22.0 (Claude)

- **Значки трея в одном стиле.** Значки программ в строке меню приводятся к монохромному
  виду под цвет текста панели, как в macOS; цветные метки (красная точка непрочитанного)
  сохраняются. Оригинальные цвета можно вернуть в Системных настройках.
- **Строка меню не светлеет** над развёрнутым на весь экран светлым окном.
- **Значки игр Steam в Доке** вместо общего значка.

## 2026-11-14 — Единообразные значки трея в строке меню

- **Что.** Значки StatusNotifierItem в строке меню приводятся к монохромному «шаблонному»
  виду, как template images в macOS (`src/tray_icon.rs`): цвет текста панели в светлой и
  тёмной теме, единый размер (плотные фигуры чуть меньше контурных), оптический центр (рамка
  с поправкой на центр масс), край рамки на целом пикселе, HiDPI — плитка в физических
  пикселях, значки темы растрируются вдвое крупнее. Форма берётся из альфы; если значок
  нарисован на непрозрачной подложке (круг, скруглённый квадрат), подложка вырезается: по
  яркости (порог Оцу, обод целиком по одну сторону — работает и на градиенте Steam), по
  однородному цвету либо по выбитым прорезям на простой подложке. Маленькие насыщенные метки
  у края (красная точка непрочитанного) остаются цветными с зазором в пиксель. Преобразование
  выполняется только при промахе `tray_tile_cache` (смена значков, масштаба, обоев или темы;
  ключ дополнен цветом чернил) — в простое работы нет. В Оформлении — выключатель «Цветные
  значки в строке меню» (`tray_colored_icons`, по умолчанию выключен) для оригиналов с
  прежней подложкой-«чипом».
- **Значки по имени.** Значок, заданный `IconName` (Steam отдаёт `steam_tray_mono` из своего
  `IconThemePath`), больше не кладётся на белый сквиркл приложения (`IconKey::tray`): из-за
  него Steam выглядел белым квадратом с невидимым серым кругом. Сначала ищутся панельные
  варианты — `-symbolic`, `-tray`, `-panel`, `_tray_mono` (`icons::tray_icon_candidates`) — в
  папках тем `apps`/`status`/`panel` любого размера, symbolic и scalable первыми, и рядом с
  файлом из `IconThemePath`.
- **Слабый контраст.** Разница яркости растягивается от ближайшего к рисунку края подложки,
  цветовые пороги — от 97-го перцентиля расстояний; подложка во весь значок узнаётся по
  краю картинки. Почти прозрачный выбитый рисунок на круглой подложке ищется во вписанном
  эллипсе, поэтому рычаг логотипа Steam, выходящий на край диска, не теряется.
- **Чёткость (после живого запуска).** Telegram был кляксой: из пиксмапов 16, 16 и 64 px
  выбирался «ближайший к 40» — первый 16×16 — и растягивался. Теперь берётся самый крупный
  от 64 px, а большие (щит MouseVPN 512×512) уменьшаются усреднением по площади
  (`tray_icon::downscale_area`/`fit_within`, до 96 px) вместо билинейки в 13 раз, дававшей
  лесенку и «грязь». Разбор идёт в высоком разрешении, плитка получается суперсэмплингом
  (рисование в k раз крупнее и усреднение блоков k×k) — гладкий край без размытия. Значки
  темы для трея растрируются в 72 pt; `-symbolic` `IconName` (у Telegram —
  `snap.telegram-desktop.-attention-symbolic`, векторный, с красной точкой) в шаблонном
  режиме предпочитается пиксмапу. Круглая подложка узнаётся по пустым углам рамки, а не по
  заполнению: выбитый логотип Steam, выходящий за диск, иначе ломал рычаг. Зазор вокруг
  метки масштабируется с разрешением.
- **Почему.** Цветной щит на квадрате, синий круг Steam, самолётик Telegram и чёрная звёздочка
  Claude рядом выглядели вразнобой и портили вид всей системы.
- **Проверка.** Юнит-тесты `tray_icon::tests` на синтетических значках: альфа-силуэт
  перекрашивается, подложка-квадрат вырезается, градиентная подложка вырезается по яркости,
  прорезь в подложке считается рисунком без кольца по краю, красный бейдж остаётся цветным,
  крупная цветная фигура бейджем не считается, сдвинутый рисунок даёт пиксель-в-пиксель ту
  же плитку и тот же размер, ×2 вдвое крупнее; бледно-серый круг на белом квадрате с
  градиентом, выбитый логотип у края диска, порядок панельных вариантов имени;
  `tray_colored_icons_round_trips`. Настоящие значки из живого трея (дамп `IconPixmap` по
  D-Bus: Telegram 64 и 16 px, Claude 64 px, MouseVPN, уменьшенный до 128 px; файл Steam
  `steam_tray_mono.png`) лежат в `src/testdata/tray` и проверяются на 18 и 36 px: форма
  (силуэт или подложка), красная точка Telegram, только цвет чернил, доля «мутных» пикселей
  и доля рисунка; выбор пиксмапа 64 из 16/16/64 и усреднение 512 → 96 — в тесте `tray`.
  Плитки всех значков просмотрены глазами на тёмно-синей и светлой панели. Вручную
  просмотрены плитки настоящих значков (AmneziaVPN, Steam, Claude) на тёмной и светлой панели.
  `cargo build --release --workspace` и `cargo test --release --workspace` без предупреждений.

## 2026-11-14 — Строка меню не засвечивается над развёрнутым окном

- **Что.** Размытие Живого стекла под строкой меню берёт пиксели только из полосы самой
  панели: в проходах Dual-Kawase пиксели внутри полосы (`band`) не читают тексели ниже неё на
  всех уровнях пирамиды, а шейдер стекла панели ограничен `uv_max_y`
  (`glass::topbar_band_uv`, `glass::band_sample_limit`). Над обоями панель выглядит как прежде;
  окно, которое заходит под панель, по-прежнему просвечивает.
- **Почему.** Геометрия развёрнутого окна верна (оно начинается ровно под панелью, y = 24),
  но радиус размытия (¼ → 1/16 разрешения, десятки пикселей) больше высоты панели в 24 pt, и
  светлое содержимое браузера или Claude Desktop прямо под ней затягивалось в стекло — панель
  светлела.
- **Проверка.** Тесты `menu_bar_blur_never_reads_a_maximized_window_under_it` (на пяти
  разрешениях и масштабах ни один уровень пирамиды не читает ниже панели),
  `band_limit_stays_on_texel_centres_inside_the_band`, `no_band_on_heads_without_the_menu_bar`;
  в GPU-сценарий `FEATHER_DEBUG_GLASS=run` добавлено сравнение пикселей панели без окна и над
  белым развёрнутым окном (допуск 6). Без исправления сценарий падает: `[181,215,247]` →
  `[199,225,249]`, с исправлением проходит. Сценарий запускался с чистым `XDG_CONFIG_HOME`:
  с `dock_edge=left` из настроек пользователя его давняя проверка Дока ищет зелёное окно не там.

## 2026-11-14 — Значки игр Steam в Доке

- **Что.** Окно без своего `.desktop` с app_id `steam_app_<N>` берёт значок
  `steam_icon_<N>` (`apps::window_icon_name`), а поиск значков смотрит и в
  `~/.var/app/com.valvesoftware.Steam/.local/share/icons` — туда Flatpak-Steam кладёт значки игр.
- **Почему.** Proton/XWayland-окна игр называются `steam_app_8500`, а Steam ставит значок как
  `steam_icon_8500`, да ещё в домашнюю папку песочницы: Док показывал заглушку.
- **Проверка.** Тесты `steam_game_windows_use_steam_icon_names` и
  `flatpak_and_snap_export_icon_bases_are_included`; на машине пользователя значки EVE
  (8500) лежат в `…/com.valvesoftware.Steam/.local/share/icons/hicolor/*/apps/`.

## 2026-11-14 — Выпуск 0.21.0 (Claude)

- **Скорость анимаций.** В Системных настройках → Оформление новый ползунок «Скорость
  анимаций» от 0,5× до 2×: все анимации Пёрышка ускоряются или замедляются вместе.
- **Замок на Astra Linux.** Экран блокировки снова принимает верный пароль: стек PAM
  `feather-lock` больше не включает несуществующий `system-auth` (PR #2).

## 2026-11-14 — Ползунок «Скорость анимаций»

- **Что.** В «Оформлении» под выключателем «Анимации интерфейса» появился ползунок
  «Скорость анимаций» (Медленно — Быстро, от 0,5× до 2×, середина — «Обычная»). Шкала
  логарифмическая, шаг — одно деление. Множитель глобальный (`animation::speed()`), он
  умножает `dt` всех пружин в `Animations::advance` и у полки (`drop_shelf`), поэтому пропорции
  между анимациями сохраняются. Сохраняется как `animation_speed=` в настройках, при
  выключенных анимациях ползунок скрыт.
- **Почему.** Отдельные ползунки для каждой анимации сочли лишними: их много, и порознь легко
  нарушить согласованность (Mission Control медленнее окон внутри него).
- **Проверено.** `cargo build --release` без предупреждений, `cargo test --release` — всё
  зелёное; новые тесты: шкала ползунка, вдвое более быстрое успокоение пружины при 2×,
  сохранение/ограничение `animation_speed`, подпись «1,5×». Вживую в сеансе не смотрелось.

## 2026-11-14 — Замок принимает пароль на Astra (PR #2, @th3sl0wsn4il)

- **Что.** `/etc/pam.d/feather-lock` подключает только один общий стек: `common-auth` /
  `common-account` (Debian/Ubuntu/Astra), а перед ними `pam_parsec_mac.so` с
  `module_unknown=ignore` — обязателен на Astra и пропускается, где модуля нет. `install.sh`
  на Arch (нет `common-auth`, есть `system-auth`) заменяет строки на `auth include system-auth`
  и `account include system-auth` — без `@include`, это синтаксис патчей Debian. Тот же стек
  пишут `build-deb.sh` и `install-ubuntu.sh`.
- **Почему.** `include` отсутствующего файла (`system-auth` на Astra) роняет весь стек: верный
  пароль получает отказ, и сеанс после блокировки не открывается.
- **Проверено.** Тестовые стеки через `pam_start_confdir` на libpam 1.7.0: include
  несуществующего файла → «Permission denied»; строка Parsec без модуля → Success для auth и
  account. Подмена `install.sh` проверена на поддельном `pam.d` только с `system-auth`.
  `bash -n` для трёх скриптов. На Astra и Arch вживую не проверялось.

## 2026-11-14 — Выпуск 0.20.8

- **Прокрутка колёсиком и тачпадом в модальных списках «Системных настроек»** (`src/system_settings.rs`):
  - В `Panel` добавлено независимое смещение `picker_scroll` и методы `picker_total` / `picker_offset` для всех трёх листов выбора с поиском: часового пояса («Дата и время»), добавления приложения в автозапуск («Программы по умолчанию») и выдачи разрешений («Конфиденциальность»).
  - `scroll_by` прокручивает открытый лист выбора вместо фоновой страницы, блокирует фоновый скролл под модальными окнами, сбрасывает `picker_scroll` при вводе поискового запроса и рисует пропорциональный ползунок справа при `total > 8`.
- **Выбор любого приложения и своя команда в «Открыть с помощью…» в «Файлах»** (`files/src/openwith.rs`, `files/src/app.rs`):
  - В подменю «Открыть с помощью» добавлен пункт «Другое приложение…» (а при отсутствии MIME-обработчиков диалог открывается сразу).
  - Реализовано стеклянное модальное окно (`OpenWithDialog` / `paint_open_with`) с текстовым полем (фильтрация полного списка установленных `.desktop`-приложений `Db::all_apps` или ввод произвольной команды / пути к исполняемому файлу с поддержкой аргументов и `%f` / `%u` в `launch_custom`), прокруткой списка колёсиком мыши и буфером обмена (`Ctrl + C/X/V`).
- **Умный алгоритм контраста верхней панели и её меню для любых обоев** (`src/shell.rs`, `src/theme.rs`):
  - Добавлены перцептивный профиль яркости полосы обоев `BarProfile` (`mean`, 10-й и 90-й перцентили `low` / `high`), `analyze_bar` (64 колонки в линейном пространстве WCAG с удвоенным весом левой зоны меню и правой зоны значков/часов) и подбор полярности и плотности вуали `BarColors::from_profile` двоичным поиском по целевым порогам контраста WCAG.
  - В `MacShell::install_asset` замер яркости переведён с предзатемнённого буфера `glass` (`×0.8` в тёмной теме, из-за чего на «Горном озере» выбирался белый текст по светло-голубому небу) на реальное превью экрана `preview.thumb`.
  - Для выпадающих и контекстных меню (`menu_panels`, `dock_menu`) добавлена карточка `draw_menu_panel_for` с внешней многокольцевой тенью (не замутняющей полупрозрачное стекло внутри), локальной оценкой яркости подложки `sample_glass_luma` (16 точек без аллокаций) с автоусилением матовой тонировки поверх контрастного фона и повышенной читаемостью разделителей и подсказок клавиш.
- **Почему.** Запрос пользователя: исправить отсутствие прокрутки мышью в списках часовых поясов и автозапуска, разрешить указывать свои приложения в «Открыть с помощью…» и обеспечить высокий контраст верхней панели и её меню на любых обоях (включая «Горное озеро»).
- **Проверено.** `cargo build --release --workspace` без ошибок и предупреждений; `cargo test --release --bin feather-de` (235 passed, включая новые тесты `picker_scrolls_independently_from_page_and_resets_on_search`, `smart_bar_contrast_guarantees_wcag_readability_on_all_wallpapers` и `menubar_contact_sheet` по всем 8 фото-обоям и 4 градиентам в светлой и тёмной темах), `cargo test --release -p feather-files` (47 passed, включая `all_apps_sorts_visible_and_launch_custom_rejects_empty` и `open_with_lists_programs_for_the_file_in_place_of_the_menu`).

## 2026-11-14 — Выпуск 0.20.7

- **Запоминание позиции «Полки» (`DropShelf`)** (`src/settings.rs`, `src/drop_shelf.rs`, `src/main.rs`):
  - В `Settings` добавлено поле `drop_shelf_pos` (`drop_shelf_pos=x,y` в `settings.conf`) с проверкой конечности координат при загрузке и сохранении.
  - При перетаскивании заголовка Полки (`MovePanel` в `drop_shelf_release`) и при открытии встряхиванием (`drop_shelf_motion`) позиция асинхронно сохраняется на диск через `save_settings()` и восстанавливается при следующем запуске композитора (`state.drop_shelf.set_pos(...)`).
- **Переход на шторку-Подложку при переносе окна по `Super + Shift + S`** (`src/scratch.rs`):
  - В `scratch_move_focused()` при переносе активного окна с обычного рабочего стола на Подложку вместо показа баннера-подсказки сразу вызывается `set_scratch_open(true)` — шторка выдвигается автоматически вместе с перенесённым окном.
- **Живая смена темы в открытых окнах «Терминала»** (`terminal/src/main.rs`):
  - «Терминал» переведён на `feather_ui::appearance::init()` и `feather_ui::appearance::watch(...)` (как «Файлы», «Заметки» и остальные встроенные программы): при смене светлой/тёмной темы рабочего стола в уже открытых терминалах сразу обновляются палитра, цвета `report_colors` вкладок, хромированный заголовок и панель вкладок.
- **Нейтральное приглашение bash в новой Ubuntu** (`packaging/setup-desktop.sh`):
  - При первичной настройке системы (`setup-desktop.sh --user …`) в `~/.bashrc` пользователя добавляется условие для `TERM_PROGRAM="Feather Terminal"`, убирающее стандартное зелёное `PS1` из Ubuntu `/etc/skel/.bashrc`.
- **Отмена операций (`Ctrl + Z`) в «Файлах»** (`crates/feather-ui/src/fileops.rs`, `files/src/app.rs`, `files/src/jobs.rs`, `files/src/main.rs`):
  - Добавлен стек отмены (до 50 операций) по `Ctrl + Z`: отмена создания папки (удаление пустой или перенос непустой в Корзину; немедленное переименование новой папки объединяется с её созданием), переименования, удаления в Корзину (`trash_recorded` → `Effect::Restore`), копирования (безопасный перенос копий в Корзину) и перемещения (`paste_with_recorded` → `Effect::UndoMove` обратно в исходные пути без перезаписи существующих файлов).
- **Полноэкранный режим по `Cmd + F` (`Super + F`) для любого приложения** (`src/shortcuts.rs`, `src/input.rs`, `src/window.rs`, `src/handlers.rs`, `src/shortcuts_guide.rs`):
  - `Super + F` теперь переключает настоящий полноэкранный режим (`set_window_fullscreen`), скрывая Dock и верхнюю панель и возвращая окно обратно при повторном нажатии `Super + F`; снято ограничение `is_builtin()`, чтобы встроенные окна тоже могли переходить в полный экран.
- **Меню верхней панели в тон её расцветки по обоям** (`src/theme.rs`, `src/shell.rs`):
  - Добавлены `palette_for` и `draw_glass_panel_for`: выпадающие меню верхней панели (`menu_panels`) теперь используют ту же светлую/тёмную расцветку (`bar_colors().dark`), что и сама верхняя панель поверх текущих обоев.
- **Интеграция PR #1 (`th3sl0wsn4il`): Steam `DISPLAY`, `linux-drm-syncobj` и чёрные окна Zen/Firefox** (`src/xwayland.rs`, `src/handlers.rs`, `src/main.rs`, `src/render.rs`, `src/rounded.rs`, `packaging/install.sh`, `session/feather-de-drm.desktop`, `docs/XWAYLAND.md`):
  - Поиск `xwayland-satellite` в `~/.local/bin`, `~/.cargo/bin`, `/usr/local/bin`, `/usr/bin` и расширение `PATH` в `packaging/install.sh`; очищен `session/feather-de-drm.desktop` (`Exec=feather-session`).
  - Фильтрация `dmabuf_render_formats()` без `DRM_FORMAT_MOD_INVALID`; освобождение уже сигналенных точек `DrmSyncPoint` в `AcquireBlocker` с резервным one-shot таймером; `replace_alpha` в `rounded.rs` только для непрозрачных буферов (`has_alpha=false`), включая нескруглённые окна.
- **Проверено.** `cargo build --release --workspace` и `cargo build --release --bin feather-de` / `-p feather-files` без ошибок и предупреждений; `cargo test --release --bin feather-de -- settings::tests scratch::tests drop_shelf::tests` (25 passed), `cargo test --release -p feather-terminal` (26 passed), `cargo test --release -p feather-files` (46 passed, 1 ignored `app::tests::preview`, включая `ctrl_z_undoes_new_folder_rename_trash_and_paste`), `cargo test --release -p feather-ui` (24 + 1 passed) и `bash -n packaging/setup-desktop.sh`. Живой интерактивный запуск и DRM-сессия не проверялись.

## 2026-11-13 — Выпуск 0.20.6 (Claude)

- **Пункт управления стал аккуратнее:** карточки с подсвеченной кромкой, круглые плашки переключателей,
  ползунки с ручкой, обложка на карточке «Сейчас исполняется»; названия «Не беспокоить» и «Тёмный режим»
  больше не обрезаются. На страницах Wi‑Fi, Bluetooth и «Звук» — кнопка «назад», уровень сигнала дугами,
  значки типа Bluetooth-устройства с батарейкой, галочка у активного пункта.
- **Верхняя панель:** новые значки динамика и «Не беспокоить», значки не сдвигаются при смене минуты,
  убран лишний зазор перед часами, Wi‑Fi не подсвечивается вместе со значком Пункта управления.
- Новых зависимостей пакета нет. Подробности — в записи ниже.

## 2026-11-13 — Верхняя панель и Пункт управления: отделка (Claude)

- **Что.** Пункт управления (`src/control_panel.rs`, `src/shell.rs`): панель 360 pt со скруглением 26, карточки
  со скруглением 16 и подсвеченной сверху кромкой (`control_panel::card` — общая для живой отрисовки и
  подготовленной подложки); круглые плашки переключателей с градиентом акцента; названия «Не беспокоить» и
  «Тёмный режим» больше не обрезаются; ползунки с белой ручкой; обложка на карточке «Сейчас исполняется»;
  значки «Масштаб»/«Обои» на плашках. Страницы Wi‑Fi/Bluetooth/Звук: круглая кнопка «назад», переключатель
  с тенью ручки, строки с плашками, уровень сигнала дугами и замок вместо процентов, значки типа
  Bluetooth-устройства (наушники, мышь, клавиатура, телефон) и батарейка, галочка у активного, разделители.
  Все значки CC перерисованы единым штрихом со скруглёнными концами (динамик, полумесяц, Bluetooth, солнце,
  контраст, клавиатура). Области нажатия страниц не менялись; ползунки главной страницы берут прямоугольник
  из `cc_slider_rect`, общий для отрисовки и клика.
- **Верхняя панель** (`ensure_topbar_rendered`): новый динамик и полумесяц по размеру панели; значок Wi‑Fi
  больше не подсвечивается вместе со значком Пункта управления; место под часы считается по самым широким
  цифрам (значки не сдвигаются при смене минуты) вместо жёстких 146 pt — лишний зазор перед часами убран;
  тонировка панели плавно редеет книзу; подсветка наведения со скруглением 7.
- **Почему.** Просьба пользователя: причесать верхнюю панель и сделать Пункт управления «премиальнее».
- **Проверено.** `dbus-run-session -- cargo test --release --bin feather-de` — 231 passed, 15 ignored;
  `cargo build --release --workspace` без предупреждений. Снимки — внеэкранная отрисовка настоящим
  кодом оболочки поверх встроенных обоев (новый тест `control_center_showcase`,
  `FEATHER_CC_SHOWCASE=/каталог`), 1440×900 @2x, светлая и тёмная темы: `docs/images/cc-polish/`.
  Перерисовка главной страницы с подготовленной подложкой 2,2–2,8 мс (бюджет 4 мс), там же. **Не проверено:**
  вложенный запуск и DRM-сессия, живое стекло GPU, масштабы 1x/1,25x глазами (тест совпадения подложки на
  них проходит), страницы Wi‑Fi/Bluetooth без подложки дают 2,5–4 мс на первом кадре — до правки не замерялось.

## 2026-11-13 — Выпуск 0.20.5

- **Авторизация отправителей на приватных и управляющих интерфейсах D-Bus** (`src/dbus_auth.rs`, `src/api/server.rs`, `src/api/mod.rs`, `src/api/automation.rs`, `src/file_portal.rs`, `crates/feather-api/src/lib.rs`, `docs/API.md`):
  - **`org.feather.ScreenCast1`** (`/org/feather/ScreenCast1`): добавлена строгая проверка `verify_portal_backend_for_screencast` на `Start` и `Stop` — вызовы разрешены только текущему владельцу `org.freedesktop.impl.portal.desktop.feather`, чей исполняемый файл `/proc/<pid>/exe` совпадает с запущенным `feather-de` и запущен с флагом `--file-portal`, а остановка потока `Stop` дополнительно проверяет совпадение уникального имени отправителя, создавшего поток.
  - **`org.freedesktop.impl.portal.desktop.feather`** (`Chooser`, `AccessPortal`, `ScreenshotPortal`, `ScreenCastPortal`, `PortalSession::close` в `src/file_portal.rs`): добавлена проверка `verify_xdg_portal_frontend` на все методы `org.freedesktop.impl.portal.*` — прямые вызовы в обход брокера `xdg-desktop-portal` (`org.freedesktop.portal.Desktop`, исполняемый файл `xdg-desktop-portal`) и закрытие чужих сессий отклоняются с `org.freedesktop.DBus.Error.AccessDenied`.
  - **`org.feather.Shell1`** (`/org/feather/Shell1`): добавлена проверка `verify_shell_caller` с ограниченным кэшем соединений — отклоняются все вызовы из изолированных песочниц (Flatpak, `xdg-dbus-proxy`, Bubblewrap, Snap) и процессов чужого UID (`org.feather.Shell1.Error.AccessDenied`), а методы `Screenshot` и `ObserveWindow` дополнительно учитывают глобальный запрет `ScreenCapturePolicy::Deny` в настройках конфиденциальности.
- **Почему.** По находке аудита внешних D-Bus интерфейсов: без проверки отправителя на приватных интерфейсах любой процесс на сессионной шине мог вызвать `org.feather.ScreenCast1.Start` напрямую мимо портала и политики `Deny`, либо подделать `app_id` прямым вызовом `org.freedesktop.impl.portal.*`. Все проверки выполняются на фоновых потоках D-Bus без касания главного цикла событий (`0 %` ЦП в простое).
- **Проверено.** Модульные тесты `dbus_auth::tests`, сквозной тест шины `api::tests::server_routes_every_method_on_a_real_bus` (включая отказ стороннему клиенту в `ScreenCast1.Start` / `Stop`), изолированная проверка с `feather-de --windowed` и `feather-de --file-portal` на приватной шине `dbus-run-session`, `cargo build --release --workspace` без предупреждений.

## 2026-11-13 — Выпуск 0.20.4

- **Значки приложений Flatpak и Snap в оболочке Пёрышка** (`src/icons.rs`):
  - В `IconLoader::search_dirs` добавлен полный поиск значков по каталогам экспорта Flatpak (`~/.local/share/flatpak/exports/share/icons`, `/var/lib/flatpak/exports/share/icons`), Snap (`/var/lib/snapd/desktop/icons`), всем базам из `$XDG_DATA_HOME` / `$XDG_DATA_DIRS`, `~/.local/share/pixmaps`, а также резервный поиск по кэшированным значкам `128×128` / `64×64` каталога Flathub AppStream.
  - В `IconLoader::find` добавлено снятие суффиксов `.svg` / `.png`, если они указаны прямо в поле `Icon=` `.desktop`-файла. Исправляет отображение значков у установленных из Flathub приложений (например, `Zen Browser` — `app.zen_browser.zen.svg`) в Launchpad, Dock, Spotlight, трее и на рабочем столе.
- **Проверено.** `cargo test --release --bin feather-de` (229 модульных тестов, включая `flatpak_and_snap_export_icon_bases_are_included` и `flatpak_exported_svg_and_suffixed_icon_names_resolve`), `cargo build --release --workspace` без предупреждений.

## 2026-11-12 — Выпуск 0.20.3

- **Поддержка каталога Flathub (Flatpak) во встроенном «Магазине программ»** (`store/src/flatpak.rs`, `store/src/catalog.rs`, `store/src/app.rs`, `store/src/packagekit.rs`, `src/app_watch.rs`):
  - **Подключение Flathub в один щелчок** прямо на главной странице и в поиске Магазина: если пакет `flatpak` ещё не установлен в системе, Магазин сам устанавливает его через `PackageKit`, добавляет пользовательский репозиторий `flathub` (`--user`), загружает каталог AppStream и мгновенно обновляет витрину без перезапуска окна.
  - **Потоковый разбор AppStream XML без тяжёлых C-библиотек** (`libflatpak` не линкуется): чтение `appstream.xml.gz` по одному компоненту в буфер `~32 КБ` с поддержкой локализованных описаний (`<description xml:lang="…">` и поабзацных `<p xml:lang="…">` / `<li xml:lang="…">` с откатом на английский) и чётких значков `128×128`.
  - **Объединение дубликатов и выбор источника**: программы, доступные одновременно как системный пакет и во Flathub, сливаются в одну карточку с переключателем **`[ Системный пакет | Flathub ]`** на странице приложения; установка/обновление/удаление `--user` пакетов Flathub работает без запроса пароля администратора, раздел «Обновления» объединяет системные обновления и обновления Flatpak, а установленные приложения сразу появляются в Launchpad и Spotlight через `inotify`.
- **Встроенное интерактивное окно-памятка «Горячие клавиши Пёрышка»** (`src/shortcuts_guide.rs`, `BuiltinWindowKind::ShortcutsGuide`):
  - Открывается и закрывается мгновенно по **`Super + Shift + /`** (`Super + ?`) или **`Super + F1`**, из меню **`🪶 Пёрышко → Горячие клавиши…`**, **`Справка → Горячие клавиши Пёрышка`**, кнопки **«Все клавиши…»** на 4-м шаге Мастера приветствия, а также из **Launchpad** и **Spotlight** (собственный процедурный значок `IconKind::Shortcuts`).
  - Включает 6 вкладок-категорий (`Все`, `Оболочка и шторки`, `Столы и тайлинг`, `Окна и PiP`, `Захват и система`, `Программы` — переключение кликом или `Tab` / `Shift + Tab`), мгновенный поиск прямо с клавиатуры с автоисправлением раскладки `QWERTY ↔ ЙЦУКЕН`, объёмные 3D-бейджи клавиш, живое отображение пользовательских переназначений из настроек и кнопку **«Настроить…»** для перехода прямо к таблице сочетаний в «Системных настройках → Клавиатура».
  - Полная локализация на 6 языков (`crates/feather-ui/src/translations.tsv`), экспорт системных значков приложений (`docs/images/icons/*.png`) и снимки `15-shortcuts-guide.png` в `docs/USER_GUIDE.md` и `docs/USER_GUIDE.en.md`. Бюджет простоя не затронут (`0 %` ЦП: статические таблицы без фоновых задач, растеризация строго по `dirty`).
- **Проверено.** `cargo test --release -p feather-ui -p feather-store`, `cargo build --release --workspace` (0 ошибок, 0 предупреждений), `cargo test --release --bin feather-de` (227 модульных тестов), визуальная проверка снимков интерфейса Магазина и памятки клавиш.

## 2026-11-12 — Форум на GitHub Discussions и форма сообщения об ошибке (Claude)

- **Что.** В репозитории включены GitHub Discussions (категории «Объявления», «Вопросы и ответы», «Идеи»,
  «Покажи и расскажи», «Общение») — это форум пользователей. Добавлена форма сообщения об ошибке
  `.github/ISSUE_TEMPLATE/bug.yml` (версия, способ установки, дистрибутив, видеокарта и драйвер, мониторы и
  масштаб, режим запуска, лог) и `config.yml` со ссылками на вопросы, идеи и руководство.
- **Почему.** Пользователям нужно место для общения и вопросов, а отчёты об ошибках должны сразу содержать
  сведения, без которых ошибку не повторить.
- **Проверено.** Оба YAML-файла разбираются; категории Discussions получены через GraphQL API.

## 2026-11-12 — Иллюстрированное руководство пользователя (RU / EN) и обновление README

- **Что.**
  - Написан полный иллюстрированный учебник по пользованию Пёрышком на двух языках:
    [docs/USER_GUIDE.md](docs/USER_GUIDE.md) (русский) и [docs/USER_GUIDE.en.md](docs/USER_GUIDE.en.md) (английский)
    с 28 локализованными скриншотами (`docs/images/guide/ru/*.png` и `docs/images/guide/en/*.png`), снятыми прямо со
    свежей сборки `0.20.2`. Подробно разобраны верхние шторки Пункта управления и Центра уведомлений, пооконный
    аудио-микшер, шторка-Подложка (`Super + S`), Полка перетаскивания (`Drop Shelf`), три режима рабочих столов
    (`Свободные окна`, `Авто-плитка` и `Бесконечная лента` со скроллингом), Призрачный PiP, `Menu HUD`, все 8
    встроенных программ, все 15 разделов настроек, игры/Wine, `featherctl` и полная таблица горячих клавиш.
  - Актуализированы [README.md](README.md) и [README.en.md](README.en.md): добавлены прямые карточки перехода в
    руководство с главной страницы GitHub, превью-галерея и актуальные описания всех возможностей `0.20.2`.
- **Почему.** Чтобы любой новый пользователь на главной странице GitHub сразу видел живые скриншоты и мог перейти в
  понятный настольный мануал по всем функциям и сочетаниям клавиш на русском или английском языке.
- **Проверено.** Проверены все относительные ссылки на файлы и изображения в `README.md`, `README.en.md`,
  `docs/USER_GUIDE.md` и `docs/USER_GUIDE.en.md`, визуально просмотрены сгенерированные русские и английские снимки.

## 2026-11-12 — Выпуск 0.20.2

- **Центральная HUD-табличка при переключении рабочих столов** (`src/banner.rs`, `src/spaces.rs`, `src/input.rs`):
  при переходе между рабочими столами через горячие клавиши (`Cmd + 1…9`, `Cmd + Shift + 1…9`,
  `Ctrl + Alt + ←/→`, `Ctrl + Alt + Shift +←/→`) или смахивание тремя пальцами по трекпаду по центру экрана на
  `1,2 с` появляется стеклянная карточка (`Liquid Glass`) со значком номера стола, индикатором страниц-точек,
  счётчиком `N / M` и подписью текущего режима раскладки (`Свободные окна` / `Авто-плитка` / `Бесконечная лента`)
  либо отметкой «Окно перенесено на этот стол». Отрисовывается один раз за переключение (`0 %` ЦП в простое).

## 2026-11-12 — Выпуск 0.20.1

- Прямое переключение рабочих столов по **`Cmd + 1…9`** (`Super + 1…9`, независимо от раскладки клавиатуры):
  если стола с таким номером ещё нет, он создаётся на лету, а пустые хвостовые столы сами схлопываются при уходе.
- Мгновенный перенос активного окна (в том числе с Подложки) сразу на нужный рабочий стол по
  **`Cmd + Shift + 1…9`** (`Super + Shift + 1…9`) с переходом за ним.
- Сочетание «Запись экрана» перенесено с `⇧⌘5` на **`⌥⌘5`** (`Super + Alt + 5` и `Ctrl + Shift + Print`) и
  добавлено в список переназначаемых сочетаний в «Системные настройки → Клавиатура».

## 2026-11-12 — Мгновенный переход по рабочим столам `Cmd + 1…9` и перенос окна `Cmd + Shift + 1…9`

- **Что.**
  - *Прямые переходы по номерам столов (`src/spaces.rs`, `src/input.rs`, `src/shortcuts.rs`, `src/shell.rs`,
    `src/system_settings.rs`)*:
    `Cmd + 1…9` (`Super + 1…9`) мгновенно переключает на рабочий стол `1…9` независимо от активной раскладки
    клавиатуры (`evdev` верхнего ряда и `KP_1…KP_9`), создавая недостающие столы на лету и автоматически убирая
    пустые хвостовые столы при уходе (`prune`). `Cmd + Shift + 1…9` (`Super + Shift + 1…9`) переносит активное
    окно (включая вывод окна с Подложки) сразу на выбранный стол и переходит вместе с ним.
  - *Настраиваемое сочетание «Запись экрана»*: перенесено с `⇧⌘5` на `⌥⌘5` (`Super + Alt + 5`, плюс
    `Ctrl + Shift + Print`) и добавлено в список переназначаемых сочетаний в «Системные настройки → Клавиатура».
- **Почему.** В многостоловом и тайлинговом режиме (`Авто-плитка`, `Бесконечная лента`) прямой прыжок и перенос
  окна по `Cmd + 1…9` / `Cmd + Shift + 1…9` избавляет от последовательного пролистывания соседних столов и не
  затрагивает `Ctrl + 1…9` вкладок браузеров.
- **Проверено.** `cargo build --release --workspace` (0 ошибок, 0 предупреждений), `cargo test --workspace`
  (включая `spaces::tests`, `cycle_tests::space_digits_work_across_layouts_shift_symbols_and_keypad` и
  `tsv_catalog_is_well_formed`), а также вложенный прогон `FEATHER_DEBUG_SPACE_MODES=run`.

## 2026-11-12 — Выпуск 0.20.0

- **Режимы рабочих столов (`Ctrl + Alt + M`)**: каждый рабочий стол независимо работает как свободная `Подложка`,
  `Авто-плитка` (Master-Stack с живым перетаскиванием делителей) или `Бесконечная лента` в стиле PaperWM / Niri
  (`Super + R` меняет ширину колонки `50 % → 67 % → 100 %`, колёсико и трекпад прокручивают ленту с инерцией).
- **Живое оптическое стекло на GPU (`Liquid Glass`)**: панели оболочки, Dock, меню, Spotlight, Пункт управления,
  Центр уведомлений и Полка перетаскивания преломляют и размывают живую картинку под собой (Dual-Kawase +
  SDF-фаска с дисперсией и каустикой) с отсечением пересчёта на неподвижных кадрах (`0 %` ЦП в простое).
  Повышена контрастность оглавлений и вторичных подписей на полупрозрачном стекле поверх тёмных и светлых окон.
- **Полка перетаскивания (`Drop Shelf`)**: встряхивание курсора во время переноса файла/текста или `Super + D`
  открывает стеклянную полку для временного сбора файлов, картинок и фрагментов текста между окнами и рабочими
  столами.
- **Поиск по командам меню (`Menu HUD`, `Super + /`)**: мгновенный поиск по дереву меню активной программы
  (`DBusMenu` / `org.gtk.Menus`) и меню Пёрышка с хлебными крошками, бейджами клавиш и автоисправлением
  раскладки `QWERTY ↔ ЙЦУКЕН`.
- **«Картинка в картинке» и Призрачный PiP (`Super + P` / `Super + Alt + P`)**: закрепление любого окна в углу
  экрана поверх рабочих столов и режим «Сквозь курсор», пропускающий клики и прокрутку в нижнее окно (удержание
  `Super` временно возвращает захват).
- **Пооконный аудио-микшер**: индивидуальная громкость, mute и выбор устройства вывода отдельно для каждой
  звучащей программы прямо в панели динамика строки меню, Пункте управления, «Системных настройках → Звук» и
  `featherctl audio`.

## 2026-11-12 — Поиск по командам меню (Menu HUD), Призрачный PiP и Пооконный аудио-микшер

- **Что.**
  - *Мгновенный поиск по командам меню — Menu HUD (`src/menu_hud.rs`, `src/appmenu.rs`, `src/spotlight.rs`,
    `src/shell.rs`, `src/shortcuts.rs`, `src/input.rs`)*:
    палитра команд по `Super + /` (а также из «Справка → Поиск по меню…», Spotlight и `featherctl menu-hud`)
    в духе macOS Tahoe `Help → Search` и Unity HUD. По требованию разворачивает дерево `com.canonical.dbusmenu` /
    `org.gtk.Menus` активного окна (с неблокирующей подгрузкой ленивых подменю Qt `AboutToShow`) и системные
    меню оболочки в плоский список листовых пунктов с хлебными крошками (`Файл ▸ Экспорт`), отметками `✓`/`●`
    и правыми бейджами горячих клавиш (`⌘S`, `⇧⌘E`). Поддерживает многословный поиск по названию и пути меню
    и автоматическое переключение раскладки `QWERTY ↔ ЙЦУКЕН` при опечатках (`cj[hfybnm` → `сохранить`).
  - *«Картинка в картинке» и Призрачный PiP «Сквозь курсор» (`src/pip.rs`, `src/window.rs`, `src/render.rs`,
    `src/spaces.rs`, `src/space_layout.rs`, `src/monitors.rs`, `src/banner.rs`, `src/theme.rs`)*:
    `Super + P` сжимает любое окно с сохранением пропорций, примагничивает его к одному из четырёх углов
    рабочей области, оставляет неподвижным поверх скользящих рабочих столов и временно выводит из `Авто-плитки`
    и `Бесконечной ленты` (с возвратом слота при выходе). `Super + Alt + P` включает призрачный режим
    (`72 %` непрозрачности): окно отдаёт фокус клавиатуры нижнему окну и пропускает все клики, наведение и
    прокрутку сквозь себя (`pip_is_ghosted`), а удержание `Super` мгновенно возвращает захват для перетаскивания
    в другой угол или изменения размера. В строке меню добавлен живой индикатор PiP.
  - *Пооконный аудио-микшер в стиле SoundSource (`src/controls.rs`, `src/control_panel.rs`,
    `src/system_settings.rs`)*:
    панель динамика в строке меню, страница «Звук» Пункта управления и раздел «Системные настройки → Звук»
    показывают активные звуковые потоки программ (`sink-inputs` PipeWire / PulseAudio) с индивидуальным
    ползунком громкости `0–100 %` (сохраняющим стереобаланс, троттлинг `2 %`), кнопкой mute и пилюлей
    перенаправления потока на выбранное устройство вывода (`move-sink-input`). Подписка на события `sink-input`
    и опрос `pactl list sink-inputs` включаются атомарным флагом `watch_streams` строго при открытой панели
    звука (`0 %` CPU в простое).
  - *API, CLI и локализация (`src/api/`, `crates/feather-api/`, `crates/feather-ui/src/translations.tsv`,
    `docs/`)*:
    добавлены методы `GetWindowPip`, `SetWindowPip`, `GetMenuHud`, `ShowMenuHud`, `ListAudioStreams`,
    `SetStreamVolume`, `SetStreamMute`, `MoveStreamOutput` в `org.feather.Shell1`, команды `featherctl window pip`,
    `featherctl menu-hud` и `featherctl audio`, а также переводы всех новых строк на 6 языков
    (`ru`, `en`, `es`, `de`, `fr`, `zh`).
- **Почему.** Сочетание глобального поиска по меню приложений, призрачного PiP с прозрачностью для курсора и
  встроенного в строку меню пооконного аудио-микшера даёт рабочему столу инструменты уровня лучших платных
  утилит macOS (Raycast Menu Search, PiP / Fenêtre, SoundSource) прямо из коробки, без фоновых демонов и с
  нулевой ценой в простое.
- **Проверено.**
  - `cargo build --release --workspace` (0 ошибок, 0 предупреждений) и `cargo test --workspace` (все юнит-тесты
    пройдены, включая `menu_hud::tests`, `pip::tests`, `controls::tests`, `control_panel::tests`,
    `featherctl` и `tsv_catalog_is_well_formed`).
  - Вложенные e2e-проверки: `FEATHER_DEBUG_MENU_HUD=run`, `FEATHER_DEBUG_PIP=run`,
    `FEATHER_DEBUG_SPACE_MODES=run`, `FEATHER_DEBUG_GLASS=run` и живой прогон `featherctl` по D-Bus.
  - Замеры бюджетов (`FEATHER_PROFILE=1`, `2880×1800` HiDPI `2.0x`): `0` тиков ЦП за `5,0 с` простоя (`0,00 %`),
    `RssAnon = 27 900 КиБ` (`27,2 МиБ ≤ 60 МБ`), анимации оболочки `сцена + GL`: меню `0,33 мс`, Пункт
    управления `0,35 мс`, Spotlight/HUD `0,33 мс`, Launchpad `0,67 мс` (все `≤ 1,0 мс`), `swap = 0,08 мс`.

## 2026-11-12 — Живое стекло на GPU (Liquid Glass), Полка перетаскивания и исправление полноэкранного видео в Ленте

- **Что.**
  - *Живое оптическое стекло на GPU (`src/glass.rs`, `src/render.rs`, `src/theme.rs`, `src/shell.rs`,
    `src/banner.rs`, `src/audio_hud.rs`, `src/ring.rs`, `src/screenshot.rs`, `src/screencast.rs`,
    `src/session_lock.rs`)*:
    панели оболочки (строка меню, Dock, выпадающие меню, Пункт управления, Spotlight, Центр уведомлений,
    всплывающие тосты, `Alt + Tab`, Кольцо запуска, индикатор записи экрана и Полка перетаскивания) теперь
    отрисовываются поверх `GlassElement` с живым двухуровневым размытием **Dual-Kawase** на GPU
    (`1/4` логического разрешения → `1/8` → `1/16` → `1/8` → `1/4`), аналитическим SDF-преломлением на
    скруглённой фаске (`sdRoundBox`), тонкой хроматической дисперсией `R/B`, световой каустикой ободка и
    подъёмом насыщенности `1,18×`. Чисто процессорный слепок мира (`WorldSnap`) и карта актуального размытия
    `valid_blur` отсекают любые обращения к EGL/FBO, когда фон неподвижен или движение в окне не задевает
    капсулы стекла, а на первом кадре пружинной анимации размывается вся огибающая траектории панели. При
    полноэкранном окне `GlassSpec` пуст — прямой KMS scanout не затрагивается. На экране блокировки
    (`src/session_lock.rs`) живое стекло отключено (только статическая дымка обоев). Запасной режим:
    `FEATHER_GLASS=0`.
  - *Полка перетаскивания / Drop Shelf (`src/drop_shelf.rs`, `src/desktop.rs`, `src/shortcuts.rs`,
    `src/input.rs`, `src/spotlight.rs`, `src/api/`, `crates/feather-api/`,
    `crates/feather-ui/src/translations.tsv`)*:
    парящая стеклянная полка в стиле Dropover / Yoink для временного сбора файлов (`text/uri-list`) и
    текста (`UTF-8`) через `wl_data_device` (`ClientDndGrabHandler` и `ServerDndGrabHandler`). Открывается
    потряхиванием курсора во время перетаскивания (`≥ 3` разворота за `480 мс`), поднесением перетаскиваемого
    объекта к левому/правому краю экрана, сочетанием `Super + D`, иконкой в строке меню, пунктом меню
    «Окно → Полка перетаскивания», через Spotlight и D-Bus (`GetDropShelf`, `ShowDropShelf`, `ClearDropShelf`,
    `AddToDropShelf`, `featherctl shelf`). Поддерживает перетаскивание как отдельных карточек, так и пачки
    «Все (N)», копирование в буфер обмена и автоматический отступ под активные тосты уведомлений.
  - *Исправление полноэкранного видео и CSD-разворачивания в «Ленте», «Авто-плитке» и «Подложке»
    (`src/handlers.rs`, `src/space_layout.rs`, `src/scratch.rs`, `src/foreign_toplevel.rs`, `src/api/mod.rs`)*:
    пока окно на управляемом столе находится в полноэкранном режиме (например, видео YouTube в браузере),
    `space_layout_sync` удерживает фоновые колонки ленты и ячейки плитки неподвижными (`top_fullscreen_here`),
    не сбрасывая прокрутку ленты; выход из полноэкранного режима синхронно инвалидирует кеш стола и пересобирает
    раскладку до отправки `xdg_toplevel.configure`; переходы `Super + стрелки / Home / End` сначала снимают
    полноэкранный режим активного окна; запросы клиентского разворачивания CSD (`maximize_request` /
    `unmaximize_request`) переключают штатный зум колонки (`100 %` ширины стола) вместо выпадения из раскладки.
- **Почему.** Живое оптическое стекло и полка перетаскивания закрывают два самых заметных визуальных и
  эргономических преимущества macOS Tahoe без ущерба для бюджетов Пёрышка, а исправление перехода из
  полноэкранного видео устраняет наложение колонок (например, браузера и Telegram) в режиме «Бесконечная лента».
- **Проверено.**
  - `cargo build --release --workspace` — 0 ошибок, 0 предупреждений.
  - Юнит- и интеграционные тесты: `cargo test --release -p feather-api -p feather-ui` (31/31),
    `glass::tests`, `drop_shelf::tests`, `space_layout::tests` (10/10),
    `FEATHER_DEBUG_GLASS=run` (проверка цветопередачи Red/Green/Blue сквозь живое стекло, прямого `Y`,
    `0` проходов Kawase при перерисовке открытого окна и `0` капсул при полноэкранном окне),
    `FEATHER_DEBUG_SHELF=run` (вызов тряской курсора, приём `wl_data_device`, дедупликация, `Super + D`),
    `FEATHER_DEBUG_SPACE_MODES=run` (полный цикл полноэкранного окна `feather-textedit` в «Ленте» без
    наложения колонок), живой прогон `featherctl shelf` по D-Bus.
  - Замеры бюджетов (`FEATHER_PROFILE=1`, `2880×1800` HiDPI `2.0x`): `0` тиков ЦП за `5,0 с` простоя (`0,00 %`),
    `RssAnon = 35 188 КиБ` (`34,4 МиБ ≤ 60 МБ`), анимации оболочки `сцена + GL`: меню `0,62 мс`, Пункт
    управления `0,57 мс`, Spotlight `0,57 мс`, Launchpad `0,75 мс`, разворачивание из Dock `0,88 мс`
    (все `≤ 1,0 мс`).

## 2026-11-12 — Режимы рабочих столов: Свободные окна · Авто-плитка · Бесконечная лента

- **Что.**
  - *По-столовые режимы раскладки (`src/space_layout.rs`, `src/window.rs`, `src/spaces.rs`, `src/tiling.rs`)*:
    каждый рабочий стол теперь имеет собственный независимый режим `SpaceMode`:
    - `Free` («Свободные окна», по умолчанию) — классические плавающие окна macOS Tahoe с прилипанием к краям;
    - `Tile` («Авто-плитка») — автоматическая BSP-сетка с отступами `TILE_GAP = 6 px` и живыми пропорциями
      разбиений `Split`;
    - `Tape` («Бесконечная лента») — прокручиваемая горизонтальная лента колонок в духе Niri / PaperWM с
      выглядывающими по бокам соседними колонками (`TAPE_PEEK = 28 px`), пресетами долей ширины по
      `Super + R` (`1/2 → 2/3 → На весь стол → 1/3`), переходами `Super + Home / End` и горизонтальной
      прокруткой `Super + колесо мыши / трекпад`.
    При возврате стола в `Free` или переносе окна на свободный стол восстанавливается его прежний свободный
    размер и место (`tile_free`). Дочерние диалоги (`has_parent()`) и полноэкранные окна остаются свободными.
    Режимы столов сохраняются между сеансами в `windows.conf` (`space_mode\t<стол>\t<режим>`).
  - *GPU-прокрутка ленты и миниатюры обзора (`src/animation.rs`, `src/render.rs`)*:
    сдвиг «Бесконечной ленты» анимируется пружиной `TapeMotion` чисто через GPU-трансформации без перерисовки
    CPU-буферов (`0,02 мс` CPU на кадр), далёкие заэкранные колонки отсекаются в `draws_window`, а живые
    миниатюры неактивных столов в Mission Control масштабируют всю ширину ленты `[x_min .. x_max]`.
  - *Оболочка, клавиши, Spotlight, локализация и API (`src/shell.rs`, `src/mission.rs`, `src/theme.rs`,
    `src/banner.rs`, `src/spotlight.rs`, `src/shortcuts.rs`, `src/input.rs`, `src/key_repeat.rs`,
    `src/api/`, `crates/feather-api/`, `crates/feather-ui/src/translations.tsv`)*:
    - сочетание `Ctrl + Alt + M` (перенастраиваемое в Системных настройках → Клавиатура), индикатор-пилюля в
      строке меню для не-`Free` столов, радиопункты в меню «Окно» (`⌘R`, `⌘0`), интерактивные пилюли режима
      под каждой плиткой стола в Mission Control, поиск режимов в Spotlight (`плитка`, `лента`, `niri`, `bsp`),
      векторные значки в теме и баннере, перевод всех строк на 6 языков (`ru`, `en`, `es`, `de`, `fr`, `zh`);
    - методы `GetSpaceMode` / `SetSpaceMode` в `org.feather.Shell1` и команда
      `featherctl space-mode [free|tile|tape|next] [N]`.
- **Почему.** Сообществу Linux часто приходится выбирать между тремя несовместимыми мирами: плавающим
  окружением в стиле macOS, классическим тайлингом Hyprland/Sway и ленточным тайлингом Niri. Независимый
  режим на каждом рабочем столе позволяет совместить все три подхода в одном лёгком сеансе Пёрышка без
  плагинов и без малейшего ущерба бюджетам `SPEC.md`.
- **Проверено.** `cargo build --release --workspace` без ошибок и предупреждений; `cargo test --release --workspace`
  (347 модульных тестов, 0 падений, включая `space_layout::tests`, `window_memory::tests`, `featherctl` и
  проверку 6-язычного `translations.tsv`); вложенный сценарий `FEATHER_DEBUG_INPUT_ONLY=1 FEATHER_DEBUG_SPACE_MODES=run`
  с тремя настоящими Wayland-клиентами `feather-terminal` (переключение `Ctrl + Alt + M`, BSP-сетка, ресайз
  перегородок и автозум `Super + F`, прокрутка ленты, `TAPE_PEEK`, захват границы выглядывающей колонки без
  срыва фокуса, `Super + R`, обмен `Super + Shift + ←`, щелчок по пилюле режима в Mission Control и возврат
  свободных рамок в `Free`); визуально проверены снимки `hold-tile`, `hold-tape` и `hold-mission`; проверен
  `featherctl space-mode` на тестовой шине; замеры бюджетов `SPEC.md`: `0` тиков CPU за 5 с простоя,
  `RssAnon` 30 124 КиБ (~29,4 МиБ ≤ 60 МБ), CPU на кадр прокрутки ленты `0,018–0,021 мс`, сцена+GL в бюджете.

## 2026-11-11 — Выпуск 0.19.10

- Полноценное управление тайлами на Подложке (`Super+S`): навигация по плиткам (`Super+стрелки`),
  обмен местами и поворот оси разбиения (`Super+Shift+стрелки`, `Super+ЛКМ`), живое растягивание
  перегородок с клавиатуры (`Ctrl/Alt+Super+стрелки`) и мышью, выравнивание 50/50 (`Super+0`,
  двойной клик по перегородке) и разворот активной плитки на весь экран Подложки (`Super+F`).
- Исправлена пропажа иконки курсора ресайза при уходе изнутри клиентского окна на границу и в DRM;
  увеличена полоса захвата краёв (`15 px`) и закруглённых углов окон.

## 2026-11-11 — Управление тайлами на Подложке и исправление курсора и полосы ресайза окон

- **Что.**
  - *Подложка (`src/scratch.rs`, `src/tiling.rs`, `src/spaces.rs`, `src/input.rs`, `src/key_repeat.rs`)*:
    добавлено полноценное управление плитками на открытой Подложке с клавиатуры и мыши.
    Каждое разбиение хранит пропорцию и ориентацию (`Split { ratio, side_by_side }`).
    - Клавиши: `Super + стрелки` переводят фокус на соседнюю плитку; `Super + Shift + стрелки`
      меняют активную плитку с соседней (или поворачивают ось разбиения «лево/право ↔ верх/низ»,
      если соседа по этой оси нет); `Ctrl + Super + стрелки` и `Alt + Super + стрелки` двигают
      перегородку активной плитки с автоповтором при удержании; `Super + 0` (`Ctrl + Super + 0`)
      выравнивает все плитки 50/50; `Super + F` (а также зелёная кнопка и двойной щелчок по
      заголовку) разворачивает активную плитку на весь экран Подложки и возвращает сетку обратно.
    - Мышь: перетаскивание внутренней перегородки меняет пропорции вживую и сохраняет их после
      отпускания (двойной щелчок по перегородке возвращает 50/50); `Super + ПКМ` тянет внутренние
      границы плитки; при `Super + ЛКМ` подсвечивается целевая плитка перед обменом местами.
      Внешние отступы Подложки у краёв экрана оставлены свободными от полосы ресайза, чтобы щелчок
      по матовому фону по-прежнему закрывал Подложку.
  - *Ресайз окон и курсор (`src/window.rs`, `src/input.rs`, `src/handlers.rs`, `src/render.rs`,
    `src/cursor.rs`, `src/main.rs`)*:
    - Устранена пропажа иконки курсора ресайза при уходе указателя изнутри окна клиента на его
      границу и при клиентском `xdg_toplevel.resize`: `set_compositor_cursor` теперь выполняется
      после `pointer.motion(None)`, а `SeatHandler::cursor_image` удерживает `compositor_cursor`,
      не давая сбросу курсора в Smithay при `wl_pointer.leave` затереть стрелку ресайза обратно в
      `Default` при оставшемся `compositor_cursor == Some(...)`. Обновление курсора также добавлено
      в `refresh_pointer_focus`.
    - Полоса захвата ресайза увеличена до `RESIZE_BAND = 10` снаружи + `RESIZE_BAND_INNER = 5`
      внутри рамки (15 логических px / 30 физ. px на 2×, без пересечения с кнопками светофора),
      углы — до `RESIZE_CORNER = 24` и `RESIZE_CORNER_INNER = 7` внутри скругления `12 px`.
    - Предзагружены угловые курсоры (`NwResize`, `NeResize`, `SwResize`, `SeResize`) в DRM;
      внешние полосы ресайза окон подавлены над строкой меню, видимым Dock и открытыми панелями
      оболочки (`shell_takes_pointer`).
- **Почему.** На Подложке раньше работал только обмен плиток через `Super + ЛКМ`: `apply_tile`
  игнорировал `SCRATCH_SPACE`, пропорции не хранились, а отпускание кнопки после ресайза вызывало
  `scratch_drop`, сбрасывая сетку в 50/50 или случайно меняя окна местами. В обычных окнах переход
  `Some(surface) → None` внутри `pointer.motion` вызывал `SeatHandler::cursor_image(Default)` уже
  после `set_compositor_cursor`, сбрасывая визуальный курсор в обычную стрелку, пока
  `compositor_cursor` хранил старое значение и блокировал повторную установку.
- **Проверено.** `cargo build --release --workspace` без предупреждений; `cargo test --release --workspace`
  (343 теста, 0 падений, включая новые модульные тесты `window::resize_band_tests` и `scratch::tests`);
  вложенные сценарии `FEATHER_DEBUG_INPUT_ONLY=1 FEATHER_DEBUG_RESIZE=1` (переход изнутри `foot` на
  внутреннюю границу и в скруглённый угол с проверкой `CursorImageStatus::Named`, ресайз углов и
  левого края) и `FEATHER_DEBUG_SCRATCH=run` (фокус, обмен и растягивание клавишами, ресайз
  перегородки мышью без сброса и обмена, выравнивание `Super + 0`, клик по фону); бюджеты:
  `0` тиков CPU за 5 с простоя, `RssAnon` 35 964 КиБ (~35,1 МиБ ≤ 60 МБ), сцена+GL 0,47 мс на
  анимации (≤ 1 мс).

## 2026-11-11 — Выпуск 0.19.9 (Claude)

- Логи сеанса (`apps.log`, `drm.log`) больше не растут бесконечно за многодневную сессию:
  при 4 МБ содержимое уходит в `.old`, а файл обрезается на месте, даже если Chromium/Electron
  держат его открытым.
- Глобальное меню Qt-программ не накапливает записи закрытых окон.
- Прокрутка плотных списков на 4K во встроенных программах больше не может подвиснуть
  на расчёте областей перерисовки.

## 2026-11-11 — Доработки после ревью 0.19.8

- **Логи сессии действительно ограничены.** Ротация через `rename` не работала: Chromium/Electron
  и сам композитор продолжали писать в унаследованные `O_APPEND`-дескрипторы, и рос уже
  `apps.log.old`/`drm.log` до конца сессии. Теперь `apps::trim_session_logs` раз в минуту
  (из housekeeping, два `stat`) при превышении 4 МБ копирует файл в `.old` в отдельном потоке
  и обрезает его на месте — запись через старые дескрипторы продолжается с нового конца.
  `drm.log` обрезается, только если наш stderr открыт на дозапись (`>>`).
- **`appmenu::Registrar` без утечки.** Очередь `order` не чистилась в `UnregisterWindow` и при
  `NameOwnerChanged` и росла на каждое окно. Вставка/удаление сведены в `insert`/`remove`/
  `forget_service`, которые держат `order` и `windows` одним множеством (≤ 256).
- **`FrameDiff::damage_rects` без O(n³).** На разрозненном 4K-кадре (~1350 полос) точное
  попарное слияние занимало 1,1 с в release. Свыше 48 полос они сначала линейно сводятся
  в горизонтальные полосы по строкам и сливаются по наименьшему зазору; точный перебор — только
  для ≤ 48. Тот же кадр — миллисекунды.
- Убран дубль `needs_redraw = true` в `main.rs`.
- Проверено: новые тесты `damage_rects_scattered_4k_frame_stays_fast_and_covers_every_change`
  (падает на старом коде), `order_tracks_windows_and_evicts_oldest`,
  `trim_keeps_append_descriptors_writing_at_the_new_end`; `cargo test --release --workspace` —
  340 пройдено, 0 упало; release-сборка без предупреждений.

## 2026-11-11 — Выпуск 0.19.8

- Заметно более быстрый отклик и плавность рабочего стола: композитор больше не запускает
  холостые проходы рендера на движение захваченной мыши в играх, нажатия клавиш и прокрутку
  трекпадом — кадр собирается строго при реальном изменении сцены.
- Экономия памяти и пропускной способности на HiDPI/4K: уведомления и подписи окон в Mission
  Control вынесены в отдельные компактные буферы (без раздувания оверлея до полного экрана),
  полоса столов и значки трея кэшируются, демонстрация экрана PipeWire композитит только
  изменённые области, а курсоры предзагружаются при старте DRM.
- Ускорены шрифты и все встроенные приложения: двухпоколенный глифовый кэш без сброса горячих
  глифов, раздельные прямоугольники повреждений `damage_rects`, частичное копирование `wl_shm`
  в Терминале (~0,86 МБ вместо 33 МБ на нажатие клавиши на 4K), мгновенная прокрутка списков
  в Файлах и больших текстов в Текстовом редакторе.
- Укреплена стабильность длительных сессий: единый поток `feather-reaper` на `pidfd_open`,
  устойчивость `feather-logind` после сна, защита буфера обмена на экране блокировки, отвязка
  фокуса клавиатуры в модальных оверлеях и ротация логов по 4 МБ.
- Новых зависимостей пакета нет.

## 2026-11-11 — Ускорение отрисовки, снижение задержки ввода и укрепление стабильности

- **Что.**
  - *Композитор — рендеринг по требованию (`input.rs`, `mission.rs`)*: убран безусловный
    `needs_redraw = true` на каждое событие libinput. Движение захваченной мыши в 3D-играх
    (`pointer_locked`), обычные нажатия/отпускания клавиш и 120–240 Гц прокрутка трекпадом,
    уходящие клиенту, больше не запускают холостые проходы композиции до реального `wl_surface.commit`
    от программы; перерисовка при движении свободного курсора включается только при смене позиции
    курсора или состояния наведения/перетаскивания.
  - *Композитор — раздельные компактные буферы и кэши (`shell.rs`, `render.rs`, `pw_cast.rs`, `cursor.rs`)*:
    баннеры уведомлений (`toast_buffer`) и нижняя плашка заголовка окна в Mission Control
    (`mission_title_buffer`) вынесены из общего `overlay_buffer`, чтобы одновременное открытие меню
    слева сверху + уведомления справа сверху или полосы столов + подписи окна внизу на 4K не
    раздувало оверлей в 33 МБ полноэкранный буфер. Верхняя полоса Mission Control кэшируется при
    ведении мыши по окнам, ресемплированные значки трея и их проверка контрастности кэшируются между
    тиками часов/наведения, поток PipeWire ScreenCast переиспользует `OutputDamageTracker` с учётом
    повреждений вместо полной 4K-перекомпозиции каждого кадра, а темы курсоров предзагружаются при
    старте DRM без обращения к диску в первом кадре перетаскивания.
  - *Общая графика и шрифты (`feather-ui`)*: глифовый кэш переведён на двухпоколенную схему
    (2 × 512 КБ) без 100 % сброса горячих глифов при переполнении; в цикле вывода текста убраны
    тройные поиски в `HashMap` на символ; `wrap_two_lines` переписан в один линейный проход без
    посимвольных аллокаций строк; добавлены `FrameDiff::damage_rects` (до 12 раздельных полос
    повреждений вместо одного общего прямоугольника на всё окно) и `copy_shm_rects`.
  - *Встроенные приложения (`terminal`, `files`, `textedit`, `store`, `notes`, `monitor`, `preview`, `calc`)*:
    в Терминале разделены `chrome_dirty` и `full_redraw`, добавлено частичное копирование буфера
    `wl_shm` по возрасту слота (на 4K нажатие клавиши копирует ~0,86 МБ вместо 33 МБ), переиспользование
    строк `Row` при прокрутке и дросселирование чтения `/proc` до 5 раз/с; в Файлах предвычислены
    колонки даты и размера при чтении папки, убрано клонирование `Entry` при отрисовке, а иконка DnD
    вынесена в отдельный малый пул `SlotPool`; в Текстовом редакторе убрано клонирование всего текста,
    разметки и совпадений на каждый кадр и мигание каретки, поиск видимых строк и подсветок переведён
    на бинарный поиск; в Магазине декодирование иконок переведено на один постоянный поток; все
    приложения переведены на `damage_rects`.
  - *Стабильность и безопасность (`apps.rs`, `power.rs`, `appmenu.rs`, `handlers.rs`, `session_lock.rs`,
    `main.rs`, `spotlight.rs`, `desktop.rs`, `screencast.rs`)*: вместо отдельного потока на каждую
    запущенную программу работает один поток `feather-reaper` на `pidfd_open` + `poll`; временные сбои
    D-Bus после сна больше не роняют поток `feather-logind`; реестр DBusMenu ограничен FIFO-вытеснением
    вместо вечного отказа после 256 окон; `xdg-activation` очищает устаревшие токены и не даёт окнам с
    чужого стола или при заблокированном экране перехватывать фокус; протоколы `data-control` закрыты на
    экране блокировки; фокус клавиатуры снимается с клиентов во всех модальных режимах (Spotlight,
    Launchpad, Mission Control, пароль Wi-Fi); добавлена ротация `drm.log` и `apps.log` по 4 МБ и
    экранирование ID заметки в Spotlight.
- **Почему.** Комплексный аудит скорости, задержки ввода, расхода памяти на 4K и надёжности длительных
  сессий показал узкие места на горячем пути ввода, лишние полноэкранные копирования буферов и
  потенциальные отказы при долгой работе.
- **Проверка.** `cargo build --release --workspace` без предупреждений, `cargo test --release --workspace`
  (включая новые тесты раздельных буферов оболочки, `damage_rects` и `wrap_two_lines`), проверка кадра
  композитора во вложенном режиме и сборка Ubuntu `.deb` в GitHub Actions CI.

## 2026-11-11 — Выпуск 0.19.7 (Claude)

- Arch Linux: свой репозиторий pacman `[feather-de]` с обновлениями через `sudo pacman -Syu`
  и установка одной командой
  `curl -fsSL https://zumka1991.github.io/feather-de/arch/install.sh | bash`. Пёрышко
  ставится ещё одним сеансом рядом с KDE/GNOME; после установки показывается, где выбрать его
  на экране входа.
- Пакет Arch получил верную версию и зависимость `xwayland-satellite` (X11-программы).
- Для Ubuntu изменений нет.

## 2026-11-11 — Репозиторий pacman для Arch Linux (Claude)

- **Что.** Свой репозиторий `[feather-de]` для Arch Linux рядом с APT на GitHub Pages
  (`https://zumka1991.github.io/feather-de/arch/$arch`): задание `arch` в
  `.github/workflows/release.yml` собирает пакет в контейнере `archlinux:base-devel`, подписывает
  пакет и базу тем же ключом GPG (`packaging/publish-arch.sh`), выпуск кладёт `arch/` в
  gh-pages и `.pkg.tar.zst` в GitHub Release. Установка одной командой
  `curl -fsSL …/arch/install.sh | bash` (`packaging/get-arch.sh`): ключ в pacman-key, секция в
  pacman.conf, `pacman -Syu feather-de` и звук/Wi-Fi/Bluetooth/порталы, подсказка, где выбрать
  сеанс на экране входа (по найденному SDDM/GDM/LightDM/ly/greetd).
- PKGBUILD берёт версию из `Cargo.toml` (была застывшая 0.1.0), `glibc` без жёсткой
  `>=2.44`, добавлены `libdrm`, `xwayland-satellite` (как в .deb) и `clang` для сборки;
  `feather-de.install` после установки печатает, как запустить Пёрышко вторым рабочим столом.
- README (рус./англ.): раздел Arch Linux переписан — установка, ручное подключение,
  обновления, запуск вторым сеансом по экранам входа, без DM, NVIDIA, удаление. Страница
  установки на Pages получила раздел Arch.
- **Почему.** На Arch ставили только из исходников через `makepkg`, без обновлений, и не было
  объяснения, как выбрать Пёрышко рядом с KDE/GNOME.
- **Проверка.** Пакет собран `makepkg --sign` в чистом `archlinux:base-devel`, репозиторий
  разложен `publish-arch.sh`; установка через `get-arch.sh` из этого репозитория в другом
  чистом контейнере Arch: pacman принял подписи базы и пакета, у бинарника нет ненайденных
  библиотек, сеанс появился в `wayland-sessions`, повторный запуск ничего не дублирует.
  Найдено и исправлено: без локального мастер-ключа pacman (`pacman-key --init` не делали)
  `--lsign-key` падал, теперь скрипт создаёт его сам. CI-задание на GitHub ещё не запускалось.

## 2026-11-10 — Выпуск 0.19.6 (Claude)

- Скачивание файлов из Codex Desktop и других Electron-программ: диалог сохранения теперь
  открывается (в «Загрузках»), даже если программа передала только имя файла без папки.
  Раньше такой запрос отклонялся, и диалог не появлялся.
- Новых зависимостей пакета нет.

## 2026-11-10 — Диалог сохранения из Electron (Claude)

- **Что.** Портал выбора файла больше не отклоняет запрос с неабсолютной начальной папкой:
  такая папка просто игнорируется, а диалог сохранения без папки открывается в «Загрузках»
  (`file_portal.rs`, `config`).
- **Почему.** В Codex Desktop картинка не скачивалась: Electron-программы передают
  `defaultPath: "image.png"`, Chromium превращает это в `current_folder = "."`, и портал
  отвечал кодом 2 («Неверный путь») — диалог не появлялся вовсе.
- **Проверка.** Запрос `SaveFile` с `current_folder="."` через
  `org.freedesktop.portal.FileChooser`: до правки ответ `(2, …)`, после — диалог открыт.
  Тест `portal_filters_choices_raw_paths_and_non_overwriting_batch_save` дополнен этим случаем.
- **Буфер обмена.** Копирование картинки из Codex исправно: наблюдатель `wl-paste --watch`
  показал `image/png` 2,6 МБ, вставка в Telegram (Wayland) прошла. Правок не потребовалось.

## 2026-11-10 — Выпуск 0.19.5 (Claude)

- Окна легче ресайзить: край ловится в 8 px снаружи и 3 px внутри рамки, угол — на 20 px
  вдоль каждого края, целиться в сам скруглённый угол больше не нужно.
- Все окна ресайзятся одинаково, в том числе с собственными рамками (GTK, Chromium,
  Electron); учитываются минимальный и максимальный размеры программы, верхний край
  упирается в верхнюю панель, курсор ресайза держится всё перетаскивание.
- Новых зависимостей пакета нет.

## 2026-11-10 — Единый ресайз окон (Claude)

- **Не надо целиться в угол.** Зона захвата: 8 px снаружи рамки и 3 px внутри (было 6 px
  только снаружи), а угол тянется на 20 px вдоль каждого края — у скруглённых углов раньше
  попадался лишь квадрат 6×6 за пределами окна (`window.rs`, `resize_edges_in_band`).
- **Все окна ресайзятся одинаково.** Полоса есть у каждого окна, кто бы ни рисовал рамку:
  раньше окна с клиентскими декорациями (GTK, Chromium/Electron) ресайзились только своими
  рамками разной ширины. Учитываются min/max-размеры клиента (`xdg_toplevel.set_min_size`),
  верхний край любого окна упирается в верхнюю панель (раньше — только у встроенных),
  курсор ресайза держится всё перетаскивание, в том числе начатое самим клиентом.
- Исправлен курсор: полоса нижнего окна больше не просвечивает сквозь встроенное окно сверху.
- Проверено: 4 новых модульных теста, весь набор тестов, сквозная проверка
  `FEATHER_DEBUG_RESIZE=1 --windowed --autostart foot` (угол встроенного окна, упор в
  панель, угол и левый край `foot` с неподвижным правым краем).

## 2026-11-10 — Выпуск 0.19.4 (Claude)

- Исправлено падение всего рабочего стола при наведении на значок Dock с названием шире
  самой панели. Так же защищено выделение области записи экрана.
- Файлы, Просмотр, Текстовый редактор, Монитор, Магазин, Заметки и Калькулятор сообщают
  композитору только изменившуюся часть окна: меньше подвисаний, особенно в развёрнутых
  окнах на 4K.
- Долгие шаги главного цикла (дольше 16 мс) записываются в журнал с названием причины.
- Новых зависимостей пакета нет.

## 2026-11-10 — Аудит скорости и стабильности (Claude)

Источник — код горячих путей и журнал настоящей DRM-сессии (`drm.log`, 4K ×2, RX 580).

- **Падение всей сессии.** В журнале за 2026-10-29 паника главного потока:
  `min > max … min = 4.0, max = -107.0`. Это подпись под значком Dock: название шире самой
  панели переворачивало границы `clamp`. Верхняя граница теперь не опускается ниже нижней
  (`shell.rs`). Так же защищено выделение области записи экрана (`screencast.rs`): область,
  оставшаяся от большего экрана, давала ту же панику.
- **Подвисания цикла на 20–60 мс** (273 сообщения libinput «event processing lagging
  behind»). Файлы, Просмотр, Текстовый редактор, Монитор, Магазин, Заметки и Калькулятор
  помечали изменённым весь буфер при каждом кадре, и композитор заново загружал в GPU всё
  окно — до 33 МБ на мигание курсора в развёрнутом окне 4K. Новый `FrameDiff` в `feather-ui`
  сравнивает кадр с предыдущим по хешам блоков 128×8 px (около 65 КБ на окно 4K вместо копии
  кадра) и сообщает настоящий прямоугольник. Неизменившийся кадр даёт 1×1 px: коммит и
  frame callback ведут себя как раньше на любом композиторе.
- **Диагностика.** `SlowSteps`: шаг цикла дольше 16 мс (кадр с разбивкой CPU-буферы / сцена
  и GL, запросы клиентов, событие ввода) попадает в журнал, не чаще раза в 5 с. В обычном
  шаге это одно сравнение.
- Проверено и оставлено как есть: блокирующие вызовы (`Command::output`, `wait`, `sleep`)
  стоят только на рабочих потоках и в тестах; работа после каждого пробуждения цикла дешёвая.
  Ошибка `GL_INVALID_VALUE in glTexSubImage2D(… 48 > 32)` (84 раза) — устаревший damage
  клиентского курсора внутри Smithay после смены размера буфера; вызов отбрасывается,
  следующий прямоугольник рисует верную картинку. `Page flip commit failed (EINVAL)` при
  старте лечится повторной установкой режима.
- Не сделано: `resvg` собран без `raster-images` (120 предупреждений «Images decoding was
  disabled»), SVG-значки со встроенной растровой картинкой рисуются без неё; включение
  добавит зависимости. Паника при рисовании оболочки по-прежнему роняет сессию: перехват
  требует восстановления отравленных буферов и сделан не был.
- Проверка: `cargo build --release` без предупреждений; `cargo test --release --workspace`
  зелёный, два новых теста `draw::diff_tests`. Вложенный экземпляр 2880×1800 с Текстовым
  редактором (`WAYLAND_DEBUG=1`): первый кадр `damage_buffer(0, 0, 1920, 1280)`, следующий
  `damage_buffer(0, 32, 256, 136)`, кадр композитора просмотрен — окно целое. В DRM-сессии
  не проверялось: число сообщений libinput после обновления покажет журнал.

## 2026-11-10 — Выпуск 0.19.3 (Claude)

- Запись экрана: исправлен зелёный экран с артефактами в видео HEVC (запись 4K и других
  крупных областей на видеокартах AMD). Записи, сделанные в 0.19.2, можно восстановить без
  перекодирования — подробности в записи ниже.
- Уведомления закрываются крестиком и поверх Подложки (Super+S).
- Новых зависимостей пакета нет.

## 2026-11-10 — Уведомления закрываются поверх Подложки (Claude)

- Жалоба: при открытой шторке (Подложка, Super+S) уведомления не закрываются. Баннеры
  рисовались поверх неё, а щелчок уходил мимо оболочки: при открытой Подложке клики
  пропускались к ней только для открытых панелей, баннеры в этот список не входили. Щелчок по
  крестику убирал Подложку или попадал в окно под баннером.
- `input.rs`: при открытой Подложке щелчок по баннеру (тело, кнопки, ×) теперь обрабатывает
  оболочка (`MacShell::toast_contains`). Строка меню и Dock, как и раньше, не оживают.
- Проверка: `cargo build --release` без предупреждений; вложенный запуск
  `FEATHER_DEBUG_SCRATCH=run` с тремя терминалами: новый шаг проверки (× на баннере поверх
  Подложки закрывает баннер, Подложка остаётся открытой) прошёл, вся проверка дошла до `done`.

## 2026-11-10 — Запись экрана: зелёный экран в HEVC (Claude)

- Жалоба пользователя после 0.19.2: все записи 4K показывают зелёный экран с полосой
  артефактов сверху. Причина — `-tag:v hvc1` для `hevc_vaapi`. С меткой hvc1 MP4 хранит
  VPS/SPS/PPS только в заголовке, а там остаются начальные параметры кодировщика. Настоящие
  параметры radeonsi пишет в поток, и они другие (иной PPS и хвост SPS), поэтому декодер
  разваливается. С меткой hev1 (по умолчанию) параметры остаются в потоке, и картинка верная.
  Вчерашние проверки считали только кадры, но не смотрели саму картинку.
- Метка убрана. Новый тест `every_available_encoder_keeps_the_picture` кодирует однотонный
  кадр каждым доступным кодировщиком (x264, h264_vaapi, hevc_vaapi) и сверяет цвет после
  декодирования. С возвращённой меткой hvc1 он падает (208/228/208 вместо 224/60/40).
- Шесть записей пользователя от 2026-11-10 восстановлены без перекодирования: параметры потока
  заменены на настоящие из эталонной 4K-кодировки с теми же настройками. Копии сохранены
  рядом с пометкой «(исправлено)», оригиналы не тронуты.
- Проверка: `cargo test --release --workspace` зелёный. Во вложенном экземпляре (2880×1800,
  HEVC, hev1) записано 150 кадров за 5 с, кадр просмотрен — картинка целая. Кадры из всех
  шести восстановленных роликов просмотрены, ошибок декодера нет.

## 2026-11-09 — Выпуск 0.19.2 (Claude)

- Запись экрана без фризов: рабочий стол больше не подтормаживает во время записи, а в видео
  нет застывших кадров. Видео кодирует видеокарта (VAAPI: H.264, для 4K — HEVC); если
  аппаратного кодирования нет, используется x264, как раньше.
- Правильные цвета (BT.709) и звук микрофона в синхроне с видео; ключевой кадр каждые 2 с —
  удобно монтировать. Для 4K советуем 30 FPS.
- Новых зависимостей пакета нет.

## 2026-11-09 — Запись экрана без фризов (Claude)

- Жалоба пользователя: встроенная запись экрана идёт с фризами, а нужен ролик для YouTube.
  Экран 3840×2160, RX 580. На каждый кадр главный поток заново рисовал всю 4K-сцену (новый
  `OutputDamageTracker`), читал 33 МБ с GPU и копировал их в новый `Vec`. x264 `ultrafast`
  занимал около двух ядер, а таймер записи накапливал запаздывание.
- Главный поток: трекер повреждений хранится всю запись. Неизменившаяся область не
  перерисовывается и не читается с GPU. Отображённый PBO уходит в поток кодирования целиком,
  без копирования (`FrameData::Mapped`), и освобождается, когда тот его отпускает. Таймер
  идёт по абсолютным срокам (старт + n·интервал).
- Кодирование: при первом открытии панели в фоне один раз проверяются `h264_vaapi` и
  `hevc_vaapi` (крошечное пробное кодирование). H.264 выбирается до ~120 Мпикс/с (до 1440p30),
  HEVC — выше (4K30); x264 — если аппаратного кодирования нет или сторона кадра вне 128…4096.
  RGBA → NV12 считает GPU (`scale_vaapi`) с явной матрицей BT.709: по умолчанию radeonsi
  перенасыщал цвета. Файлы помечены как BT.709 (и x264 тоже — раньше он писал BT.601 без
  метки). Ключевой кадр каждые 2 с — для монтажа, AAC 192 кбит/с, буфер канала 1 МиБ.
- Кадры ставятся по часам: пропуски заполняются последним кадром целиком (раньше — не больше
  8 подряд, и видео укорачивалось). Неподвижный конец держится до момента остановки, а звук
  микрофона сдвигается `-itsoffset` на время запуска ffmpeg, поэтому он не расходится с видео.
  Принудительный выбор — `FEATHER_RECORD_ENCODER=x264|h264|hevc`, устройство —
  `FEATHER_VAAPI_DEVICE`. `FEATHER_DEBUG_RECORD=<секунды>` задаёт длину отладочной записи.
- Замеры на RX 580 (4K, кодирование из канала): x264 — 65 к/с при ~2 ядрах, `hevc_vaapi` —
  43 к/с при ~0,5 ядра, `h264_vaapi` — 21 к/с (на 4K не успевает, на 1080p — 79 к/с).
- Проверка: `cargo build --release` без предупреждений, `cargo test --release` зелёный (новые
  тесты: выбор кодировщика, раскладка кадров по часам, 2 с при 30 к/с = 60 кадров на
  аппаратном пути). Во вложенном экземпляре (2880×1800, mpv с testsrc2 60 к/с) за 5 с записано
  150 кадров, потерь и повторов 0, главный поток в среднем 0,8 мс на кадр (раньше — полная
  перерисовка плюс копирование). На неподвижном экране считано с GPU 7 кадров из 180. Цвет
  проверен: 223/59/40 при эталоне 224/60/40. Запись в настоящей DRM-сессии пользователь не
  проверял.

## 2026-11-09 — Выпуск 0.19.1 (Claude)

- Кольцо программ больше не переставляет программы: у каждой постоянное место, как в Доке
  (закреплённые — в порядке Дока, остальные — по времени запуска). Новая программа встаёт в
  конец, закрытая уходит, не сдвигая остальных.
- Переход — только явным действием: щелчком по программе или Enter. Повторное нажатие Cmd, Esc
  или щелчок мимо просто закрывают кольцо; стрелки, Tab, колесо, буквы и движение мыши только
  подсвечивают.
- Новых зависимостей пакета нет.

## 2026-11-09 — Кольцо программ: постоянные места и переход только по щелчку (Claude)

- Жалоба пользователя после 0.19.0: после перехода программы в кольце переставлялись (порядок
  был по недавности, как у Alt+Tab), а повторный Cmd переводил на программу, хотя хотелось
  просто закрыть кольцо.
- Порядок теперь как в Доке: закреплённые программы в порядке Дока, затем остальные по первому
  окну. Места не зависят от фокуса: переход ничего не переставляет, новая программа встаёт в
  конец, закрытая уходит без сдвига остальных. При открытии подсвечена предыдущая программа.
- Переход — только явным действием: щелчком по сектору или Enter (Enter пользователь попросил
  вернуть как подтверждение с клавиатуры). Второй Cmd, Esc, щелчок в центре или мимо закрывают
  кольцо без перехода; стрелки, Tab, колесо, буквы и движение мыши только подсвечивают; пробел
  ничего не делает. Alt+Tab не тронут.
- Проверка: `cargo build --release` без предупреждений, `cargo test --release` зелёный, e2e
  `FEATHER_DEBUG_RING=1` — все сценарии `ok` (второй Cmd и пробел не переключают, Enter и
  щелчок переводят, места после перехода те же, щелчок переводит в том числе на свёрнутую программу с другого стола);
  на настоящих окнах foot щелчок по сектору (`FEATHER_DEBUG_RING_CLICK_MS`) перевёл фокус с Файлов
  на «Терминал 2» по `ListWindows`.

## 2026-11-09 — Выпуск 0.19.0 (Claude)

- Кольцо программ: короткое нажатие Cmd (Super) раскладывает открытые программы по кругу вокруг
  курсора. «Cmd, Cmd» — назад к предыдущей программе; выбор — движением мыши, стрелками, Tab,
  колесом или первой буквой; переход — щелчком, Enter или вторым Cmd; Esc — закрыть. Сочетания
  с Cmd и Alt+Tab работают как раньше. Выключатель — «Системные настройки → Клавиатура →
  Кольцо программ». Подробности — `docs/RING.md`.
- Демонстрация экрана через PipeWire: OBS и другие программы видят экран через портал Пёрышка
  (раньше портал отвечал заглушкой). Пока только весь монитор, без выбора окна.
- Новая зависимость пакета: `libpipewire-0.3-0` — apt поставит сам (в Ubuntu с PipeWire она уже есть).

## 2026-11-09 — Кольцо программ по нажатию Cmd (Claude)

- Что: короткое одиночное нажатие Cmd (Super) открывает кольцо открытых программ вокруг курсора
  (`src/ring.rs`, [docs/RING.md](docs/RING.md)). Сразу выбрана предыдущая программа: «Cmd, Cmd» —
  назад к ней, как быстрый Alt+Tab. Выбор — движением мыши в сторону иконки, стрелками
  (пространственно, к ближайшей иконке), Tab/Shift+Tab, колесом или первой буквой названия;
  переход — щелчком, Enter или вторым Cmd; Esc или щелчок мимо закрывают. В центре — название
  и число окон, на иконке — значок числа окон, у свёрнутой — точка. Переход тот же, что у Dock
  и Alt+Tab: разворачивает свёрнутое, переводит на стол программы. Выключатель — «Системные
  настройки → Клавиатура → Кольцо программ» (`keyboard_app_ring`).
- Почему такой триггер: одиночный Super раньше ничего не делал, но с ним набирают все
  сочетания. Кольцо открывается только на отпускании и только при «чистом» тапе: короче 300 мс,
  без других клавиш, кнопок мыши, прокрутки и жестов между нажатием и отпусканием, без зажатой
  до этого клавиши. Поэтому Cmd+Shift+5, Cmd+Tab, Cmd+перетаскивание и раздумья с зажатым Cmd его
  не вызывают и ничего не мелькает. Не открывается на блокировке, в диалоге пароля, при записи
  сочетания, со «Залипанием клавиш», в игре с захваченным указателем, поверх Alt+Tab, Mission
  Control, Launchpad, Spotlight и записи экрана, во вложенном столе Ларвиса.
- Как: решение принимается в фильтре клавиатуры, действие — после него (`KeyAction::Ring`),
  фокус — через `refresh_focus()`. В простое работы нет.
- Вид (по просьбе пользователя «чтобы под систему»): Liquid Glass с бликом, светлой кромкой,
  отсветом и мягкой тенью, углубление в центре; иконки по очереди выезжают из центра с лёгким
  перелётом, при закрытии кольцо втягивается и гаснет; подсветка плавно едет по дуге,
  выбранная иконка увеличивается, огонёк на кромке показывает направление. Светлая/тёмная
  тема и акцентный цвет — из палитры; с выключенными анимациями движения нет. Всё движение —
  GPU (пружины в `animation.rs`), буферы стекла и иконок рисуются один раз при открытии, при
  смене выбора — только подпись; после затухания буферы освобождаются.
- Проверка: `cargo build --release` без предупреждений, `cargo test --release` зелёный
  (8 новых тестов `ring::`, в том числе затухание движения до нуля работы); e2e `FEATHER_DEBUG_RING=1` на вложенном экземпляре через настоящую
  обработку клавиш и мыши — все сценарии `ok`; снимок кольца с foot ×2, Файлами и «О системе»;
  переход вторым тапом проверен по `ListWindows` (`org.feather.RingTest`).
  Не проверено: физическая клавиатура и мышь в DRM-сеансе, игра с настоящим pointer lock
  (проверено только условие запрета), диалог polkit поверх открытого кольца вживую.

## 2026-11-09 — Демонстрация экрана через PipeWire: OBS видит экран (Claude)

- Жалоба: OBS не захватывает экран. Причина: портал `ScreenCast` был заглушкой — отвечал «успешно»
  с выдуманным узлом PipeWire `1` и размером 1920×1080, а потока не было.
- Композитор сам отдаёт монитор в PipeWire (`src/pw_cast.rs`, крейт `pipewire` 0.10). PipeWire работает
  в своём потоке `feather-pipewire` (стартует при первой демонстрации), цикл событий его не ждёт.
  Кадр снимается во внеэкранную текстуру и читается через PBO только после реальной перерисовки
  монитора, не чаще 60 в секунду; буферы memfd, RGBA/RGBx. В простое — 0 % CPU (проверено: 0 тиков
  за 5 с при подключённом потребителе и статичном экране).
- Под блокировкой в поток идёт экран блокировки, рабочий стол не утекает. Если монитор пропал или
  сменил размер, поток останавливается.
- Портал спрашивает поток у композитора через новый интерфейс `org.feather.ScreenCast1`
  (`Start`/`Stop`, описан в `docs/API.md`) и останавливает его при закрытии сеанса.
  `AvailableSourceTypes` = только монитор (окно ещё не умеем), курсор: скрыт или в кадре.
- Сборка теперь требует `libpipewire-0.3-dev` (CI, `install-ubuntu.sh`), Arch — `libpipewire`.
- Проверка: `cargo build --release` без предупреждений, `cargo test --release` зелёный; вложенный
  экземпляр (`FEATHER_API_NAME=org.feather.CastTest`), `Start` → узел 101 → `gst-launch-1.0 pipewiresrc`
  получил правильный кадр 1890×2120 с курсором; смена темы и блокировка пришли в поток; `Stop`
  удаляет узел. Путь «OBS → xdg-desktop-portal → портал Пёрышка» на живом сеансе не проверен:
  нужен перезапуск сеанса с новой сборкой.
- Не сделано: захват отдельного окна, окно выбора монитора, значок демонстрации в строке меню.

## 2026-11-09 — CodeGraph для агентов, на пробу (Claude)

- Подключён CodeGraph 1.6.2 (граф кода через MCP, инструмент `codegraph_explore`), только для
  Claude Code и только в этом проекте: `.mcp.json` и раздел в `.claude/CLAUDE.md`. Корневые
  `CLAUDE.md`/`AGENTS.md` и глобальные настройки не тронуты, авторазрешений нет, телеметрия выключена.
- Хук `UserPromptSubmit` установщика убран: он ищет только по словам и на русских запросах
  подмешивал пустой блок «ничего не найдено».
- Индекс (`codegraph init`) строится за ~5 с, 32 МБ в `.codegraph/` (уже в `.gitignore`); у каждого
  разработчика свой. `callers refresh_focus` совпадает с grep; обработчики Smithay (`delegate_*!`)
  вызывающих не показывают — их вызывает библиотека.
- Откат: `codegraph uninit --force`, удалить `.mcp.json` и `.claude/CLAUDE.md`.

## 2026-11-09 — Выпуск 0.18.0 (Claude)

- Программы GTK 3/4 без своей шапки (Transmission, диалоги, простые окна) получают тот же заголовок
  Пёрышка со светофорами, что Qt и встроенные окна, вместе с меню тайлинга на зелёной кнопке.
  Программы со своей шапкой и libadwaita выглядят как раньше, двойного заголовка нет.
- Snap-программы на GTK 3 тоже получают маковские кнопки (правила темы в `~/.config/gtk-3.0/gtk.css`;
  прежний файл возвращается при выключении «Программы GTK в стиле Пёрышка»).
- Firefox, Chrome, Electron и Telegram по-прежнему рисуют свои кнопки (слева); как включить единый вид
  в самих программах — `docs/DECORATIONS.md`.
- Новых зависимостей пакета нет.

## 2026-11-09 — Одинаковые маковские кнопки окна у программ GTK (Claude)

- Жалоба: у программ «зоопарк» кнопок. Qt, foot и X11 (через satellite) уже получали наш заголовок
  по xdg-decoration. GTK этот протокол не знает и рисовал свою шапку: со светофорами темы, но другого
  размера и цвета, а у snap-программ без нашей темы — ×–□ Adwaita.
- Композитор поддерживает KDE server-decoration (`org_kde_kwin_server_decoration_manager`, режим по
  умолчанию «сервер»), как KWin и sway. GTK 3/4 без HeaderBar (Transmission, диалоги, простые окна)
  отдают рамку нам и получают тот же заголовок, что Qt и встроенные окна, с зелёной кнопкой тайлинга.
  HeaderBar, libadwaita и Firefox по-прежнему просят «клиент», двойного заголовка нет. Режим хранится
  на `wl_surface`, потому что GTK 4 объявляет его до создания `xdg_toplevel`.
- Тема GTK пишет правила GTK 3 и в `~/.config/gtk-3.0/gtk.css` (snap ставит на него симлинк). Прежний
  файл сохраняется и возвращается при выключении; тест отката это проверяет.
- Не сделано, с причинами (`docs/DECORATIONS.md`): Firefox 159 рисует кнопки своим CSS
  (`MOZ_GTK_TITLEBAR_DECORATION=system` даёт двойной заголовок, проверено). Chrome в теме «Классическая»
  рисует свои кнопки, а в «GTK» — наши светофоры (проверено). `XDG_CURRENT_DESKTOP` не подменяем: от него
  зависит хранилище паролей Chrome. Electron и Telegram рисуют свою рамку; в VS Code
  `window.titleBarStyle: native` даёт наш заголовок.
- Проверено: `cargo build --release` без предупреждений, `cargo test --release`. Вложенный запуск со
  снимками кадра «до/после»: GTK 3/4 с HeaderBar и без, libadwaita, Baobab, Transmission, Qt 6, qBittorrent,
  foot, X11 (tkinter), Firefox, Chrome, VS Code, Telegram. В простое с SSD-окном GTK — 0 тиков CPU за 10 с.

## 2026-11-09 — Выпуск 0.17.1 (Claude)

- Клавиатура: в Настройки → Клавиатура → «Переключение языка» теперь можно выбрать и Caps Lock — рядом
  с Alt + Shift, Ctrl + Space и Ctrl + Shift; то же в мастере первого запуска.
- Caps Lock как в macOS: нажатие — сменить язык, удержание — включить заглавные, нажатие при
  включённых заглавных — выключить их. Заглавные больше не «залипают» от случайного Shift + Caps.
- Новых зависимостей пакета нет.

## 2026-11-09 — Caps Lock как в macOS: нажатие — язык, удержание — заглавные (Claude)

- Жалоба: при переключении языка по Caps Lock иногда «проскальзывали» заглавные (Shift + Caps в XKB
  `grp:caps_toggle` включал Caps Lock), и после этого Caps только менял язык — выключить заглавные можно было
  лишь тем же Shift + Caps, о котором никто не знает, или через Настройки.
- Теперь клавишей владеет композитор (`input::CapsHold`), раскладка XKB держит обычный Caps_Lock:
  короткое нажатие — следующий язык; удержание дольше 0,4 с — включить заглавные; любое нажатие при
  включённых заглавных — выключить их (язык не меняется). Shift + Caps — просто смена языка.
  Сам Caps Lock переключается настоящим нажатием через XKB, поэтому модификаторы у программ, индикатор
  на экране блокировки и светодиоды остаются согласованными. Работает и на экране блокировки.
- Проверено: `cargo build --release`, `cargo test --release`; вложенный запуск с
  `FEATHER_DEBUG_CAPS_CHECK=1 FEATHER_DEBUG_INPUT_ONLY=1` — `[feather-caps-check]` пройден.

## 2026-11-09 — Клавиатура: Caps Lock среди способов переключения языка (Claude)

- По отзыву с форума: смена языка по Caps Lock пряталась в «Клавиша Caps Lock» → «Переключение языка», и
  найти её можно было, только если знаешь, где она лежит. Теперь, как в macOS, GNOME, KDE и Windows, путь
  начинается от действия: Настройки → Клавиатура → «Переключение языка» → Alt + Shift / Ctrl + Space /
  Ctrl + Shift / **Caps Lock**. Тот же выбор из четырёх вариантов в мастере первого запуска.
- Хранится по-прежнему как `keyboard_caps=layout`, поэтому меню «Клавиша Caps Lock» и новый ряд всегда
  показывают одно и то же; старые файлы настроек читаются без изменений. Выбор сочетания снимает с Caps Lock
  переключение языка, но не трогает другие его режимы (Escape, Control).
- Когда язык переключает Caps Lock, сочетание (Alt+Shift и т. п.) в XKB больше не добавляется — оно свободно
  для программ; подсказка в меню источников ввода показывает «Caps Lock».
- Проверено: `cargo build --release`, `cargo test --release` (новые проверки `set_switch`/`options()` и
  попадание по кнопке Caps Lock в мастере).

## 2026-11-08 — Выпуск 0.17.0 (Claude)

- Файлы: кнопки окна стоят в строке заголовка, а боковая панель с папками — отдельной карточкой под ней.
- Обои: превью-монитор с настоящей картинкой и её характеристиками, масштаб «Заполнить / Вписать / Растянуть»,
  автосмена (при входе, 30 мин, час, день, по порядку или случайно), кнопка «Следующие», все градиенты отдельными плитками.
- Пять новых обоев: «Волны», «Дюны», «Хребты», «Изумруд», «Графит».
- Звук: в Пункте управления видно больше выходов, при переполнении появляется полоса прокрутки; подключённые
  Bluetooth-наушники и гарнитуры включаются сами (отключается в Настройках → Звук).
- Новых зависимостей пакета нет.

## 2026-11-08 — Файлы: кнопки окна отдельно от панели; раздел обоев 2.0 и пять новых обоев; наушники (Claude)

- **Файлы.** По отзыву с форума: кнопки закрытия/сворачивания стояли на плавающей боковой панели и
  воспринимались как её часть. Теперь они в общей строке заголовка на фоне окна, а панель с папками —
  отдельная карточка под ней, на уровне разделителя панели инструментов.
- **Обои.** Превью-монитор с настоящей картинкой (копия итогового кадра 384×216 от raster worker), сведения
  об исходнике (разрешение, формат, размер, основной цвет, цвет текста меню), масштаб «Заполнить / Вписать /
  Растянуть», автосмена по коллекции (вход, 30 мин, час, день; по порядку или случайно), кнопка «Следующие»,
  все градиенты отдельными плитками. Подробно — [docs/WALLPAPERS.md](docs/WALLPAPERS.md).
- **Новые обои:** «Волны», «Дюны», «Хребты», «Изумруд», «Графит» — процедурные, 2560×1440 JPEG по 0,2–0,6 МБ,
  генератор в `tools/wallpaper-gen` (вне workspace, в сборку DE не входит).
- Протокол помощника декодирования: аргумент режима масштаба и 12-байтный заголовок со сведениями о картинке.
- **Звук: Bluetooth-наушники «не видно».** На странице «Звук» Пункта управления под выходы было ровно 3 строки
  (4-я не влезала на пиксель), остальные открывались только прокруткой без индикатора. Теперь шаг строки 34,
  в Пункте управления видно 4 выхода, панель динамика растёт до 6; при переполнении — полоса прокрутки,
  предел прокрутки считается от фактической высоты.
- **Автопереключение на наушники.** Звуковой worker замечает новый выход с `device.bus=bluetooth` или
  `device.form_factor` headphone/headset и делает его основным, переводя играющие потоки (как ручной выбор).
  Не срабатывает на первом списке и при пересоздании того же устройства в течение 10 с (смена профиля
  Bluetooth не отменяет выбор пользователя). Отключается в Настройках → Звук («Переключаться на наушники»,
  `auto_headphones`). Новых процессов и опроса нет — работает на уже существующих событиях `pactl subscribe`.
- **Как проверено:** release без предупреждений; `dbus-run-session -- cargo test --release` — всё зелёное
  (новые тесты: режимы масштаба и заголовок помощника, порядок/случайная автосмена, превью и средний цвет,
  появление наушников и признаки в JSON pactl, 4 выхода в Пункте управления);
  снимки страницы настроек и Файлов в светлой и тёмной теме. Пик памяти смены обоев, живую сессию и настоящее
  подключение наушников к новой сборке не проверяли.

## 2026-11-08 — Выпуск 0.16.0 (Claude)

- Клавиатура: типографская раскладка Ильи Бирмана на правом Alt («ёлочки», — тире, ₽, ≠, ©, →), включается
  в Настройках → Клавиатура.
- Браузеры из Flatpak и Snap (например, Zen) можно выбрать браузером по умолчанию, и ссылки открываются в них.
- Если нет xwayland-satellite (сборка из исходников), после входа появляется понятное уведомление вместо невнятной
  ошибки Steam «Unable to open a connection to X».
- Тесты Файлов больше не падают случайно: снятие удержания сборщика не забирает чужих потомков.
- Новых зависимостей пакета нет.

## 2026-11-08 — Исправления по первому отзыву: типографская раскладка, Flatpak-браузер, X11 (Claude)

- **Типографская раскладка Ильи Бирмана.** В Настройках → Клавиатура появился переключатель «Типографская раскладка»:
  к XKB-опциям добавляются `misc:typo,lv3:ralt_switch`, и с правым Alt набираются «ёлочки», — тире, ₽, ≠, ©, →.
  Хранится в `keyboard_typography` и применяется сразу, как Caps Lock. Переключение языка по Caps Lock уже было.
- **Браузер из Flatpak нельзя было выбрать по умолчанию.** Список в «Приложения по умолчанию» смотрел только
  `XDG_DATA_DIRS`, а при входе через экран входа папок экспорта Flatpak там нет (их добавляет `/etc/profile.d`).
  Launchpad их добавлял сам, поэтому Zen запускался, но в списке браузеров его не было. Теперь оба списка берут папки
  из `apps::application_dirs()`. Из Exec убираются метки Flatpak `@@u`/`@@`. Запускаемым программам передаётся
  `XDG_DATA_DIRS` с этими папками, чтобы xdg-open и GIO находили выбранный Flatpak-браузер.
- **«Unable to open a connection to X» у Steam при входе.** При сборке из исходников без xwayland-satellite
  `DISPLAY` не задаётся, и Steam показывает невнятную ошибку. Теперь после программ автозапуска один раз за сеанс
  появляется уведомление «X11-программы недоступны» с подсказкой, что установить. В README в разделе сборки
  перечислены нужные пакеты. В .deb satellite уже есть, поэтому там ничего не меняется.
- Для снимков добавлены `FEATHER_DEBUG_OPEN=settings-keyboard` и `settings-browser-picker`.
- **Как проверено:** весь workspace, 311 тестов (новые: компиляция раскладки со всеми режимами Caps + typo и
  сохранение настройки; `launched_programs_see_flatpak_exports_once`). Вложенный запуск: раскладка загружена с
  `misc:typo,lv3:ralt_switch`, переключатель виден. Поддельный `app.zen_browser.zen.desktop` в
  `~/.local/share/flatpak/exports` при `XDG_DATA_DIRS=/usr/local/share:/usr/share` появился в списке браузеров.
  С `FEATHER_XWAYLAND_SATELLITE=/nonexistent` появилось уведомление. Набор символов на настоящей клавиатуре и настоящий
  Flatpak Zen не проверялись.

## 2026-11-08 — Тесты архивов Файлов больше не падают случайно (Claude)

- `encrypted_archives_ask_for_a_password` изредка падал на `status()` с ECHILD. Причина — `ReapingHold::drop`
  (`feather_ui::process`): снятие последнего удержания делало `waitpid(-1)` и забирало чужого завершившегося потомка,
  например `bsdtar` соседнего теста, который как раз ждал его статус. Теперь досборка после удержания идёт только при
  установленном сборщике `reap_children()`: без него у каждого потомка есть свой ждущий. В Файлах и Терминале сборщик
  ставится при запуске, их поведение не изменилось.
- **Как проверено:** новый тест `a_dropped_hold_leaves_other_waiters_their_children` до исправления падал с
  «No child processes», после — проходит; тесты Файлов 20 прогонов подряд без падений; весь workspace — 310 тестов.

## 2026-11-08 — Выпуск 0.15.1 (Claude)

- Терминал с одной вкладкой снова без полосы вкладок: открыть вторую можно аккуратным «+» справа в заголовке окна.
  Со второй вкладки появляется полоса в стиле macOS.
- Новых зависимостей пакета нет.

## 2026-11-08 — Терминал: «+» в заголовке вместо полосы на одну вкладку (Claude)

- Полоса вкладок с одной вкладкой занимала 34 pt впустую. Теперь с одной вкладкой полосы нет: справа в заголовке
  окна, как в панели Safari, стоит тихий «+» (подсвечивается при наведении). Со второй вкладки появляется полоса со
  своим «+», а плюс в заголовке прячется. На Подложке заголовка нет, там вкладка открывается по Ctrl+Shift+T.
- **Как проверено:** сборка без предупреждений; кадр вложенного Пёрышка с новым режимом `FEATHER_TERMINAL_DEBUG=plus`
  (нет полосы, наведение на «+», цель щелчка) и прежним `tabs`.

## 2026-11-07 — Выпуск 0.15.0 (Claude)

- Вкладки Терминала в стиле macOS Tahoe: активная вкладка — приподнятая плашка, крестик при наведении, кнопка «+»
  видна всегда, даже с одной вкладкой. Фоновая вкладка с новым выводом отмечается синей точкой.
- Значок Кофеина в строке меню — чашка на блюдце, его больше не спутать с батареей. Во включённом режиме над чашкой пар.
- Новых зависимостей пакета нет.

## 2026-11-07 — Вкладки Терминала в стиле macOS и новый значок Кофеина (Claude)

- **Панель вкладок Терминала** переделана под macOS Tahoe: утопленная скруглённая дорожка, активная вкладка —
  приподнятая плашка с тенью и жирной подписью, тонкие разделители между спокойными вкладками, крестик закрытия слева
  при наведении, кнопка «+» с подсветкой. Фоновая вкладка с новым выводом получает синюю точку, пока её не откроют.
  Полоса стала выше (34 pt вместо 28) и видна всегда, даже с одной вкладкой, чтобы «+» был под рукой; только на
  Подложке одинокая вкладка окно не загромождает. Геометрия отрисовки и попаданий общая (`tab_geometry`).
- **Значок Кофеина** путали с батареей: пустая кружка была скруглённым прямоугольником с «носиком» ручки. Теперь это
  чашка-пиала на блюдце с петлёй ручки; включённая — залита, над ней три струйки пара. Тот же рисунок в баннере.
- **Как проверено:** `cargo build --release` без предупреждений, тесты `feather-de` (181) и `feather-terminal` (26)
  проходят. Значок отрисован в превью рядом с батареей в светлой и тёмной теме. Вкладки — кадр вложенного Пёрышка
  (`FEATHER_DEBUG_INPUT_ONLY=1`, `FEATHER_DEBUG_SCREENSHOT`) с новым режимом `FEATHER_TERMINAL_DEBUG=tabs`: три вкладки,
  наведение, цели закрытия и «+». Тёмная тема вкладок и DRM-сессия вживую не проверялись.

## 2026-11-06 — Выпуск 0.14.0 (Claude)

- Файлы открывают и распаковывают RAR сами, включая RAR4, RAR5, многотомные архивы и архивы с паролем. При неверном
  пароле можно ввести его снова.
- В Файлах снова распаковываются все архивы и работает «Сжать»: в настоящем окне они завершались ошибкой.
- Окна Chrome и других программ на Chromium больше не оставляют зазор над Dock, когда открываются развёрнутыми.
- Смена размера Dock больше не переносит развёрнутое окно со второго монитора на основной.
- Новых зависимостей пакета нет.

## 2026-11-06 — RAR в Файлах и распаковка в настоящем окне (Claude)

- **В настоящем окне не распаковывался ни один архив**, и окно пароля не появлялось: «Нет программ bsdtar и unar».
  Обработчик `SIGCHLD` забирал завершившийся распаковщик раньше `try_wait()`, а в тестах этого обработчика нет. Ошибка
  жила с карточки прогресса (2026-10-31); «Сжать» и `udisksctl` страдали от того же. Новый
  `feather_ui::process::hold_reaping()` отодвигает сборщик, пока кто-то ждёт статус процесса.
- **RAR теперь читают сами Файлы** через чистый Rust-крейт `rars` (Apache-2.0) в отдельном процессе
  `feather-files --unrar`. Причина: у `unar` зашифрованные RAR4 не распаковывались вообще, зашифрованный многотомный
  RAR5 молча терял файл, большой RAR5 со словарём 256 МБ падал, а пароль он принимает только аргументом. Несвободные
  `unrar` и `7zip-rar` не понадобились, новых зависимостей у пакета нет; `unar` остаётся для ARJ, ACE и других форматов.
  Файлы выросли с 4,7 до 6,1 МБ.
- **Пароль RAR идёт через stdin** и в списке процессов не виден. Неверный пароль и нехватка тома различаются точно, в том
  числе у RAR4 с зашифрованными именами, где проверки пароля в формате нет. Добавлены старые тома `имя.r00`.
- **Ещё не сделано:** zip и 7z по-прежнему получают пароль аргументом, как и раньше; это отдельный пункт в ROADMAP.
- **Как проверено:** 27 файлов настоящих архивов от `rar` 7.20 и 6.23 в `files/tests/fixtures/rar` (RAR4 и RAR5; обычные, solid,
  без сжатия, тома, пароль с шифрованием данных и имён, PPMd, ссылки), неверные пароли, порча, обрезка, нехватка томов,
  отмена. Новый тест запускает распаковку с обработчиком `SIGCHLD` и без исправления падает с той самой ошибкой.
  Вложенный экземпляр: окно пароля, красная строка, повторный ввод, карточка прогресса на зашифрованном архиве 2,4 ГБ;
  во время распаковки пароля нет ни в `cmdline`, ни в `environ` процессов Файлов; пик помощника 6 МБ, окна 28 МБ. Архив
  3,4 ГБ со словарём 256 МБ: 9,2 с и 324 МБ (`unrar` 10,5 с, `unar` не распаковал). На архивах, созданных в Windows, и в
  настоящей DRM-сессии не проверялось; ✕ на карточке проверен только тестом, не кликом в окне.

## 2026-11-06 — Зазор внизу развёрнутого окна (Claude)

- **Зазор в 28 px над Dock устранён.** Chromium и Electron при запуске просят развернуть окно раньше, чем выбирают
  свою рамку: высота считалась с запасом на наш заголовок, которого потом не оказывалось. Теперь смена режима рамки
  (`set_decoration_mode`) пересчитывает развёрнутые и прикреплённые к краю окна. Обратный случай, когда окно заходило
  под Dock, закрыт той же правкой, но на настоящем клиенте не проверялся.
- **`refit_maximized_windows`** теперь ставит окно на его собственный монитор и обновляет `y`. Раньше смена размера
  Dock или панели переносила развёрнутое окно со второго монитора на основной и могла оставить такой же зазор.
- **Как проверено:** вложенный режим, Chrome с `--start-maximized`. Было: на экране 1440×900 высота 774 вместо 802.
  Стало: на экране 945×1060 высота 962, то есть вся рабочая область. Новый модульный тест, проверки мониторов
  (`FEATHER_DEBUG_MONITORS`) и прикрепления к краям (`FEATHER_DEBUG_TILING`), 181 тест проходит. В DRM и с
  Electron-программами не проверено.

## 2026-11-07 — Выпуск 0.13.1 (Claude)

- Шторка (Super+S) открывается быстрее: около 0,3 с вместо 0,5.
- Шторка больше не подтормаживает, если сразу после Super+S нажать Alt+Tab.
- Новых зависимостей пакета нет.

## 2026-11-07 — Шторка быстрее и без рывков

- **Анимация** Super+S занимает около 0,3 с вместо 0,5 (21 кадр вместо 30 при 60 Гц).
- **Рывок при Alt+Tab сразу после Super+S устранён.** Причина: клиенты получали смену активного окна прямо во
  время движения и перерисовывались целиком, а картинки спрятанных окон загружались в видеокарту разом в первом
  кадре. Смена активного вида теперь ждёт конца движения, картинки загружаются заранее, матовый фон не
  пересобирается при каждом открытии, скрытые Dock и строка меню не рисуются.
- **Как проверено:** вложенный режим, три настоящих терминала, замер медленных кадров. Было: худший кадр 7–11 мс
  при Alt+Tab и 11–22 мс в первом кадре открытия. Стало: во время движения не больше 4,8 мс, более долгие кадры
  только после его конца; самый первый кадр после запуска по-прежнему около 10 мс. В DRM и с Telegram не проверено.

## 2026-11-06 — Выпуск 0.13.0 (Claude)

- Подложка: слой окон поверх всех столов. Super+S показывает её на матовом фоне, Super+Shift+S переносит
  окно с фокусом туда и обратно. Одно окно на весь экран, несколько плитками, без Dock и строки меню.
- Программа, закрытая на подложке, туда же и откроется.
- При нажатии на чашку по центру экрана появляется плашка режима повышенной бодрости.
- На экранах входа и блокировки настоящие батарея и Wi-Fi.
- Новых зависимостей пакета нет. На настоящем экране и с Telegram подложка ещё не проверялась:
  [чек-лист](docs/DRM_CHECKLIST.md).

## 2026-11-06 — Подложка и плашка кофеина

- **Подложка:** слой окон поверх всех столов, как `special workspace` в Hyprland. Super+S показывает её на
  матовом фоне, Super+Shift+S переносит окно с фокусом туда и обратно. Одно окно на весь экран, несколько
  плитками, строки меню и Dock в это время нет. Программа, закрытая на подложке, туда же и откроется.
  [WINDOWS.md](docs/WINDOWS.md)
- **Кофеин:** при нажатии в центре экрана плашка «Режим повышенной бодрости включён» или «выключен».
- Исправлено: `remove_space` сдвигал номер служебного стола Ларвиса при удалении обычного стола.
- **Почему:** пользователь хочет держать Telegram и терминал под одной клавишей.
- **Проверено** во вложенном режиме с настоящими терминалами: перенос, плитки, обмен плиток, закрытие щелчком
  мимо, Alt+Tab, повторный запуск, кадры просмотрены, простой 0 тиков за 5 с. **Не проверено:** Telegram и
  программы со своим заголовком (их кнопки композитор убрать не может), DRM-сессия.

## 2026-11-06 — Настоящие значки батареи и Wi-Fi на экранах входа и блокировки (Claude)

- **Что:** панель в правом верхнем углу показывает батарею с процентами и Wi-Fi только там, где они
  есть, теми же значками, что строка меню. Ширина панели зависит от содержимого. Перерисовка идёт при
  изменении показанного, без таймеров; смена оставшегося времени батареи её не вызывает.
- **Почему:** значки были нарисованы всегда, и в виртуальной машине без батареи на экране входа был
  виден полный заряд.
- **Проверено:** снимки `FEATHER_DEBUG_LOCK=1` во вложенном режиме без батареи, с
  `FEATHER_DEBUG_BATTERY=low` (8 %, красный) и `charging`, Wi-Fi через поддельный NetworkManager из
  `bench/network-settings-check.py` на частной шине. Простой 0 тиков за 5 с во всех прогонах, тесты
  прошли. Настоящие батарея и Wi-Fi и режим DRM не проверялись: на машине разработки их нет.

## 2026-11-06 — Выпуск 0.12.0 (Claude)

- Окна встают на половину или четверть экрана: у краёв, в меню зелёной кнопки, в меню «Окно» и по
  Ctrl+Super+стрелкам.
- Программы открываются на прежнем месте и в прежнем размере, при входе возвращается прошлый сеанс.
- Spotlight ищет открытые окна, разделы настроек, заметки и файлы домашней папки.
- История буфера обмена (Super+Shift+V) и панель эмодзи (Super+.).
- Кофеин в строке меню запрещает сон и гашение экрана. На ноутбуках там же батарея с процентами.
- В Магазине вкладка «Обновления».
- Поддержка чужих панелей и методов ввода: layer-shell, foreign-toplevel, text-input, input-method.
- Композитор держит меньше памяти: на нагрузке 30 МиБ вместо 50.
- Новых зависимостей пакета нет. В DRM-сессии выпуск ещё не проверялся:
  [чек-лист](docs/DRM_CHECKLIST.md).

## 2026-11-06 — Тайлинг, память окон, умный Spotlight, кофеин и совместимость

- **Тайлинг:** половины и четверти у краёв экрана с подсветкой, меню зелёной кнопки, Ctrl+Super+стрелки,
  меню «Окно». Щелчок по заголовку прижатого или развёрнутого окна больше его не сдвигает, раньше
  развёрнутое окно теряло разворот уже от щелчка. [WINDOWS.md](docs/WINDOWS.md)
- **Память окон:** программа открывается на прежнем месте и в прежнем размере, при входе возвращаются
  программы прошлого сеанса. Настройка включена по умолчанию. [WINDOWS.md](docs/WINDOWS.md)
- **Spotlight:** разделы настроек, окна, заметки и файлы домашней папки, без индекса и фоновой работы.
  **История буфера** (Super+Shift+V) только в памяти, **панель эмодзи** (Super+.). [SPOTLIGHT.md](docs/SPOTLIGHT.md)
- **Кофеин** и **батарея** в строке меню. [LOCK_POWER.md](docs/LOCK_POWER.md)
- **Магазин:** вкладка «Обновления» со списком из PackageKit и счётчиком в боковой панели.
- **Протоколы:** layer-shell, wlr и ext foreign-toplevel, text-input, input-method, virtual-keyboard.
  Они доступны любому клиенту сеанса. [PROTOCOLS.md](docs/PROTOCOLS.md)
- **Память:** настройки malloc снижают RssAnon на нагрузке с 50 до 30 МиБ при прежнем времени кадра.
  [MEMORY_CHECKS.md](docs/MEMORY_CHECKS.md)
- **Почему:** скорости и функций хватало, не хватало того, что заметно каждый день, и совместимости.
- **Проверено** во вложенном режиме с настоящими клиентами: `feather-terminal`, `foot`, `wl-copy`, тестовые
  клиенты layer-shell и input-method. Настоящий PackageKit вернул список обновлений, сами обновления не
  ставились. Батарея проверена на поддельном UPower. 189 тестов композитора с `--include-ignored`, все
  тесты workspace прошли. Простой: 0 тиков за 5 с. **Не проверено:** DRM-сессия, настоящая батарея,
  установка обновлений, waybar, rofi, fcitx5, ibus. [DRM_CHECKLIST.md](docs/DRM_CHECKLIST.md)

## 2026-11-05 — Стол Ларвиса среди столов пользователя

- Стол Ларвиса стоит после столов пользователя. Ctrl + Alt + → с последнего стола ведёт на
  него, Ctrl + Alt + ← с него — на последний стол. В Mission Control есть плитка «Ларвис»
  с живой миниатюрой вложенного стола. Mission Control открывается и поверх стола Ларвиса,
  окна на его плитку не переносятся.
- Сигнал `SpaceChanged(u number, u count, b larvis)` при любой смене стола, числа столов или
  показа стола Ларвиса; `featherctl watch` его печатает. Собирается в `api_sync()` вместе с
  сигналами окон, в простое работы нет.
- Почему: пользователь выбрал вариант, где стол Ларвиса — настоящий стол среди его столов.
- Проверено: `FEATHER_DEBUG_LARVIS_DESKTOP` (шаги вправо и влево, плитка, Mission Control
  поверх стола Ларвиса, кадр просмотрен), `featherctl watch` и `featherctl window move` на
  второй стол: `space 1/2`, `space 2/2`, `space 2/2 larvis`.

## 2026-11-05 — Стол Ларвиса как рабочий стол Пёрышка

- Окно вложенного стола Ларвиса (`org.feather.LarvisDesktop`) в основном сеансе больше не
  задача: его нет в Dock, Alt+Tab, Mission Control, числе столов, `ListWindows` и сигналах окон
  (`src/larvis.rs`, признак `ManagedWindow::larvis`). Раньше оно висело свёрнутым окном в Dock.
- Значок Ларвиса в меню-баре рядом с треем появляется, пока стол запущен. Щелчок или Cmd + U
  показывает стол Ларвиса вместо столов пользователя. Окна пользователя скрываются, как при
  смене стола, а наш меню-бар остаётся на месте; вложенный стол свой меню-бар больше не
  рисует, чтобы его надписи не просвечивали. Повторный щелчок
  возвращает обратно. Туда же ведут Cmd + W, Cmd + M, Ctrl + Alt + ←/→, Mission Control, Dock,
  Alt+Tab и новое окно пользователя. Закрыть стол Ларвиса этими клавишами нельзя.
- API: `GetLarvisDesktop` → `(running, shown)` и `ShowLarvisDesktop(b)`; `featherctl larvis`.
- Почему: пользователь хотел переключатель на стол Ларвиса, встроенный в систему, а не лишнее
  окно в списке задач.
- Проверено: `FEATHER_DEBUG_LARVIS_DESKTOP` во вложенном сеансе. Вложенный стол Ларвиса
  запускался через `--autostart`, рядом было окно пользователя и окно на столе Ларвиса.
  Проверены Dock, Alt+Tab, число столов, щелчок по значку туда и обратно, Cmd + U, Cmd + W,
  шаг стола, Mission Control, `featherctl larvis` и `window list`. Кадры просмотрены.

## 2026-11-04 — Иконка Пёрышка

- Нарисована иконка рабочего стола: белое перо на ночном небе в цветах обоев Aurora
  (`assets/icons/feather-de.svg`, 1024×1024, скруглённый квадрат). Прописана как
  `Icon=feather-de` в `session/*.desktop`; для установки скопировать SVG в
  `~/.local/share/icons/hicolor/scalable/apps/`.
- Для Дока: иконки `larvis-gui` (окно Ларвиса) и `org.feather.LarvisDesktop` (его стол)
  лежат в `~/.local/share/icons/hicolor/scalable/apps/`; Док находит их по `app_id` окна,
  код композитора не менялся. Исходники и установка — в репозитории Ларвиса
  (`gui/src-tauri/icons/`).
- Проверено: SVG отрисован в 512 px и просмотрен; иконки приложений Пёрышка не менялись.

## 2026-11-04 — Рабочий стол Ларвиса

- Добавлен вложенный сеанс для автоматизации с собственными окнами и указателем.
  Cmd + U показывает или скрывает его. Cmd + Shift + U на открытом столе
  временно передаёт управление пользователю. Во вложенной проверке скрытый
  сеанс показал 0 тиков CPU за 5 с и 29,4 МиБ RssAnon в простое.
- Запуск браузера из вложенного сеанса использует отдельный профиль.

## 2026-11-03 — Выпуск 0.11.1

- Ларвис может менять положение Dock и проверять результат в текущем сеансе через
  `GetDockEdge` и `SetDockEdge`. Feather применяет и сохраняет положение так же, как
  при смене через «Рабочий стол и Dock».
- Во вложенном сеансе проверили перенос Dock снизу налево, сохранение положения
  и отказ при недопустимом значении.

## 2026-11-03 — Выпуск 0.11.0

- `FEATHER_AUTOMATION=1` включает методы снимка окна, клика, прокрутки, клавиатуры
  и вставки текста. Снимок содержит только выбранное окно. Ввод привязан к фокусу и
  геометрии снимка, чтобы Ларвис мог работать с Wayland и XWayland приложениями.
  Методы описаны в [docs/API.md](docs/API.md).
- Файл `~/.config/feather-de/enable-automation` включает автоматизацию при обычном
  входе в сеанс. Параметр `FEATHER_AUTOMATION` имеет приоритет.
- Проверено во вложенном сеансе. Ларвис нашёл кнопку в «Заметках» по снимку,
  ввёл русский текст и подтвердил запись на новом снимке. Содержимое файла совпало
  с заданием. Тестовое GTK-приложение через XWayland получило вставку и клик.
  Ввод по использованному токену и в окно без фокуса отклонён.

## 2026-11-03 — Выпуск 0.10.0 (Claude)

- API рабочего стола `org.feather.Shell1` на сессионной шине D-Bus: окна, рабочие столы,
  Mission Control и Launchpad, приложения, звук и микрофон, яркость, ночной режим, тёмная тема,
  «Не беспокоить», медиа, снимок экрана, блокировка и сон. Через него рабочим столом управляет
  голосовой ассистент Ларвис. Описание — [docs/API.md](docs/API.md).
- Утилита `featherctl` для скриптов и горячих клавиш: `featherctl window list`,
  `featherctl volume +5`, `featherctl space 2` и другие.

## 2026-11-03 — API рабочего стола `org.feather.Shell1` и `featherctl` (Claude)

- **Что сделано.** Композитор обслуживает на сессионной шине интерфейс `org.feather.Shell1`
  (`/org/feather/Shell1`): окна (список, фокус, закрытие, свернуть, развернуть, полный экран,
  перенос на стол), рабочие столы, Mission Control и Launchpad, приложения из `.desktop`
  (список, запуск, активация), звук и микрофон с HUD мультимедийных клавиш, яркость, ночной
  режим, тёмная тема, «Не беспокоить», MPRIS (play/pause, следующий, предыдущий), снимок
  экрана с путём к файлу, блокировка и сон. Свойства `Version`/`CompositorVersion`, сигналы
  `WindowOpened`, `WindowClosed`, `FocusChanged`. Новый крейт `crates/feather-api` содержит
  типы (serde), ошибки `org.feather.Shell1.Error.*`, прокси на zbus и утилиту `featherctl`
  (добавлена в Makefile и `packaging/install.sh`). Описание, опасные методы (`CloseWindow`,
  `Suspend`), примеры `featherctl`/`busctl`/Python — [docs/API.md](docs/API.md).
- **Как устроено.** `src/api/server.rs` — свой поток `feather-api` с zbus. Метод превращается в
  `Call` и уходит в цикл через ограниченный calloop-канал (`try_send`). Цикл выполняет его
  существующими путями (`execute_shell_action`, `switch_space`, `activate_app`, `controls`,
  `apply_system_setting`, `mpris`) и отвечает через одноразовый канал. Снимок отвечает путём из
  потока кодирования (`take_screenshot_for`). Сигналы окон рассылаются из `refresh_focus()`.
  Под блокировкой экрана доступны только чтение, звук, медиа, блокировка и сон. Вложенный запуск
  занимает имя, только если оно свободно. `FEATHER_API_NAME` задаёт другое имя, `FEATHER_API=0`
  выключает сервис.
- **Почему.** Голосовому ассистенту Ларвису и скриптам нужен способ управлять рабочим столом
  без эмуляции ввода.
- **Как проверено.** `cargo build --release` без предупреждений. `cargo test -p feather-api`: 6
  тестов (подписи типов, имена ошибок, разбор команд `featherctl`).
  `dbus-run-session -- cargo test --release api:: -- --include-ignored`: 4 теста, включая
  каждый метод на настоящей шине с поддельным циклом. Живая проверка: вложенный
  `--windowed` под `dbus-run-session`, `FEATHER_DEBUG_INPUT_ONLY=1`, свой `XDG_CONFIG_HOME`,
  вызовы через `featherctl` и `busctl`. Работают все методы окон, столов, приложений и режимов,
  оба снимка (2880×1800 и 1600×1136 PNG), закрытие Wayland-окна, отказ `FocusWindow` под
  блокировкой, сон во вложенном режиме (только блокировка). Сигналы приходят по порядку.
  Громкость проверена на ±1 % с возвратом (`pactl`). Яркость (нет во вложенном режиме),
  микрофон (нет устройства) и медиа (нет плеера на изолированной шине) проверены только по
  ошибкам. Простой 0 тиков/5 с. RssAnon с API и без: 35,0 и 34,7 МиБ, +2–3 спящих потока. Рост
  RssAnon после панелей/снимков при трёх открытых окнах (46 → 55–57 МиБ) одинаков без API —
  это существующий пункт про арены malloc.

## 2026-11-02 — Выпуск 0.9.1 (Claude)

- Буфер обмена: композитор поддерживает протоколы `ext-data-control` и `wlr-data-control`.
  Заработали wl-copy/wl-paste и менеджеры буфера, а картинки, скопированные в программах вроде
  PhotoCraft, вставляются в ChatGPT и другие Wayland-программы.
- Файлы: текст в поле переименования, в поиске и в строке пути выделяется протяжкой мыши.

## 2026-11-02 — Буфер обмена: протоколы data-control (Claude)

- **Что сделано.** Композитор объявляет `ext_data_control_manager_v1` и
  `zwlr_data_control_manager_v1` (оба с primary selection, `src/main.rs`, `src/handlers.rs`):
  программы могут читать и задавать буфер без фокуса клавиатуры.
- **Почему.** Без них arboard (photocraft и другие Rust-программы) молча уходил в X11-буфер, и
  xwayland-satellite отказывал Wayland-программам в `image/png` — картинка, скопированная в
  photocraft, не вставлялась в ChatGPT. wl-copy/wl-paste и менеджеры буфера тоже не работали.
  Сохранение картинок ChatGPT идёт через `dialog.showSaveDialog` → портал FileChooser:
  проверено, что `SaveFile` доходит до бэкенда Пёрышка и открывает окно Файлов.
- **Как проверено.** `cargo build --release`; вложенный экземпляр (wayland-2,
  `FEATHER_DEBUG_INPUT_ONLY=1`): `wl-copy`/`wl-paste` — текст, PNG побайтно и primary
  selection, `WAYLAND_DEBUG` подтверждает `zwlr_data_control_manager_v1.get_data_device`.
  Отказы `set_selection` от окна без фокуса видны с
  `RUST_LOG=smithay::wayland::selection=debug`. Работающей сессии нужен перезапуск, а процессу
  портала (`feather-de --file-portal`, живёт с прошлого обновления) — перезаход.

## 2026-11-02 — Файлы: выделение текста протяжкой мыши (Claude)

- **Что сделано.** В поле имени при переименовании, в поиске и в строке пути («Перейти к
  папке») текст теперь выделяется протяжкой мыши с зажатой кнопкой. Нажатие запоминает поле и
  его геометрию (`text_drag`), движение расширяет выделение от точки нажатия, отпускание или
  новое нажатие заканчивают протяжку. Перерисовка — только когда выделение изменилось.
- **Почему.** Клик в поле лишь ставил каретку, а движение мыши поле не обрабатывало: выделить
  часть имени мышью было нельзя.
- **Как проверено.** Тест `search_and_rename_edit_selection_caret_and_mouse_in_both_views`
  дополнен протяжкой в поле имени (оба вида) и в поиске; `cargo test --release -p
  feather-files` — 35 тестов прошли.

## 2026-11-01 — Выпуск 0.9.0 (Claude)

- Диспетчер задач «Мониторинг системы» по Ctrl+Alt+Del, как в Windows: процессы с нагрузкой
  на ЦП и памятью, сортировка, поиск, «Снять задачу» (Delete; с Shift — сразу) и графики ЦП,
  памяти, диска и сети. Повторное Ctrl+Alt+Del поднимает уже открытое окно.
- В «Экран и питание» блокировку, гашение экрана и сон можно отложить на 2 или 5 часов.

## 2026-11-01 — Мониторинг системы по Ctrl+Alt+Del и сроки питания до 5 часов (Claude)

- **Что сделано.** Новая программа `feather-monitor` (каталог `monitor/`) — диспетчер задач в
  духе Windows, оформленный как «Мониторинг системы». Вкладка «Процессы»: имя, ЦП, память
  (RssAnon), PID, итоги ЦП/памяти в заголовках, подсветка «горячих» ячеек, сортировка по
  столбцам, поиск, «Все пользователи». «Снять задачу» (кнопка или Delete) шлёт SIGTERM и через
  3 с SIGKILL, если процесс с тем же временем старта ещё жив; с Shift — сразу SIGKILL. Для
  feather-de, systemd, dbus, pipewire, Xwayland и т. п. сначала спрашивает. Вкладка
  «Производительность»: графики ЦП, памяти, диска и сети за 60 с и сводки. Композитор:
  Ctrl+Alt+Del (и KP_Delete) поднимает уже открытое окно или запускает программу, пункт меню
  `🪶` «Мониторинг системы» делает то же; при отсутствии бинарника остаётся старое встроенное
  окно. Добавлено в Makefile, install/uninstall, `.desktop`, README, переводы на 5 языков.
- В «Экран и питание» к срокам блокировки/гашения/сна добавлены «Через 2 ч» и «Через 5 ч»;
  60 минут теперь подписаны «Через 1 ч».
- **Почему.** Пользователь попросил диспетчер задач как в Windows через Ctrl+Alt+Del и сроки
  питания длиннее часа.
- **Как проверено.** `cargo build --release` без предупреждений; `feather-monitor` — 6 тестов
  (выборка /proc видит себя с памятью и долей ЦП, завершение дочернего `sleep`, проверка
  повторно использованного PID, сортировка/поиск/выбор клавишами, подтверждение для
  feather-de, форматы чисел); `feather-ui` 18 тестов (шаблоны переводов); композитор —
  тесты power/settings/shortcuts (25). Отрисовка с живыми данными при 2,5× (светлая и тёмная
  темы): кадр ~9–15 мс, выборка /proc ~5 мс на 139 процессов. Живой запуск в сеансе: первый
  кадр 17 мс, RSS 33 МБ, ~5 % одного ядра при открытом окне (перерисовка раз в секунду),
  после закрытия — ничего. **Не проверено вживую:** само сочетание Ctrl+Alt+Del — нужен
  перезапуск композитора с новой сборкой.

## 2026-10-31 — Выпуск 0.8.1 (Claude)

- «Файлы» показывают ход распаковки: внизу окна карточка с полосой, «X из Y — осталось около
  N мин» и кнопкой ✕, как при копировании. Большой архив больше не распаковывается «молча».
- ✕ останавливает распаковку и убирает недоделанное; закрытие окна во время распаковки
  сначала спрашивает подтверждение.

## 2026-10-31 — «Файлы»: карточка прогресса распаковки (Claude)

- **Что сделано.** Распаковка архива показывает внизу окна такую же карточку, как копирование:
  «Распаковка «имя»», полоса, «X из Y — осталось около N» и кнопка ✕. `fsops::extract_with`
  запускает bsdtar/unar через `spawn`, раз в 100 мс читает `rchar` из `/proc/<pid>/io`
  (сколько байт архива прочитано) против размера архива или суммы томов RAR и убивает
  распаковщик при отмене; скрытая папка удаляется. Закрытие окна во время распаковки теперь
  спрашивает «Распаковка ещё не закончена» вместо того, чтобы молча бросить распаковщик.
- **Почему.** Пользователь распаковывал 5,7-гигабайтный zip с Lineage 2 (11,7 ГБ внутри),
  и ничего не происходило видимо: распаковка шла в скрытую папку, о ходе работы не говорило
  ничего, а ошибка мелькнула во всплывающей строке. Обе попытки в окне не удались; первая,
  вероятно, началась до того, как архив докачался (окно открыто в 14:30, архив дописан в
  14:33). Тот же код на целом архиве из терминала распаковывает его за 83 с.
- **Как проверено.** `cargo test -p feather-files` — 35 тестов, новый
  `extract_reports_progress_and_stops` (прогресс не превышает размер архива, отмена не оставляет
  ничего, кроме архива); прогон `extract_with` на L2Erica_ep.zip: прочитано 5 740 083 226 из
  5 756 407 392 байт; отладочный рендер карточки (`FEATHER_FILES_PREVIEW`); clippy чистый.

## 2026-10-31 — Выпуск 0.8.0 (Claude)

- «Файлы» распаковывают все распространённые архивы: кроме zip, 7z, rar и tar.* теперь
  одиночные gz, xz, bz2, zst, а также cab, arj, lzh, cpio и ace.
- Zip из Windows с русскими именами файлов распаковываются с правильными именами.
- Архив, открытый из другой программы (Telegram, Рабочий стол), сразу распаковывается рядом.
- «Упорядочить» по имени, типу, дате изменения или размеру — в меню по правому клику и кликом
  по заголовку колонки в виде списка.
- Диск без метки в боковой панели называется «Диск 249 ГБ», а не набором букв и цифр.

## 2026-10-31 — «Файлы»: все архивы и «Упорядочить» (Claude)

- **Что сделано.** Список архивов расширен: одиночные gz, xz, bz2, zst, lz, lzma, tar.lz,
  tar.lzma, cab, arj, lzh/lha, cpio, ace. Если bsdtar архив не прочитал, распаковку повторяет
  unar (вопрос о пароле остаётся за bsdtar). Zip из Windows с именами в CP866 распознаётся по
  центральному каталогу и распаковывается с правильными русскими именами. «Файлы» стали
  обработчиком архивов (`Exec=feather-files --open %F` и MIME-типы): архив, открытый из Telegram
  или с Рабочего стола, сразу распаковывается; «Показать в папке» по-прежнему только выделяет
  файл. «Упорядочить» по имени, типу, дате изменения и размеру — в меню пустого места (новая
  строка-заголовок раздела) и кликом по заголовку колонки списка со стрелкой направления.
  Диск без метки, подключённый udisks, больше не называется по UUID папки, а остаётся
  «Диск 249 ГБ».
- **Почему.** Пользователь заметил, что zip не распаковываются, и попросил распаковывать все
  архивы и добавить упорядочивание. Разбор показал: ассоциации zip в системе не было, и zip из
  Telegram только показывался в папке; одиночные .gz bsdtar не читает; Windows-zip давал имена
  из битых байтов. Распаковка внутри «Файлов» работала, но один `.apk` из `app-release.zip`
  легко было не заметить — рядом накопилось девять копий.
- **Проверка.** 34 теста «Файлов» прошли, новые: zip с CP866/UTF-8 без флага/с флагом,
  одиночный .gz через unar, сортировка по четырём ключам с папками сверху, заголовки колонок
  и меню. Настоящие zip пользователя распакованы функцией `extract` на копиях. Вид списка с
  меню проверен рендером.

## 2026-10-31 — Выпуск 0.7.1 (Claude)

- В тёмной теме Дока круглые и другие не квадратные значки (например, Chrome) больше не
  сливаются с фоном: у их плашки появилась тонкая светлая кромка, ярче сверху.

## 2026-10-31 — Док: светлая кромка тёмных плашек значков (Claude)

- **Что сделано.** Значки не квадратной формы (круглый Chrome и т. п.) лежат на нейтральной
  плашке-«сквиркле», как в Tahoe. В тёмной теме плашка стала чуть светлее (78→56 вместо
  72→52) и получила тонкую светлую кромку с градиентом: ярче сверху, как стеклянный край
  значков macOS. Толщина кромки — 1/64 размера значка (1–2,5 px). Значки-плитки
  (собственные квадратные значки программ) и светлая тема не изменились.
- **Почему.** Пользователь заметил, что в тёмном Доке значок Chrome сливается с фоном.
- **Проверка.** 152 теста композитора прошли, новый проверяет кромку тёмной плашки и
  неизменность светлой. Рендер настоящего значка Chrome «до/после» на тёмном фоне.

## 2026-10-31 — Выпуск 0.7.0 (Claude)

- «Файлы» видят все диски и флешки, а не только уже подключённые: клик подключает и
  открывает диск, кнопка ⏏ безопасно извлекает флешку, список обновляется сам. Для этого
  нужен udisks2 — apt поставит его сам.
- В Пункте управления появилась плитка «Сейчас исполняется»: трек, исполнитель, ⏮ ⏯ ⏭.
  Клик по названию возвращает окно плеера, если оно спряталось (как у Rhythmbox).
  Медиаклавиши Play/Pause, Next, Prev и Stop теперь работают.
- В строке меню появился значок звука: он сразу открывает громкость и выбор устройства.
  Значок Wi‑Fi больше не показывается на компьютерах без Wi‑Fi.
- По клику на часы над уведомлениями открывается календарь на месяц.

## 2026-10-31 — «Сейчас исполняется», значок звука и календарь (Claude)

- **Что сделано.** Новый `src/mpris.rs`: поток на сессионной шине следит за плеерами MPRIS2
  (NameOwnerChanged + PropertiesChanged, без опроса) и присылает снимок текущего. В Пункте
  управления появилась плитка «Сейчас исполняется»: трек, исполнитель, ⏮ ⏯ ⏭, клик по
  названию возвращает окно плеера (`Raise`). Медиаклавиши Play/Pause/Stop/Next/Prev
  управляют текущим плеером. В строке меню появился динамик (перечёркнут при mute): он
  открывает отдельную панель «Звук» под собой — громкость, mute, выходы, без плиток.
  Значок Wi‑Fi скрыт, если адаптера нет. В Центре уведомлений над историей — календарь
  на месяц с листанием. Попутно исправлено: нижние 43 px любой страницы Пункта управления
  перехватывали клики под кнопку настроек, хотя она есть только у Wi‑Fi и Bluetooth.
- **Почему.** Пользователь закрыл Rhythmbox во время воспроизведения: тот спрятал окно и
  играл дальше, повторное открытие mp3 окно не вернуло, а в Пёрышке не было ни MPRIS, ни
  медиаклавиш, чтобы его остановить или показать. Значок звука, скрытие Wi‑Fi на
  компьютере без адаптера и календарь попросил пользователь.
- **Проверка.** 151 тест композитора прошёл, новые: выбор текущего плеера, разбор
  Metadata, кнопки плитки, панель звука (без «назад», выходы в зоне клика), значки строки
  меню, сетка и листание календаря. На живой шине `fetch` прочитал Rhythmbox («Тяжелые
  Времена» — Цифей, CanRaise) и Chrome; Rhythmbox поставлен на паузу и поднят через MPRIS.
  Панель звука, плитка и календарь проверены рендером в PNG. Живой композитор не
  перезапускался — изменения заработают после обновления Пёрышка.

## 2026-10-31 — «Файлы»: диски и флешки в боковой панели (Claude)

- **Что сделано.** Раздел «Места» показывает все диски и флешки с файловой системой, а не
  только уже смонтированные в `/media`. Список читается из sysfs, базы udev и
  `/proc/self/mountinfo` (`fsops::volumes`); системные разделы, EFI, восстановление Windows и
  `UDISKS_IGNORE` скрыты. Клик по неподключённому диску вызывает `udisksctl mount` на рабочем
  потоке и открывает его; у подключённых через udisks — кнопка ⏏ (размонтировать и обесточить
  флешку). Фоновый поток ждёт в `poll` изменений `/run/udev/data` и POLLPRI `mountinfo` и
  присылает новый список, в простое работы нет. udisks2 добавлен в Recommends пакета.
- **Почему.** Пользователь заметил, что проводник не видит дисков и флешек: автомонтировщика
  в Пёрышке нет, а боковая панель показывала только уже смонтированные тома.
- **Проверка.** 31 тест `feather-files` прошёл, включая новые: разбор поддельных
  sysfs/udev/mountinfo и клики «подключить → открыть → извлечь → Домой». На реальной машине
  список совпал с `lsblk` (флешка WINRE, NTFS-диск, DATA в `/mnt/data`); флешка подключилась
  в `/run/media/<user>/WINRE` и отключилась теми же функциями. Отрисовка проверена в PNG.

## 2026-10-31 — Донаты: Boosty и CloudTips (Claude)

- **Что сделано.** `.github/FUNDING.yml` включает кнопку «Sponsor» на GitHub со ссылками на
  [Boosty](https://boosty.to/featheros) и [CloudTips](https://pay.cloudtips.ru/p/235b60f7).
  В README.md и README.en.md появился раздел «Поддержать проект». Те же ссылки — на сайте
  featheros.ru (блок «Поддержите Пёрышко») и в репозитории Пёрышко OS.
- **Почему.** Пользователь выбрал сервисы, которые выплачивают в России и работают с
  самозанятыми: GitHub Sponsors, Patreon и Ko-fi платят через Stripe/PayPal.
- **Проверка.** Обе страницы отвечают 200; блок на сайте проверен на 375 и 1440 px.

## 2026-10-31 — Лицензия GPL-3.0-or-later (Claude)

- **Что сделано.** В корне появился `LICENSE` с полным текстом GNU GPL v3. Во всех десяти
  крейтах рабочего пространства (`feather-de`, `feather-ui` и приложения) прописаны
  `license = "GPL-3.0-or-later"` и `repository`. В пакете `.deb` файл
  `/usr/share/doc/feather-de/copyright` вместо `License: none` указывает `GPL-3.0+` со ссылкой
  на `/usr/share/common-licenses/GPL-3`. Раздел «Лицензия» в README.md и README.en.md описывает,
  что покрывает GPL, а что сохраняет свои лицензии: шрифты (OFL/Apache), xwayland-satellite
  (MPL-2.0), зависимости.
- **Почему.** Лицензию выбрал пользователь: копилефт, как у GNOME, niri и COSMIC, чтобы
  распространяемые изменённые версии Пёрышка оставались открытыми. Тем же решением
  лицензирован репозиторий Пёрышко OS.
- **Проверка.** `cargo metadata`: лицензия видна у всех 10 крейтов. Все ~350 зависимостей
  разрешительные (MIT, Apache-2.0, BSD, Zlib, ISC, Unicode-3.0, одна с вариантом LGPL-2.1+)
  и совместимы с GPL-3.0; несвободных или GPL-несовместимых нет.

## 2026-10-31 — Выпуск 0.6.3 (Claude)

- «Файлы» распаковывают архивы RAR, в том числе RAR5 и многотомные (`имя.part1.rar`).
  Нужную программу `unar` apt поставит сам.
- Для зашифрованных RAR, zip и 7z «Файлы» спрашивают пароль; при неверном просят ещё раз.
- Распаковка zip с паролем больше не зависает.

## 2026-10-31 — Пароль для зашифрованных архивов в «Файлах» (Claude)

- **Что сделано.** Если архиву нужен пароль, Файлы показывают окно в стиле macOS «Введите пароль
  для «…»» с полем из точек. Поле общее, из `feather-ui`. Скопировать или вырезать пароль из него
  нельзя, вставить можно. После «Распаковать» или Enter распаковка снова идёт в фоне: unar
  получает пароль через `-p`, bsdtar (zip) — через `--passphrase`. Зашифрованный 7z libarchive
  не расшифровывает, его отдаём unar. При неверном пароле окно появляется снова с красной строкой
  «Неверный пароль. Попробуйте ещё раз.», Escape или «Отменить» стирают введённое.
- **Пароль.** Хранится в `Zeroizing<String>`, переходит в поток распаковки перемещением
  (`Effect::Extract(путь, Some(пароль))`), не печатается в Debug и стирается, как только
  распаковка закончилась. Ограничение: пока работает unar или bsdtar, пароль виден в их
  командной строке (`/proc/PID/cmdline`). Иначе передать его этим программам нельзя.
- **Заодно исправлено.** На зашифрованном zip без пароля bsdtar раньше не останавливался:
  он печатал «Enter passphrase:» и читал пустой stdin без конца, поток распаковки так и висел.
  А при запуске Файлов из терминала bsdtar спрашивал пароль в этом терминале. Теперь он
  запускается через `setsid` и с stdin только на запись, поэтому сразу выходит с «Couldn't read
  passphrase», и Файлы спрашивают пароль сами.
- **Проверка.** Новый тест `encrypted_archives_ask_for_a_password` собирает zip с паролем
  (bsdtar, ZipCrypto) и, если есть `7z`, 7z с зашифрованным заголовком. Без пароля тест ждёт
  «нужен пароль», с неверным — «неверный пароль», с верным — распакованный файл, и проверяет,
  что временных папок не осталось. Тест `encrypted_archive_asks_for_a_password_and_unpacks_again`
  проверяет логику повтора в `app.rs`: ошибка «нужен пароль» → окно → ввод, вставка и запрет
  копирования → `Effect::Extract` с паролем, который не виден в Debug. Затем: неверный пароль →
  повторный запрос, Escape стирает поле, другие ошибки только сообщаются, чужое окно
  подтверждения не заменяется. Тесты проходят с unar (копия из `.deb`, `FEATHER_UNAR`) и без
  него. Само окно проверено отрисовкой в PNG. На настоящем RAR5 с паролем не проверял: WinRAR
  здесь нет, а unar на этой машине не установлен.

## 2026-10-31 — Распаковка RAR в «Файлах» (Claude)

- **Почему не работало.** `.rar` уже отдавался bsdtar, но libarchive плохо читает RAR5:
  на архиве пользователя (150 МБ) распаковка висела больше 5 минут, на другом (820 МБ)
  падала с «Can't decompress an entry marked as a directory». Зашифрованные RAR libarchive
  не поддерживает совсем, а у 7z из Ubuntu нет RAR-кодека (`7zip-rar` лежит в multiverse).
- **Что сделано.** RAR распаковывает `unar` (пакет `unar`, свободный, universe: есть и в 24.04,
  и в 26.04). Он справился с теми же архивами за 5 и 41 с. Без unar Файлы, как раньше, пробуют
  bsdtar и подсказывают поставить unar. Многотомные `имя.partN.rar` распаковываются с первого
  тома, по какому бы ни щёлкнули, а папка получает имя без `.partN`. Распаковка по-прежнему идёт
  в фоновом потоке, во временную скрытую папку. Ошибки выводятся по-русски: «Архив защищён
  паролем», «Архив повреждён», «Архив повреждён или не хватает одной из его частей» (если тома
  не хватает, unar молча пропускает файл и выходит успешно), «…это не архив».
  Ввод пароля пока не сделан.
- **Пакет.** `unar` добавлен в `Depends` deb-пакета (Файлы вызывают его сами, как bsdtar; с
  зависимостями около 20 МБ), в `install-ubuntu.sh` и в `optdepends` PKGBUILD (`unarchiver`).
- **Проверка.** Тест `rar_unpacks_with_volumes` сам собирает несжатые RAR5: обычный архив с
  папкой и кириллицей, два тома с файлом, разрезанным пополам, и битый архив. Он проверяет
  распаковку, двойной щелчок по второму тому, нехватку тома и тексты ошибок. С unar
  (`FEATHER_UNAR=…`) и без него, только через bsdtar, тест проходит. `cargo build --release`
  собирается без предупреждений, `dbus-run-session -- cargo test --release --workspace`
  проходит целиком. На этой машине unar ещё не установлен: проверял копией из `.deb` Ubuntu.

## 2026-10-31 — Выпуск 0.6.2 (Claude)

- Программы автозапуска (например, MouseVPN) стартуют после ввода пароля, а не на экране
  входа: раньше после выхода и повторного входа они могли не запуститься.
- Если программа не открывается, причина остаётся в журнале: вывод программ пишется в
  `~/.local/state/feather-de/apps.log`, запуски и ранние выходы — в `drm.log`. Если у
  запущенной программы через 20 с нет окна, в `drm.log` записывается, на чём висят её
  процессы. Это нужно, чтобы найти, почему после выхода и входа не открываются Chrome,
  Claude и Telegram: этот сбой ещё не исправлен.
- Bluetooth: зависшие наушники, которые не удавалось подключить заново, теперь можно
  «Забыть», а затянувшееся «Подключение…» — отменить.

## 2026-10-31 — Автозапуск после пароля и журнал запусков программ (Claude)

- **Разбор повторного сбоя.** 31.10 в 04:00 при выходе работала ещё 0.6.0: 0.6.1 поставили
  через apt за 5 с до выхода, а уже запущенный процесс выполнял старый код, поэтому
  `end_sessions` в этом выходе не участвовал. По журналу Telegram и Chrome закрылись сами
  при обрыве Wayland, но процессы сеанса 1 освободили `session-1.scope` только к 04:00:54,
  через 4 с после старта нового Пёрышка. В `drm.log` ни в одном из трёх неудачных входов
  (30.10 05:44, 15:44, 31.10 21:00 UTC) нет запуска xwayland-satellite, после перезагрузки
  он есть всегда. Почему остальные программы не открылись, по журналам не установить:
  их вывод уходил в `/dev/null`. Гипотеза о зависшем `xdg-desktop-portal` не подтвердилась:
  при симуляции выхода и входа на отдельной шине (`dbus-run-session`) портал заново поднял
  GTK-бэкенд за 0,08 с.
- **Автозапуск — только после ввода пароля** (`maybe_launch_autostart`, вызов из
  `unlock_session`). Раньше программы входа стартовали, пока экран входа ещё ждал пароль,
  то есть пока программы прошлого сеанса ещё завершались. Программа с одним экземпляром
  (MouseVPN) отдавала себя умирающему экземпляру и выходила. Как в macOS, объекты входа
  теперь запускаются после входа.
- **Журнал запусков.** Вывод запущенных программ пишется в
  `~/.local/state/feather-de/apps.log`, журнал прошлого входа сохраняется как `apps.log.old`.
  В `drm.log` попадают «Запуск: …», ошибка `spawn` и выход программы в первые 15 с: с кодом
  (WARN) или успешный (INFO, обычно это передача окна уже работающему экземпляру). Если
  после входа снова ничего не откроется, причина будет в этих журналах. Добавлен
  `FEATHER_DEBUG_UNLOCK=<мс>` для проверки входа.
- **Сторож запуска.** Пользователь уточнил: после выхода и входа не открываются Chrome, Claude
  и Telegram — все три работали в момент выхода и держат один экземпляр; «похоже, что-то
  зависает». Запуск из Дока, Launchpad или Spotlight (`spawn_wayland_app` возвращает pid,
  он же лидер сеанса программы) ставит один таймер на 20 с (`watch_launch`). Если ни одно
  новое окно не принадлежит процессу этого сеанса (учётные данные клиента Wayland →
  `process::session_of`), в `drm.log` пишется WARN со списком «pid имя состояние wchan»
  (`process::describe_session`): видно, ждёт ли программа FUSE, ответ D-Bus или futex.
  В простое работы не прибавилось. Для проверки `FEATHER_DEBUG_LAUNCH="cmd1|cmd2"`.
- Проверено: `cargo build --release` без предупреждений; `dbus-run-session -- cargo test
  --release --workspace` — 239 тестов прошли. Вложенный запуск `--login --autostart "sleep
  3031 & echo … >&2; exit 3"` с `FEATHER_DEBUG_UNLOCK=6000 FEATHER_DEBUG_QUIT=10000`:
  на экране входа `sleep` не запущен, он стартует сразу после разблокировки, ранний выход
  с кодом 3 записан в журнал, вывод программы — в `apps.log`, при выходе программа сеанса
  завершена. `FEATHER_DEBUG_LAUNCH="sleep 3041|foot"`: через 20 с WARN только для `sleep`
  (`sh do_wait; sleep hrtimer_nanosleep`), `foot` с окном не упомянут, при выходе завершено 4
  процесса. Настоящий выход и вход на DRM не проверялись.

## 2026-10-30 — Bluetooth: «Забыть» для зависших устройств и отмена подключения (Claude)

- **Наушники нельзя было забыть.** Если BlueZ помнит устройство как доверенное (`Trusted`), но
  сопряжение потеряно (`Paired = false`, так случилось с CMF Buds Pro 2 у пользователя), оно
  попадало в «Другие устройства» без кнопки «Забыть», а worker отклонял `ForgetBluetooth`
  («уже удалено»). Повторно сопрячь такие наушники не выходило. Теперь любое запомненное
  устройство (сопряжённое, доверенное или подключённое, `BtDevice::remembered`) показано в
  «Мои устройства» со статусом «Требуется повторное сопряжение» и забывается через
  `org.bluez.Adapter1.RemoveDevice`.
- **«Подключение…» без конца.** Интерфейс снимал этот статус только по обновлению от worker'а,
  а оно уходило лишь при изменении состояния BlueZ, и кнопка в настройках была неактивной.
  Теперь после каждого действия worker присылает состояние, а пока идут `Pair`/`Connect`, он
  продолжает читать команды (`connect_cancellable`): «Отменить» (в настройках или повторное
  нажатие в Пункте управления), «Забыть» или выключение Bluetooth прерывают попытку через
  `CancelPairing` + `Disconnect`, остальные команды ждут в очереди. Цикл событий не
  блокируется, вызовы D-Bus по-прежнему только в потоке `feather-bluetooth`.
- Проверено: `cargo build --release` без предупреждений; `dbus-run-session -- cargo test
  --release --workspace` — 239 тестов прошли, в том числе новый
  `private_bus_forget_trusted_unpaired_device_cancels_pending_pairing` (mock BlueZ: `Pair`
  висит, «Забыть» отменяет его и удаляет устройство) и дополненные тесты страниц. Сквозной
  `bench/bluetooth-settings-check.py` и настоящие наушники не проверялись.

## 2026-10-30 — Выпуск 0.6.1 (Claude)

- После выхода из Пёрышка и повторного входа снова запускаются Telegram, MouseVPN и другие
  программы с одним экземпляром: при выходе Пёрышко закрывает запущенные из него программы,
  а не оставляет их работать без экрана.

## 2026-10-30 — После выхода и входа программы снова запускаются (Claude)

- **После выхода из Пёрышка и повторного входа не запускались Telegram, MouseVPN и другие
  программы с одним экземпляром.** С 0.4.2 программы запускаются в собственном сеансе
  (`setsid`, чтобы Electron не переключал консоль), и при выходе Пёрышка ядро больше не
  посылало им SIGHUP от его терминала. Telegram и VPN-клиент жили дальше без дисплея, а
  новый запуск только передавал окно этому экземпляру. Теперь Пёрышко запоминает сеансы
  запущенных программ (`feather_ui::process::remember_session`: Dock, Launchpad, Spotlight,
  автозапуск, xwayland-satellite) и при выходе завершает их: SIGTERM, через 1,5 с SIGKILL
  оставшимся (`end_sessions`). Лидер сеанса сверяется по времени запуска, чтобы не тронуть
  чужой процесс с повторно выданным номером. Работы в простое не прибавилось.
- Проверено: тест `logout_ends_the_sessions_of_started_programs`; вложенный запуск с
  `--autostart "sleep 3017 & sleep 3018"` и выходом через действие меню
  (`FEATHER_DEBUG_QUIT=4000`) — «завершено программ сеанса: 3», ни одного `sleep` не
  осталось. Выход и вход в настоящей сессии не проверялись.

## 2026-10-30 — Выпуск 0.6.0 (Claude)

- **Магазин программ.** Новая программа «Магазин» в Доке и Launchpad: подборка на главной,
  разделы, поиск, страница программы с описанием. Установка и удаление в один щелчок,
  пароль спрашивает Пёрышко; перед удалением Магазин предупреждает, если вместе с
  программой уйдут другие пакеты. Нужны пакеты `packagekit` и `appstream` (в Ubuntu
  Desktop и Пёрышко OS они уже есть).

## 2026-10-30 — Магазин программ (`feather-store`) (Claude)

- **Новая программа «Магазин».** Свой каталог программ вместо чужого GNOME Software:
  боковая панель с поиском и разделами (Главная, Интернет, Офис, Графика и фото, Музыка
  и видео, Игры, Разработка, Образование и наука, Утилиты, Система, Установленные),
  сетка карточек со значками и кнопкой «Установить»/«Открыть», страница программы с
  описанием и сведениями (разработчик, лицензия, пакет, сайт). На главной — «Подборка
  Пёрышка»: выбор редакции и игры. Ввод с клавиатуры в любом месте начинает поиск.
- **Каталог** — метаданные AppStream (DEP-11), которые apt скачивает вместе со списками
  пакетов (`/var/lib/swcatalog`, значки рядом). Разбор свой, без YAML-библиотеки: 2215
  программ Ubuntu 26.04 за 0,24 с на фоновом потоке; бэкпорты не показываются, -updates
  и -security заменяют записи выпуска.
- **Установка и удаление через PackageKit** (D-Bus, `zbus`): пароль спрашивает агент polkit
  Пёрышка, прогресс и состояние («Загрузка…», «Установка…») — из сигналов транзакции.
  Перед удалением — пробный прогон: если вместе с программой уйдут другие пакеты, Магазин
  показывает их и просит подтвердить («Удалить всё»). Устаревшие списки пакетов
  обновляются сами и установка повторяется один раз. Ошибки — понятным текстом (нет сети,
  идёт другая установка, нет места). Одна операция за раз; окно можно закрыть — PackageKit
  доведёт её до конца.
- Значки грузятся лениво на рабочем потоке, только для показанных карточек. Возврат к окну
  перечитывает список установленного (`dpkg-query`), если ставили из терминала.
- Регистрация: `feather-store.desktop` (обработчик `appstream://`), значок-сумка в оболочке
  (`IconKind::Store`), закреплён в Доке; `feather-store <id>` открывает страницу программы.
  В Recommends пакета `feather-de` добавлены `packagekit` и `appstream`. Переводы строк на
  5 языков. `FontSystem::ellipsize_raw` стал публичным (названия программ не переводятся).
- Проверено: `cargo build --release` без предупреждений, все тесты workspace; 7 тестов
  `feather-store` (разбор DEP-11 и описаний, поиск, навигация, установка/ошибка/удаление
  с подтверждением); на настоящем PackageKit — поиск пакета и пробное удаление
  `gnome-software` (показал два плагина, система не изменена); снимки всех экранов в
  светлой и тёмной теме; окно во вложенном Пёрышке при масштабе 2×. Настоящая установка
  с паролем пока не проверялась.

## 2026-10-30 — Выпуск 0.5.0 (Claude)

- Свёрнутые окна, окна на других рабочих столах и под полноэкранной игрой больше не
  рисуются впустую на частоте экрана: браузер с видео в Dock не грузит процессор и
  видеокарту, игре достаётся больше.
- Увеличение значков Dock при наведении считает видеокарта — движение мыши по Dock легче.
- Видео и анимации в Chromium, Firefox и mpv идут ровнее: программы узнают точное время
  показа своего кадра (`wp_presentation`).
- Меньше задержка: кадр собирается перед самым обновлением экрана, и свежий кадр программы
  успевает в него. Если заметите рывки — `FEATHER_RENDER_DEADLINE=0` возвращает прежнее.
- Несколько мониторов с разной частотой больше не тормозят друг друга.
- В простое Пёрышко просыпается раз в минуту, а не каждую секунду.

## 2026-10-30 — Аудит скорости: скрытые окна, Dock на GPU, wp_presentation, кадры по мониторам (Claude)

- **Скрытые окна больше не рисуют на частоте экрана.** Обратные вызовы кадра уходили всем
  окнам — свёрнутым, на других столах, под полноэкранной игрой и под Launchpad. Теперь
  сцена запоминает, какие окна нарисовал каждый выход (`shown_windows`), и вызовы сразу
  получают только они. Скрытые — раз в секунду по одноразовому таймеру, который ставится,
  только пока у такого окна ждёт вызов (клиент не зависает, простой остаётся нулевым).
  Окно без первого буфера считается показанным.
- **Увеличение Dock на GPU.** Иконки, которые при наведении меняют размер, раньше
  бикубически масштабировались на CPU в буфер полки при каждом движении курсора (0,5–1 мс
  на иконку в 4K). Теперь это отдельные текстуры из готового изображения 64/192/320 px,
  размер задаёт GPU; на CPU остаются полка, точки и подпись. Текстуры загружаются один раз
  и освобождаются, когда ничего не увеличено. Нет готового изображения — прежний путь;
  ошибка загрузки — прежний путь до конца сеанса.
- **`wp_presentation`** (P0 из SPEC): Chromium, Firefox и mpv узнают, когда и на каком
  vblank показан их кадр. В DRM обратная связь едет вместе с кадром в `queue_frame` и
  отвечается временем переворота из ядра (`HwClock | HwCompletion | Vsync`, ZeroCopy при
  прямом выводе, переменная частота при VRR); во вложенном режиме — при submit.
- **Каждый монитор в своём темпе.** Раньше один `frame_pending` на все выходы: быстрый
  монитор ждал vblank медленного. Теперь у выхода свой признак `dirty`, рендерятся только
  свободные, а обратные вызовы после кадра получают окна тех выходов, что поставили кадр;
  окна выхода с пустым кадром — по таймеру простоя 16 мс, тоже только этого выхода.
- **Кадр собирается перед vblank, а не сразу после него** (DRM, без VRR). Срок — за
  2 × недавняя худшая стоимость кадра + 1 мс, но не меньше 4 мс и четверти периода; коммит
  клиента, пришедший в середине периода, успевает в ближайший кадр. Под блокировкой срок
  не действует. Отключается `FEATHER_RENDER_DEADLINE=0`.
- Мелочи: обои помечены непрозрачными (экран под ними не очищается); секундный таймер
  обслуживания в простое просыпается к смене минуты и снова идёт раз в секунду при
  уведомлениях, открытых меню (полноэкранный буфер освобождается вовремя), своих окнах,
  блокировке и записи экрана, а также после сна системы.
- Проверено: release без предупреждений; `dbus-run-session -- cargo test --workspace` — все
  прошли (композитор 144), новые тесты GPU-иконок Dock и срока кадра. Вложенно ×2 с
  Chrome на `bench/anim.html` (`FEATHER_DEBUG_FRAMES`): 61 коммит/с → свёрнуто 1/с →
  восстановлено 60/с; при наведении 3 иконки на GPU, после ухода 0 текстур; снимок
  просмотрен. Простой без клиентов: 0 тиков/5 с, RssAnon 33,3 МиБ. Ревью Gemini 4 Argon (три прохода, один пустой по тайм-ауту): подтвердилось и
  исправлено — таймер простоя раздавал вызовы окнам всех мониторов; остальное не подтвердилось.
  Своя находка при перечитывании: под блокировкой выходы помечались грязными на каждом
  dispatch (холостые кадры ~60/с) — исправлено до проверки. **В настоящей
  DRM-сессии не проверялось:** срок кадра, wp_presentation с временем ядра и несколько
  мониторов принимает пользователь.

## 2026-10-30 — Выпуск 0.4.2 (Claude)

- Запуск Codex, Antigravity, Chromium и других Electron-приложений больше не блокирует
  экран: программы запускаются в своём сеансе и не могут переключить консоль.

## 2026-10-30 — Запуск Electron-приложений больше не блокирует экран (Claude)

- **При запуске Codex, Antigravity и Chromium экран блокировался.** Программы из Dock,
  Launchpad и Spotlight запускались в сеансе процесса Пёрышка и наследовали его
  управляющий терминал — tty7. Ядро разрешает переключать VT через управляющий терминал, и
  при старте Electron-приложения на ~80 мс включалась tty6 (в журнале `Started
  getty@tty6.service` в ту же секунду, что `app-org.chromium.Chromium-*.scope`). logind
  приостанавливал DRM-сеанс, а Пёрышко при смене VT блокирует экран — приходилось вводить
  пароль. Теперь `feather_ui::process::new_session` делает `setsid()` в дочернем процессе:
  у программы свой сеанс и нет терминала. Применено к запуску приложений
  (`spawn_wayland_command`), терминала из Настроек и xwayland-satellite (X-программы
  тоже); короткие служебные утилиты (pactl, gsettings, ffmpeg) не менялись.
- Проверено: тест `programs_start_in_their_own_session_without_a_terminal` (свой сеанс,
  tty_nr = 0), все тесты workspace, сборка без предупреждений. На живом сеансе не
  проверялось: нужна установка новой версии и перезаход.

## 2026-10-30 — Выпуск 0.4.1 (Claude)

- Значок только что установленной программы появляется в Dock и Launchpad сразу, без
  выхода из сеанса, даже если программа положила его в новую папку темы значков.
- Файлы: контекстное меню расширяется под длинные пункты, а слишком длинное имя в
  «Сжать «…»» обрезается многоточием и больше не вылезает за край.

## 2026-10-30 — Значки новых программ без перезахода, длинные имена в меню Файлов (Claude)

- **Значок программы не появлялся до перезахода**, если она положила его в папку темы,
  которой ещё не было (первая `~/.local/share/icons/hicolor/512x512/apps` — так было с
  Antigravity). Загрузчик значков составлял список папок тем один раз за сеанс и помнил
  ненайденные имена. Теперь при каждой смене списка программ (inotify на папках .desktop)
  счётчик `icons::rescan_icon_dirs` растёт: загрузчик в потоке растра заново составляет
  список папок и забывает найденные пути, а счётчик входит в `IconKey`, поэтому запасная
  картинка из кэша не отвечает за новый ключ, и опоздавший результат старого поиска не
  подменяет новый. В простое работы не прибавилось.
- **Файлы: длинное имя вылезало за контекстное меню** («Сжать «очень-длинное-имя…»).
  Меню теперь шире по самому длинному пункту (220–340 пт), имя в «Сжать «…»» обрезается
  многоточием внутри кавычек, а любой пункт при отрисовке — по ширине меню.
- Проверено: тесты `new_programs_list_icon_folders_again` и `long_names_fit_the_menu`, все
  тесты workspace, `cargo build --release` без предупреждений. Вживую не проверялось.

## 2026-10-30 — Выпуск 0.4.0 (Claude)

- Файлы: «Открыть с помощью…» в контекстном меню файла — список программ, которые умеют
  открывать этот тип файла (по .desktop и MIME-базе системы, включая Snap и Flatpak), и
  запуск выбранной.

## 2026-10-30 — Файлы: «Открыть с помощью…» (Claude)

- В контекстном меню одного файла (не папки, не в Корзине) появился пункт «Открыть с
  помощью…». Щелчок заменяет меню на месте списком программ, которые умеют открывать этот
  тип; выбор запускает программу с файлом. Раньше файл открывался только программой по
  умолчанию (свои программы Пёрышка или `xdg-open`).
- Новый модуль `files/src/openwith.rs`: тип файла по `mime/globs2` (вес, длина шаблона,
  флаг `cs`), а без совпадения — по первым 512 байтам (текст / двоичный); родители типа из
  `subclasses` (text/x-rust → text/plain) и синонимы из `aliases`. Программы — `.desktop` из
  XDG_DATA_DIRS (плюс Snap и Flatpak) с `MimeType=`; без `Terminal=true`, `Hidden=true`,
  отсутствующего `TryExec`. Порядок: `[Default Applications]` и `[Added Associations]` из
  mimeapps.list, затем точный тип раньше родительского, программы Пёрышка первыми, дальше
  по имени; `[Removed Associations]` учитываются. Коды `Exec=` (%f %F %u %U %i %c %k %%)
  раскрываются, без кода путь дописывается в конец.
- Базу читают только при первом «Открыть с помощью» (≈2 мс на этой машине), потом держат и
  перечитывают, лишь если изменилась папка applications или mimeapps.list — в простое
  работы нет. Длинное имя программы обрезается многоточием, список не выходит за окно.
- Проверено: тесты `programs_for_a_file_default_first_then_by_type`, `exec_field_codes`,
  `open_with_lists_programs_for_the_file_in_place_of_the_menu` (25 тестов Файлов прошли),
  `cargo build --release` всего workspace без предупреждений; на системной базе списки для
  png/pdf/html/txt/mp3/mp4/docx правильные. Вживую в сеансе меню не проверялось.

## 2026-10-30 — Выпуск 0.3.2 (Claude)

- Файлы: переименование медленным щелчком по имени выделенного объекта (как в Finder) и
  Ctrl+C/X/V в полях имени, пути и поиска, в том числе в русской раскладке.

## 2026-10-30 — Файлы: переименование медленным щелчком, Ctrl+C/X/V в поле имени (Claude)

- **Щелчок по имени выделенного файла не открывал переименование.** Переименование
  начиналось при отпускании кнопки, только если кнопку держали дольше двойного щелчка
  (`last_click` ставится при нажатии) — обычный щелчок короче. Теперь как в Finder: щелчок
  по имени уже выделенного объекта ставит таймер на 0,7 с (`rename_at`, calloop-таймер
  `arm_rename_timer`); второй щелчок (двойной — открыть), любая клавиша или другой щелчок его
  отменяют. Перетаскивание сбрасывает нажатие, как и раньше.
- **Ctrl+C/X/V в поле имени, пути (Ctrl+L) и поиска** ничего не делали: TextInput не знал о
  буфере обмена. Теперь `Effect::CopyText` отдаёт выделенный текст системному буферу
  (text/plain;charset=utf-8, UTF8_STRING, text/plain), `Effect::PasteText` читает текст из
  буфера (свой — сразу, чужой — через канал в потоке) и вставляет первую строку. Сочетания
  по физической клавише — работают и в русской раскладке.
- Проверено: тест `slow_click_on_the_name_renames_and_the_field_uses_the_clipboard` в обоих
  видах (иконки и список) — первый щелчок только выделяет, второй медленный переименовывает
  после паузы, двойной не переименовывает; Ctrl+С/Ч/М в русской раскладке; вставка в поиск
  сразу фильтрует. Вживую в сеансе не проверялось.

## 2026-10-30 — Выпуск 0.3.1 (Claude)

- Установка одной командой (`curl -fsSL https://zumka1991.github.io/feather-de/install.sh | bash`),
  .deb сам подключает репозиторий, метапакет `feather-desktop` с программами как в Ubuntu
  Desktop, xwayland-satellite внутри пакета (X11-программы), запуск AppImage из Файлов.
  Уже установленному Пёрышку: `sudo apt update && sudo apt upgrade`, набор программ —
  `sudo apt install feather-desktop`.

## 2026-10-30 — Метапакет feather-desktop: программы как в Ubuntu Desktop (Claude)

- Система на Пёрышке выглядела «кастрированной»: кроме своих программ и Firefox — ничего.
  Новый метапакет `feather-desktop` (Architecture: all, собирает `build-deb.sh`) зависит от
  `feather-de` и рекомендует набор из `packaging/desktop-set.list`, как в Ubuntu Desktop 26.04
  без GNOME-оболочки: LibreOffice (Writer, Calc, Impress, русский), Showtime, Rhythmbox,
  Snapshot, магазин GNOME Software с Snap, «Программы и обновления», Диски, Resources,
  Baobab, Символы, Transmission, печать (CUPS) и сканер, gnome-keyring, gvfs, udisks2,
  upower, power-profiles-daemon, fwupd, ubuntu-drivers, unattended-upgrades, avahi, кодеки
  GStreamer, Qt Wayland, тема Yaru для GTK-программ, Liberation, орфография, 7zip, exFAT,
  libfuse2. То, что Пёрышко умеет само, не дублируется. Всё в Recommends: программу можно
  удалить, не снося метапакет; новые программы набора приходят с `apt upgrade`.
- `get.sh` ставит `feather-desktop` (`--minimal` — только Пёрышко); `publish-apt.sh` публикует
  оба пакета (свой пул и «последние N» у каждого); образ Пёрышко OS ставит метапакет и его
  Recommends (feather-os `tools/install-desktop.sh`).
- Файлы: проверка «скачанный AppImage без бита исполнения запускается» на настоящем процессе.

## 2026-10-30 — Установка одной командой, .deb подключает репозиторий, X11 и AppImage из пакета (Claude)

- **`curl -fsSL https://zumka1991.github.io/feather-de/install.sh | bash`** (`packaging/get.sh`,
  CI кладёт его на Pages): подключает репозиторий (ключ сверяется с отпечатком), ставит пакет
  с Recommends и запускает `setup-desktop`. Работает и через `| sudo bash` (экран входа — для
  `SUDO_USER`). Сборка из исходников (`install-ubuntu.sh`) осталась для разработки.
- **`setup-desktop`** (`packaging/setup-desktop.sh` → `/usr/libexec/feather-de/setup-desktop`):
  языковые пакеты, локали, greetd с экраном входа Пёрышка, графическая загрузка и сеть под
  NetworkManager — вынесено из `install-ubuntu.sh`, теперь общее для пакета и исходников.
- **.deb сам подключает репозиторий, как Chrome:** ключ в `/usr/share/keyrings/feather-de.asc`,
  postinst пишет `/etc/apt/sources.list.d/feather-de.sources`, если репозиторий ещё не подключён
  (ISO, инструкция с сайта, get.sh); purge убирает. Постоянная ссылка на пакет:
  `releases/latest/download/feather-de_amd64.deb`; страница на Pages переписана.
- **X11-программы в установке из пакета:** xwayland-satellite (в Ubuntu 26.04 его нет) входит
  в .deb как `/usr/libexec/feather-de/xwayland-satellite`, композитор ищет его там первым.
  До этого пакет и ISO оставались без Wine/Steam/старых программ.
- **AppImage из Файлов не запускался:** уходил в xdg-open, а тот не знает, чем открыть
  `application/x-executable`. Теперь Файлы запускают `.AppImage` сами (свежескачанному ставят
  бит исполнения), без libfuse2 — через `APPIMAGE_EXTRACT_AND_RUN=1`; `libfuse2t64` добавлен в
  Recommends и в `install-ubuntu.sh`.
- Скилл выпуска `.claude/skills/release/SKILL.md` (`/release`) и проверка пакета в чистой
  Ubuntu без root: `packaging/test-install-chroot.sh пакет.deb` (mmdebstrap).
- Проверено: test-install-chroot.sh в чистой Ubuntu 26.04 с Recommends — .deb подключил
  репозиторий и purge его убрал; get.sh поставил пакет, greetd на пользователя, graphical.target,
  ru_RU.UTF-8, сеть под NetworkManager. Тесты Пёрышка 141, Файлов 20 (новый — AppImage без FUSE).

## 2026-10-30 — Выпуск 0.3.0 (Claude)

- В APT-репозитории: Electron/Chromium в родном Wayland, бикубическое растягивание старых
  программ, `.deb` из браузера (`desktop-file-utils`), проверка совместимости в установщике,
  архиватор в Файлах, Ctrl+буква в русской раскладке. Новые зависимости пакета
  (`desktop-file-utils`, `shared-mime-info`, `libarchive-tools`) apt поставит сам.

## 2026-10-29 — Codex в Wayland, чёткое растягивание, .deb из браузера, архиватор, Ctrl в русской раскладке (Claude)

- **Codex/ChatGPT, Chrome, VS Code и другие Electron/Chromium-программы** шли через XWayland
  и на HiDPI растягивались в «кубики»: новые Electron больше не читают
  ELECTRON_OZONE_PLATFORM_HINT. При запуске Пёрышко узнаёт такую программу по
  `chrome_100_percent.pak` и `resources.pak` рядом с её исполняемым файлом (или уровнем
  выше) и добавляет `--ozone-platform=wayland --enable-wayland-ime`. Shell-конструкции и уже
  заданный флаг не трогаются. Проверено вживую: ChatGPT 26.1023 с флагом подключается только
  к wayland-1.
- **Растянутые окна (старые X-программы при «Увеличивать Wine и старые приложения»)** шейдер
  окон теперь выбирает бикубически (Catmull-Rom за 9 билинейных выборок, без ореолов) вместо
  билинейного: текст резче, без зубцов. Включается только при увеличении больше 1,2×;
  развёрнутые X-окна тоже идут через шейдер (радиус 0), полноэкранные сохраняют прямой вывод.
- **.deb из браузера: «не найдено приложений».** На Ubuntu Server нет `desktop-file-utils`,
  `update-desktop-database` не запускался, и без `mimeinfo.cache` порталы не видели
  «Установку программ». Теперь `desktop-file-utils` и `shared-mime-info` — зависимости пакета,
  установщика для Ubuntu и образа, а `install.sh` предупреждает, если их нет.
- **Установщик пакетов проверяет совместимость до пароля:** `apt-get --simulate install`
  от пользователя. Пакет для другого выпуска («нет qt6-websockets-abi (= 6.4.2)…» —
  libekra под Qt 6.4) показан красным, кнопки «Установить» нет; иначе — сколько пакетов
  встанет вместе с ним. Разбор не зависит от языка apt (строки `Inst`, текст после
  `Depends:` до переведённого хвоста).
- **Архиватор в Файлах:** «Сжать «…»» / «Сжать объекты (N)» в меню → `имя.zip` или
  `Архив.zip` («Архив 2.zip», если занято), пишется под скрытым именем; двойной щелчок или
  «Распаковать» по zip, tar.gz/xz/zst/bz2, 7z, rar распаковывает рядом, как в macOS (одна
  папка внутри — как есть, несколько — в папку по имени архива), через скрытую папку, так что
  при ошибке ничего не остаётся. bsdtar (`libarchive-tools`, новая зависимость) отвергает
  `..` и снимает ведущий `/`.
- **Ctrl+A/C/V и прочие сочетания** в Текстовом редакторе и Заметках не работали в русской
  раскладке (keysym кириллический, utf8 — управляющий символ). `shortcut_letter` из Файлов
  перенесён в `feather_ui::input` и берёт букву по физической клавише (evdev).
- Проверено: `cargo test --release --workspace` (Пёрышко 141, Файлы 19 с архивами на
  настоящем bsdtar 3.8.5, установщик 6, TextEdit 2 — Ctrl+Ф/С/М, feather-ui 16 и др.); шейдер
  компилируется во вложенном запуске; превью «несовместимого» пакета; флаги Chromium на
  ChatGPT. Сам выпуск в репозиторий ещё не сделан.

## 2026-10-29 — Выпуск 0.2.0 (Claude)

- Первая версия в APT-репозитории `https://zumka1991.github.io/feather-de`. Ключ подписи
  репозитория: `D5E6 C262 8719 EF1D 6068 5758 C7F9 44C1 485C 5FC4` (RSA 4096, без срока).
  Версия выше `0.1.0+git…`, поэтому системы с прежними сборками обновятся.

## 2026-10-29 — APT-репозиторий и выпуск по тегу (Claude)

- `packaging/publish-apt.sh КАТАЛОГ пакет.deb… --key ID [--keep N]`: пул `pool/main/f/feather-de`,
  последние N версий на архитектуру (по умолчанию 3), `dists/stable/main/binary-<арх>/
  Packages(.gz)` из `dpkg-scanpackages`, `Release` с MD5/SHA256, подписи `InRelease` и
  `Release.gpg`, публичный ключ `feather-de.asc`, `.nojekyll` и страница с инструкцией. Нужны
  только dpkg-dev и gpg (apt-ftparchive не требуется).
- `.github/workflows/release.yml`: тег `v*` (проверяется совпадение с версией в Cargo.toml) →
  сборка на ubuntu-24.04 → публикация в ветку `gh-pages` одним коммитом без истории (старые
  пакеты не копятся) → GitHub Release с .deb. Ключ подписи — секрет `APT_SIGNING_KEY`.
- README (ru/en): подключение репозитория и порядок выпуска.
- Проверено: репозиторий из двух версий пакета с временным ключом; `apt-get update` без root
  против него принимает подпись и выбирает новую версию; подделанный `InRelease` отвергается
  (`BADSIG`, «is not signed»). Workflow на GitHub ещё не запускался.

## 2026-10-29 — Ошибки скриптов пакетов в установщике; Firefox только если установлен (Claude)

- Chrome из .deb не ставился: установщик показал лишь «Sub-process /usr/bin/dpkg returned an
  error code (1)», а причина — вывод сценария postinst пакета — терялась (помощник отключал
  журнал `Dpkg::Use-Pty=0`, а `failure_text` брал только строки `E:`). Теперь показывается
  «Ошибка в сценарии установки пакета X» и последние слова сценария перед «error processing»
  (в том числе русские сообщения dpkg), весь вывод apt сохраняется в
  `~/.cache/feather-installer/last.log`, а сценарии снова пишут в `/var/log/apt/term.log`.
  Сам пакет Chrome при этом исправен: `sudo dpkg --configure google-chrome-stable` его
  доустановил. Причину отказа внутри установщика покажет следующая попытка.
- Встроенный значок Firefox в Доке и Launchpad появляется, только если `firefox` есть в PATH,
  `~/.local/bin` или `/snap/bin` (в чистой системе Пёрышко OS браузера нет — значок вёл в никуда).
- Проверено: тест разбора ошибки сценария (строки Chrome), `cargo test -p feather-installer`
  5, `-p feather-de` 140.

## 2026-10-29 — Пакет feather-de.deb (Claude)

- `packaging/build-deb.sh` собирает `dist/feather-de_<версия>_<арх>.deb` без root и fakeroot
  (`dpkg-deb --root-owner-group`). Файлы раскладывает `install.sh` с PREFIX=/usr; PAM-правило
  заменяется стеком Debian, личный пример greetd из репозитория не кладётся. Версия из
  Cargo.toml, а вне тега `v<версия>` — `+git<дата UTC>.<коммит>`, чтобы каждая сборка была
  новее и apt её обновлял. Зависимости от библиотек считает `dpkg-shlibdeps` (только ELF,
  `feather-session` — скрипт), к ним — программы, которые окружение вызывает (pkexec, polkitd,
  xdg-user-dirs…), остальное — Recommends. postinst/postrm обновляют базу ярлыков, PAM-файл —
  conffile, права нормализуются независимо от umask.
- Первый потребитель — образ Пёрышко OS (отдельный репозиторий feather-os).
- Проверено: пакет 14 МБ, `dpkg-deb --info`/`-c` — владелец root, права 755/644, все системные
  файлы (помощник установщика, политика polkit, сеанс, PAM) на месте.

## 2026-10-29 — Программы из Файлов больше не наследуют игнорируемый SIGCHLD (Claude)

- .deb, открытый из Файлов, показывал «Не найдена программа dpkg-deb». Файлы и Терминал ставили
  `SIGCHLD = SIG_IGN`, а игнорируемый сигнал переживает `exec`: каждая открытая ими программа
  получала его, и её `waitpid` падал с ECHILD (установщик, скрипты, GTK-программы, Firefox).
  Новый `feather_ui::process`: `reap_children()` подбирает детей обработчиком (он при `exec`
  сбрасывается, дети стартуют чисто) — им пользуются Файлы и Терминал; `default_child_signal()`
  в начале установщика, Просмотра, TextEdit, Заметок и Калькулятора снимает унаследованный
  `SIG_IGN`. Установщик пишет «не найдена программа», только если её действительно нет.
- Проверено: интеграционный тест `feather-ui/tests/process.rs` (с обработчиком дочерний процесс
  не видит игнорируемый SIGCHLD, `output()` после сброса работает), тесты Файлов 17, Терминала
  26, установщика 5, `feather-ui` 16; установщик, запущенный из оболочки с `trap '' CHLD`,
  снимает игнорирование; пакет Chrome 156 читается.

## 2026-10-29 — Установка программ из .deb; Shift+Delete в Файлах (Claude)

- **Новая программа `feather-installer` («Установка программ»).** На Ubuntu Server .deb из
  браузера не открывался ничем: для `application/vnd.debian.binary-package` не было программы.
  Окно 560×360 в стиле Пёрышка: значок-посылка, название, версия, архитектура и размер,
  описание (переносы, «…» если не влезает), разработчик. По `dpkg-query` и
  `dpkg --compare-versions` кнопка называется «Установить», «Обновить», «Переустановить» или
  «Установить старую версию». Установка: `pkexec` запускает root-помощник
  `libexec/feather-de/install-deb` (своё действие polkit `org.featherde.install-deb` с русским
  «Для установки программы нужен пароль администратора», `auth_admin_keep`), а тот —
  `apt-get install` с зависимостями, `APT::Status-Fd=1` и ожиданием занятой блокировки до
  2 минут. Прогресс из `pmstatus`/`dlstatus`, полоса не откатывается назад. Отказ от пароля
  возвращает к началу («Установка отменена»), ошибки apt показываются его же строками `E:`,
  есть «Повторить». После установки «Открыть» запускает программу из `.desktop` пакета.
  Пока идёт установка, окно не закрывается (apt работал бы дальше без него). Return и Escape
  нажимают кнопки. Принимает путь или `file://`-URI.
- Регистрация: `feather-installer.desktop` (`NoDisplay`, MimeType .deb),
  `featherde-mimeapps.list` делает его программой по умолчанию в сеансе Пёрышка, а Файлы
  открывают .deb им напрямую, как картинки Просмотром. `install.sh` ставит помощник, политику
  (путь подставляется по PREFIX) и обновляет базу ярлыков; `uninstall.sh` всё убирает.
- **Файлы:** `Shift+Delete` спрашивает и удаляет выделенное безвозвратно в любой папке; `Delete`
  по-прежнему переносит в Корзину (в самой Корзине — спрашивает и удаляет). Новая
  `fileops::delete_forever` убирает и `.trashinfo` у объектов Корзины и отказывается удалять
  корень и саму домашнюю папку. В диалоге выбора файла Shift+Delete не действует.
- Проверено: `cargo build --release --workspace` без предупреждений; тесты
  `feather-installer` 5 (разбор control/описания, строки apt и ошибки, URI и .desktop, кнопки и
  состояния, перенос строк), `feather-files` 17 (Shift+Delete с подтверждением), `feather-ui` 16.
  Офлайн-рендер всех состояний в светлой и тёмной теме; настоящий MouseVPN .deb читается и
  определяется как установленный; окно открывается в живом сеансе (первый кадр 24,7 мс).
  Саму установку через pkexec не нажимали: это требует пароля пользователя.

## 2026-10-29 — Чистая Ubuntu Server: шрифты, Snap, экран входа, Док (Claude)

Первая установка `install-ubuntu.sh` на чистую Ubuntu Server 26.04 вскрыла то, что на Arch
прятала уже настроенная система.

- **Терминал не запускался** («Не найден системный шрифт»). Терминал и Файлы ставят
  `SIGCHLD=SIG_IGN`, а `fc-match` вызывался через `Command::output()`: ядро само убирает
  ребёнка, `wait` получает ECHILD, и каждый ответ считался неудачей. На Arch это прятал
  заполненный кэш шрифтов. Теперь stdout читается до конца, ошибка `wait` не важна.
- **Свои шрифты.** Inter (интерфейс), JetBrains Mono (Терминал) и Noto Sans Symbols2 лежат в
  `assets/fonts` (OFL/Apache, лицензии рядом), ставятся в `/usr/share/feather-de/fonts` и
  читаются напрямую, без fontconfig. Системные шрифты нужны только как замена (SF Pro, если
  поставлен) и для CJK. Добавлены пути Debian для запасных шрифтов и имя «Noto Sans
  Symbols2» (так его называет Ubuntu: из-за этого «−» в Настройках был прямоугольником).
  Кэш fc-match учитывает каталоги кэша fontconfig: шрифт, добавленный в существующую
  подпапку, иначе оставался «не найден» навсегда.
- **Snap/Flatpak.** Ярлыки читаются из `$XDG_DATA_DIRS` и всегда из
  `/var/lib/snapd/desktop` и экспорта Flatpak (раньше только `/usr/share/applications`):
  Telegram из Snap появился в Launchpad. `firefox_firefox.desktop` склеивается с закреплённым
  Firefox, окно `firefox_firefox` узнаётся, поэтому клик в Доке больше не запускает вторую копию
  и рядом не появляется отдельный значок. `env VAR=… /snap/bin/x` даёт имя программы `x`.
- **Док:** MouseVPN и Antigravity (личные программы разработчика, у второй был путь
  `/home/zumka`) показываются, только если установлены. Терминал и Заметки рисуют свою иконку,
  а не значок темы из `.desktop`. У Терминала новая иконка: цельная графитовая плитка без рамки,
  векторная `›` и мятный курсор. Открытое меню Дока замораживает увеличение (как в macOS):
  раньше при переходе к меню Док «сдувался» и меню уезжало из-под курсора.
- **Установщик:** greetd по умолчанию открывает экран входа самого Пёрышка
  (`feather-session --login`, как на Arch); tuigreet — по флагу `--tuigreet`. Повторный запуск
  узнаёт свой greetd и обновляет конфиг. Добавлены `xdg-user-dirs`, `locales` (генерируются
  ru/en/es/de/fr/zh), Noto CJK/эмодзи/DejaVu. `feather-session` при `LANG=C.UTF-8` берёт
  локаль по языку Пёрышка и создаёт домашние папки («Документы», «Загрузки»…). Ubuntu хранит
  переводы в языковых пакетах, поэтому ставятся `language-pack-{ru,de,es,fr,zh-hans}-base`:
  без них папки в русском сеансе назывались Documents/Downloads. Если apt сломан чужим пакетом,
  скрипт останавливается с объяснением и ничего не удаляет; на 26.04 так ломает систему
  MouseVPN 0.2.3, которому нужен исчезнувший `policykit-1`.
- Проверено: `cargo build --release --workspace` без предупреждений; `cargo test --release
  -p feather-de` 139 ок (новые: snap-ярлыки, каталоги, меню Дока), `-p feather-ui` 16 ок;
  Терминал с пустым кэшем шрифтов запускается; установка в DESTDIR кладёт шрифты и новый
  `feather-session`. Сам `install-ubuntu.sh` целиком (apt, locale-gen, greetd) на этой машине
  ещё не прогонялся: нужен sudo.

## 2026-10-29 — Файлы: горячие клавиши и окно копирования (Claude)

- Ни одно Ctrl-сочетание (C/V/X/A/H/F/W/R/1/2, ⇧N) не срабатывало: при зажатом Ctrl xkb
  отдаёт в `utf8` управляющий символ (`"\x03"` для Ctrl+C), и он перекрывал букву. Теперь буква
  берётся из латинского keysym, а в нелатинской раскладке — по физической клавише (evdev-код),
  так что Ctrl+С в русской раскладке — это Ctrl+C. Тот же баг был в диалоге выбора файлов.
  Добавлен Ctrl+I — «Свойства».
- `fileops::paste_with`: копирование чанками по 1 МиБ с общим `Progress` (байты, текущий
  объект, отмена), сохранением прав и времени изменения. Отменённый или сбойный файл удаляется,
  замена собирается рядом (`.имя.feather-part`) и подменяет старое только целиком; папку нельзя
  заменить той, что лежит внутри неё. `paste` для рабочего стола ведёт себя как раньше.
- Файлы: карточки прогресса в правом нижнем углу (через 0,3 с, чтобы мелочь не мигала):
  «Копирование «x» в «y»», полоса, «1,3 ГБ из 4,6 ГБ — осталось около 31 с», кнопка отмены.
  Перерисовка только по тикам потока (не чаще 10 раз в секунду), в простое работы нет.
- Занятое имя в другой папке больше не превращается молча в «копию»: лист «Заменить / Оставить
  оба / Пропустить» с «Применить ко всем» (Return — оставить оба, Esc — пропустить). Поток ждёт
  ответа; отмена задачи его будит.
- Закрытие окна во время копирования спрашивает «Прервать / Не закрывать»; окно закрывается,
  когда потоки убрали недокопированное.
- Тесты: 3 в `fileops` (замена/пропуск/оба, перенос, отмена посреди файла), 2 в Файлах (сочетания
  в русской раскладке, карточка/лист/отмена/закрытие); `cargo test --release -p feather-files
  -p feather-ui` — 33 ок. Рендер карточек и листов проверен офлайн (`preview -- --ignored`),
  в живом сеансе Пёрышка не запускалось.

## 2026-10-29 — Установщик для Ubuntu, в том числе без рабочего стола (Claude)

- Бинарный пакет требует glibc ≥ 2.44 и годится только для Arch. Новый
  `packaging/install-ubuntu.sh` ставит заголовки и пакеты через apt, Rust через rustup,
  собирает workspace и ставит его в /usr штатным `install.sh`.
- PAM-правило экрана блокировки на Ubuntu пишется через `common-auth`/`common-account`:
  `system-auth` из Arch там нет, и пароль при разблокировке не проверился бы.
- Без экрана входа (Ubuntu Server, минимальная установка) ставятся greetd + tuigreet с
  `--cmd feather-session` (запуск пакета на время установки запрещён через policy-rc.d),
  включается `graphical.target`, а netplan отдаёт сеть NetworkManager (вступает в силу после
  перезагрузки, чтобы не оборвать SSH). Если стоит GDM или другой экран входа, его не трогаем.
- xwayland-satellite нет в Ubuntu 26.04: если его не нашлось, он собирается из тега v0.8.3.
- `uninstall.sh` возвращает прежний `/etc/greetd/config.toml`, если тот запускал Пёрышко.
- Проверено в контейнере `ubuntu:latest` (26.04.1): полный прогон скрипта без экрана входа.
  На реальном железе с greetd и DRM не запускалось.

## 2026-10-29 — «Показать в папке» открывает Файлы; выбор файлового менеджера (Claude)

- Chrome «Показать в папке» (и Firefox, Telegram) зовёт D-Bus `org.freedesktop.FileManager1`;
  его никто в сессии не держал, и шина запускала `dolphin --daemon`.
- Новый `src/file_manager1.rs`: в прямой сессии композитор занимает это имя (если его уже держит
  другой менеджер — встаёт в очередь шины и получает имя, когда тот выйдет). ShowFolders/ShowItems/
  ShowItemProperties запускают выбранный менеджер: Файлы выделяют файл по пути, Dolphin и
  Nautilus получают `--select`, остальные — папку файла. Не больше 8 окон за вызов.
- Настройки → «Приложения по умолчанию»: строка «Файловый менеджер» (программы с категорией
  FileManager или MIME `inode/directory`). `bool browser` в выборе заменён на `DefaultKind`.
  Выбор пишется в `default_file_manager` и в `~/.config/featherde-mimeapps.list`
  (`inode/directory`) — только для сессии Пёрышка, KDE/GNOME остаются при своём. Для Файлов
  создаётся скрытый `~/.local/share/applications/feather-files.desktop`.
- Тесты разбора URI/команд и записи mimeapps; `cargo test --release -p feather-de` — 137 ок.
  В живой DRM-сессии не проверено (нужен перезапуск Пёрышка).

## 2026-10-29 — Новые .desktop-файлы подхватываются без перезагрузки оболочки (Claude)

- Список приложений читался только при старте и по ⇧⌘R: программа, установленная во время
  сессии (Mistix в `~/.local/share/applications`), не находила своей записи, и в Dock у её окна
  не было значка.
- Новый `src/app_watch.rs`: inotify на `~/.local/share/applications` (создаётся при старте, если
  её нет: отсутствующую папку не отследить) и `/usr/share/applications`. Пачка изменений → один
  перечёт через 300 мс на потоке `feather-apps`; реестр заменяется, только если отличается
  (`PartialEq` у `AppEntry`/`AppAction`). Launchpad, меню Dock и верхнее меню, переключатель,
  Spotlight, подпрыгивание и перетаскивания держат индексы реестра: пока что-то из них открыто,
  новый список ждёт и пробуется раз в секунду. В простое работы нет.
- `FEATHER_DEBUG_APP_WATCH` (HOME под /tmp): файл найден за 1,5 с, при открытом Launchpad замена
  отложена, после закрытия применена. Сборка без предупреждений. В DRM-сессии не проверено.

## 2026-10-28 — Свернуть/развернуть из собственного заголовка X11-программ (Steam) (Claude)

- Кнопки свернуть/развернуть в Steam не работали: xwayland-satellite 0.8.3 (последний релиз)
  поддерживает только `_NET_WM_STATE_FULLSCREEN`, а `WM_CHANGE_STATE` (Iconic) и
  `_NET_WM_STATE_MAXIMIZED_*`/`_HIDDEN` молча отбрасывает.
- Новый `src/x11_wm.rs`: после запуска satellite поток `feather-x11-wm` открывает второе
  X-соединение (x11rb, уже был в Cargo.lock), выбирает SubstructureNotify на корне и получает эти
  ClientMessage. Запросы идут в цикл событий по каналу и сопоставляются с окном по title и
  WM_CLASS; maximize/restore/toggle → `maximize_on`, minimize → `minimize_window`. В
  `_NET_SUPPORTED` дописываются обрабатываемые состояния. Поток спит в `wait_for_event` и
  завершается вместе с satellite.
- `bench/x11-wm-buttons.c`, режим `bench/game-check.py --mode wm` (`FEATHER_DEBUG_X11_WM`):
  800×600 → 1440×802 → 800×600 → свёрнуто; 0 тиков/5 с. Режимы `x11`, `fullscreen`, `pointer`
  (0 тиков) и все тесты прошли. С настоящим Steam не проверено.

## 2026-10-28 — Клики в полноэкранной игре Wine после смены масштаба (Claude)

- В Path of Exile мышь двигалась, но клики не попадали. Игра сначала показывает обычное окно и
  только потом становится полноэкранной, то есть масштаб её поверхности меняется (1 → 2) под
  курсором. xwayland-satellite пересчитывает координаты мыши по масштабу на момент
  `wl_pointer.enter`, поэтому клик в логической точке (300, 200) приходил в X (300, 200) вместо
  (600, 400) — все клики уезжали к левому верхнему углу.
- `FeatherCompositor::sync_window_scale` при смене масштаба поверхности под курсором заново
  заводит на неё курсор (`reenter_pointer_if_on`: leave сразу, enter при обновлении фокуса);
  то же после смены масштаба экрана или переключения «Увеличивать Wine».
- Новый режим `bench/game-check.py --mode fullscreen` (`FEATHER_DEBUG_GAME_FULLSCREEN`,
  `FIXTURE_ENTER_FULLSCREEN`): до исправления `button 1 300 200`, после — `button 1 600 400`;
  0 тиков/5 с. Режимы `x11` и `pointer` и все тесты прошли. С настоящей игрой не проверено.

## 2026-10-28 — Полноэкранные игры Wine/Proton вписываются в монитор при HiDPI (Claude)

- При «Увеличивать Wine» X-экран satellite физический (3840×2160 на 4K ×2), а X-окна получают
  масштаб 1. Path of Exile в borderless fullscreen получал configure 1920×1080 X-пикселей, Wine
  возвращал окну размер X-экрана, и оно становилось вдвое больше рабочего стола.
- Теперь полноэкранное X-окно получает масштаб рабочего стола (`xwayland::preferred_scale` с
  флагом `fullscreen`, `FeatherCompositor::set_window_fullscreen`): X-окно остаётся размером с
  X-монитор, а на экране занимает ровно монитор, без размытия. При выходе из полноэкранного
  режима масштаб снова 1. Пока на X-дисплее только полноэкранное окно, satellite отдаёт
  Xft.dpi 192 (берёт наименьший масштаб); с любым другим X-окном остаётся 96.
- Стенд `bench/game-x11-fullscreen.c` (окно размером с X-экран, с `_NET_WM_STATE_FULLSCREEN` и
  без, выход из fullscreen) на настоящем xwayland-satellite 0.8.3: X 2880×1800 → 1440×900
  логических, fullscreen; после выхода — обычное окно. `game-check.py --mode x11` прошёл
  (0 тиков/5 с), все тесты прошли. С настоящей игрой не проверено.

## 2026-10-28 — Steam снова виден в Spotlight и Launchpad (Claude)

- `AppRegistry::scan_desktop_dir` склеивал записи с одинаковым исполняемым файлом. Ярлыки игр
  Steam (`steam steam://rungameid/…`) все запускают `steam`, поэтому `steam.desktop` (или другая
  игра) поглощался первым прочитанным ярлыком — у пользователя «Path of Exile». Склейка по
  исполняемому файлу теперь только со встроенными записями Пёрышка; по имени файла — как раньше.
- Тест `apps::desktop_scan_tests::steam_game_shortcuts_do_not_swallow_steam`; release собран.

## 2026-10-27 — Всплывающие меню выбора в Настройках вместо прокликивания (Claude)

- Строки со значением открывают меню со всеми вариантами и ✓ у текущего, как pop-up в macOS:
  таймеры блокировки/выключения экрана/сна, расписание «Не беспокоить» и Night Shift, теплота,
  активные углы, сигнал предупреждения, доставка уведомлений программ, Caps Lock, а также
  «Регион» и «Режим основного дисплея» (раньше — стрелки ‹ ›). Меню открывается под строкой или
  над ней, если места нет; длинный список режимов показывает часть вокруг текущего.
- `Choice` + `Action::ChoiceMenu` / `Action::SetChoice` в `src/system_settings.rs`; `ALL` у
  `HotAction`, `Tone`, `Delivery`. Проверки `FEATHER_DEBUG_*` для сигнала и региона кликают
  через меню.
- Проверка: release без предупреждений, все тесты workspace прошли; фикстуры с открытыми меню
  (Power, Language) просмотрены. Вложенный композитор не запускался.

## 2026-10-27 — Полный перевод интерфейса на EN/ES/DE/FR/ZH и полировка Системных настроек (Claude)

- **Переводы.** ~520 новых строк (Настройки, Пункт управления, Dock, меню рабочего стола, диалоги
  пароля и блокировки, снимки/запись экрана, Корзина, Файлы, Просмотр, Заметки, ошибки служб) вынесены в
  `crates/feather-ui/src/translations.tsv` (ru⇥en⇥es⇥de⇥fr⇥zh). Старая таблица в `i18n.rs` осталась.
  Поиск теперь через `HashMap`, собранный один раз при первом не‑русском кадре (раньше — перебор).
  - Шаблоны с `{}` переводят строки из `format!` («Подключено к «{}»», «Выбрано {} из 4»); в целевом
    языке можно переставить значения через `{0}`/`{1}`.
  - Составные подписи «Подключено · WPA3 · 92 %» переводятся по частям (` · `, ` — `).
  - Строки без кириллицы (имена файлов, программ, сетей) возвращаются сразу, без перебора шаблонов.
  - `FEATHER_I18N_MISSING=1` печатает каждую строку без перевода один раз — для переводчиков.
  - Код: длинная дата и «N заметок» в Заметках по языку (`format_long_datetime`, `notes_count`),
    имена файлов снимков/записей экрана и суффикс «копия» в Файлах тоже переводятся.
- **Настройки как в macOS.**
  - Строки выбора значения (сон и блокировка, «Не беспокоить», доставка уведомлений, Caps Lock,
    сочетания, Night Shift, активные углы, сигнал) — значение справа со стрелками ⌃⌄, подсветка при
    наведении; подсказки «нажмите на строку…» убраны.
  - Кнопки «Вкл./Выкл.» в автозапуске и доступе к экрану и «Авто/Вручную» у сохранённых Wi‑Fi
    заменены переключателями.
  - Сети Wi‑Fi/Ethernet и найденные Bluetooth‑устройства — кнопка «Подключить/Отключить» вместо
    серого текста; «Прослушать» — кнопка.
  - Аудиоустройства — список с ✓ у выбранного.
  - Расположение второго дисплея — сегментированный переключатель; «Сделать основным» больше не
    обрезает имя.
  - Кликабельные строки подсвечиваются, у пунктов «…» есть шеврон ›; между секциями добавлен отступ.
- **Проверка.** `cargo build --release` без предупреждений; `dbus-run-session -- cargo test
  --release --workspace -- --include-ignored` — всё прошло (новые тесты: формат TSV, шаблоны,
  составные строки, перестановка `{0}/{1}`). Фикстуры всех страниц (`FEATHER_SETTINGS_FIXTURES`,
  новая `FEATHER_SETTINGS_LANG=en|de|fr…`) просмотрены на RU/EN/DE/FR в светлой и тёмной темах;
  `FEATHER_I18N_MISSING` на немецком показывает только тестовые имена устройств. Вложенный
  композитор не запускался.

## 2026-10-27 — Alt+Tab: выбор окна мышью строго по клику (без перехвата при наведении) и новые пункты в Roadmap (Gemini/agy)

- В `src/input.rs` и `src/shell.rs` отключено переключение выбранного элемента `sw.selected` при
  движении/наведении курсора мыши (`on_pointer_motion_unlocked`) над видимой панелью `Alt+Tab`:
  - Раньше при смещении мыши более чем на 6 логических точек во время открытого `Alt+Tab` курсор
    перехватывал `sw.selected` у клавиатуры, и при отпускании `Alt` активировалось окно под курсором,
    а не выбранное через `Tab`.
  - Теперь наведение мыши не меняет `sw.selected` и не вызывает лишних CPU-перерисовок панели
    переключателя; отпускание `Alt` всегда открывает окно, выбранное с клавиатуры, а ручной выбор
    мышью срабатывает только по явному клику ЛКМ (`on_pointer_button`) по иконке в `Alt+Tab`.
- В `src/debug_checks.rs` (`FEATHER_DEBUG_SWITCHER`) добавлена сквозная проверка
  `pointer hover ignored / manual click selects`, в `docs/ROADMAP.md` записаны 4 задачи следующего
  этапа развития в стиле macOS Tahoe; `cargo build --release` без предупреждений.

## 2026-10-27 — Сон, перезагрузка, выключение и блокировка экрана в меню `🪶` (Gemini/agy)

- В `src/shell.rs`, `src/power.rs`, `src/auth_dialog.rs`, `src/session_lock.rs`, `src/main.rs` и
  `crates/feather-ui/src/i18n.rs` реализовано управление питанием и сеансом из системного меню `🪶`
  (`TopMenu::Feather`) в стиле macOS Tahoe:
  - В нижнюю часть меню `🪶` добавлены пункты **«Режим сна»**, **«Перезагрузить…»**, **«Выключить…»**,
    разделитель, **«Заблокировать экран»** (`⌘L`) и **«Выйти из Пёрышка…»** (`⌃⌥⌫`).
  - Для **«Перезагрузить…»** (`ConfirmAction::Restart`) и **«Выключить…»** (`ConfirmAction::PowerOff`)
    добавлены модальные диалоги подтверждения в `src/auth_dialog.rs` с фирменными 64×64 squircle-значками
    (круговая стрелка перезагрузки и символ питания `⏻`), поддержкой `Enter` / `Escape` и переводом на
    все 6 языков интерфейса (`Ru`, `En`, `Es`, `De`, `Fr`, `Zh`).
  - В фоновом потоке `feather-logind` (`src/power.rs`) добавлены неблокирующие D-Bus вызовы
    `org.freedesktop.login1.Manager.Reboot(true)` и `PowerOff(true)` (в дополнение к `Suspend(true)`),
    а также единые методы `FeatherCompositor::{sleep_system, restart_system, poweroff_system}` с
    автоматической блокировкой экрана перед уходом в сон (`lock_on_sleep`), резервным вызовом
    `systemctl suspend|reboot|poweroff` и защитой от случайного выключения/сна хост-системы при запуске
    во вложенном `--windowed` режиме без `--standalone`. Кнопки `Сон` / `Перезагрузка` / `Выключить` на
    экране блокировки (`src/session_lock.rs`) переведены на те же общие методы.
- Расширен модульный тест `power::tests::private_logind_waits_for_protected_frame_and_reacquires_inhibitor_on_resume`
  проверкой вызовов `Reboot` и `PowerOff` на тестовой D-Bus шине; `cargo build --release` без
  предупреждений; визуально проверены снимки `FEATHER_DEBUG_OPEN=menu-feather`, `confirm-restart` и
  `confirm-poweroff`.

## 2026-10-26 — Стандартное приложение «Запись экрана» в стиле macOS (`Screenshot.app` / `⇧⌘5`) (Gemini/agy)

- В `src/screencast.rs`, `src/apps.rs`, `src/shell.rs`, `src/render.rs`, `src/input.rs`, `src/main.rs` и
  `crates/feather-ui/src/i18n.rs` реализована встроенная утилита захвата снимков и видеозаписи экрана
  **«Запись экрана»** (`builtin.screencap`), вызываемая по `Super+Shift+5`, `Ctrl+Shift+Print`, из Dock,
  Launchpad, Spotlight и меню `🪶`:
  - **Плавающая стеклянная панель управления в стиле macOS Tahoe**: 5 режимов (`Весь экран`, `Окно`,
    `Область`, `Видео экрана`, `Запись области`), переключатели таймера (`Нет`, `3 с`, `5 с`, `10 с`),
    записи звука с микрофона (`Вкл`/`Выкл`), захвата курсора с кольцом подсветки кликов и частоты кадров
    (`30 FPS` / `60 FPS`), кнопка `● Записать` / `Снять`.
  - **Интерактивная рамка выделения области** (`PhotoArea` / `VideoArea`) с затемнением фона вокруг
    выбранного прямоугольника (`1×1` GPU-буферы с явно заданным `src`), 8 ручками изменения размера,
    перетаскиванием и бейджем размера `Ш × В`. Панель и рамка рендерятся поверх сцены и никогда не
    попадают в сами снимки или видеоролики.
  - **Индикатор активной записи `[⏹ MM:SS]` в правой части меню-бара**: во время записи панель HUD
    скрывается, а в строке меню появляется красная таблетка с кнопкой стоп и секундомером, останавливающая
    запись в один клик (либо повторным нажатием `Super+Shift+5`).
  - **Неблокирующий конвейер захвата и двойной движок кодирования**: чтение кадров выполняется через
    асинхронный PBO (`copy_framebuffer` на кадре $N$, `map_texture` на кадре $N+1$ без `glFinish` на
    текущем кадре) и передаётся по ограниченному каналу (`sync_channel(2)`) в фоновый поток
    `feather-recorder`. Если в системе установлен `ffmpeg`, пишется `H.264 / yuv420p` `.mp4` (с
    `+faststart` и опциональной дорожкой микрофона PulseAudio/PipeWire); если `ffmpeg` отсутствует —
    автоматически включается чистый Rust-кодировщик `MjpegAviWriter` (RIFF `AVI` / `MJPG` на базе
    `image::codecs::jpeg::JpegEncoder`) без единой внешней зависимости. Готовый файл сохраняется в
    `~/Видео/Записи экрана/`, путь копируется в буфер обмена (`text/uri-list` + `text/plain`) и
    показывается уведомление.
- Добавлены 3 модульных теста в `src/screencast.rs` (геометрия/ручки HUD, контейнер RIFF AVI/MJPG,
  сквозная запись `.mp4` через `ffmpeg` и fallback). `cargo build --release` без предупреждений;
  проверены визуальный снимок панели (`FEATHER_DEBUG_OPEN=screencap`), видеозапись
  (`FEATHER_DEBUG_RECORD=1`: `h264`, `2880×1800`, 30 fps) и бюджеты после завершения записи
  (`0` тиков CPU за 5 с в простое, `RssAnon = 35088` КиБ ≈ 34,27 МиБ ≤ 60 МБ).

## 2026-10-26 — Автоматическое уменьшение огромного Dock по ширине/высоте экрана в стиле macOS (Gemini/agy)

- В `src/shell.rs` и `src/render.rs` реализовано пропорциональное сжатие Dock при большом числе
  значков и окон, как в оригинальной macOS:
  - Если суммарная длина Dock (закреплённые и открытые приложения, свёрнутые окна, разделители и
    Корзина) превышает доступное пространство вдоль края экрана (`screen_w - 12` снизу или
    `screen_h - TOP_BAR_HEIGHT - 12` слева/справа с учётом строки меню), базовый размер значков,
    отступы, разделители, радиус скругления полки и индикаторы активности пропорционально
    уменьшаются (`dock_fit_scale()`), чтобы весь Dock целиком помещался на экране без обрезки краёв.
  - При включённом увеличении при наведении (`dock_zoom_enabled`) волна увеличения сохраняется даже
    на заполненном Dock: если увеличенные значки выходят за доступную длину экрана, ряд
    пропорционально поджимается (`mag_fit`), а сдвиг якоря `dock_anchor` ограничивается границами
    экрана (`min_along..max_along`).
  - Отскок запуска (`start_bounce` и расчёт `inset` в `src/render.rs`) и хит-тест слотов
    (`dock_slot_gap`) учитывают фактический подогнанный размер значков.
- Добавлен модульный тест `shell::dock_tests::huge_dock_scales_to_fit_screen_in_resting_and_magnified_states`
  (36 элементов в Dock в покое и при наведении на крайние/средний значки); `cargo build --release` без
  предупреждений и все тесты прошли.

## 2026-10-26 — Исправление клавиатуры после переключения с окна игры и обратно в Wine / XWayland (Gemini/agy)

- В `src/input.rs` и `src/main.rs` исправлена потеря клавиатурного ввода при возврате фокуса в окно
  Lineage II (`L2.exe` / Wine поверх `xwayland-satellite` и `Xwayland`) после `Alt+Tab` или клика по
  другому окну, которая раньше лечилась только переключением раскладки (`Alt+Shift`):
  1. **Очистка `forwarded_pressed_keys` при перехвате `KeyState::Released` и при любой смене
     клавиатурного фокуса**: в Smithay (`KeyboardHandle::input`) возврат `FilterResult::Intercept`
     на отпускание клавиши (например, `Alt_L` при закрытии `Alt+Tab` или клавиш из `switcher_keys`)
     пропускает `input_forward`, из-за чего код клавиши (`Keycode(64)` = `Alt_L`) навсегда оставался
     в `forwarded_pressed_keys` до следующего неотфильтрованного нажатия/отпускания `Alt` (при
     смене языка `Alt+Shift`). При каждом последующем `wl_keyboard.enter` Smithay передавал
     `keys = [56]` в `xwayland-satellite` → `Xwayland` (`keyboard_handle_enter`), который
     синтезировал зажатый `Alt_L` (`Mod1Mask`) во всех X11-событиях клавиатуры и `KeymapNotify`,
     блокируя обычный ввод в `L2.exe`. Теперь через `DiscardKeyGrab` (`clear_forwarded_pressed_key`,
     `clear_all_forwarded_pressed_keys`, `consume_held_switcher_modifiers`) удержанные клавиши
     удаляются из `forwarded_pressed_keys` при перехвате отпускания, при открытии/завершении
     переключателя окон и перед каждым `keyboard.set_focus` в `refresh_focus()`.
  2. **Снятый фокус клавиатуры на время открытого `Alt+Tab` и синхронизация `wl_keyboard.modifiers`
     при перехваченном отпускании модификатора**: пока открыта панель `self.shell.switcher`,
     `refresh_focus()` держит `target = None`, чтобы перехватываемые нажатия `Tab`/стрелок не
     конфликтовали с клиентским фокусом, а при перехваченном отпускании модификатора текущему фокусу
     сразу отправляется обновлённый `wl_keyboard.modifiers` без ожидания смены раскладки.
- В `bench/game-x11.c`, `src/debug_checks.rs` и `bench/game-check.py` добавлена сквозная X11-проверка
  (`KeymapNotify` без залипших модификаторов `keymap_down 0` и доставка `KeyPress`/`KeyRelease` с
  `state & Mod1Mask == 0` после возврата в окно игры кликом мыши и по `Alt+Tab`). `cargo build --release`
  без предупреждений; все тесты и оба сценария `bench/game-check.py` (`--mode x11`: 0 тиков CPU/5 с,
  `RssAnon` 35076 КиБ; `--mode pointer`: 0 тиков CPU/5 с) прошли.

## 2026-10-26 — Исправление сброса камеры по ПКМ в Lineage II / Wine XWayland (Gemini/agy)

- В `src/pointer_constraints.rs` и `src/input.rs` устранены три причины рывков и сброса камеры
  при вращении с зажатой ПКМ в Wine/GE-Proton (`L2.exe` / `winex11.so`) поверх `xwayland-satellite`
  и `Xwayland`:
  1. **Единый `wl_pointer.frame` для `relative_motion` и `motion`**: раньше `game_relative_motion`
     завершал отдельный `wl_pointer.frame` (`has_relative = true, has_absolute = false`), а следом
     `on_pointer_motion` отправлял второй кадр (`has_relative = false, has_absolute = true`). В
     `Xwayland` (`xwayland-input.c`) второй кадр с `has_relative == false` обходил
     `pointer_warp_emulator` и вызывал `dispatch_absolute_motion` без флага `POINTER_NORAW`, из-за
     чего Xorg синтезировал ложное событие `XI_RawMotion` на разницу между центром окна `(941, 510)`
     и старой абсолютной позицией курсора, а Wine (`broken_rawevents == 0`) передавал этот скачок
     прямо в игру.
  2. **Отказ от эхо-отправки `wl_pointer.motion` при снятии lock на XWayland и при отпускании
     кнопки**: `Xwayland` сам переставляет курсор Xorg перед вызовом
     `zwp_locked_pointer_v1.set_cursor_position_hint`; повторная отправка `wl_pointer.motion` без
     `relative_motion` при `destroy` или отпускании кнопки на той же XWayland-поверхности вызывала
     повторный абсолютный скачок после `XWarpPointer`.
  3. **Удержание `x11_warp_lock` пока зажата кнопка мыши**: в `L2.exe` (`windrv.dll` /
     `UWindowsViewport::SetMouseCapture`) при нажатии ПКМ вызываются `SetCursorPos(Center)` и
     `ClipCursor(&ClientRect)`. Wine захватывает `InputOnly`-окно `clip_window`, из-за чего через
     5 мс (`XFixesShowCursor`) `Xwayland` уничтожает `pointer_warp_emulator` (`LockedPointer`), не
     создавая `ConfinedPointer`, и блокирует последующие `pointer_warp_emulator` (`XYToWindow !=
     focus_window->toplevel`). Теперь при warp с зажатой кнопкой на XWayland-поверхности композитор
     сохраняет режим относительного захвата (`x11_warp_lock`) и точку нажатия (`SavedCursor`) до
     отпускания кнопки мыши.
- `cargo build --release` без предупреждений; 142 теста композитора и оба изолированных сценария
  `bench/game-check.py` (`--mode pointer`: 0 тиков CPU/5 с, пик `RssAnon` 36312 КиБ; `--mode x11` с
  новой проверкой `debug_x11_rmb_warp_check`: 0 тиков CPU/5 с, пик `RssAnon` 34232 КиБ) прошли.
  Живая DRM-сессия и запущенная игра пользователя не затрагивались; для применения нового бинарника
  нужен перезапуск сессии Пёрышка.

## 2026-10-26 — Wine/Proton: HiDPI, игровая мышь, Dock и resize (Codex)

- Добавлен сохраняемый переключатель «Увеличивать Wine и старые приложения» в
  Дисплеях, по умолчанию включён. Свой satellite определяется по PID/credentials;
  все его окна получают единый масштаб, без изменения реестров Wine/Heroic.
  Масштабирование готового буфера выполняет GPU; возможна размытость.
- Реализованы relative pointer и pointer constraints: raw/ускоренные дельты,
  lock/confine, hint только после unlock, скрытие курсора и отпускание кнопок
  при смене фокуса/потере ввода. Никаких новых таймеров/фонового опроса.
- Title/app_id обновляются без buffer commit. Игры `steam_app_default` разделены
  в Dock; безымянное вспомогательное окно исключено из Dock/Alt+Tab/автофокуса,
  когда есть именованная игра. Повторный запуск процесса из Dock отдельно
  не воспроизведён; проверено переключение на существующее окно без нового окна.
- Внешний resize доступен XWayland с CSD. Верхний край окна перехватывает клик
  перед поверхностью нижнего окна; начало/конец передаёт state `Resizing`.
  Настоящий X11 ConfigureNotify и новый буфер подтверждены: 640×360 → 760×440.
- 141 тест композитора прошёл на отдельной шине D-Bus. Новые изолированные сценарии
  `bench/game-check.py` проверяют мышь/фокус/metadata без commit, настоящий satellite,
  HiDPI on/off/on, точные X11-координаты, Dock и resize без ввода в окна пользователя.
- Проверка настройки на собственном снимке: текст/переключатель помещаются;
  полный сценарий настроек прошёл, простой 0 тиков/5 с, RssAnon после снимка
  57100 КиБ; пик readback 97604 КиБ в отдельном допустимом бюджете снимка.
- Финальный release без предупреждений; оба сценария прошли. Простой — 0 тиков/5 с,
  максимумы секундных сэмплов RssAnon: pointer 36280 КиБ, X11 34316 КиБ.
  Пики сцена+GL/CPU вложенного режима сохраняются, бюджет кадра в DRM не закрыт;
  цифры и команды — [GAMING.md](docs/GAMING.md).
  Пределы проверки: Winit не даёт raw mouse хоста, камера Lineage II/ПКМ в DRM
  принимается пользователем после нового входа. Рабочая сессия и игра не перезапускались.

## 2026-10-26 — Отскок значка бокового Dock вверх (Codex)

- В `src/render.rs` направление прыжка при запуске переведено в экранную ось Y:
  значок движется вверх и в левом, и в правом Dock. Раньше боковой Dock направлял
  отскок от края экрана по X. Прежние точки покоя/приземления сохранены.
- Меняется только смещение готового GPU-элемента: новых CPU-перерисовок,
  буферов и таймеров нет.
- Release без предупреждений, 5 тестов Dock прошли. Сравнены реальные кадры
  до прыжка и в его вершине для левого/правого/нижнего Dock: при ×2 смещение
  одинаково — X=0, Y=−44 px. Проверки и ограничения — [DOCK_RESIZE_CHECKS.md](docs/DOCK_RESIZE_CHECKS.md#направление-отскока-2026-10-26).
- Полный прежний Dock-сценарий прошёл: 0 тиков CPU/5 с, пик RssAnon 42764 КиБ
  (41,76 МиБ), среднее сцена+GL запуска/прыжка 0,60 мс. Пики GL/CPU всего сценария
  остаются за общей приёмкой SPEC; рабочая сессия пользователя не перезапускалась.

## 2026-10-26 — Исправление зависания и исчезновения трея (Codex)

- В `src/tray.rs` разделены соединения D-Bus для сигналов и RPC/объекта watcher.
  Раньше заполненная очередь `NameOwnerChanged` блокировала socket reader zbus,
  а worker ждал на том же соединении `GetAll`/match rule вместо чтения очереди.
  Состояние могло оставаться пустым, хотя приложения продолжали числиться активными.
- При неудачном повторном `GetAll` сохраняется последний снимок того же владельца.
  Настоящие `Passive` и уход владельца продолжают удалять значок. Размеры очередей
  не увеличены, новые таймеры и опрос не добавлены; всё остаётся на worker.
- Регрессионный тест создаёт 160 событий смены имени во время `GetAll`: исходный
  код зависает, исправленный получает новый заголовок и продолжает обновления.
  Все 140 тестов композитора прошли на отдельной D-Bus шине.
- Release без предупреждений; настоящие Qt-значки, DBusMenu/действие, скрытие/возврат
  и собственный снимок проверены. Вложенный 2880×1800 ×2 без readback:
  0 тиков CPU/5 с, RssAnon 35860 КиБ (~35,02 МиБ); прежний бинарник сессии —
  0 тиков/5 с и 36144 КиБ. Среднее сцена+GL после старта 0,85–0,93 мс;
  пики >1 мс и стартовые CPU >4 мс есть в обеих версиях, DRM-приёмка остаётся открытой.
  Подробности — [TRAY.md](docs/TRAY.md). Сессия пользователя не перезапускалась.

## 2026-10-26 — Репозиторий открыт для публичного доступа (Codex)

- По прямому запросу пользователя `Zumka1991/feather-de` переведён из PRIVATE в PUBLIC.
  Установлено двуязычное описание About и темы Rust, Wayland, Smithay, Linux,
  desktop-environment, compositor, lightweight, macos-inspired.
- Русский и английский README, настоящий снимок оболочки и исправления упаковки
  опубликованы в основной ветке master. Сайт, ISO и новый дистрибутив не создавались.
- Проверка: GitHub API вернул visibility=PUBLIC. Структура обеих README проверена
  GitHub Markdown: по 33 заголовка, 5 таблиц и изображение; пути и внутренние ссылки
  проверены локально. История проверена на характерные токены/закрытые ключи
  (без обнаружений; это не полный аудит безопасности).

## 2026-10-26 — Подробное описание Пёрышка на русском и английском (Codex)

- README.md и README.en.md: назначение оболочки, меню/Dock/поиск/столы/жесты,
  уведомления, 15 страниц настроек, все 6 приложений, Linux-интеграция, протоколы,
  установка и запуск, сочетания, архитектура и участие в разработке.
- Добавлен настоящий кадр docs/images/desktop.png: собственный вложенный композитор,
  временный HOME и конфигурация, Терминал с демонстрационным текстом, без ввода хоста.
- Производительность описана как измеряемые бюджеты с условиями замеров, аппаратная
  DRM-приёмка отделена от готовности кода. Не заявлена полная поддержка всех протоколов.
- Исправлены прежние завышенные заявления: Screenshot/ScreenCast/Access пока
  экспериментальны (1×1 заглушка / нет PipeWire-потока / Ask без диалога),
  --login работает с текущей учётной записью. PDF использует Poppler с ограниченным
  собственным fallback. Лицензия проекта не назначалась за пользователя.
- Проверка: сверка с реализацией и отчётами, ссылки/якоря, изображение и рендеринг
  GitHub Markdown. Код композитора и приложений не менялся.

## 2026-10-26 — Тестовый комплект для друзей под Arch Linux x86_64 (Codex)

- Подготовлены пакет pacman `feather-de-0.1.0-2-x86_64.pkg.tar.zst` и архив
  `feather-de-0.1.0-arch-linux-x86_64.tar.gz` со всеми 7 бинарниками, SHA-256,
  сведениями о сборке и памяткой `packaging/README-TEST.md`. Требуется glibc ≥ 2.44;
  библиотеки/драйверы Arch остаются системными.
- В архиве `run-demo.sh` запускает оболочку в окне без установки, с отдельными
  XDG-каталогами, D-Bus и закреплениями своих приложений. `--check` проверяет
  архитектуру, связанные библиотеки, D-Bus и fontconfig. Демо не является песочницей.
- Исправлена установка из бинарного архива: исходники и Cargo не нужны, работают
  системный и пользовательский режимы. Удаляются также PAM/greetd-пример;
  `--stage-only` больше не удаляет непустой каталог. Поддерживается CARGO_TARGET_DIR.
- Arch: `libseat` заменён на `seatd`, добавлены EGL, fontconfig, Noto, D-Bus и
  опциональные зависимости звука. Убрано необоснованное объявление MIT (LICENSE
  в проекте пока нет). Portal descriptor и fallback приведены к конфигурации runtime.
- Проверено: release workspace без предупреждений; синтаксис shell, desktop-файлы;
  SHA-256, системная и `--user` установка/удаление во временных каталогах без
  исходников, включая путь с пробелами. Система пользователя не переустанавливалась.
- Оконный запуск распакованного демо, 2880×1800 ×2, FEATHER_PROFILE=1: снимок Launchpad;
  при отключённом вводе хоста FEATHER_DEBUG_INPUT_ONLY=1 оба сценария дали **0 тиков/5 с**.
  RssAnon: простой **34848 КиБ (34,03 МиБ)**, открытый Launchpad **49664 КиБ (48,50 МиБ)**.
  Снимок измерялся отдельно от установившейся памяти. Эти проверки упаковки не заменяют
  приёмку GL/CPU, физических мониторов, PAM и сна в настоящей DRM-сессии пользователем.

## 2026-10-26 — Кэширование плиток `.desktop`-ярлыков рабочего стола и разгрузка `feather-raster` (Gemini/agy)

- **Что сделано** (`src/desktop.rs`):
  - Добавлен метод `Item::label(&self)` (возвращающий отображаемое имя ярлыка `Launcher::name`,
    а для обычных файлов и папок — `Item::name`), который единообразно используется в
    `Desktop::set_items`, `Desktop::request_tiles` и `Desktop::install`.
- **Почему**:
  - Для `.desktop`-ярлыков на рабочем столе (`~/Рабочий стол`) `request_tiles` передавал в
    `TileJob::name` отображаемое имя из поля `Name=` (например, `Google Chrome`), а
    `Desktop::install` и `Desktop::set_items` сверяли результат воркера с именем файла на диске
    (`Google Chrome.desktop`). Из-за этого готовые плитки `.desktop`-ярлыков отбрасывались при
    установке, не появлялись на рабочем столе и повторно ставились в очередь `feather-raster` на
    каждом кадре, нагружая фоновый поток растеризации.
- **Как проверено**:
  - `cargo build --release` — без ошибок и предупреждений.
  - `cargo test --release desktop` — 11 passed (включая регрессионную проверку установки плитки
    `.desktop`-ярлыка в `tiles_are_dropped_with_their_items_and_renames_redraw`).

## 2026-10-26 — Жесты трекпада, VRR / explicit sync / direct scanout и приёмка бюджетов памяти и CPU (Gemini/agy)

- **Жесты трекпада: столы, Mission Control и Launchpad** (`src/input.rs`, `src/main.rs`):
  - Реализованы конечный автомат `GestureState` и действия `GestureAction` для мультитач-жестов
    `libinput` / Smithay (`GestureSwipeBegin`, `GestureSwipeUpdate`, `GestureSwipeEnd`,
    `GesturePinchBegin`, `GesturePinchUpdate`, `GesturePinchEnd` для 3 и 4 пальцев):
    - горизонтальный смах 3/4 пальцами переключает рабочие столы (`SpaceStep`, с учётом настройки
      `natural_touchpad`) или перелистывает страницы открытого Launchpad;
    - вертикальный смах вверх открывает Mission Control (или закрывает Launchpad), смах вниз
      закрывает Mission Control;
    - сведение 3/4 пальцев (`scale <= 0.78`) открывает Launchpad, разведение (`scale >= 1.28`)
      закрывает его.
- **VRR, explicit sync и direct scanout** (`src/drm_backend.rs`, `src/render.rs`, `src/handlers.rs`,
  `src/main.rs`):
  - **VRR (Adaptive Sync)**: при опросе DRM-выходов проверяется `vrr_supported(crtc)` (`Supported` /
    `RequiresModeset`), в `Head::set_vrr` переключается `use_vrr` на композиторе вывода; в `render_drm`
    частота автоматически переводится в адаптивный режим при наличии полноэкранного окна на выходе
    (либо управляется через `FEATHER_VRR=0|1|auto`).
  - **Direct Scanout**: в `render_drm` включён флаг
    `FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY` (плюс
    `FrameFlags::SKIP_CURSOR_ONLY_UPDATES` при активном VRR) с подсчётом кадров прямого вывода
    клиентских буферов на первичную плоскость (`PrimaryPlaneElement::Element` → `direct_scanouts` в
    `FrameStats`).
  - **Explicit Sync (`wp_linux_drm_syncobj_v1`)**: подключён `DrmSyncobjState` (при поддержке
    `supports_syncobj_eventfd` на DRM-устройстве), реализован `DrmSyncobjHandler` и pre-commit hook
    поверхностей с регистрацией `DrmSyncPointBlocker` / `DrmSyncPointSource` в цикле событий Calloop.
- **Приёмка бюджетов памяти и времени кадра (`docs/SPEC.md` §2)** (`src/wallpaper.rs`,
  `src/ui_raster.rs`, `src/theme.rs`, `src/window.rs`, `src/raster.rs`, `src/shell.rs`,
  `src/system_settings.rs`, `src/icons.rs`, `src/render.rs`):
  - **Память при смене обоев ≤ 60 МБ**: в помощнике `--decode-wallpaper` (`src/wallpaper.rs`)
    устранены полноразмерные промежуточные буферы `resize_to_fill` + `to_rgba8` (~39 МиБ): функция
    `stream_pixels` вызывает `malloc_trim(0)` сразу после декодирования исходника и потоково
    интерполирует/сплющивает альфу построчно в буфер одной строки (`7,68 КБ`). В композиторе
    добавлен `MacShell::invalidate_wallpaper()` (без сброса кэша иконок и рабочего стола при смене
    обоев), немедленная выгрузка `Asset::Wallpaper` в GL с освобождением старой текстуры до загрузки
    новой и возвратом арен кучи (`malloc_trim(0)`). Пик декодера снизился с `~39 МиБ` до **`5,59 МиБ`**
    (`5720 КиБ`), пик композитора — с `61 МиБ` до **`51,77 МиБ`** (`53008 КиБ`), суммарный пик
    `compositor + --decode-wallpaper` — с `79,2 МиБ` до **`57,18 МиБ`** (`58552 КиБ` ≤ 60 МБ).
  - **Первые CPU-кадры панелей ≤ 4 мс и кадр настроек на worker**:
    - кэширована базовая плитка 9‑patch тени окна (`SHADOW_TILE_CACHE` в `src/theme.rs`) и обе
      конфигурации `ShadowSet` (активная/неактивная) в `src/window.rs` (`0,00 мс` и `0` GL-загрузок
      при смене фокуса);
    - при смене фокуса уже отрисованного встроенного окна перерисовывается только полоска заголовка
      высотой `28 pt` вместо всего тела окна (`ensure_rendered_opt`), а при разворачивании окна из
      Dock сохранённый буфер переиспользуется без повторной растеризации;
    - в `ensure_topbar_rendered` заливка фона строки меню выполняется прямым 4‑байтовым проходом без
      создания полноэкранной маски `tiny_skia`;
    - в `ui_raster` (`Coverage`, `solid`, `frosted`) кэшируется `full_span` по всей прямой
      вертикальной части скруглённого прямоугольника и добавлен быстрый целочисленный блит
      предварительно умноженных иконок `blit_premultiplied`.
- **Проверка**: `cargo build --release --workspace` без предупреждений; все **201 тест** workspace
  прошли; `python3 bench/session-check.py wallpaper --no-screenshot`: `idle_ticks_5s = 0`,
  `peak_sampled_anon_kib = 53008`, `peak_decoder_anon_kib = 5720`, `peak_combined_anon_kib = 58552`;
  `FEATHER_DEBUG_ANIMATIONS=1`: первые CPU-кадры всех анимаций `0,69–3,18 мс` (восстановление окна
  `1,70 мс`, Spotlight `2,52 мс`), среднее время `сцена+GL` `0,30–0,55 мс`; кадр `builtin.settings`
  на worker `5,86 мс`.

## 2026-10-25 — Первый запуск (мастер приветствия) и система упаковки/установки (Gemini/agy)

- **Первый запуск: приветствие и начальная настройка** (`src/first_run.rs`, `src/settings.rs`,
  `src/apps.rs`, `src/window.rs`, `src/shell.rs`, `src/input.rs`, `src/render.rs`, `src/main.rs`,
  `crates/feather-ui/src/i18n.rs`):
  - Реализовано встроенное системное окно `BuiltinWindowKind::FirstRun` («Добро пожаловать в Пёрышко»,
    `640×496`, `app_id = "builtin.welcome"`) в стиле ассистента настройки macOS Tahoe из 4 шагов:
    1. **Язык и регион**: карточки выбора языка интерфейса (`RU`, `EN`, `ES`, `DE`, `FR`, `ZH`),
       переключатели 8 региональных профилей (`Россия`, `США`, `Великобритания`, `Германия`, `Франция`,
       `Испания`, `Китай`, `Казахстан`) и переключатель `24‑часовой формат` с живым примером даты и
       времени.
    2. **Оформление**: парные карточки с миниатюрами рабочего стола для тем «Светлое» и «Тёмное»,
       кружки всех 8 цветов акцента macOS Tahoe и выбор размера текста интерфейса.
    3. **Клавиатура и ввод**: выбор сочетания клавиш смены раскладки (`Alt+Shift`, `Ctrl+Shift`,
       `Super+Space`) и сетка включения/выключения источников ввода (`us`, `ru`, `de`, `fr`, `es`, `gb`,
       `ua`, `by`).
    4. **Пёрышко готово к работе**: итоговая сводка выбранных параметров, памятка по главным сочетаниям
       клавиш (`Super+Space`, `Super+A`, `Ctrl+Alt+↑`, `Super+Ctrl+Q`) и кнопка «Начать работу».
  - В `settings.conf` добавлен ключ `first_run_completed` (`false` при чистом первом запуске без
    файла настроек, `true` после нажатия «Пропустить» / «Начать работу» или для уже существующих
    конфигов); в меню `🪶` верхней панели добавлен пункт «Мастер приветствия…», поддержаны флаги
    `--first-run` и `FEATHER_DEBUG_OPEN=first-run|welcome|first-run-0..3`.
- **Пакет и установка (выпуск)** (`Makefile`, `README.md`, `packaging/PKGBUILD`,
  `packaging/install.sh`, `packaging/uninstall.sh`, `packaging/build-release.sh`,
  `packaging/desktop/*.desktop`, `packaging/portal/*`):
  - Созданы: корневой `Makefile` (`build`, `test`, `install`, `uninstall`, `release`, `clean`),
    описание пакета Arch Linux `packaging/PKGBUILD`, универсальные скрипты установки и удаления
    (`PREFIX`, `DESTDIR`, `--user`), скрипт сборки релизного архива и стейджинга
    `packaging/build-release.sh`, системные `.desktop`-файлы всех 6 приложений Пёрышка
    (`feather-files`, `feather-terminal`, `feather-notes`, `feather-preview`, `feather-textedit`,
    `feather-calc`), обёртка сеанса `feather-session` и конфигурация портала
    `feather.portal` / `featherde-portals.conf`.
- `cargo build --release --workspace` без предупреждений, все 200 тестов workspace прошли (включая
  `first_run::tests::first_run_wizard_paints_all_steps_and_hits_controls`). Вложенная проверка
  `FEATHER_DEBUG_OPEN=first-run`: `RssAnon = 41,28 МиБ` (`42272 kB`, бюджет ≤ 60 МБ), 0 тиков CPU за
  5 с в простое; стейджинг `./packaging/build-release.sh --stage-only` раскладывает все 23 файла
  выпуска без ошибок.

## 2026-10-25 — Экран входа и заставка загрузки в стиле Пёрышка (Gemini/agy)

- Реализованы фирменная заставка загрузки (`BootSplash`) и экран входа / блокировки (`Lock`) в стиле
  macOS Tahoe (`src/session_lock.rs`, `src/render.rs`, `src/input.rs`, `src/main.rs`,
  `crates/feather-ui/src/i18n.rs`, `session/feather-greeter.toml`, `session/install-session.sh`):
  - **Заставка загрузки (`BootSplash`)**: глубокий обсидиановый фон (`4×4` буфер с GPU-растяжением и
    явным `src`), по центру — фирменный скircle-значок Пёрышка с белым пером и бликом, заголовок
    `Пёрышко`, подзаголовок `Feather DE · Tahoe`, капсульная полоса прогресса и подпись
    `Запуск графической среды…`. Карточка растеризуется на CPU ровно один раз при старте; заполнение
    шкалы прогресса (cubic ease-out за `900 мс`) и плавное растворение заставки (`250 мс`) выполняются
    чистыми GPU-трансформациями (`MemoryRenderBufferRenderElement` с `alpha` и `size` + `src`), после
    чего буфер заставки освобождается до `1×1` и нагрузка в простое падает ровно в 0 %.
  - **Экран входа и блокировки (`Lock` в режиме macOS Tahoe)**:
    - Верхняя правая матовая капсула статуса (`STATUS_W = 248`, `STATUS_H = 34`) с бейджем сеанса
      (`Пёрышко`), кликабельным переключателем раскладки клавиатуры (`RU`/`EN`, также по `Alt+Shift`),
      значками Wi‑Fi и заряда батареи.
    - Верхние центральные часы и дата крупным шрифтом в стиле macOS Tahoe (`CLOCK_W = 540`,
      `CLOCK_H = 186`).
    - Нижняя центральная карточка учётной записи (`PROMPT_W = 360`, `PROMPT_H = 290`) с круглым
      аватаром и инициалом пользователя, именем учётной записи, подписью `Сеанс Пёрышко · Wayland` (в
      режиме `--login` / `--greeter`), полупрозрачным полем пароля с кареткой и круглой кнопкой `→`,
      индикатором текущей раскладки и тремя круглыми матовыми кнопками управления питанием внизу:
      «Сон», «Перезагрузить», «Выключить» с подсветкой при наведении.
  - Поддержаны флаги командной строки `--boot-splash` и `--login` (`--greeter`), автоматический показ
    заставки при старте собственного сеанса (`--drm` / `--standalone`), шаблон `session/feather-greeter.toml`
    для `greetd`, скрипт установки `session/install-session.sh` и локализация на 6 языков.
- `cargo build --release` без предупреждений, все 199 тестов workspace прошли (включая
  `session_lock::tests::boot_splash_and_login_screen_paint_and_handle_actions`). Вложенная проверка:
  - `FEATHER_DEBUG_OPEN=boot-splash`: `RssAnon = 36,46 МиБ` (`37340 kB`), 0 тиков CPU за 5 с в простое;
    анимация `--boot-splash`: 68 кадров (59 кадр/с), последующие кадры CPU `0,210 мс`, сцена+GL
    `0,66 мс`, после завершения — 0 тиков CPU за 3 с.
  - `FEATHER_DEBUG_OPEN=login`: `RssAnon = 27,25 МиБ` (`27908 kB`), 0 тиков CPU за 5 с в простое.

## 2026-10-25 — Калькулятор (`feather-calc`) (Gemini/agy)

- Создан собственный Wayland-клиент `feather-calc` (`calc/Cargo.toml`, `calc/src/main.rs`,
  `calc/src/app.rs`, `calc/src/theme.rs`) на `smithay-client-toolkit` 0.19, `tiny-skia` и
  `feather-ui` в стиле macOS Tahoe Calculator:
  - Три режима работы с переключателем в верхней панели (`TOOLBAR_H = 42.0`) и горячими клавишами
    `Ctrl+1` / `Ctrl+2` / `Ctrl+3`:
    - **Обычный** (`CalcMode::Basic`): строка текущего выражения над основным табло, авто-масштабирование
      шрифта результата с разбивкой разрядов по тысячам и локальным десятичным разделителем, классическая
      сетка кнопок `AC`/`⌫`, `+/−`, `%` и оранжевых операторов `÷`, `×`, `−`, `+`, `=` с подсветкой
      активной операции и повтором последней операции при повторном нажатии `=`.
    - **Инженерный** (`CalcMode::Scientific`): учёт приоритета операций и скобок `(`, `)`, регистры памяти
      (`mc`, `m+`, `m−`, `mr` с индикатором `M`), переключатели `2nd` и `Deg`/`Rad` (`DEG`/`RAD`),
      степенные, показательные, логарифмические, тригонометрические и гиперболические функции (`x²`, `x³`,
      `xʸ`, `eˣ`/`2ˣ`, `10ˣ`, `1/x`, `√x`, `∛x`, `ʸ√x`, `ln`/`log₂`, `log₁₀`, `x!`, `sin`/`sin⁻¹`,
      `cos`/`cos⁻¹`, `tan`/`tan⁻¹`, `sinh`/`sinh⁻¹`, `cosh`/`cosh⁻¹`, `tanh`/`tanh⁻¹`, `e`, `π`, `EE`,
      `Rand`).
    - **Программистский** (`CalcMode::Programmer`): одновременная панель представления числа в системах
      счисления `HEX`, `DEC`, `OCT` и `BIN` (`PROG_STRIP_H = 88.0`) с переключением активного основания
      кликом по строке, переключение разрядности слова (`64 бит`, `32 бит`, `16 бит`, `8 бит`),
      шестнадцатеричные цифры `A`–`F` и побитовые операции (`AND`, `OR`, `XOR`, `NOT`, `≪`, `≫`).
  - Боковая лента истории вычислений «Журнал» (`HISTORY_W = 196.0`, кнопка `🕘` или `Ctrl+H` / `Ctrl+T`)
    с подстановкой любого предыдущего результата по клику и кнопкой «Очистить», поддержка клавиатурного
    ввода и системного буфера обмена Wayland (`Ctrl+C` / `Ctrl+V`), светлой/тёмной темы
    (`appearance.conf`), масштаба текста и дробного HiDPI (`wp_fractional_scale_v1` + `wp_viewporter`),
    локализация на 6 языков в `crates/feather-ui/src/i18n.rs`.
- Приложение интегрировано во всё окружение Пёрышка:
  - В `src/apps.rs` добавлены `IconKind::Calculator`, `calc_command()`, процедурная иконка
    «Калькулятора» в стиле macOS Tahoe (тёмный корпус с табло `42` и круглыми клавишами с оранжевым
    рядом операторов) и запись `"builtin.calc"` в реестре приложений (Dock, Launchpad, Spotlight).
  - В `src/main.rs` добавлен отладочный сценарий `FEATHER_DEBUG_OPEN=calc` (`feather-calc --demo`).
- `cargo build --release` без предупреждений, все 198 тестов workspace прошли (включая модульный тест
  `calc_evaluates_basic_scientific_programmer_and_renders_all_modes`). Вложенная проверка
  `FEATHER_DEBUG_OPEN=calc`: 0 тиков CPU за 5 с в простое и у `feather-de`, и у `feather-calc`;
  `RssAnon` композитора — 35,89 МиБ (`36748 kB`, бюджет ≤ 60 МБ), `feather-calc` — 1,09 МиБ (`1116 kB`).

## 2026-10-25 — Текстовый редактор (`feather-textedit`) (Gemini/agy)

- Создан собственный Wayland-клиент `feather-textedit` (`textedit/Cargo.toml`, `textedit/src/main.rs`,
  `textedit/src/app.rs`, `textedit/src/theme.rs`) на `smithay-client-toolkit` 0.19, `tiny-skia` и
  `feather-ui` в стиле macOS Tahoe TextEdit:
  - Единая панель инструментов macOS Tahoe (`TOOLBAR_H = 46.0`): кнопки управления окном («светофор»),
    действие «Новый» (`＋`, `Ctrl+N`), «Открыть…» (`Ctrl+O`), «Сохранить» (`Ctrl+S`), заголовок и
    подзаголовок активного документа с индикатором несохранённых изменений, переключатель номеров строк
    (`#`, `Ctrl+L`), переключатель переноса по словам (`↩`, `Ctrl+Alt+W`), масштабирование шрифта
    редактора (`A−`, индикатор кегля `14 пт`, `A+`, `Ctrl+-` / `Ctrl+=` / `Ctrl+0` / `Ctrl+колесо`) и
    переключатель панели поиска и замены (`🔍`, `Ctrl+F` / `Ctrl+H`).
  - Панель вкладок документов (`TAB_BAR_H = 32.0`) при открытии нескольких файлов (`Ctrl+T`,
    `Ctrl+Tab`, `Ctrl+W`, закрытие вкладки крестиком).
  - Встроенная панель поиска и замены (`FIND_BAR_H = 40.0`): живой поиск без учёта регистра с
    подсветкой всех совпадений и активного совпадения в тексте, переходы `‹` / `›` (`Enter` / `F3`),
    замена текущего совпадения («Заменить») и всех совпадений («Все»), закрытие по `Esc`.
  - Многострочный холст редактора с нумерацией строк (`GUTTER_W`), подсветкой текущей строки,
    структурным и синтаксическим оформлением строк по типу документа (`Markdown`, `Rust`,
    `TOML / Config`, `JSON / YAML`, `Скрипт`, `Код`, `HTML / XML`, `Текст`: заголовки `#`, цитаты `>`,
    списки, блоки кода, комментарии и ключевые слова), автоотступом при нажатии `Enter`, историей
    правок `Undo` / `Redo` (`Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`), выделением мышью и с клавиатуры
    (`Shift+стрелки`, `Ctrl+A`, двойной клик по слову), обменом через системный буфер обмена Wayland
    (`Ctrl+C`, `Ctrl+X`, `Ctrl+V`), приёмом файлов через Wayland drag-and-drop (`text/uri-list`) и
    неблокирующими диалогами открытия/сохранения через `feather-files --file-picker` (`Mode::Open` и
    `Mode::Save` на отдельном потоке).
  - Строка состояния (`STATUS_H = 26.0`) со статистикой документа (`Стр N, стлб M`, число строк, слов и
    символов, кодировка `UTF-8`, тип синтаксиса и статус сохранения), поддержка светлой/тёмной темы
    (`appearance.conf`), масштаба текста и дробного HiDPI (`wp_fractional_scale_v1` + `wp_viewporter`),
    локализация на 6 языков в `crates/feather-ui/src/i18n.rs`.
- Приложение интегрировано во всё окружение Пёрышка:
  - В `src/apps.rs` добавлены `IconKind::TextEdit`, `textedit_command()`, процедурная иконка
    «Текстового редактора» в стиле macOS Tahoe (блокнот с разлиновкой и пером/карандашом) и запись
    `"builtin.textedit"` в реестре приложений (Dock, Launchpad, Spotlight).
  - В `files/src/fsops.rs` (`open_external`) и `src/desktop.rs` (`open_desktop_selection`) открытие
    текстовых файлов и исходного кода (`Kind::Text`, `Kind::Code`) направлено в `feather-textedit`.
  - В `src/main.rs` добавлен отладочный сценарий `FEATHER_DEBUG_OPEN=textedit` с созданием
    демонстрационного документа (`--sample`).
- `cargo build --release` без предупреждений, все 197 тестов workspace прошли (включая модульный тест
  `textedit_renders_tabs_find_replace_undo_and_saves`). Вложенная проверка
  `FEATHER_DEBUG_OPEN=textedit`: 0 тиков CPU за 5 с в простое и у `feather-de`, и у `feather-textedit`;
  `RssAnon` композитора — 34,47 МиБ (бюджет ≤ 60 МБ), `feather-textedit` — 1,13 МиБ (`1156 kB`).

## 2026-10-25 — «Просмотр»: изображения и PDF (`feather-preview`) (Gemini/agy)

- Создан собственный Wayland-клиент `feather-preview` (`preview/Cargo.toml`, `preview/src/main.rs`,
  `preview/src/app.rs`, `preview/src/doc.rs`, `preview/src/theme.rs`) на `smithay-client-toolkit` 0.20,
  `tiny-skia` и `feather-ui` в стиле macOS Tahoe Preview:
  - Поддержка растровых изображений (`PNG`, `JPEG`, `WebP` через `image`), векторной графики (`SVG`
    через `resvg`/`usvg`) и многостраничных документов `PDF` (высокочёткая растеризация через
    `pdftoppm`/`gs` при наличии в системе + встроенный чистый Rust-парсер и растеризатор PDF-потоков
    `render_pdf_native` со сжатием `FlateDecode`, векторными путями и текстом `BT .. ET` без внешних
    зависимостей).
  - Единая панель инструментов macOS Tahoe (`TOOLBAR_H = 48.0`): кнопки управления окном («светофор»),
    переключатель боковой панели миниатюр, навигация по страницам (`‹` / `›`), заголовок и подзаголовок
    документа (`PDF · Стр. X из Y · W × H` или `PNG · W × H · размер`), управление масштабом
    (`−`, `По окну` / `100%`, `+`, колесо мыши с `Ctrl`), поворот на 90° против и по часовой стрелке
    (`↺`, `↻`, `Ctrl+R` / `Ctrl+Shift+R`), всплывающий инспектор сведений о файле (`ⓘ`, `Ctrl+I`) и
    кнопка «Открыть…» (`Ctrl+O`, неблокирующий запуск `feather-files --file-picker` в отдельном потоке).
  - Боковая панель миниатюр страниц (`SIDEBAR_W = 164.0`) для многостраничных PDF с подсветкой активной
    страницы и прокруткой, панорамирование перетаскиванием мыши при увеличении, приём файлов через
    Wayland drag-and-drop (`text/uri-list`), поддержка светлой и тёмной темы (`appearance.conf`),
    масштаба текста и дробного HiDPI (`wp_fractional_scale_v1` + `wp_viewporter`), локализация на 6
    языков в `crates/feather-ui/src/i18n.rs`.
- Приложение интегрировано во всё окружение Пёрышка:
  - В `src/apps.rs` добавлены `IconKind::Preview`, `preview_command()`, процедурная иконка «Просмотра»
    в стиле macOS Tahoe (пейзаж в белой рамке с лупой) и запись `"builtin.preview"` в реестре приложений
    (Dock, Launchpad, Spotlight).
  - В `files/src/fsops.rs` (`open_external`) и `src/desktop.rs` (`open_desktop_selection`) открытие
    файлов `.png`, `.jpg`, `.jpeg`, `.webp`, `.svg` и `.pdf` направлено в `feather-preview`.
  - В `files/src/preview.rs` быстрый просмотр (`Space` в «Файлах») дополнен рендерингом `.svg` через
    `resvg`.
  - В `src/main.rs` добавлен отладочный сценарий `FEATHER_DEBUG_OPEN=preview` с генерацией
    многостраничного демонстрационного PDF (`--sample-pdf`).
- `cargo build --release` без предупреждений, все 196 тестов workspace прошли (включая модульные тесты
  `loads_png_jpeg_webp_svg_and_multipage_pdf_and_rotates` и
  `preview_ui_renders_empty_and_multipage_pdf_and_handles_controls`). Вложенная проверка
  `FEATHER_DEBUG_OPEN=preview`: 0 тиков CPU за 5 с в простое и у `feather-de`, и у `feather-preview`;
  `RssAnon` композитора — 34,00 МиБ (бюджет ≤ 60 МБ), `feather-preview` — 28,05 МиБ.

## 2026-10-25 — Конфиденциальность: доступ программ к записи экрана (портал) (Gemini/agy)

- В `src/file_portal.rs` встроенная служба портала (`org.freedesktop.impl.portal.desktop.feather`)
  расширена интерфейсами `org.freedesktop.impl.portal.Access`,
  `org.freedesktop.impl.portal.Screenshot`, `org.freedesktop.impl.portal.ScreenCast` и объектами
  сеансов `org.freedesktop.impl.portal.Session`. Реализованы политики доступа к захвату экрана
  (`ScreenCapturePolicy`: `Ask` «Спрашивать», `Allow` «Разрешать», `Deny` «Запрещать»), режим
  отображения указателя в записи по умолчанию (`screen_capture_cursor`) и проверка индивидуальных
  правил приложений (`ScreenCaptureApp`, `evaluate_and_record_portal_access`) с автоматической
  записью новых программ, обращающихся к порталу, в `~/.config/feather-de/settings.conf`. Конфигурация
  `feather.portal` и `featherde-portals.conf` обновлена до `FileChooser;Access;Screenshot;ScreenCast;`.
- В `src/system_preferences.rs` на фоновом потоке `feather-system` добавлена синхронизация правил
  приложений с D-Bus службой `org.freedesktop.impl.portal.PermissionStore` (таблицы `screencast` и
  `screenshot`, команда `Command::SyncPortalPermission`) и подхват записанных порталом клиентов при
  `Command::Refresh`.
- В `src/settings.rs` и `src/main.rs` добавлено чтение и сохранение ключей `screen_capture_policy`,
  `screen_capture_cursor` и `screen_capture_app=<id>|<label>|<allow|deny>` в `settings.conf`, а также
  отладочное открытие `FEATHER_DEBUG_OPEN=settings-privacy`.
- В «Системных настройках» (`src/system_settings.rs`) добавлена страница «Конфиденциальность»
  (`Page::Privacy`) с выбором глобальной политики для новых запросов портала, переключателем
  показа курсора в записи, списком программ с переключением «Вкл. / Выкл.», удалением, очисткой и
  шторкой предварительного добавления установленных приложений (`privacy_picker`), локализованная на
  6 языков в `crates/feather-ui/src/i18n.rs`.
- `cargo build --release` без предупреждений, все 194 теста workspace прошли (включая новые модульные
  тесты `screen_capture_portal_policy_and_per_app_rules` и
  `screen_capture_privacy_preferences_round_trip_and_deduplicate`). Вложенная E2E-проверка
  (`FEATHER_DEBUG_PRIVACY=1`): обращение нового приложения к порталу, переключение индивидуальных
  прав и глобальной политики, сохранение в `settings.conf`, 0 тиков CPU за 5 с в простое, `RssAnon` —
  48,34 МиБ (бюджет ≤ 60 МБ).

## 2026-10-25 — Снимки экрана: папка и формат (Gemini/agy)

- В `src/screenshot.rs` добавлен тип `Format` (`Png` `.png`, `Jpeg` `.jpg`, `Webp` `.webp`) и
  настраиваемая папка сохранения (`custom_dir`, `set_custom_dir`, `default_dir`,
  `dir_display_label`, `encode_dir_id`, `parse_dir_id`). Кодировщик `save_to` / `encode_and_save_with`
  поддерживает сохранение в PNG (`png`), JPEG (`image::codecs::jpeg::JpegEncoder`, качество 92) и
  беспотерьный WebP (`image::codecs::webp::WebPEncoder::new_lossless`), при этом в буфер обмена
  Wayland (`Finished::clipboard`) при выборе JPEG/WebP одновременно предлагаются как выбранный
  MIME-тип, так и `image/png` для совместимости со всеми приёмниками вставки.
- В `src/wallpaper.rs` (`wallpaper::Picker`) переиспользован существующий фоновый поток
  `feather-picker` для запуска выбора папки `feather-files --file-picker` в режиме
  `feather_ui::picker::Mode::Directory` (`open_screenshot_dir`), а в `files/src/picker.rs`
  (`App::debug_picker_choose`) поддержано подтверждение текущей директории в режиме выбора папки.
- В `src/settings.rs` и `src/main.rs` добавлено чтение и сохранение ключей `screenshot_format` и
  `screenshot_dir` в `~/.config/feather-de/settings.conf`, а также отладочное открытие
  `FEATHER_DEBUG_OPEN=settings-screenshots`.
- На странице «Системные настройки → Рабочий стол и Dock» (`Page::Desktop` в `src/system_settings.rs`)
  добавлен раздел «Снимки экрана» с выбором формата (`PNG`, `JPEG`, `WebP`), отображением текущей
  папки сохранения и кнопками «Выбрать…» и «Сбросить», локализованный на 6 языков в
  `crates/feather-ui/src/i18n.rs`.
- `cargo build --release` без предупреждений, все 192 теста workspace прошли (включая новый модульный
  тест `formats_encode_save_to_custom_directory_and_roundtrip_paths`). Вложенная E2E-проверка
  (`FEATHER_DEBUG_SCREENSHOT_SETTINGS=1`): выбор пользовательской папки, сохранение снимков в PNG,
  JPEG и WebP, сброс папки и запись в `settings.conf`, 0 тиков CPU за 5 с в простое, `RssAnon` —
  50,49 МиБ (бюджет ≤ 60 МБ).

## 2026-10-25 — Язык и регион; перевод интерфейса на популярные языки (Gemini/agy)

- Создан модуль `feather_ui::i18n` (`crates/feather-ui/src/i18n.rs`) с поддержкой 6 популярных
  языков интерфейса (`Lang`: Русский `ru`, English `en`, Español `es`, Deutsch `de`, Français `fr`,
  中文 `zh`) и 8 региональных профилей (`Region`: Россия, США, Великобритания, Германия, Франция,
  Испания, Китай, Казахстан), а также региональных настроек (`use_24h_time`, `first_weekday_monday`,
  `metric_units`).
- В `feather_ui::scale` (`crates/feather-ui/src/scale.rs`) и `feather_ui::appearance`
  (`crates/feather-ui/src/appearance.rs`) добавлены атомарные и потоково-локальные состояния языка
  и региона с упаковкой в `LATEST_CONFIG`, позволяющей наблюдателю `feather-appearance` живьём
  доставлять смену языка и региона в собственные приложения («Файлы», «Заметки») без перезапуска.
- В `FontSystem` (`crates/feather-ui/src/text.rs`) встроен прозрачный перевод строк интерфейса через
  таблицу `TABLE` и шаблонные правила `i18n::tr`, при этом `TextInput`
  (`crates/feather-ui/src/input.rs`) использует `measure_raw` / `draw_raw`, чтобы не переводить
  пользовательский ввод.
- Локализованы часы в строке меню (`MacShell::format_ru_clock` в `src/shell.rs`) и на экране
  блокировки (`session_lock::clock_text` в `src/session_lock.rs`) с учётом языка, региона и
  12/24-часового формата. В `src/apps.rs` (`AppRegistry`) добавлен разбор локализованных полей
  `Name[<lang>]=` и `Comment[<lang>]=` из `.desktop`-файлов с автоматическим перестроением реестра
  при смене языка, а в `spawn_wayland_command` — передача `LANGUAGE`, `LC_TIME` и `LC_MEASUREMENT`
  дочерним процессам.
- В `src/settings.rs` добавлено сохранение и чтение `language`, `region`, `use_24h_time`,
  `first_weekday_monday` и `metric_units` в `settings.conf`. В `src/system_settings.rs` реализована
  страница `Page::Language` («Язык и регион», `FEATHER_DEBUG_OPEN=settings-language`) с выбором
  основного языка, региона, 24-часового времени, первого дня недели, единиц измерения и живым
  примером форматирования даты, времени, чисел, валюты и температуры.
- `cargo build --release` без предупреждений, все 191 тест workspace прошли. Вложенная E2E-проверка
  (`FEATHER_DEBUG_LANGUAGE=1`): переключение всех 6 языков, региона, 12/24-часового формата, дня
  недели и единиц измерения, сохранение в `settings.conf`, 0 тиков CPU за 5 с в простое, `RssAnon` —
  42,00 МиБ (бюджет ≤ 60 МБ).

## 2026-10-25 — Универсальный доступ: крупный текст, контраст, меньше прозрачности, залипание клавиш (Gemini/agy)

- В `feather-ui::scale` (`crates/feather-ui/src/scale.rs`) и `feather-ui::appearance`
  (`crates/feather-ui/src/appearance.rs`) добавлены атомарные и потоково-локальные флаги
  `high_contrast` и `reduce_transparency`, упакованные в `LATEST_CONFIG` и синхронизируемые
  наблюдателем `feather-appearance` живьём в собственные приложения («Файлы», «Заметки»).
- В `src/theme.rs`, `src/shell.rs`, `src/raster.rs`, `src/system_settings.rs` и
  `crates/feather-ui/src/appearance.rs` реализованы визуальные режимы:
  - **«Уменьшить прозрачность»** (`reduce_transparency`): заменяет полупрозрачное размытие фона
    (`ui_raster::frosted`) в `fill_frosted`, `draw_glass_panel` и `raster_cc_backdrop` сплошной
    непрозрачной заливкой и делает непрозрачными строку меню (`BarColors`), Dock (`dock_fill`),
    меню, Пункт управления, уведомления и боковые панели «Файлов»/«Заметок».
  - **«Увеличить контраст»** (`high_contrast`): усиливает контраст вторичного и третичного текста,
    разделителей (`separator`), контуров окон и стеклянных панелей (`window_outline`, `glass_stroke`),
    а также обводит карточки, переключатели и кнопки в «Системных настройках» и клиентских
    приложениях чёткими границами.
- В `src/main.rs` и `src/input.rs` реализовано **залипание клавиш** (`sticky_keys`):
  одиночное нажатие и отпускание `Shift`, `Ctrl`, `Alt` или `Super` без других клавиш фиксирует
  модификатор в состоянии XKB (`latched_modifiers`) до следующего нажатия обычной клавиши, после
  чего зафиксированные модификаторы автоматически отпускаются (`release_latched_modifiers`);
  повторное нажатие уже зафиксированного модификатора снимает фиксацию.
- В `src/settings.rs` добавлено сохранение и чтение `high_contrast`, `reduce_transparency` и
  `sticky_keys` в `settings.conf`. В `src/system_settings.rs` добавлена страница
  `Page::Accessibility` («Универсальный доступ», пиктограмма в боковой панели и ключ
  `FEATHER_DEBUG_OPEN=settings-accessibility`) с разделами «Зрение» (размер текста интерфейса,
  увеличение контраста, уменьшение прозрачности) и «Клавиатура и ввод» (залипание клавиш).
- `cargo build --release` без предупреждений, все 190 тестов workspace прошли. Вложенная E2E-проверка
  (`FEATHER_DEBUG_ACCESSIBILITY=1`): переключение всех четырёх режимов, проверка ввода `"Aab"` с
  залипанием `Shift` и двойным нажатием для снятия фиксации, сохранение в `settings.conf`,
  0 тиков CPU в простое, `RssAnon` — 54,84 МиБ (бюджет ≤ 60 МБ).

## 2026-10-25 — «Об этом компьютере»: процессор, память, видеокарта и диски (Gemini/agy)

- В `system_preferences::State` (`src/system_preferences.rs`) добавлена структура `HardwareInfo`
  (`cpu`, `memory`, `gpu`, `disks`), заполняемая в фоновом потоке `feather-system` без дочерних
  процессов и без блокировки цикла событий:
  - `parse_cpu_info`: читает `/proc/cpuinfo` (модель, частота и число ядер с русским склонением);
  - `parse_mem_info`: читает `/proc/meminfo` (`MemTotal` и `MemAvailable`);
  - `scan_gpu_info` и `lookup_pci_gpu`: определяют активную видеокарту через `/sys/class/drm/card*/device`
    (`uevent`, `mem_info_vram_total`) и потоковый поиск модели/подсистемы в `pci.ids`;
  - `scan_disks_info` и `format_disks_info`: запрашивают объём и свободное место корневого раздела
    через `statvfs("/")` и список физических накопителей из `/sys/block` (`nvme*`, `sd*`, `vd*`, `mmcblk*`).
  При повторном открытии окна «Об этом компьютере» (`open_or_focus_builtin`) запрашивается
  `Command::Refresh` для обновления доступной памяти и свободного места на диске.
- Обновлено окно «Об этом компьютере» (`BuiltinWindowKind::AboutFeather` в `src/window.rs`):
  добавлена карточка характеристик (Процессор, Память, Видеокарта, Диски, Память оболочки,
  Оформление, Масштаб, Раскладка), расширена колонка значений и поддержан ключ
  `FEATHER_DEBUG_OPEN=about`.
- `cargo build --release` без предупреждений, все 190 тестов workspace прошли (включая модульные
  тесты парсеров `hardware_parsers_format_cpu_memory_gpu_and_disks` и рендер светлой/тёмной
  фикстур окна `AboutFeather`). Вложенная проверка с открытым окном «Об этом компьютере»:
  0 тиков CPU за 5 с в простое, `RssAnon` композитора — 33,57 МиБ (бюджет ≤ 60 МБ).

## 2026-10-25 — Автозапуск программ при входе по стандарту XDG Autostart (Gemini/agy)

- Реализована поддержка стандарта Linux XDG Autostart (`$XDG_CONFIG_HOME/autostart/*.desktop`,
  обычно `~/.config/autostart/`):
  - Фоновый рабочий поток `feather-system` (`src/system_preferences.rs`) сканирует все видимые
    установленные приложения (`Type=Application`), собственные программы Пёрышка
    (`feather-files.desktop`, `feather-terminal.desktop`, `feather-notes.desktop`) и каталог
    `$XDG_CONFIG_HOME/autostart/*.desktop`, учитывая `Hidden`, `X-GNOME-Autostart-enabled`,
    `OnlyShowIn` и `NotShowIn` (`FeatherDE`).
  - Поддержаны команды добавления (`Command::AddAutostart`), включения/отключения без потери
    файла (`Command::ToggleAutostart`, меняющий `Hidden=true` и `X-GNOME-Autostart-enabled=false`)
    и удаления записи (`Command::RemoveAutostart`).
- При входе в сессию Пёрышка (`FeatherCompositor::maybe_launch_autostart` в `src/main.rs`) после
  готовности каталога приложений (`appmenu::Update::Ready`) и снимка `feather-system`
  автоматически запускаются все включённые записи из `~/.config/autostart` без чтения диска на
  цикле событий композитора.
- На странице «Системные настройки → Приложения» (`Page::Defaults` в `src/system_settings.rs`)
  добавлен раздел «Автозапуск при входе» со списком записей, переключением «Вкл. / Выкл.»,
  удалением и модальным листом выбора установленного приложения с живым поиском
  (`Action::AutostartPicker`). В `Layout::push` добавлен автоматический расчёт `right_reserve`
  для правых кнопок в строках `Style::Row`.
- `cargo build --release` без предупреждений, все 189 тестов workspace прошли (включая тесты
  чтения/записи/фильтрации `OnlyShowIn`/`NotShowIn`/переключения/удаления `.desktop` в
  `system_preferences::tests` и проверки геометрии/поиска в `system_settings::tests`).
  Вложенная E2E-проверка с `FEATHER_AUTOSTART=1` подтвердила автоматический старт
  `feather-notes.desktop` из `$XDG_CONFIG_HOME/autostart`: 0 тиков CPU за 5 с в простое,
  `RssAnon` композитора 32,88 МиБ, клиента — 1,04 МиБ.

## 2026-10-25 — «Оформление»: цвет акцента, цвет выделения и размер текста интерфейса (Gemini/agy)

- В `feather-ui::scale` и `settings.conf` добавлены настройки:
  - `AccentColor` (`accent_color`: 8 цветов macOS Tahoe — Синий, Фиолетовый, Розовый, Красный,
    Оранжевый, Жёлтый, Зелёный, Графитовый), применяемый к системной палитре (`Palette::accent`),
    плиткам рабочего стола (`src/desktop.rs`), стилям GTK 3/4 (`src/gtk_theme.rs`), а также
    клиентам «Файлы» и «Заметки» (`feather_ui::appearance::colors::accent()`).
  - `Option<AccentColor>` (`highlight_color`: «Как цвет акцента» либо один из 8 цветов),
    применяемый к `Palette::highlight`, выделению текста во всех полях ввода `TextInput`
    (`crates/feather-ui/src/input.rs`) и редакторе «Заметок» (`notes/src/app.rs`), а также к
    прямоугольнику выделения мышью на рабочем столе (`Desktop::band_buffers`) и в «Файлах»
    (`files/src/app.rs`).
  - `TextSize` (`text_size`: «Мелкий» 92 %, «Обычный» 100 %, «Крупный» 110 %, «Очень крупный»
    120 %), масштабирующий измерение, усечение и отрисовку шрифта интерфейса в
    `crates/feather-ui/src/text.rs` без затрагивания моноширинной сетки «Терминала».
- На странице «Системные настройки → Оформление» (`Page::Appearance`) добавлены строки
  «Цвет акцента» (8 кружков `Style::ColorSwatch`), «Цвет выделения» (9 кружков: «Как цвет акцента»
  с двойным кольцом + 8 цветов) и сегментный переключатель «Размер текста интерфейса»
  («Мелкий / Обычный / Крупный / Макс.»). Наблюдатель `feather-appearance`
  (`crates/feather-ui/src/appearance.rs`) отслеживает все 4 параметра в `settings.conf` через
  `inotify` и атомарно применяет их на потоке цикла событий клиента (`appearance::sync`).
- `cargo build --release` без предупреждений, все 189 тестов workspace прошли (включая новые
  тесты сохранения/загрузки `settings.conf`, живого отслеживания `feather-appearance` и
  проверку геометрии кликов и фикстур `Page::Appearance` на масштабах ×1 / ×1,25 / ×2).
  Вложенные проверки `bench/client-ui-check.py` (×1,25): для «Файлов» пик `RssAnon` композитора
  24,59 МиБ, клиента — 4,38 МиБ, 0 тиков CPU за 5 с; для «Заметок» пик композитора 24,66 МиБ,
  клиента — 1,04 МиБ, 0 тиков CPU за 5 с.

## 2026-10-25 — Bluetooth (BlueZ): включение, поиск и подключение (Gemini/agy)

- Добавлены фоновый поток `feather-bluetooth` (`src/controls/bluetooth.rs`, стек 256 КиБ,
  событийная подписка на `org.bluez` через `ObjectManager` без опроса по таймерам),
  живая карточка и подпанель Bluetooth в Пункте управления (`control_panel::Page::Bluetooth`),
  а также страница «Системные настройки → Bluetooth» (`system_settings::Page::Bluetooth`).
- Поддержаны включение/выключение адаптера (`org.bluez.Adapter1.Powered`), поиск устройств
  (`StartDiscovery` / `StopDiscovery` с автоматической остановкой при закрытии UI Bluetooth),
  подключение и сопряжение (`Pair` + `Trusted = true` + `Connect`), отключение (`Disconnect`),
  удаление сохранённых устройств (`RemoveDevice`), отображение заряда батареи
  (`org.bluez.Battery1.Percentage`) и фильтрация безымянных BLE-устройств с MAC-заглушками.
  В закрытом состоянии изменения `RSSI` игнорируются, обеспечивая 0 % CPU в простое.
- `cargo build --release` без предупреждений, все 188 тестов workspace прошли (включая
  приватный D‑Bus тест `private_bus_bluez_object_manager_and_device_actions`, модульный тест
  подпанели Пункта управления и фикстуры светлой/тёмной тем на масштабах ×1 / ×1,25 / ×2).
  Сквозной вложенный сценарий `bench/bluetooth-settings-check.py` (×2, `FEATHER_DEBUG_INPUT_ONLY=1`,
  приватная шина D‑Bus): без снимка пик `RssAnon` 47,96 МиБ, установившийся 38,10 МиБ,
  0 тиков CPU за 5,04 с; со снимком пик 92,62 МиБ, установившийся 53,06 МиБ (≤ 60 МБ),
  0 тиков CPU за 5,03 с. [BLUETOOTH.md](docs/BLUETOOTH.md).

## 2026-10-25 — раздел «Сеть»: сохранённые Wi‑Fi, Ethernet и VPN (Gemini/agy)

- Добавлен раздел «Системные настройки → Сеть» (`Page::Network`) и расширен фоновый
  поток `feather-network`: отображение и управление Wi‑Fi (включая встроенную шторку
  ввода пароля WPA2/WPA3 с маскированием `draw_masked` и `Zeroizing<String>`),
  сохранёнными профилями Wi‑Fi (`SavedWifi`: статус, переключение «Авто»/«Вручную»
  через `GetSettings` + `GetSecrets` + `Update` без потери пароля, удаление через `Delete`),
  проводными адаптерами Ethernet (`Device.Wired`: наличие кабеля, скорость в Мбит/с,
  подключение/отключение) и профилями VPN / WireGuard (`ActivateConnection` /
  `DeactivateConnection`).
- Детальный снимок (`detailed = true`) запрашивается только при открытой подпанели Wi‑Fi
  Пункта управления или открытой странице «Сеть»; кнопка «Настройки сети…» в Пункте
  управления переводит прямо в «Системные настройки → Сеть». Ошибки команд сохраняются
  на странице до следующего явного действия и не стираются фоновыми снимками.
- `cargo build --release` без предупреждений, все 184 теста workspace прошли (включая
  расширенный приватный D‑Bus тест `controls::network::tests` и фикстуры светлой/тёмной
  тем на масштабах ×1 / ×1,25 / ×2). Сквозной вложенный сценарий
  `bench/network-settings-check.py` (×2, `FEATHER_DEBUG_INPUT_ONLY=1`, приватная шина
  D‑Bus): без снимка пик `RssAnon` 47,48 МиБ, установившийся 37,46 МиБ, 0 тиков CPU за
  5,03 с; со снимком пик 97,68 МиБ, установившийся 58,12 МиБ (≤ 60 МБ), 0 тиков CPU за
  5,03 с. [NETWORK.md](docs/NETWORK.md).

## 2026-10-25 — системные звуки и настройки сигналов (Codex)

- «Звук»: предупреждения с тремя собственными сигналами и предпрослушиванием,
  уровень 0–100 %, звук снимка экрана и отключаемый отклик клавиш громкости.
  Параметры сохраняются; автоматические сигналы соблюдают «Не беспокоить» и блокировку.
- Добавлены `xdg_system_bell_v1`, GTK system_bell и BEL собственного Терминала.
  Уведомления и интерфейс используют один спящий worker: синтез PCM/memfd,
  запуск и ожидание проигрывателя вне цикла событий. Всплески отбрасываются,
  зависший процесс завершается; при отсутствии темы есть встроенный сигнал уведомления.
- Release без предупреждений, 184 теста прошли. Вложенные клики, настоящий notify-send
  и Терминал проверены подставным проигрывателем, настройки восстановились.
  Без снимка ×2: пик 48,54 МиБ, 0 тиков/5,040 с; со снимком: 92,97 МиБ,
  возврат ниже 60 МБ за 0,208 с, 0 тиков/5,049 с. Страница и темы просмотрены.
  Регрессия микрофона: 11 команд, 0 тиков/5,042 с, без ввода хоста.
  Слышимый результат в DRM и общие пики CPU/GL остаются открытыми;
  рабочая DRM-сессия не перезапускалась. [SYSTEM_SOUNDS.md](docs/SYSTEM_SOUNDS.md).

## 2026-10-25 — защита Alt+Tab от неверного выбора (Codex + Gemini/agy)

- Фактически активная программа начинает снимок MRU даже после смены Spaces.
  Клавиатурный выбор защищён от дрожания указателя; hit testing использует текущую
  геометрию до первого кадра. Таймер показа относится к конкретному открытию.
- Подтверждение разрешает актуальную группу через живое окно; закрытый выбор
  не запускает приложение заново. Свёрнутое окно другого стола восстанавливается
  видимым. Escape/потеря фокуса отменяют панель, перехваченные key releases не
  уходят новому клиенту после закрытия.
- Найден воспроизводимый конфликт `grp:alt_shift_toggle`: XKB скрывает логический
  Alt или Shift в зависимости от порядка нажатия. Для переключателя дополнительно
  учитываются удерживаемые левый Alt и оба Shift; AltGr сохраняет своё назначение.
- Все 180 тестов прошли, release без предупреждений. Вложенные raw-key сценарии:
  оба порядка Alt/Shift, 32 быстрых переключения, закрытие/отмена/потеря фокуса;
  регрессии Dock с настоящими окнами/кликом по Alt+Tab и медиаклавиш прошли. Без снимка ×2:
  пик 41,20 МиБ, 0 тиков/5,039 с; со снимком 87,33 МиБ, возврат ниже 60 МБ за 0,100 с.
  Общие пики сцены/GL остаются открытыми; рабочая DRM-сессия не перезапускалась.
- Gemini 4 Argon через agy выполнил статическое ревью и предложил патчи; Codex
  проверил и адаптировал их, самостоятельно добавил проверки и исправление конфликта
  раскладки. Подробности, команды и ограничения: [SWITCHER.md](docs/SWITCHER.md).

## 2026-10-25 — настройки микрофона и страница звука (Claude, Codex, Gemini/agy)

- Завершена оставленная Claude служебная часть: «Системные настройки → Звук»
  показывает микрофоны и выходы, выбор устройства, уровень 0–100 % и mute.
  Клик и перетаскивание регулятора сохраняют баланс; при смене входа переносятся
  только записи с прежнего входа по умолчанию. Monitor sources исключены,
  недоступные аналоговые разъёмы помечены явно.
- Снимки приходят по событиям Pulse/PipeWire и обновляют страницу при закрытом CC.
  Запросы/ожидания остаются на audio worker, CPU-кадр — на raster worker;
  нового опроса и автоматической записи микрофона нет. Ошибки входов не ломают выходы.
  Команды громкости и sink-события используют сохранённый снимок входов; source/server
  обновляют его через отдельный флаг, поэтому подписка не теряет изменения, а Fn
  не ждёт лишних запросов микрофона.
- По статическому ревью Gemini 4 Argon через agy исправлены исчезновение ошибки
  команды при новом снимке, применение плавного перетаскивания и потеря баланса
  после нуля. agy подготовил изменения, Codex проверил и применил их, добавил
  проверки ошибки команды и применения уровня до отпускания.
- Release без предупреждений, все 178 тестов прошли; фикстуры страницы проверены
  в светлой/тёмной теме при ×1/1,25/2. Финальный вложенный прогон ×2 без снимка:
  пик 46,73 МиБ, простой 0 тиков/5,040 с, ввод хоста отсутствует. Со снимком:
  пик 92,21 МиБ, возврат ниже 60 МБ за 0,102 с; общие пики GL/CPU ещё не приняты. Воспроизводимые вложенные прогоны и итоговые замеры:
  [MICROPHONE.md](docs/MICROPHONE.md). Рабочая DRM-сессия не перезапускалась;
  физическая запись/mute после нового входа остаются ручной приёмкой.
  Звуки предупреждений и интерфейса оставлены отдельным пунктом Roadmap.

## 2026-10-24 — несколько мониторов и виртуальная проверка (Codex)

- Выходы основной GPU получают отдельные CRTC, scanout-буферы и damage. Udev hotplug
  заменяет предположение об одном мониторе; отключённые выходы удаляются из Wayland.
- В «Дисплеях» сохраняются основной экран и расположение остальных. Меню/Dock — на
  основном, координаты слева/сверху могут быть отрицательными. Окна разворачиваются
  на своём экране; после отключения дисплея возвращаются на доступный. Поверхности
  получают enter/leave, всплывающие меню ограничены экраном родителя.
- Блокировка, DPMS, VT и ночная гамма учитывают все выходы. Внешний клиент блокировки
  создаёт поверхность для каждого экрана; гибель владельца сохраняет блокировку.
  Подтверждение защищённого DRM-кадра ждёт все выходы, общего CPU-буфера экранов нет.
- Release без предупреждений, 172 теста прошли. Виртуальные сценарии без снимка ×2:
  0 тиков/≥5 с, пик до 44,88 МиБ; Fn повторно проверены. Визуальный прогон дал 1 тик
  за 5 с: это отмечено отдельно, общая приёмка производительности не закрыта.
- Виртуальная проверка использует настоящий Терминал и Wayland-клиентов: перенос,
  максимизация/fullscreen, смена основного, отключение/возврат, сохранение и блокировка.
  Физического второго монитора нет: аппаратная приёмка KMS/hotplug/VT и бюджеты
  нескольких выходов остаются открытыми. Масштаб общий, одна GPU. [MONITORS.md](docs/MONITORS.md).

## 2026-10-24 — изоляция ввода при проверке простоя после Fn/громкости (Codex)

- Установлена причина прежних 2–5 тиков: тестовое окно принимало движения мыши хоста.
  `FEATHER_DEBUG_INPUT_ONLY` теперь задаёт пустую область ввода Winit до первого кадра;
  внутренние сценарии ввода сохраняются. Рабочая DRM-сессия не перезапускалась.
- Проверка аудио умеет считать имена протокольных методов без сохранения аргументов
  и отклоняет замер с входящим вводом хоста. Окно замера CPU выбирается длиной не
  менее 5 с, в отчёт добавлена его фактическая длительность.
- Release без предупреждений, все 167 тестов workspace повторно прошли.
  Прогоны громкости без снимка ×1/×2: 0 тиков за
  ≥5,03 с, пики 25,95/31,53 МиБ. Протокольный прогон ×2: 0 тиков, 0 событий ввода
  хоста. Проверены настройка сочетаний, внутренние клики и восстановление после
  перезапуска: оба раза 0 тиков. Пункт вложенного простоя в ROADMAP закрыт;
  настоящая Fn-клавиатура/DRM и общие бюджеты кадра открыты. [AUDIO_KEYS.md](docs/AUDIO_KEYS.md).

## 2026-10-24 — центрирование значка терминала в Dock (Codex)

- После обрезки прозрачных полей почти квадратные плитки центрируются по обеим осям.
  Papirus Terminal имеет видимую область 88×80 при растре 100×100: прежде верх совпадал
  с ячейкой, а весь зазор оставался снизу. Теперь смещение делится поровну; при значке
  50 пунктов терминал опускается примерно на 2,3 пункта. Общая сетка Dock не меняется.
- Release без предупреждений; финальный кадр самого композитора ×2 просмотрен:
  `/tmp/feather-audio-keys-final/frame.png`.

## 2026-10-24 — клавиши громкости / Fn (Codex)

- Стандартные мультимедийные клавиши: ±5 %, mute, повтор при удержании. Обычные
  F10/F11/F12 сохраняются. Команды идут после фильтра клавиатуры на существующий
  audio worker, быстрые нажатия объединяются с сохранением порядка и баланса каналов.
- Небольшой индикатор над Dock показывает подтверждённое состояние и исчезает через
  1,4 с. Обновляется Пункт управления, сбрасывается устаревшее превью его ползунка.
- 167 тестов прошли; отдельный fake pactl проверяет полный путь клавиш, смену и
  отключение выходов, удержание и завершение повтора. Реальная громкость не менялась.
  Снимок просмотрен, release чистый. **Приёмка простоя открыта:** визуальный прогон 0
  тиков/5 с, часть прогонов без снимка 2–5 тиков; причина не установлена. Аппаратная
  проверка Fn/DRM и общие CPU/GL-бюджеты также открыты. [AUDIO_KEYS.md](docs/AUDIO_KEYS.md).

## 2026-10-24 — свои сочетания клавиш и автоповтор встроенных полей (Codex)

- «Клавиатура → Сочетания действий»: запись комбинации для 16 действий, проверка
  конфликтов, отключение и возврат стандартных. Назначения сохраняются; работают и
  в русской раскладке. Фокусирующие действия выполняются после фильтра клавиатуры.
- Поиск, Launchpad, дата/время, поиск поясов и пароль Wi-Fi повторяют удержанную клавишу
  с выбранными задержкой/скоростью. Один отменяемый таймер; клики, смена фокуса и
  отпускание останавливают повтор. Клиентам лишние события клавиатуры не отправляются.
- Поздняя компиляция раскладок больше не возвращает прежнюю скорость повтора.
- 165 тестов, release без предупреждений; вложенные сценарии ×1/×2, запись через
  интерфейс и восстановление после перезапуска, снимок просмотрен. ×1 без снимка:
  пик 33,68 МиБ, простой 0 тиков/5 с. Приёмка холодных CPU/GL-кадров и DRM открыта.
  [KEYBOARD.md](docs/KEYBOARD.md).

## 2026-10-24 — тема GTK «Пёрышко»: светофоры в Firefox и программах GTK (Claude)

- `Feather`/`Feather-Dark` поверх встроенной Adwaita (GTK 3/4) и пользовательский
  `gtk.css` для libadwaita: светофоры слева, плоская шапка, скругления, синий акцент,
  светлый/тёмный вариант вслед за оформлением. KDE-модуль кнопок отключается.
- Всё изменённое сохраняется и возвращается выключателем «Программы GTK в стиле
  Пёрышка». Только в собственной сессии. [GTK_THEME.md](docs/GTK_THEME.md).

## 2026-10-24 — Dock слева и справа (Claude)

- Раскладка Dock считается в его собственных осях (вдоль панели и к краю). Боковой Dock —
  повёрнутый буфер, значки и текст не поворачиваются: `DockMap` переводит позиции, все
  проверки попадания идут через `dock_local`/`dock_global_rect`. Подпись при наведении
  стоит сбоку, меню открывается внутрь экрана, прыжок при запуске идёт от края, точки
  окон у края, автоскрытие уезжает в свою сторону.
- Развёрнутые окна и сетка рабочего стола оставляют место сбоку (`maximized_area`,
  `dock_side_reserved`). Настройка «Положение на экране»: слева / снизу / справа.
- Офлайн-лист `dock_edge_sheet` (ignored, `FEATHER_DOCK_SHEET`) проверяет вид и попадание
  на каждом краю. 147 тестов.
- Отладка MouseVPN: тестовое окно умеет «спрятаться в трей» и показаться заново
  (`TAURI_HIDE=1`, `FEATHER_DEBUG_MINIMIZE=hide`). Кнопки работают, ошибка пока не воспроизведена.

## 2026-10-24 — клавиатура и Dock в Системных настройках (Claude)

- «Клавиатура → Клавиши»: задержка автоповтора (1000–150 мс) и скорость (10–70/с)
  применяются сразу во всех программах (`wl_keyboard.repeat_info`). Caps Lock: обычный,
  Control, Escape, переключение языка или ничего (опция XKB, компилируется вместе с
  раскладками на потоке настроек).
- «Рабочий стол и Dock»: размер значков 40/50/64 (буфер, увеличение, место под Dock у
  развёрнутых окон и сетка рабочего стола считаются от него) и автоскрытие. Dock
  уезжает пружиной на GPU, появляется у нижнего края, спрятанный не ловит клики.
  Развёрнутые окна сразу берут новую высоту.
- 147 тестов. Положение слева/справа и свои сочетания клавиш — отдельными шагами.

## 2026-10-24 — ярлыки программ на рабочем столе из Launchpad (Claude)

- Значок из Launchpad, брошенный на рабочий стол, создаёт там ярлык `.desktop` в клетке
  под курсором, а брошенный на папку рабочего стола — ярлык в ней. Позиция пишется
  раньше файла в том же потоке, поэтому ярлык сразу встаёт на место.
- Рабочий стол показывает ярлыки с именем и значком программы (как в Launchpad) и
  запускает их двойным кликом или Enter. Запускаются только исполняемые ярлыки, как в
  GNOME/KDE: скачанный `.desktop` сам не запустится. Свои ярлыки Пёрышко создаёт с 0755.
  Для встроенных окон ярлык не создаётся.
- Сценарий `FEATHER_DEBUG_LAUNCHER` (своя папка рабочего стола), тесты разбора Exec и
  Name[ru].
- Над окном программы перенос из Launchpad становится обычным Wayland-переносом файла:
  временный исполняемый ярлык в `$XDG_RUNTIME_DIR/feather-launchers`, поэтому «Файлы»
  копируют его в открытую папку. Значок остаётся под курсором. Если программа его не
  приняла, Dock закрепляет программу, а рабочий стол создаёт ярлык.

## 2026-10-24 — «Файлы»: заголовок и путь по отпусканию, перенос окна за них (Claude)

- Имя папки вверху открывало поле пути уже при нажатии, и окно нельзя было потащить.
  Теперь сдвиг больше чем на 4 px переносит окно, а клик открывает поле при отпускании.
  Кнопки пути внизу так же: переход при отпускании на той же кнопке, сдвиг переносит окно.

## 2026-10-24 — ползунок громкости и меню Dock (Claude)

- Ползунки Control Center не просили новый кадр при перетаскивании и двигались только по
  клику. Теперь кадр запрашивается на каждое движение. Громкость меняется во время
  перетаскивания (команда не чаще чем через 2 %), после отпускания показывается новое
  значение, пока звуковая служба его не подтвердит, без рывка к старому.
- В меню значка Dock «Завершить» последним пунктом, как в macOS.

## 2026-10-24 — ночной режим и яркость (Claude)

- Ночной режим: вручную или по расписанию, 4 степени тепла, плавный переход за ~10 с на
  существующем секундном тике. Гамма-таблица CRTC ставится заново после VT и modeset.
  Страница «Дисплеи».
- Яркость: ползунок в Control Center и клавиши яркости. Подсветка ноутбука через logind,
  внешний монитор через DDC/CI (`ddcutil`) на отдельном потоке, пишется только последнее
  значение. Проверено на LG HDR 4K (DDC/CI, 117 мс на запись).
- 152 теста. [DISPLAY_COLOR.md](docs/DISPLAY_COLOR.md).

## 2026-10-24 — значки трея и языка на любых обоях, размер окна после разворачивания (Claude)

- Трей: значки сохраняют свои цвета. Если значок по яркости сливается с панелью (белый на
  светлых обоях, тёмный на тёмных), под ним мягкий круг. Индикатор языка берёт цвет букв
  от своей плашки, а не от темы. Раньше на тёмных обоях и в выделенной строке меню языков
  буквы пропадали.
- Проверено офлайн-листом `menubar_contact_sheet` (ignored-тест, пишет PNG): 3 встроенных
  обоев и 4 градиента × светлая/тёмная тема × обычное состояние, наведение на язык, открытое
  меню языков. Шесть типов значков трея.
- Окна: размер до разворачивания запоминается только у показанного окна с настоящим
  размером. Electron/Chromium разворачиваются до первого кадра, и запомненный 0×0 при
  перетаскивании сжимал окно до минимума (программа потом сохраняла этот размер).
  Без запомненного размера окно восстанавливается в 60 % экрана по центру. Перетаскивание
  за нашу шапку тоже разворачивает окно обратно, курсор держит ту же точку шапки.
  149 тестов.

## 2026-10-24 — меню-бар по обоям и заметные значки трея (Claude)

- Цвет меню-бара (текст, подложка, подсветка) выбирается по яркости обоев под ним, как в
  macOS Tahoe, а не по теме. На тёмных обоях («Сияние») текст белый и нет светлой дымки.
  Яркость считается один раз при смене обоев по уже размытой копии.
- Значки трея: одноцветные (например белые символьные) перекрашиваются в цвет текста бара,
  цветные, если почти сливаются с фоном, получают мягкую подложку. Разбор только при
  перерисовке бара.
- 147 тестов. Снимок не делался: хост вложенного режима был неактивен.

## 2026-10-24 — Mission Control: миниатюры, удаление стола, Dock (Claude)

- Плитки других столов показывают их окна в миниатюре. Крестик удаляет стол и переносит
  его окна на соседний. Dock во время обзора нажимается. 146 тестов.

## 2026-10-24 — Mission Control (Claude)

- Ctrl+Alt+↑ или активный угол: окна стола раскладываются пружиной (GPU-масштаб
  настоящих буферов), фон затемняется, сверху полоса столов с «+». Клик выбирает окно
  или стол, перетаскивание переносит окно на стол или на новый стол.
- 146 тестов, сценарий `FEATHER_DEBUG_MISSION`, снимок. [WINDOWS.md](docs/WINDOWS.md).

## 2026-10-24 — рабочие столы, шаг 1 (Claude)

- Окна принадлежат столам. Ctrl+Alt+←/→ переключает, Ctrl+Alt+Shift+←/→ переносит
  окно. Столы создаются шагом вправо и пропадают, когда пустой последний стол покидают.
- Окна других столов скрыты, но доступны из Alt+Tab и Dock, которые переводят на их стол.
  Сдвиг столов пружиной на GPU.
- 144 теста, сценарий `FEATHER_DEBUG_SPACES`, снимок анимации. [WINDOWS.md](docs/WINDOWS.md).

## 2026-10-24 — Alt+` и активные углы (Claude)

- Alt+`/Super+` (в русской раскладке «ё») перебирает окна активной программы по кругу,
  с Shift — назад. Без панели, как Cmd+` в macOS.
- Активные углы: Launchpad, рабочий стол, центр уведомлений, Spotlight, блокировка;
  настраиваются в «Рабочий стол и Dock», сохраняются. Без таймеров, однократное
  срабатывание, не срабатывают при перетаскивании.
- 143 теста. [WINDOWS.md](docs/WINDOWS.md).

## 2026-10-24 — глобальное меню GTK (Claude)

- `gtk_shell1` v1 из официального XML GTK: адрес меню-бара и действий окна, capability
  глобального меню-бара. GTK3 и GTK4 сами убирают меню из окна.
- `org.gtk.Menus`/`org.gtk.Actions` на потоке appmenu строят то же дерево, что DBusMenu.
  Работают секции, подменю, выключенные пункты, галочки, выбор одного из, сочетания из
  `accel`, обновление по `Changed` и при открытии, активация действий.
- 141 тест, `bench/gtkmenu.py`: GTK 3 и 4 вложенно, снимки просмотрены, File/New вызывает
  действие. [APPMENU.md](docs/APPMENU.md#gtk).

## 2026-10-24 — терминал: курсор при стрелках (Claude)

- Стрелки влево/вправо в bash двигали курсор, но на экране он стоял. Readline двигает
  его возвратом на символ (`\b`) и CSI C/D, а такие движения не меняют ячеек, поэтому
  строку никто не перерисовывал. `Term::take_dirty` теперь помечает строку, которую
  курсор покинул, и строку, где он стоит. Тест на BS, CSI C, CUP и скрытие курсора.
- XWayland проверен с настоящим xwayland-satellite 0.8.3: окна `xmessage` и GTK
  (`GDK_BACKEND=x11 zenity`) со значками в Dock.

## 2026-10-24 — XWayland через xwayland-satellite, запуск по требованию (Claude)

- Композитор сам держит X-дисплей `:N` (lock-файл и оба сокета). xwayland-satellite
  стартует только при первом X-клиенте и получает сокеты через `-listenfd`. После выхода
  сокеты снова отслеживаются. Три быстрых падения подряд отключают X. При сигналах
  сокет и lock удаляются. `DISPLAY` выдаётся запускаемым программам и активации D-Bus.
- Проверено поддельным satellite. С настоящим пакетом `xwayland-satellite` проверка ещё
  предстоит. [XWAYLAND.md](docs/XWAYLAND.md).

## 2026-10-24 — расписание «Не беспокоить» (Claude)

- «По расписанию» и выбор интервала на странице «Уведомления». Работает через полночь,
  секундный таймер переключает режим сам. Выключение вручную действует до конца
  интервала. Луна, Control Center и настройки показывают действующее состояние.
- 137 тестов (интервалы, ранний выход, сохранение). Снимок страницы не делался:
  вложенный запуск отложен после зависания хоста. [NOTIFICATIONS.md](docs/NOTIFICATIONS.md).

## 2026-10-24 — звуки уведомлений (Claude)

- Новый баннер звучит сигналом из `sound-file`/`sound-name` или темы freedesktop;
  `suppress-sound`, обновления, «Не беспокоить» и «Только центр» без звука. Переключатель
  «Звук уведомлений» на странице «Уведомления», сохраняется.
- Отдельный поток проигрывателя, по одному звуку, всплеск отбрасывается. 136 тестов,
  в том числе проигрыватель-заглушка. [NOTIFICATIONS.md](docs/NOTIFICATIONS.md).

## 2026-10-24 — настройки уведомлений по программам (Claude)

- Новая страница Системных настроек «Уведомления»: «Не беспокоить» (тот же
  переключатель, что в Control Center) и список программ с режимами «Баннеры и центр»,
  «Только центр», «Выключены». Новые отправители запоминаются сами, до 64 программ,
  всё сохраняется в settings.conf.
- 134 теста: маршрутизация, ограничение списка, разбор настроек, проверка всех страниц на
  дробном масштабе. Снимок страницы ×2 просмотрен. [NOTIFICATIONS.md](docs/NOTIFICATIONS.md).

## 2026-10-24 — экран блокировки в стиле macOS (Claude)

- Вместо тёмной панели: обои под лёгким затемнением, дата и крупное время сверху,
  внизу аватар, имя, стеклянное поле пароля со стрелкой и раскладка. Время меняется
  по минутам секундным таймером; клики по полю и стрелке считаются по новой геометрии.
- Обои загружаются и пока экран заблокирован. Окна под замком по-прежнему не рисуются.
- lock-check прошёл, встроенный замок 0 тиков/5 с, 27,4 МиБ. [LOCK_POWER.md](docs/LOCK_POWER.md).

## 2026-10-24 — центр уведомлений и сохраняемый «Не беспокоить» (Claude)

- Клик по часам открывает центр: история до 50, группы по программам, действия и
  кнопки, крестики, «Очистить все», колесо, Escape. Истёкшие баннеры уходят в центр
  (`persistence`), сигнал закрытия идёт, когда пользователь или программа убирает запись.
- «Не беспокоить» сохраняется, у часов видна луна; уведомления в этом режиме идут сразу
  в центр, баннер показывается только у critical.
- SPEC: бюджет памяти уточнён. 60 МБ относятся к установившемуся режиму, пик снимка
  допустим до 60 МБ + 2 кадра с возвратом ≤ 2 с (замер 32,7 → 76,1 → 35,6 МиБ).
- 132 теста. [NOTIFICATIONS.md](docs/NOTIFICATIONS.md).

## 2026-10-24 — сервер уведомлений и баннеры (Claude)

- `org.freedesktop.Notifications` 1.2 на отдельном worker: Notify/replaces_id,
  CloseNotification, сигналы NotificationClosed, ActionInvoked и ActivationToken
  (действие получает xdg-activation токен). Разметка тела сводится к тексту, картинки
  `image-data`/`image-path` проверяются и уменьшаются до 96 px. Имя занимается только
  без очереди: mako/dunst и демон хоста не вытесняются, вложенный режим сервер не
  запускает (`FEATHER_DEBUG_NOTIFY=1` — только на своей шине).
- Баннеры macOS: стопка до трёх, новые сверху, иконка приложения или картинка, тело
  в две строки, кнопки действий, крестик при наведении, наведение задерживает скрытие.
  Critical и `expire_timeout = 0` не исчезают сами. «Не беспокоить» показывает только critical.
- 131 тест (D-Bus клиент на собственной шине, разбор, стопка/клики/таймеры). Вложенно на
  своей шине: 0 тиков/5 с, RssAnon 35,6 МиБ с баннерами. [NOTIFICATIONS.md](docs/NOTIFICATIONS.md).

## 2026-10-24 — настройки блокировки и энергосбережения (Codex)

- Страница «Экран блокировки и энергосбережение»: ручная блокировка и независимые
  интервалы блокировки, выключения экрана, сна. По умолчанию таймеры выключены.
  Значения сохраняются; повреждённые интервалы не принимаются.
- Страница участвует в проверках всех страниц на масштабах ×1/1,25/2 и обеих темах.
  Весь workspace: 125 тестов. Во вложенном режиме без снимка: 0 тиков/5 с,
  49,68 МиБ; большой диагностический снимок превышает 60 МиБ и на старой странице
  оформления. Приёмка общих пиков GL/CPU/readback открыта. [LOCK_POWER.md](docs/LOCK_POWER.md).

## 2026-10-24 — простой, гашение монитора и сон (Codex)

- `ext-idle-notify` / `idle-inhibit`, один одноразовый таймер; inhibition учитывается
  только для живых видимых окон. Первое действие после гашения только будит экран.
- DRM: DPMS через очистку плоскостей, logind в отдельном потоке, hints, Lock,
  PrepareForSleep и delay-inhibitor до защищённого кадра. Вызов Suspend не мешает
  принимать сигналы; inhibitor приобретается снова после пробуждения.
- Вложенный режим не обращается к logind и не усыпляет хост. Тест с собственным
  dbus-daemon проверяет жизненный цикл inhibitor, hints и сигналы; настоящие DPMS /
  suspend/resume ещё требуют приёмки пользователя. [LOCK_POWER.md](docs/LOCK_POWER.md).

## 2026-10-24 — экран блокировки и PAM (Codex)

- Super+L и собственный экран с проверкой реального UID через PAM в worker-потоке.
  Пароль стирается, старый результат проверки не применяется при подготовке ко сну.
  Внешние блокировщики используют ext-session-lock; гибель клиента сохраняет замок.
- Отдельная защищённая сцена, перехват ввода, снятие старых захватов, ограничение
  скриншотов/clipboard. Подтверждение после показанного кадра; отклонённый lock-объект
  не может вызвать unlock даже с поведением Smithay 0.7. Возвращение из VT блокирует.
- Настоящие Wayland-клиенты во вложенном экземпляре проверяют владельца, отклонённый
  unlock, нормальный unlock, focus и fail-closed после завершения клиента. Также
  проверены Super+L, сочетания и мышь. Проверка настоящего пароля в DRM — за пользователем.
  Текущая пользовательская сессия не трогалась. [LOCK_POWER.md](docs/LOCK_POWER.md).

## 2026-10-24 — тёмная тема «Файлов» и «Заметок» (Codex)

- Общая палитра: окна, боковая панель, поля, выделение, меню и листы; тёплый акцент
  «Заметок», тёмный быстрый просмотр. Уже открытые окна реагируют на смену темы.
- Настройки читает worker по inotify каталога, с поддержкой атомарной замены и создания
  отсутствующего каталога; без таймеров/опроса. UI получает только значение темы.
- 120 тестов, фикстуры ×1/1,25/2, реальные переходы Light → Dark → Light → Dark в обоих
  клиентах, просмотрены снимки. [CLIENT_APPEARANCE.md](docs/CLIENT_APPEARANCE.md).

## 2026-10-24 — быстрый просмотр по пробелу в «Файлах» (Codex)

- PNG/JPEG/WebP и текст поверх окна; стрелки — следующий/предыдущий, пробел/Escape —
  закрыть, Enter/кнопка — обычное открытие. Для прочих форматов — информационная карточка.
- Один worker, ограниченная очередь и размеры декодирования/текста, отбрасывание старых
  результатов; FIFO и специальные файлы не читаются. Нет работы в простое.
- Проверены канал настоящего клиента, прозрачность, Unicode, лимиты, ошибка файла,
  переключение/закрытие и пробел в полях ввода. [QUICK_LOOK.md](docs/QUICK_LOOK.md).

## 2026-10-24 — общие поля ввода во всей оболочке и приложениях (Codex)

- Общий TextInput подключён к дате/времени и часовому поясу, паролю Wi-Fi, поиску и
  переименованию «Файлов», поиску «Заметок». Ctrl+A выделяет, есть курсор, Shift,
  Home/End, слова, Delete, клик/Shift+клик и горизонтальная прокрутка; русская раскладка.
- Пароль хранится и передаётся в Zeroizing без копии, рисуется точками, сохраняет
  байтовый лимит. Исправлена область клика по краю имени при переименовании.
- 115 тестов; снимки полей просмотрены. Вложенный сценарий настроек ×2: 0 тиков/5 с,
  RssAnon максимум 54 608 КиБ, терминал также 0 тиков/5 с. Старые пики GL/CPU не закрыты.
  Реальные часы и Wi-Fi не менялись; [TEXT_INPUTS.md](docs/TEXT_INPUTS.md).

## 2026-10-24 — обои после обновления работающего бинарника (Codex)

- Ошибка `No such file or directory`: после пересборки Linux возвращает из
  `current_exe()` путь с ` (deleted)`. Помощник декодирования теперь запускается через
  `/proc/self/exe`, поэтому использует доступный inode работающего композитора.
- Регрессия воспроизведена на старой отдельной копии бинарника; новая версия проходит
  атомарную замену на ходу, галерею, настоящий picker и свой PNG. Реально отсутствующий
  файл по-прежнему оставляет предыдущие обои. I/O и ожидание остались на worker.
- Release без предупреждений, 111 тестов; [WALLPAPERS.md](docs/WALLPAPERS.md).
  Пики памяти помощника и прежняя приёмка GL/CPU остаются отдельными открытыми задачами.

## 2026-10-24 — выбранное место «Файлов» в Dock (Codex)

- Убрано принудительное добавление «Файлов» в начало при каждой сборке модели;
  сохраняется порядок `dock=`. Старые настройки без этого значка нормализуются при
  загрузке, чтобы видимые позиции совпадали с индексами вставки.
- «Файлы» остаются постоянным значком, подчиняются блокировке и не показывают ложное
  «Удалено из Dock» при переносе наружу. Проверены перетаскивание в конец, сохранение
  и повторный запуск с теми же настройками; [DOCK_PINS.md](docs/DOCK_PINS.md).

## 2026-10-24 — закрепление и блокировка Dock (Codex)

- ПКМ по приложению: «Закрепить в Dock» / «Открепить от Dock». Незакреплённое
  приложение исчезает после последнего окна; движение внутри секции работающих
  значков больше не закрепляет его автоматически. Явный перенос в закреплённую
  секцию и перенос из Launchpad работают.
- «Заблокировать Dock» с галочкой в меню значка, Корзины и фона: запрещает перенос
  в Dock, из Dock и перестановку. Обычные клики и явное закрепление доступны.
  Блокировка сохраняется асинхронно как `dock_locked`; дополнительных таймеров нет.
- Проверены реальные окна терминала, последний close, сворачивание, ПКМ и переносы
  в собственном вложенном экземпляре, сохранение/загрузка настроек и прежний Dock-сценарий.
  111 тестов; снимки меню просмотрены, замеры и ограничения — [DOCK_PINS.md](docs/DOCK_PINS.md).
  Рабочая DRM-сессия пользователя не перезапускалась.

## 2026-10-24 — «Файлы»: путь и «Свойства», поле Spotlight, Roadmap (Claude)

- «Файлы»: Ctrl+L / Ctrl+Shift+G или щелчок по заголовку — поле пути (выделено, `~` и
  относительные пути, путь к файлу открывает папку, ошибка — сообщение). «Свойства» /
  «Свойства папки»: тип, размер (байты и кратко), содержимое, расположение, даты, права и
  владелец; размер папки считается в потоке, обход ограничен (1 млн / 20 с → «более»).
- Spotlight на общем поле ввода: курсор, выделение, Ctrl+A, слова.
- docs/ROADMAP.md — единый чек-лист; ссылки из SPEC, CLAUDE.md, AGENTS.md.
- Остановлены пять осиротевших экземпляров Пёрышка на tty3 (по PID).
- Тесты зелёные; лист «Свойства» визуально не снимался (нет отладочного входа в «Файлах»).

## 2026-10-24 — подсветка, тени подписей, поля ввода, мышь под labwc (Claude)

- Подсветка при наведении: системные настройки (боковая панель, кнопки, выпадающие
  кнопки, сегменты, строки, миниатюры, меню — синим как в macOS), окна пароля/подтверждения,
  Пункт управления (плитки, сети Wi-Fi, выходы звука, «назад»). Перерисовка — только при
  смене элемента под курсором.
- Подписи на рабочем столе: мягкая размытая тень (маска текста + тройное боксовое размытие)
  вместо жёсткого ореола; считается один раз на значок в фоновом потоке.
- Общее поле ввода `feather_ui::input::TextInput`: курсор, Shift-выделение, Ctrl+A,
  слова, Home/End, Delete; подключено к поиску Launchpad (щелчок ставит курсор, стрелки
  листают страницы только при пустом поиске). Остальные поля — следующим шагом.
- Мышь в сессии через labwc (`start-feather-de.sh`): labwc читает конфиг из
  ~/.config/feather-de/labwc, Пёрышко пишет туда <libinput> и XCURSOR и шлёт SIGHUP.
  В `--windowed` страница честно предупреждает, что мышью управляет хост.
- «Показывать при входе» в окне «Об этом компьютере» (settings.conf `show_about`).
- Сессия «Пёрышко (прямой вывод, тест)» установлена в /usr/share/wayland-sessions.
- 109 тестов. labwc-путь и DRM — проверка пользователем после нового входа.

## 2026-10-24 — мышь и курсор, значок настроек, место для приложений Пёрышка (Claude)

- Системные настройки → «Мышь и трекпад»: тема и размер курсора, скорость (ползунок),
  естественная прокрутка мыши/трекпада, касание вместо нажатия, кнопка для левой руки.
  libinput перенастраивается сразу; новые программы получают XCURSOR_*.
- Значок «Системных настроек» перерисован: металлическая плитка, графитовая шестерня с
  трапециевидными зубцами, кольцо-паз, внутренняя шестерня и ступица.
- «Файлы» закреплены в Dock навсегда (как Finder). Launchpad начинается с приложений
  Пёрышка (Файлы, Терминал, Заметки, Настройки, Мониторинг); в меню Пёрышка — «Программы».
- 107 тестов, вложенная проверка настроек; libinput на железе не проверялся.

## 2026-10-24 — «Заметки» в стиле macOS и Super+E (Claude)

- Новое приложение `feather-notes`: список с поиском и датами, редактор с заголовком из
  первой строки, выделение, буфер обмена, отмена; файлы в ~/.local/share/feather-notes,
  отложенная запись в потоке, удаление в Корзину. Dock-пункт «Заметки» запускает его.
- Super+E (⌘E) открывает новое окно «Файлов» в домашней папке, в любой раскладке.
- 106 тестов; снимок во вложенной сессии. В DRM не проверялось. docs/NOTES.md.

## 2026-10-24 — Корзина как в macOS (Claude)

- Корзина в Dock в собственном разделе (программы | свёрнутые окна | Корзина), значок
  перерисован под массу соседних плиток: перфорированное ведро в перспективе, бумага внутри.
- Пустая/полная по inotify, клик открывает её в «Файлах»,
  меню «Открыть / Очистить Корзину…» с подтверждением в модальном слое композитора.
- Перетаскивание значков рабочего стола и файлов из «Файлов» на значок Корзины.
- «Файлы»: «Вернуть» (по .trashinfo, без перезаписи), «Удалить навсегда…», кнопка
  «Очистить», Delete в Корзине — с подтверждением.
- 102 теста; вложенная проверка очистки только на временном XDG_DATA_HOME.
  Перетаскивание на Корзину и DRM вручную не проверялись. docs/TRASH.md.

## 2026-10-24 — собственный polkit-агент с окном в стиле macOS (Claude)

- Пёрышко регистрируется агентом polkit своей сессии; окно пароля рисует сам
  композитор: замок, «Программа хочет внести изменения», пользователь, пароль, Caps Lock,
  «Подробнее…», «Отменить/Разрешить», встряхивание при ошибке, вопросы PAM.
- PAM — через root-помощник polkit (сокет polkit ≥ 126 или setuid). Пароль только в
  Zeroizing, запросы принимаются лишь от polkitd, ввод перехвачен у всех клиентов.
- В DRM-сессии заменяет lxqt-агент только своей сессии; при неудаче — прежний агент.
- 100 тестов (протокол с поддельным помощником), вложенный сценарий неверный → верный
  пароль трижды. Настоящий polkitd/PAM не проверялся: нужен `pkexec true` в DRM.
  docs/POLKIT.md.

## 2026-10-24 — системные настройки в стиле macOS Tahoe (Claude)

- Окно без отдельной полосы заголовка: плавающая боковая панель на всю высоту со
  светофором внутри (сдвиг только для этого окна, клики/hover учтены), заголовок страницы
  в единой панели инструментов, содержимое уезжает под неё при прокрутке.
- Разделы боковой панели сгруппированы, значки — градиентные плитки. На страницах
  карточка раздела и сгруппированные формы: подпись слева, элемент справа, разделители.
- Переключатели Tahoe, сегменты (масштаб, сочетание раскладки), pop-up кнопки
  приложений и часового пояса, кнопки-капсулы. Список раскладок с «+ / −» внизу.
- Добавление раскладки и выбор часового пояса — листы поверх затемнения, выбор
  браузера/терминала — всплывающее меню; клик мимо закрывает. Ошибка и подтверждение
  режима экрана — плавающий баннер. Миниатюры обоев со скруглением, плитка градиента.
- Проверка: 97 тестов (фикстуры всех страниц и трёх оверлеев, 1/1,25/2, обе темы, клики
  по нарисованной геометрии); вложенный сценарий XKB/анимаций/Dock/масштаба прошёл 5 раз
  подряд, первый прогон один раз упал до исправления поиска отладочного клика.
  Отрисовка страницы в 4K ×2: 2,3–3,0 мс, «Рабочий стол» 4,0 мс (миниатюры кэшируются,
  пока галерея видна). Полный кадр окна на worker в логе 5–48 мс (с рамкой/тенью) —
  вне цикла событий, отдельно не оптимизировался. DRM не проверялся.
- Тест фикстур Пункта управления сам создаёт /tmp/feather-controls.

## 2026-10-24 — выбор файлов через «Файлы» и XDG Desktop Portal (Codex → Claude)

- «Файлы» получили режим выбора (`--file-picker`): открыть/сохранить/папка, несколько
  файлов, фильтры, choices, подтверждение замены. Обои выбираются через него вместо zenity.
- Backend портала FileChooser (`feather-de --file-portal`), отдельный процесс по D-Bus
  активации; GTK/Qt/KDE-программы направляются в портал переменными окружения сессии.
  Пользовательские настройки порталов не перезаписываются.
- Код и вложенные проверки — Codex; Claude перепроверил после смены агента: release без
  предупреждений, 97 тестов workspace, `session-check.py portal` (OpenFile/SaveFile/Close
  через настоящий xdg-desktop-portal на приватной шине) и `wallpaper` прошли, снимок окна
  выбора. Память композитора при смене обоев: пики 49–54 МиБ, устойчиво ~39 МиБ,
  простой 0 тиков/5 с; в одном прогоне Codex пик 61 МиБ — выше бюджета, разобрать.
  Проверки в DRM и с настоящими приложениями пользователя ещё нет. docs/FILES.md.

## 2026-10-24 — браузер/терминал по умолчанию, дата и время (Codex)

- Страницы «Приложения» и «Дата и время»; часы верхней панели открывают настройки.
  Список установленных браузеров/терминалов, настоящие XDG MIME-ассоциации с сохранением
  других настроек и fallback. Выбранный терминал — горячие клавиши, стол и «Файлы».
- Настоящее состояние timedated, NTP, поиск часового пояса, ручная дата/время с
  валидацией и системной авторизацией polkit. IO/D-Bus/ожидания на worker, без опроса.
- 94 теста: приватные файлы, отдельная D-Bus служба, wire types, NTP guard, ошибки
  доступа. Часы/NTP хоста не менялись. Устройство и проверки — docs/SYSTEM_PREFERENCES.md.

## 2026-10-24 — галерея обоев и свои изображения (Codex)

- Сгенерированы оригинальные «Рассвет», «Сияние» и «Горное озеро», добавлены миниатюры
  и галерея в системные настройки. Оригиналы 1672×941 и промпты — assets/wallpapers/README.md.
- Выбор своего PNG/JPEG/WebP через Wayland-диалог zenity, cover без искажения,
  ориентация JPEG, обработка alpha, сохранение пути. Ошибка/отмена сохраняют прежний фон.
- Декодирование вне event loop, ограниченный кратковременный helper; GL-текстура
  до 1920×1080, CPU-копия после загрузки освобождается. Стекло использует те же обои.
- 90 тестов workspace; команды, устройство, ограничения и сценарий — docs/WALLPAPERS.md.

## 2026-10-24 — системные настройки, первая версия (Codex)

- Перед началом предыдущая работа сохранена коммитом `327bcc0`. Четыре страницы:
  оформление, клавиатура, дисплеи, рабочий стол/Dock; светлая и тёмная темы,
  единая геометрия рисования/кликов, прокрутка небольшого окна.
- До четырёх источников из 12, реальная XKB-карта, выбор Alt+Shift/Ctrl+Space/Ctrl+Shift;
  анимации on/off без повторного появления существующих окон, тема, обои, Dock и масштаб.
- Режимы первого DRM-вывода, подтверждение/возврат 15 с, сохранение по разъёму.
  Физический KMS ещё не проверен; multi-monitor/hotplug остаются следующим этапом.
- Сохранение и XKB includes на worker, полный CPU-кадр настроек тоже на raster worker;
  bounded очереди, отбрасывание устаревших кадров, без периодической перерисовки.
- 88 тестов workspace, release без предупреждений, вложенная проверка настоящего
  переключения XKB и восстановления настроек. Полная DRM/GL приёмка открыта.
  Архитектура, команды и замеры — docs/SYSTEM_SETTINGS.md.

## 2026-10-24 — правая часть меню-бара и меню языка (Codex)

- Выровнены интервалы/центры значков справа, добавлена подсветка наведения/открытого
  меню; часы резервируют ширину, раскладка больше не сдвигает соседние цели клика.
- Вместо рамки EN/RU — заполненный знак A/РУ и меню включённых источников с отметкой
  текущего, сочетанием клавиш и переходом к настройкам клавиатуры. Стрелки/Enter работают.
- Проверены постоянные координаты, меню/выбор реальной группы, снимки обеих тем.

## 2026-10-24 — SNI-трей в верхней панели (Codex)

- StatusNotifierWatcher/host: компактные значки справа, Activate/Secondary/Scroll,
  меню в стиле оболочки с каскадами/галочками/клавиатурой, «+N», Passive/NeedsAttention,
  исчезновение владельца. Уведомление не закрывает меню. DBusMenu общий с appmenu.
- D-Bus и ARGB — на worker, сигналы без опроса, bounded очереди; чужой watcher не
  вытесняется. Для KDE поддержаны отдельные соединения одного процесса. Активация
  получает Wayland token, поздние меню отвергаются по поколению.
- Проверены приватная шина, существующий watcher, pixel/state/menu/action/removal,
  настоящий Qt/KDE QSystemTrayIcon и реальное действие. Обычный nested не подключается
  к трею хоста. XEmbed/OverlayIcon/анимированные иконки пока не поддержаны.
- 80 тестов workspace, release без предупреждений; простой 0 тиков/5 с.
  Полная DRM/GL приёмка остаётся открытой. docs/TRAY.md, docs/SESSION_CHECKS.md.

## 2026-10-24 — выбор окон Dock/Alt+Tab и закрытие Launchpad (Codex)

- Выбор окна по правой кнопке Dock теперь поднимает конкретный id; прежний ActivateWindow
  активировал группу приложения и игнорировал выбранное окно. Фокус — через refresh_focus.
- Alt+Tab получил mouse hit testing, наведение и клик для выбора, отмену снаружи;
  клики не уходят лежащему под переключателем клиенту.
- Клик/Enter в Launchpad закрывает сетку до запуска приложения, включая обычный короткий
  клик после press/release; для задержанного запуска сохраняется индикация Dock.
- Вложенный сценарий: три окна/три id и keyboard focus, клик по другой программе в
  Alt+Tab, закрытие Launchpad и новый mapped терминал. В простое 0 тиков/5 с.

## 2026-10-24 — терминал: буфер Wayland и OSC52 fallback (Codex)

- OSC52 публикует UTF-8 через wl_data_device, без X11. Native clipboard установленного
  Codex CLI может обращаться к X11; теперь терминал принимает его OSC52 fallback.
  Запрос чтения `?`, primary-only, неверный UTF-8/base64 и oversized OSC игнорируются.
- Есть отложенная публикация до первого фокуса/serial. При захвате мыши TUI локальное
  выделение выполняется с Shift, Ctrl+Shift+C копирует его через Wayland.
- Вложенная PTY fixture включает mouse 1000/1006: wl-paste на своём socket подтвердил
  OSC52 и Shift+выделение/Ctrl+Shift+C. Само предупреждение реального Codex-диалога
  не воспроизведено; его исчезновение не заявляется. docs/TERMINAL.md.

## 2026-10-24 — поиск в терминале Ctrl+Shift+F (Codex)

- Поле в шапке, счётчик, Unicode без учёта регистра, история/мягкие переносы,
  Enter/Shift+Enter/F3 и кнопки перехода, Esc, подсветка активного и остальных совпадений.
- KMP по заимствованным строкам: порции 4096 ячеек, без копии истории и хранения всех
  совпадений. В простое таймера нет. Alt-экран исключает историю основного экрана.
- Тесты Unicode/переносов/alt-экрана/редактирования и цветов подсветки. Живые проверки
  на 220 строках: поиск/следующий/предыдущий/нет результатов/Esc/повторное открытие;
  светлый ×2 и тёмный ×1,25 просмотрены. Простой терминала и композитора 0 тиков/5 с.
  Полный отчёт — docs/SESSION_CHECKS.md.

## 2026-10-23 — Dock: стабильные клики, привязка меню, прыжок только при медленном запуске (Codex)

- При сворачивании/восстановлении значок под указателем сохраняет центр, несмотря на
  добавление/удаление плитки окна. Повторный клик в ту же точку больше не попадает в соседа.
- Контекстное меню следует за текущим slot значка после исчезновения увеличения Dock;
  его пружина не перезапускается, меню рабочего стола остаётся привязано к точке открытия.
- Прыжок начинается только через 200 мс без нового окна; быстрый запуск обходится без
  анимации и её буфера. Окончание на ближайшем приземлении выдерживает пропуск кадров.
- Release без предупреждений, 72 теста workspace. Вложенный 4K ×2: четыре повторных клика,
  средний клик/«Новое окно», три окна/три точки, обход окон, меню после ухода указателя;
  быстрый запуск без прыжка, задержка 800 мс — с ним. Снимки просмотрены.
- Без readback: простой 0 тиков/5 с, пик RssAnon 45,2 МБ; у медленного запуска один прогон
  дал 1 тик, повторный — 0, без продолжающихся кадров. GL/первые CPU-кадры ещё требуют
  отдельной приёмки; хост Hyprland был неактивен. Отчёт: docs/DOCK_RESIZE_CHECKS.md.

## 2026-10-23 — исправлено падение терминала при ресайзе: выравнивание SHM (Codex)

- Причина воспроизведена: SCTK округляет slot до 64 байт, а терминал делал copy_from_slice
  на весь slot. При 733×219 ×2: 2 568 432 байта Pixmap против 2 568 448 байт slot — паника,
  уничтожение поверхности и завершение клиента. Это не анимация повторного появления.
- Общая copy_shm_pixels копирует/меняет R/B только в области пикселей. Исправлены терминал
  и DnD-иконка «Файлов», canvas «Файлов» ограничен реальным размером пикселей.
- Регрессионный тест аварийного/нечётного размеров и RGBA/BGRA; живой сценарий: 16 ресайзов
  за все края/углы и точный аварийный размер, один id/mapped без анимации появления,
  PID терминала жив до конца 20-секундной проверки. Простой 0 тиков/5 с,
  RssAnon композитора до 39,8 МБ. Пользовательская DRM-сессия не перезапускалась.
- В bench/dock-resize-check.py — повторяемые вложенные сценарии, изоляция ввода хоста,
  лог протокола и замер /proc. Подробности — docs/DOCK_RESIZE_CHECKS.md.

## 2026-10-23 — Dock: несколько копий, группировка, подпрыгивание (Claude, не проверено)

- Точки по числу окон, меню иконки со списком окон и «Новое окно», средний клик — новая
  копия, повторный клик переключает окна программы; иконка прыгает при запуске (GPU-элемент).
  Сборка чистая; визуальная проверка и замер простоя не сделаны — см. docs/NEXT_STEPS.md.
- Расследуется баг пользователя: терминал при ресайзе в Пёрышке закрывается. Ядро и ресайз
  в Hyprland не падают; добавлен сценарий FEATHER_DEBUG_DND=resize. Передача — docs/NEXT_STEPS.md.

## 2026-10-23 — «Терминал»: своё ядро VT/xterm, первая версия; кэш шрифтов (Claude)

- По выбору пользователя ядро своё: парсер DEC/ANSI, экран/история, режимы xterm
  (подробно — docs/TERMINAL.md). Окно Tahoe со вкладками, выделение/копирование/вставка,
  bracketed paste, мышь для программ, прокрутка истории, масштаб с запоминанием, DnD файлов.
  Dock «Терминал» и «Открыть в терминале» запускают его (id записи прежний).
- Кэш ответов fc-match (~/.cache/feather-de/fonts.cache, сброс по mtime папок шрифтов):
  первый кадр «Файлов» 186 → 32–34 мс, терминала 39–44 мс; композитор тоже не ждёт fc-match.
- Общий движок текста: моноширинный шрифт, метрики ячейки, рисование глифа в физических
  координатах, цепочка запасных шрифтов (символы, CJK) — иероглифы теперь видны везде.
- 19 тестов терминала (парсер, экран, SGR, alt-экран, ответы, размер, клавиши, мышь, PTY,
  отрисовка, выделение). Вживую: htop, vim, цвета 256/truecolor, рамки, CJK, «é».
  Найдено и исправлено: акцент рисовался перед буквой, углы двойных рамок, 120 пробуждений/с
  в простое из-за configure. Простой 0 тиков, `seq 1 2000000` за 1,0 с.

## 2026-10-23 — перетаскивание значков, DnD со «Файлами», меню рабочего стола (Claude)

- Значки стола перетаскиваются: сброс на пустое место — новая ячейка сетки (остальные
  значки не сдвигаются, места хранятся в ~/.config/feather-de/desktop.conf, запись в потоке),
  на папку стола — перенос в неё, в программу — настоящий Wayland DnD: композитор отдаёт
  `text/uri-list`, GNOME-список и текст. Перетаскиваемые значки идут поверх окон, папка под
  курсором подсвечивается.
- Из программ на стол: композитор заранее читает список файлов источника (после сброса
  мимо клиентов источник уже отменён), на одном диске файлы переносятся, на другом копируются.
  Иконка перетаскивания программы рисуется у курсора.
- «Файлы»: приём DnD (папка, место боковой панели, сегмент пути или текущая папка с рамкой),
  своё перетаскивание с иконкой и счётчиком, бросок туда же ничего не делает;
  `feather-files <файл>` открывает папку с выделенным файлом, `--rename` — сразу переименование.
- Меню стола: для значков — Открыть, Показать в «Файлах», Переименовать…, Скопировать,
  В Корзину; для пустого места — Новая папка, Вставить, Открыть «Рабочий стол», Терминал,
  Упорядочить значки, Сменить обои. Ctrl+C/Ctrl+V/F2 на столе. Буфер обмена композитора
  теперь хранит несколько форматов (скриншоты — image/png, файлы — uri-list и др.).
- Общие вставка/uri-list/same_device перенесены в feather-ui. 48 тестов workspace.
  Сквозные сценарии без участия хоста (FEATHER_DEBUG_DND, только свой вложенный композитор и
  свой «Файлы»): стол → «Файлы» и «Файлы» → стол реально переместили файлы на диске,
  значок переехал в ячейку (2,2) с записью позиции, снимок меню просмотрен.
  Дважды ошибался сам сценарий (точка сброса на окне) — код при этом вёл себя верно.

## 2026-10-23 — значки рабочего стола и выделение рамкой; общий крейт feather-ui (Claude)

- Рабочий стол показывает папку XDG_DESKTOP_DIR: сетка Finder от правого верхнего угла,
  клик/Ctrl/Shift, рамка выделения по пустому месту, двойной клик/Enter — папки в «Файлах»,
  файлы через xdg-open, Delete — в Корзину (freedesktop), Ctrl+A, Esc. Клик по столу снимает
  клавиатурный фокус с окон; клик по окну/Dock/Alt+Tab или новое верхнее окно возвращают его.
- Папка читается в потоке, inotify без опроса. Плитки (обычная и выделенная) рисует raster
  worker, главный поток один раз загружает их в GL-текстуры и отпускает CPU-копии; выделение —
  смена текстуры. Затем worker возвращает память (malloc_trim). Рамка — буферы 1×1 с `src`.
- Новый крейт `crates/feather-ui`: масштаб/оформление, текст (бывший src/text.rs),
  cpu_profile, примитивы, типы и иконки файлов, корзина/XDG/inotify, перенос в две строки.
  Композитор и «Файлы» используют одно и то же; старые пути crate::text/theme сохранены.
- 45 тестов workspace (раскладка/попадание, жизненный цикл плиток, растр двух состояний).
  Снимки: подписи с тёмным ореолом читаются на светлых обоях; исправлены цвета рамки, которые
  были не premultiplied. Вложенный 4K ×2 с 32 значками (хост неактивен, FPS не оценивался):
  пик RssAnon ~52,4 МиБ как у прежней сборки, значение после старта 38,9–39,2 МиБ у обеих
  сборок (разброс между прогонами ~4,5 МиБ), простой 0 тиков. DRM проверяет пользователь.

## 2026-10-23 — «Файлы»: свой файловый менеджер (Claude)

- По выбору пользователя — отдельная программа на Rust (крейт `files/`, workspace):
  Wayland-клиент на smithay-client-toolkit + tiny-skia, дизайн Finder Tahoe (плавающая боковая
  панель, единая панель инструментов со «светофором», значки/список, строка пути, меню).
  Подробности, клавиши и ограничения — docs/FILES.md.
- Точный HiDPI через wp_fractional_scale + wp_viewporter; композитор объявляет wl_shm
  Abgr8888/Xbgr8888, клиент рисует прямо в общую память. Текст — общий `src/text.rs`.
- Каталоги/копирование/корзина в потоках, inotify без опроса, буфер обмена файлов
  (text/uri-list) с другими программами. Dock «Файлы» запускает feather-files (id записи
  прежний — закрепления сохраняются), при отсутствии — Dolphin.
- 12 тестов крейта (сортировка, типы, корзина, вставка с «копия», навигация, выделение рамкой,
  переименование, uri-list, отрисовка), 34 теста композитора; release без предупреждений.
  Вложенное ×2: первый кадр ~130 мс, простой 0 тиков, RssAnon 1,5 МБ, кадр ~6 мс.
  Найдено при живом запуске и исправлено: масштаб ×1 без fractional scale, обрезанные иконки
  (зажим масштаба), полупрозрачное меню, перенос «Общедоступны/е».

## 2026-10-23 — подпись размера при выделении (Claude)

- Пользователь подтвердил работу Print/Shift+Print/Alt+Print в своей сессии.
- У выделения рядом с курсором — плашка «W × H» в пикселях будущего PNG (то же
  округление, что у захвата). Маленький буфер перерисовывается только при смене числа,
  у края экрана переносится на другую сторону курсора. 34 теста, снимок оверлея просмотрен.

## 2026-10-23 — скриншотер по Print Screen (Claude)

- Print — весь экран; Shift+Print — выделение участка мышью (затемнение и рамка,
  Esc или правая кнопка — отмена, простой клик — окно под курсором); Alt+Print (Sys_Req) —
  активное окно с прозрачными скруглёнными углами. Курсор и рамка в снимок не попадают.
- Снимок рендерится заново в офскрин-текстуру (одинаково во вложенном режиме и DRM),
  ReadPixels уходит в PBO, буфер отображается через ~16 мс без ожидания GPU. PNG
  (Fast, RGB для непрозрачных) и сохранение — в коротком потоке. Буфер обмена отдаёт сам
  композитор как `image/png` (SelectionHandler::send_selection, запись в fd из потока),
  без wl-copy; копия файла — XDG_PICTURES_DIR/«Снимки экрана», уведомление-toast.
  В простое ничего не работает. Отпускание кнопки, нажатой до выделения, уходит клиенту.
- Оверлей выделения сначала был на SolidColorRenderElement: на кадре появлялся треугольник
  мусора и разрывы рамки. Переведён на растянутые буферы 1×1 с явным `src` (по буферу на
  прямоугольник ради отдельных id) — артефакты исчезли.
- 34 теста (переворот строк/RGB PNG, прозрачные AA-углы окна), release без предупреждений.
  Вложенный ×2 (1864×1948 px): `wl-paste -t image/png` внутри Пёрышка получил PNG той же
  длины, что файл; экран/окно/участок 300,5×200 → 601×400 px сверены глазами. Главный поток:
  3,1 мс сцена+ReadPixels и 6,9 мс чтение PBO (однократно при нажатии), PNG+файл 15 мс в
  потоке. FEATHER_DEBUG_CAPTURE=screen|window|area|select — проверка без эмуляции ввода.
  Настоящие клавиши и DRM проверяет пользователь.

## 2026-10-23 — своя иконка «Файлы» (Claude)

- По просьбе пользователя иконка темы `system-file-manager` из dolphin.desktop больше не
  подменяет встроенную: у записи «Файлы» флаг `own_icon`. Нарисована новая процедурная
  иконка — светлая папка на синей плитке-скруглённом квадрате в стиле остальных плиток
  (собственный дизайн, не лицо Finder). Release без предупреждений, 32 теста, снимок Dock ×2 просмотрен.
  В будущем её получит собственный файловый менеджер.

## 2026-10-23 — иконки Dock точного размера (Claude)

- Причина: новый счётчик `icon` в FEATHER_PROFILE_UI показал, что перерисовка Dock в 4K ×2
  стоила 16,6–28,1 мс CPU, ~80 % — Bicubic-масштабирование иконок на главном потоке.
- Иконки целого физического размера растеризуются worker'ом ровно в нужном размере и
  копируются без фильтра; увеличенные при наведении и дробные (×1,25) — прежним путём.
  До готовности масштабируется другой кэшированный размер, а не заглушка.
- Release без предупреждений, 32 теста. Активный Hyprland, вложенный 4K ×2: Dock
  16,6–28,1 → 3,1–3,5 мс CPU, ~60 Гц, память без изменений (~53 МиБ пик проб).
  Снимки ×2/×1,25 сверены. Gemini 4 Argon Medium: два подтверждённых замечания исправлены.
- Открыто: шум первых кадров меню/CC/Spotlight между прогонами, пики сцена+GL на первых
  кадрах, ×1,25. DRM не проверялся, сессия пользователя не перезапускалась.
  Подробно — docs/UI_CHECKS.md.

## 2026-10-23 — реальные Wi-Fi/звук и иконки Пункта управления; передача Клоду

- Вместо заглушек подключены NetworkManager D-Bus и PipeWire Pulse compatibility/pactl.
  Wi-Fi: наличие/radio/block, SSID/состояние, список сетей/сканирование, отключение,
  saved/open/OWE/Personal/SAE подключения; защищённая новая сеть запрашивает пароль.
  Enterprise/WEP/hidden — nm-connection-editor. Звук: реальные выходы, mute, громкость,
  выбор default с переводом его играющих потоков. Баланс сохраняется, усиления >100% нет.
- Event-driven workers/ограниченные каналы, главный поток не ждёт bus/процессы.
  Ползунок показывает локальное превью, одна команда при отпускании; фонового polling нет.
  Пароль Zeroizing, не в argv/логах/настройках Feather; keyboard focus формы только через
  refresh_focus вне filter. Audio JSON/процессы ограничены размером/дедлайном,
  subscribe имеет отмену и parent-death cleanup. Ошибки и исчезнувшие устройства учтены.
- Векторные иконки всех карточек, toast скрыт при открытом CC; одна основа вместо двух.
  Bluetooth открывает blueman-manager, яркость честно недоступна; фиктивные уровни убраны.
- Gemini 4 Argon Medium выполнил два ограниченных анализа по переданному тексту.
  Подтверждённые замечания по reconnect/Refresh, SAE transition, проверке пароля,
  ограничению ожидания и выводу потоков исправлены; итог проверен основным агентом.
- Release без предупреждений, 31 тест (private NM bus, fake audio, формы/slider/scroll,
  pixel AA и прежние регрессии). Read-only probe реальных служб: 2 выхода, 20%, mute=false;
  Wi-Fi-адаптера нет, Ethernet присутствует. Физический Wi-Fi/изменение звука не выдаются
  за hardware-тест: автоматические проверки подключения/громкости только на doubles.
  Просмотрены fixtures Wi-Fi/звук/пароль и кадры самого nested композитора CC/Wi-Fi/звук.
- Активный Hyprland, 4K ×2, без readback: RssAnon после Launchpad 36,23→34,46 МиБ,
  наблюдаемый пик 54,50→52,15 МиБ (54,69 МБ), простой 1→0 тиков/5 с, ~60 Гц.
  Первый CPU-кадр CC 3,95→2,73 мс, меню 10,86→2,40 мс. После профиля исправлены только
  подпись отсутствующего адаптера и контур луны. Пики GL/CPU и DRM приёмка ещё открыты.
- По просьбе пользователя подготовлен docs/CLAUDE_HANDOFF.md: что сделано/что дальше,
  ограничения и безопасный запуск Gemini через agy без обхода permissions. В CLAUDE.md
  добавлена ссылка и исправлены устаревшие labwc/wayland-0 инструкции. HANDOFF/SPEC
  обновлены; подробности — docs/CONTROL_CENTER.md. Рабочая DRM-сессия не останавливалась.

## 2026-10-23 — CPU-подготовка панелей и основы Control Center

- Добавлена опциональная диагностика FEATHER_PROFILE_UI: стадии кадра и примитивы,
  отдельно wall/thread CPU, без чтения часов при выключенном флаге. Профиль выявил
  основные затраты в заливках/стекле/обводках, а не только в шрифтах.
- Та же AA-маска tiny-skia теперь смешивается целочисленным premultiplied source-over;
  SSE2 на x86_64, скалярные края/остальные архитектуры. Bilinear стекла переиспользует
  две строки, фон/тонировка панели объединены без потери двух слоёв на AA-краях.
  Новый zeroed overlay не очищается второй раз. Обрезка текста линейная; kerning читает
  нужную таблицу mmap и переиспользует glyph ID вместо повторного разбора TTC.
- Стекло/обводки/карточки CC готовятся на существующем raster worker, главный поток
  копирует основу и рисует динамические подписи/регуляторы. Два ограниченных буфера
  сохраняют AA-фазу с toast/без него; общие epoch и инвалидация при смене конфигурации.
  Новых таймеров/опроса в простое нет; до готовности работает прежний путь отрисовки.
- Release без предупреждений, 22 теста на отдельной D-Bus шине. Попиксельные эталоны
  проверяют clipped/fractional AA, прозрачность, bilinear/Pad, объединённую панель;
  готовая основа CC проверена в двух темах/с toast/без него и не замораживает ползунок.
  Просмотрены menu-app, CC и стресс со сменой темы/масштаба.
- Активный Feather, 2880×1800 ×2: меню 15,65→7,61 мс, CC 18,81→6,42 мс, простой 0→0
  тиков/5 с, RssAnon после Launchpad 33,79→41,79 МиБ, наблюдаемый пик 43,52→48,69 МиБ.
  Вложенный 4K ×2 на неактивном Hyprland: меню 11,22→2,75 мс, CC 28,82→3,40 мс,
  RssAnon 30,55→35,70 МиБ, пик 46,96→53,51 МиБ (56,11 МБ), простой 1→0 тиков/5 с.
  Профили без screenshot/readback и подробного трейсинга; память с шагом 100 мс.
- Время на интерактивном хосте меняется: CPU >4 мс на активном хосте, Spotlight,
  восстановление окна и пики GL >1 мс остаются открытыми. Неактивный 4K-хост не
  подтверждает FPS. DRM/возврат VT проверяет пользователь, его сессия не перезапускалась.
  Методика/числа — `docs/UI_CHECKS.md`, HANDOFF/SPEC обновлены. Следующим отдельным этапом
  записан запрос пользователя: реальные Wi-Fi/звук в CC и иконки вместо заглушек.

## 2026-10-23 — память шрифтов и пик после Launchpad

- Профиль живых выделений выявил ≥24,4 МиБ в трёх группах eager-контуров fontdue.
  Вместо предварительной подготовки всех символов используются ttf-parser + tiny-skia:
  общий read-only mmap файлов/TTC, контур и AA-маска только запрошенного глифа.
  Кэш масок ограничен 1 МиБ/4096 записей на поток; fontdue оставлен только в dev-тестах.
  Выбор семейства, начертания, fallback, advance/kerning и базовая линия сохранены.
- Release без предупреждений, 17 тестов прошли. Новые тесты сравнивают метрики с прежним
  растеризатором, проверяют общий mmap/независимые кэши и ограничение памяти при смене
  размеров текста. Просмотрены Launchpad до/после, Control Center, стресс и 4K-снимок.
- Сравнение без readback, активный Hyprland, вложенный 4K ×2: RssAnon после закрытия
  Launchpad **74,63→32,17 МиБ**, наблюдаемый пик в пробах 100 мс **88,32→47,89 МиБ**.
  Полный RSS 225,77→187,50 МиБ, то есть экономия не только в смене категории страниц.
  Простой 1→0 тиков/5 с, анимации около 60 Гц, CPU первого кадра Launchpad 3,10→1,78 мс.
  В 2880×1800: после закрытия 70,27→30,13 МиБ, пик 79,60→43,14 МиБ.
- Бюджет памяти выполнен в проверенном вложенном сценарии. Первые CPU-кадры панелей
  >4 мс, пики GL >1 мс и настоящая DRM/возврат VT остаются на проверку. Debug PNG/readback
  измерялся отдельно и временно требует дополнительных полноэкранных буферов.
- `bench/raster-check.py` дополнен частым внешним sampler RSS и настройкой геометрии.
  Методика и исходные числа — `docs/MEMORY_CHECKS.md`; HANDOFF/SPEC обновлены.
  Рабочая DRM-сессия не перезапускалась.

## 2026-10-23 — фоновая растеризация обоев, иконок и Launchpad

- Добавлен один CPU worker с ограниченными очередями: обои/размытие, файловый поиск,
  SVG/PNG, процедурные иконки и полные плитки Launchpad готовятся вне цикла событий.
  Главный поток не ждёт worker; GPU-импорт остаётся в renderer. Epoch и tickets отменяют
  старую работу при смене темы, масштаба, страницы или закрытии Launchpad.
- Шрифтовые таблицы общие через Arc, настройки рисования и кэши глифов отдельные.
  Кэш иконок ограничен 4 МиБ/128 ключами; preview предотвращает повторный decode при
  переполнении. Launchpad держит только видимую страницу, старый idle-prefetch удалён.
  После закрытия его буферы освобождаются; на GNU worker однократно возвращает свободные
  страницы аллокатору после кадра очистки, без таймера и перенастройки аллокатора.
- Добавлены стресс-сценарий быстрой смены конфигурации и `bench/raster-check.py`:
  собственные процессы/конфиги, выбор окна строго по PID, без эмуляции ввода.
  Просмотрены собственные снимки Launchpad до/после, Control Center и стресс-сценария.
  Release без предупреждений, 14 тестов прошли, BAD_SURFACE/ContextLost не повторились.
- Сравнение на активном хосте Пёрышко, 2880×1800, ×2: первый CPU-кадр Launchpad
  154,21→4,99 мс, последующие 0,016 мс, анимации около 60 Гц. RssAnon после закрытия
  77,57→70,68 МиБ; временный максимум секундных проб вырос 79428→83676 КиБ.
  На неактивном Hyprland обе версии дали простой 0 тиков/5 с; на активном хосте —
  18→2 тика, строгий ноль там не подтверждён. Память >60 МБ, пики GL >1 мс и тяжёлые
  первые кадры остальных панелей остаются открытыми; DRM/возврат VT проверяет пользователь.
- Подробные условия, ограничения и результаты — `docs/RASTER_CHECKS.md`;
  HANDOFF/SPEC обновлены. Рабочая DRM-сессия не перезапускалась.

## 2026-10-23 — глобальное меню Qt/KDE (задание 2)

- Добавлены Wayland appmenu v2 и DBusMenu: адрес принадлежит поверхности окна, в верхней
  панели показываются его File/Edit/View и другие меню, работают каскады, галочки/radio,
  disabled/hidden, shortcuts, прокрутка и стрелки/Enter/Esc. При отсутствии экспорта — fallback.
- D-Bus полностью вынесен в worker с ограниченными каналами, снимками и generation;
  главный цикл не ждёт. Обновления приходят по сигналам, опроса в простое нет.
  Registrar запускается для своей сессии до autostart Qt; вложенный режим не занимает
  его имя без явного FEATHER_APPMENU_REGISTRAR на отдельной шине. Явный DoNotQueue без
  ReplaceExisting и тест с replaceable-владельцем исключают захват чужого регистратора.
- Частичное ревью worker от Gemini 4 Argon через `agy` выявило задержку нового меню
  при зависшем RPC старого клиента. Добавлена событийная отмена при смене фокуса;
  интеграционный тест проверяет загрузку следующего меню за <500 мс.
- Исправлен EGL во вложенном backend: поверхность делается текущей перед buffer age
  и SwapInterval(0), после screenshot readback восстанавливается framebuffer вывода.
  В финальных прогонах нет прежних BAD_SURFACE/ContextLost.
- Проверены реальные команды Konsole/Clone Tab, Kate/New, Dolphin/New Tab; Qt обновляет
  подпись и выполняет обновлённый пункт; GTK сохраняет fallback. Установленный Chromium
  сам экспортирует DBusMenu — его меню тоже работает. Клиенты проверены с WAYLAND_DEBUG.
- Release без предупреждений, 10 тестов на частной D-Bus шине. Финальный Chromium без
  screenshot: ~60 FPS, среднее сцена+GL 0,44 мс, пик в установившемся интервале 1,09 мс,
  swap 0,04 мс. Qt с открытым меню: простой 0 тиков/5 с, RssAnon 58924 КиБ (~57,5 МиБ).
  Это вложенный viewport 944×490; **приёмка бюджетов для 4K/DRM остаётся открытой**, как и
  прежние пики/память после Launchpad. GTK-native ещё не реализован.
- Добавлены `bench/appmenu.cpp`, `docs/APPMENU.md`; HANDOFF/SPEC обновлены.
  Геометрия меню ограничена шириной экрана; узкий viewport не вызывает панику clamp.

## 2026-10-23 — навык внешнего субагента Antigravity CLI

- По запросу пользователя создан личный навык `~/.codex/skills/antigravity-subagent`:
  делегирование через `agy`, выбор Gemini 4 Argon, постановка ограниченной задачи
  и проверка отчёта. Файлы навыка находятся вне репозитория.
- `agy models` подтвердил варианты `gemini-4-argon-low/medium/high`; тестовый
  неинтерактивный запуск `medium` с `--mode plan` вернул `AGY_OK`, status SUCCESS.
  Учтено предупреждение CLI: `--disable-slash-commands` отключает действие `plan`.

## 2026-10-23 — повторный клик по Dock сворачивает активное окно

- Клик по иконке активного приложения сворачивает его переднее окно с существующей
  анимацией; клик по фоновому приложению поднимает его, по свёрнутому — восстанавливает,
  по незапущенному — запускает.
- Переключение выполняется только после отпускания иконки без перетаскивания.
  Alt+Tab и «Открыть» в контекстном меню Dock сохраняют обычную активацию.
- Фокус обновляется через `refresh_focus()`. Новых таймеров и буферов нет.
- Отладочный сценарий анимаций теперь сворачивает и восстанавливает окно через действие
  клика Dock. Проверка: release без предупреждений, существующие 4 теста, вложенный
  сценарий с профайлером: сворачивание/восстановление ~60 Гц, среднее сцена+GL
  0,59/0,54 мс; простой 0 тиков за 5 с. Прежние превышения пиков/памяти остаются открытыми.

## 2026-10-23 — анимации, задание 1 (Codex)

- Добавлены аналитические пружины в состоянии композитора: появление окна 0,92 → 1,
  alpha, полёт в свой слот Dock и восстановление с сохранением скорости при развороте.
  Меню, Spotlight, Control Center и Launchpad появляются через alpha и лёгкий масштаб.
- Поверхности, попапы, рамка и тень преобразуются на GPU из прежних буферов.
  Свёрнутые окна сразу теряют ввод, оставаясь в сцене до завершения движения.
  Скругление учитывает масштаб, у растягиваемых сегментов тени явно задан `src`.
- CPU-кэш панелей теперь ограничен их занятой областью; подготовка соседних страниц
  Launchpad отложена до остановки пружин. Отдельного кадрового таймера нет.
- Добавлены `FEATHER_DEBUG_ANIMATIONS`, `FEATHER_DEBUG_SCREENSHOT_MS` и статистика
  отдельных переходов. Проверено: release без предупреждений, 4 теста, собственные
  снимки Qt/Konsole, меню, Control Center и Launchpad; простой 0 тиков за 5 секунд.
- **Приёмка открыта:** среднее сцена+GL 0,44–0,82 мс, отдельные пики >1 мс;
  RssAnon после Launchpad 67–71 МиБ. Превышение памяти воспроизведено и на `46ee758`.
  Полный отчёт и оставшиеся проверки — `docs/ANIMATION_CHECKS.md`, очередь обновлена.

## 2026-10-23 — сессия с Claude (Opus 5.5)

### Графика в стиле macOS Tahoe
- **«Матовое стекло»** под Dock, меню, Control Center, Spotlight, уведомлениями и Alt+Tab:
  размытые обои 1/8 разрешения (~0,5 МБ на 4K) через pattern-шейдер tiny-skia, режим «xray»
  (показывает рабочий стол, а не окна). Ноль работы на кадр. Проверено скриншотом.
- **Скругление углов окон на GPU**: свой texture-шейдер (`src/rounded.rs`), подменяет
  стандартный только на время отрисовки окна. Нижние углы у окон с нашим заголовком, все четыре у
  квадратных CSD-приложений. Углы вычитаются из opaque-регионов (иначе чёрные уголки),
  прямой scan-out таких окон запрещён. Проверено на Konsole.
- Светлая тема по умолчанию, тёмная переключается в Control Center. Палитры, метрики macOS
  (меню-бар 24 pt, светофор 12 pt), гауссова тень окон 9-slice, шрифт Inter с кернингом.

### Прямой вывод на видеокарту (DRM/KMS)
- `src/drm_backend.rs`, `src/backend.rs`, `src/cursor.rs`, `session/start-feather-drm.sh`:
  libseat (logind) → udev → GBM/EGL → `DrmOutputManager`, кадры по vblank, libinput,
  свой курсор (xcursor, аппаратная плоскость), Ctrl+Alt+F1…F12, Ctrl+Alt+Backspace.
  Проверено пользователем на TTY3: работает.

### Оболочка
- **Dock**: запущенные приложения (по `app_id` ↔ `.desktop`/`StartupWMClass`), реальные
  иконки из темы (Papirus-Dark) в «плитках» Tahoe, перетаскивание (перестановка, закрепление,
  удаление), контекстное меню, закрепления сохраняются.
- **Launchpad** (Super+A): сетка всех приложений, поиск, страницы (колесо/свайп),
  перетаскивание в Dock, размытый фон. Плитки кэшируются, листание без растеризации,
  соседние страницы дорисовываются в простое.
- **Alt+Tab / Super+Tab**: переключатель приложений в порядке использования, панель через
  45 мс, быстрое нажатие переключает без вспышки.
- **Меню-бар**: рабочие меню приложения / «Окно» / «Справка» вместо нарисованных пунктов,
  Super+Q/W/H/M, «Оставить в Dock» в меню приложения.
- Настройки в `~/.config/feather-de/settings.conf`.

### Производительность и корректность (первая половина сессии)
- Событийный цикл calloop вместо бесконечной перерисовки: 0 % CPU в простое.
- Damage tracking, неблокирующий swap и темп по vblank хоста: Chromium с 35 до 60 FPS.
- dmabuf v4 с feedback: Mesa-клиенты больше не уходят в программный рендер.
- Ошибки ввода: фокус на невидимых окнах, принудительная рамка поверх CSD («окно в окне»),
  двойное смещение при поиске поверхности под курсором (верх и лево окон «не кликались»),
  потерянные отпускания кнопок, отсутствие `wl_pointer.leave` при перемещении окна,
  залипание Alt при уходе фокуса.
- Зомби-процессы запущенных программ теперь убираются (поток-«жнец» на каждую программу).
- Обои рисовались лишь левой верхней четвертью (`src` не задан при растягивании буфера).
- Отладочные инструменты: `FEATHER_PROFILE=1` (кадры, «клавиша → кадр»),
  `FEATHER_DEBUG_SCREENSHOT`, `FEATHER_DEBUG_OPEN`.

## До 2026-10-23 — первая версия (Gemini)
Исходный прототип: вложенный композитор Smithay в окне winit, нарисованные на CPU
меню-бар, Dock, Spotlight, встроенные окна. Работал, но перерисовывал экран непрерывно и
имел ошибки фокуса и ввода (см. выше).
