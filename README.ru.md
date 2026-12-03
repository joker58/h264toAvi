# H.264 в AVI: конвертер для Windows — MP4/MKV в AVI и исправление перемотки DVR

[English README](README.md) — основной язык проекта.

Небольшое Windows-приложение на Rust: выбирает видео (MP4/MKV/MOV и др.),
перекодирует его в **AVI** и показывает прогресс. GUI — `egui/eframe`,
медиадвижок — `ez-ffmpeg` (безопасная обёртка над libav*), диалоги — `rfd`,
фоновая задача — Tokio.

**Лучший инструмент для H.264-видео, скачанного с видеорегистраторов,
дашкамов и систем видеонаблюдения, если в нём не работает перемотка.**
У таких файлов часто отсутствует или повреждён индекс: видео воспроизводится
линейно, но перемотка, возврат и переход на метку времени не работают.
Перекодировка в AVI пересобирает контейнер и индекс, поэтому перемотка снова
работает, а результат остаётся совместимым со старыми телевизорами,
автомагнитолами и промышленными плеерами.

![Скриншот приложения](docs/screenshot.png)

## Что умеет

- Выбор исходного файла и места сохранения через нативные диалоги Windows.
- Перетаскивание файла в окно; можно также открыть файл аргументом:
  `H264toAVI.exe "D:\video.mp4"`.
- Переключение языка интерфейса: **English / Español / Português / Русский / Deutsch**
  (в правом верхнем углу). Начальный язык можно задать через
  `H264toAVI.exe --lang ru "D:\video.mp4"` (`en`, `es`, `pt`, `ru`, `de`).
- Горячие клавиши: `Ctrl+Enter`/`F5` — старт, `Esc` — отмена.
- Видео: **H.264 (libx264)** или **MPEG-4 Part 2 (mpeg4)**.
- Качество: **Компактно (CRF 26)**, **Баланс (CRF 23)** или **Высокое (CRF 20)**.
- **Ограничение битрейта по исходнику** (`maxrate = исходный видеобитрейт × 1,1`)
  включено по умолчанию — чтобы AVI не раздувался в несколько раз.
- **Копирование видео без перекодирования**: размер близок к исходнику, но
  H.264 в AVI может не открыться в старом плеере.
- Аудио: **MP3 (libmp3lame, 192 кбит/с)** или **PCM 16-bit**.
- Всегда стерео 48 кГц — предсказуемая совместимость с AVI и старыми плеерами.
- Прогресс в процентах, позиция/длительность, скорость и fps (если FFmpeg их знает).
- Отмена: останавливает FFmpeg и удаляет недописанный временный файл.
- Ошибки на русском: нет файла, нет видеодорожки, нет кодека, ошибка FFmpeg,
  проблемы с папкой/переименованием.
- GUI не блокируется: транскодинг идёт в `tokio::task::spawn_blocking`,
  события прогресса — через `std::sync::mpsc`.

> AVI — устаревший контейнер. H.264 в AVI формально не является стандартом:
> файл может не открыться в старом плеере. В этом случае выберите MPEG-4 Part 2.

### Почему ez-ffmpeg

`ez-ffmpeg` даёт безопасный Rust-API к тому же libav*-конвейеру, который
использует FFmpeg CLI: `FfmpegContext::builder()` → `Output` → `FfmpegScheduler`.
Это позволяет:

- не писать `unsafe` и не парсить stdout консольного `ffmpeg.exe`;
- получать типизированный прогресс через `ProgressHandle` (`out_time`, `speed`,
  `fps`) вместо хрупкого разбора строк;
- останавливать задачу через `abort()` и освобождать ресурсы детерминированно;
- работать на Windows с динамической или статической линковкой libav*.

Цена — приложению нужны именно **библиотеки FFmpeg** (DLL/`.lib`), а не только
`ffmpeg.exe`. Готовая папка `dist/H264toAVI-win64` уже содержит нужные DLL.

> В Git-репозитории хранится только исходный код и документация. Папка `dist/`
> не коммитится: `avcodec-63.dll` и `avfilter-12.dll` больше 100 МБ, а GitHub
> не принимает такие файлы без Git LFS. Готовый exe собирается локально через
> `scripts/build.ps1 -Package`; для распространения используйте GitHub Releases
> с zip-архивом, а не обычный git-коммит.

## Структура проекта

```
.
├─ Cargo.toml
├─ src/
│  ├─ main.rs       — запуск eframe, иконка, windows_subsystem
│  ├─ lib.rs        — экспорт модулей для тестов
│  ├─ ui.rs         — интерфейс egui, диалоги, отображение прогресса
│  ├─ converter.rs  — ez-ffmpeg, кодеки, прогресс, отмена, временный файл
│  └─ error.rs      — AppError и русские сообщения
├─ tests/convert.rs — реальные тесты H.264/MP3 и MPEG-4/PCM в AVI
├─ scripts/
│  ├─ build.ps1     — сборка с автоопределением MSVC/SDK/libclang
│  └─ package.ps1   — переносимая папка dist/H264toAVI-win64
├─ dist/            — готовый exe с DLL FFmpeg (после упаковки)
└─ docs/            — скриншот
```

### Как устроена фоновая задача

```
UI (egui) ── Job ──> ConversionRunner::start()
                         │
                         └─ tokio runtime ── spawn_blocking(run_job)
                                                    │
                              ez-ffmpeg: FfmpegContext::builder()
                                  .input(path)
                                  .output(Output ... avi ...)
                                  .build()?.start()?
                                                    │
                              ProgressHandle::snapshot() каждые ~100 мс
                                                    │
                              std::sync::mpsc::Sender<Event> ──> UI
```

Отмена реализована через `Arc<AtomicBool>`: UI выставляет флаг, фоновый цикл
видит его максимум через ~100 мс, вызывает `scheduler.abort()` и удаляет
временный `.part`-файл. Результат сначала пишется в скрытый временный файл
рядом с целевым, и только после успешного завершения переименовывается —
существующий AVI не портится при ошибке или отмене.

## Cargo.toml

Основные зависимости зафиксированы точными версиями:

```toml
[package]
name = "h264-to-avi"
version = "0.1.0"
edition = "2024"
rust-version = "1.88"

[features]
default = []
static-ffmpeg = ["ez-ffmpeg/static"]

[dependencies]
eframe = { version = "=0.33.0", default-features = false, features = [
    "accesskit", "default_fonts", "glow",
] }
rfd = { version = "=0.15.4", default-features = false, features = ["common-controls-v6"] }
ez-ffmpeg = "=0.20.0"
tokio = { version = "=1.54.1", features = ["rt-multi-thread"] }
env_logger = "=0.11.12"

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = "symbols"
```

`panic = "abort"` намеренно не включён: `catch_unwind` в фоновой задаче
превращает панику в ошибку UI, а не в вечное «Конвертация…».

## Сборка

### 0. Что нужно

1. **Rust stable (MSVC)**: <https://rustup.rs> → `stable-x86_64-pc-windows-msvc`.
2. **Visual Studio Build Tools 2022** с компонентом
   «Desktop development with C++» (MSVC x64 + Windows 10/11 SDK).
3. **LLVM/libclang** — нужен `bindgen` из `ffmpeg-sys-next`:
   `winget install LLVM.LLVM`, затем проверьте `C:\Program Files\LLVM\bin\libclang.dll`.
4. **FFmpeg с заголовками и import-библиотеками**. Варианты — ниже.

`ez-ffmpeg` линкуется с библиотеками FFmpeg (`avcodec`, `avformat`, …), а не
запускает `ffmpeg.exe`. Поэтому **CLI ffmpeg.exe в PATH не обязателен**, но
нужны `include/`, `lib/` при сборке и DLL при запуске dynamic-варианта.

### Вариант A — динамическая линковка с готовым FFmpeg (проще всего)

1. Скачайте **full shared** сборку: <https://www.gyan.dev/ffmpeg/builds/>
   (`ffmpeg-release-full-shared.7z`). Проверено на FFmpeg 9.1.
2. Распакуйте, например, в `C:\ffmpeg` так, чтобы были:
   `C:\ffmpeg\include`, `C:\ffmpeg\lib`, `C:\ffmpeg\bin`.
3. Соберите:

```powershell
$env:FFMPEG_DIR = "C:\ffmpeg"
.\scripts\build.ps1 -Package
```

Скрипт найдёт MSVC/Windows SDK, `libclang`, выставит `BINDGEN_EXTRA_CLANG_ARGS`
и выполнит `cargo build --release`. Результат:

```
target\release\h264-to-avi.exe
dist\H264toAVI-win64\H264toAVI.exe   ← запускать это
dist\H264toAVI-win64\*.dll           ← 7 DLL FFmpeg должны лежать рядом
```

Без скрипта (из «x64 Native Tools Command Prompt for VS 2022»):

```powershell
$env:FFMPEG_DIR = "C:\ffmpeg"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo build --release
```

Если `bindgen` не видит `stdint.h`, задайте include-пути MSVC и Windows SDK:

```powershell
$sdk = "C:\Program Files (x86)\Windows Kits\10\Include\10.0.22621.0"
$msvc = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.42.34226\include"
$env:BINDGEN_EXTRA_CLANG_ARGS = "--target=x86_64-pc-windows-msvc " +
  "-I`"$msvc`" -I`"$sdk\ucrt`" -I`"$sdk\shared`" -I`"$sdk\um`" -I`"$sdk\winrt`""
cargo build --release
```

**Запуск:** `dist\H264toAVI-win64\H264toAVI.exe`. DLL из этой папки уже рядом
с exe, поэтому PATH не нужен. Если запускать `target\release\h264-to-avi.exe`
напрямую, добавьте `C:\ffmpeg\bin` в PATH или скопируйте DLL в `target\release`.

> Gyan full build — GPL v3 (внутри libx264, libxvid, libmp3lame и др.).
> См. `THIRD_PARTY_NOTICES.txt` в готовой папке.

### Вариант B — статическая линковка (один exe, без DLL)

Нужен vcpkg и статическая сборка FFmpeg с CRT `/MD`
(`x64-windows-static-md` — именно `-md`, иначе Rust MSVC не слинкуется).

```powershell
git clone https://github.com/microsoft/vcpkg C:\vcpkg
C:\vcpkg\bootstrap-vcpkg.bat
$env:VCPKG_ROOT = "C:\vcpkg"
C:\vcpkg\vcpkg install "ffmpeg[avcodec,avformat,avfilter,avdevice,swresample,swscale,x264,mp3lame]:x64-windows-static-md"
.\scripts\build.ps1 -Static
```

Это долго (FFmpeg и x264 собираются из исходников), зато `target\release\h264-to-avi.exe`
самодостаточен. В `Cargo.toml` уже есть feature `static-ffmpeg`, которая
включает `ez-ffmpeg/static`.

> Если используете проприетарную сборку FFmpeg без GPL-компонентов, уберите
> `x264` и используйте LGPL-совместимый H.264-энкодер (например, OpenH264)
> или оставьте только MPEG-4 Part 2. Текущий код по умолчанию требует libx264.

### Вариант C — «FFmpeg установлен в системе»

С `ez-ffmpeg` это означает не `ffmpeg.exe` в PATH, а **системные libav*-DLL**.
Можно собрать против установленного FFmpeg (`FFMPEG_DIR`), а при запуске
положить его `bin` в PATH. Приложению всё равно нужны заголовки/`.lib` на этапе
сборки. Запуск именно CLI `ffmpeg.exe` через `Command` здесь не используется:
это ломает типизированный прогресс и безопасную обёртку `ez-ffmpeg`.

### О консоли

В `main.rs`:

```rust
#![cfg_attr(all(not(debug_assertions), target_os = "windows"),
            windows_subsystem = "windows")]
```

В release консоль не появляется; в debug она остаётся для логов FFmpeg.
Логи можно включить: `RUST_LOG=debug` при запуске из терминала.

## Какая команда FFmpeg генерируется

Код не вызывает CLI, но настройки `ez-ffmpeg` эквивалентны:

**H.264 + MP3 (по умолчанию: Баланс, CRF 23, лимит по исходнику):**

```bat
ffmpeg -i "input.mp4" ^
  -map 0:v:0 -map 0:a:0? ^
  -c:v libx264 -vtag H264 -pix_fmt yuv420p ^
  -preset medium -crf 23 -maxrate 2M -bufsize 4M -bf 0 ^
  -c:a libmp3lame -b:a 192k -ar 48000 -ac 2 ^
  -f avi "output.avi"
```

`-maxrate` здесь подставляется как `видеобитрейт_исходника × 1,1`. Если
метаданные не содержат битрейт, приложение оценивает его по размеру файла и
длительности.

**MPEG-4 Part 2 + PCM (максимальная совместимость):**

```bat
ffmpeg -i "input.mkv" ^
  -map 0:v:0 -map 0:a:0? ^
  -c:v mpeg4 -vtag XVID -pix_fmt yuv420p -q:v 4 ^
  -c:a pcm_s16le -ar 48000 -ac 2 ^
  -f avi "output.avi"
```

**Копирование видео без перекодирования:**

```bat
ffmpeg -i "input.mp4" ^
  -map 0:v:0 -map 0:a:0? ^
  -c:v copy -bsf:v h264_mp4toannexb -vtag H264 ^
  -c:a libmp3lame -b:a 192k -ar 48000 -ac 2 ^
  -f avi "output.avi"
```

Это дает размер, близкий к исходнику, но старый плеер может не открыть H.264
в AVI. Для `.ts` и сырого `.h264` битстрим-фильтр не применяется.

Почему так:

- `-vtag H264` — FourCC, без него часть плееров не поймёт H.264 в AVI.
- `-bf 0` — убираем B-кадры, чтобы старые AVI-плееры меньше спотыкались.
- `-pix_fmt yuv420p` — самый совместимый 8-битный пиксельный формат.
- `-ar 48000 -ac 2` — MP3/PCM и AVI дружат со стерео 48 кГц; surround
  осознанно сводится в стерео.
- `-f avi` — контейнер задан явно, потому что запись идёт во временный
  `.part`-файл без расширения `.avi`.
- Субтитры и дополнительные дорожки не мапятся: AVI их нормально не хранит.

## Обработка ошибок

| Ситуация | Сообщение / поведение |
|---|---|
| Файл удалён после диалога | «Файл не найден: …» |
| Не video-контейнер | «Неподдерживаемое расширение…» |
| Нет видеодорожки | «Во входном файле нет видеодорожки…» |
| Нет libx264/libmp3lame в сборке FFmpeg | «В этой сборке FFmpeg отсутствует кодировщик…» |
| Ошибка libavcodec/libavformat | «FFmpeg, этап «кодирование»: …» |
| Нет папки/прав | «Не удалось переименовать готовый файл…» |
| Отмена | «Отменено», временный файл удалён |
| Паника фонового потока | «Внутренняя ошибка…», UI не зависает |

Если DLL FFmpeg отсутствуют, приложение не дойдёт до `main`: Windows покажет
ошибку загрузки DLL. Это неизбежное следствие динамической линковки; лечится
папкой `dist` или статической сборкой.

## Тесты

Тесты создают настоящий MP4 (H.264/AAC) через `ffmpeg.exe`, конвертируют его
через тот же `ConversionRunner`, что и GUI, проверяют кодеки через `ffprobe`
и полностью декодируют результат.

```powershell
$env:FFMPEG_BIN  = "C:\ffmpeg\bin\ffmpeg.exe"
$env:FFPROBE_BIN = "C:\ffmpeg\bin\ffprobe.exe"
$env:PATH = "C:\ffmpeg\bin;$env:PATH"
cargo test -- --nocapture
```

Проверяются:
- H.264 + MP3 в AVI (FourCC, декодирование);
- MPEG-4 Part 2 + PCM в AVI;
- путь с пробелом и кириллицей.

## Известные ограничения

1. **AVI устарел.** Нет современных фич, ограниченная индексация; файлы > 2 ГБ
   требуют OpenDML и поддерживаются не всеми плеерами.
2. **H.264 в AVI нестандартен.** FourCC `H264` и `-bf 0` повышают шансы, но
   некоторые старые устройства/плееры всё равно не откроют файл. Запасной
   вариант — MPEG-4 Part 2.
3. **Только стерео 48 кГц.** Многоканальный звук сводится в стерео; это сделано
   ради совместимости, но surround теряется.
4. **Режим copy ограничен H.264 и MPEG-4 Part 2.** Для других кодеков нужно
   перекодирование. H.264 в AVI и OpenDML могут не открыться в старом плеере.
5. **Только 8-bit yuv420p.** HDR/10-bit источник не тонируется в SDR
   автоматически; цвета могут выглядеть бледно. В режиме copy исходный
   пиксельный формат сохраняется как есть.
6. **Нет аппаратного ускорения.** libx264 на CPU; 4K/длинные файлы кодируются
   медленно.
7. **Один файл за раз**, без очереди и пакетной обработки.
8. **Нет выбора разрешения/fps и two-pass.** Битрейт можно ограничить по
   исходнику, но точный целевой размер не гарантируется.
9. **Субтитры, главы, несколько аудиодорожек** не переносятся.
10. **Нет лог-файла** в release; диагностика FFmpeg доступна через `RUST_LOG`
    только при запуске из консоли.
11. **EXE не подписан** — SmartScreen может предупредить при первом запуске.
12. **Размер dynamic-поставки** ~250 МБ из-за full shared FFmpeg (все кодеки и
    фильтры). Для уменьшения нужна минимальная сборка FFmpeg.
13. **Лицензия.** Gyan full build распространяется под GPL v3; для закрытого
    продукта нужна отдельная LGPL-сборка и совместимый H.264-энкодер.

## Идеи для улучшения

- Пакетная очередь: несколько файлов, общий прогресс, папка назначения.
- Выбор разрешения/fps/пресета x264 и точного целевого размера (two-pass).
- Аппаратные энкодеры: NVENC / QSV / AMF с fallback на libx264.
- Копирование аудио, если оно уже совместимо с AVI; отдельный выбор дорожек.
- Пауза/продолжение (`FfmpegScheduler::pause/resume` уже есть в ez-ffmpeg).
- HDR → SDR tone mapping и сохранение цветовых метаданных.
- Оценка оставшегося времени (ETA) по `speed` и длительности.
- Запись лога FFmpeg в файл и кнопка «Показать лог».
- Открытие готового файла, запоминание последней папки и настроек.
- Drag-and-drop нескольких файлов и ассоциация `.mp4`/`.mkv`.
- Локализация (i18n), светлая тема, масштабирование UI.
- Подпись exe и установщик (MSIX/Inno Setup).
- CI на GitHub Actions: `cargo fmt --check`, `clippy`, тесты с FFmpeg.

## Лицензия

Код приложения — MIT. FFmpeg и сторонние библиотеки имеют собственные лицензии;
при распространении dynamic-сборки приложите `FFMPEG-LICENSE.txt` и
`THIRD_PARTY_NOTICES.txt` из `dist/H264toAVI-win64`.

## Ссылки

- egui/eframe: <https://github.com/emilk/egui>
- ez-ffmpeg: <https://github.com/YeautyYE/ez-ffmpeg>
- rfd: <https://github.com/PolyMeilex/rfd>
- FFmpeg: <https://ffmpeg.org>
- FFmpeg Windows builds: <https://www.gyan.dev/ffmpeg/builds/>
