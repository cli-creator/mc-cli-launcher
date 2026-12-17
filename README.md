# mc-cli-launcher

Минималистичный интерактивный терминальный Minecraft-лаунчер на чистом Rust (без GUI-окон и браузерных движков).

## Возможности

- **Терминальный интерфейс (`crossterm` + `figlet-rs`)**
  - Анимированный экран запуска (`Started process...` → `Start core...` → `Loading [...] 100%`) с проверкой конфигов, кэша версий, Java и активной сессии.
  - Крупный ASCII-баннер `HELLO <USERNAME>` с динамическим обновлением после входа.
  - Интерактивная командная строка `> ` с историей ввода, живыми подсказками и `Tab`-автодополнением слэш-команд.
  - 5 тем оформления (акцентные цвета: Cyan, Green, Amber, Purple, White/Monochrome).

- **Авторизация (`/auth`)**
  - **Offline** (по нику с генерацией стандартного UUIDv3 `OfflinePlayer:<nick>`).
  - **Microsoft OAuth 2.0 Device Code Flow** (вход через `microsoft.com/link`, Xbox Live → XSTS → Minecraft Services + автообновление токена).
  - **Ely.by** (поддержка 2FA `password:totp`, валидация/обновление сессии и автозагрузка `authlib-injector.jar` с проверкой SHA-256).

- **Сборки и модлоадеры (`/create`, `/instances`)**
  - Пошаговый мастер создания изолированных сборок из `version_manifest_v2.json` (Release / Snapshot / поиск по версии).
  - Поддержка **Vanilla**, **Fabric**, **Quilt**, **Forge** и **NeoForge** с автоподбором рекомендуемой версии загрузчика.

- **Загрузка, Java и запуск (`/play`)**
  - Многопоточная загрузка клиента, библиотек, нативов (`.dll` / `.so` / `.dylib`) и ассетов с проверкой **SHA-1**.
  - Автопоиск локальных JVM и автозагрузка нужной версии Java через **Eclipse Adoptium API** (или ручной режим с кастомным путём к `java` и JVM-аргументами).
  - Настройка **RAM** (`-Xms` / `-Xmx`) с отображением доступной памяти системы.
  - Выбор **GPU** (Auto / Discrete dGPU / Integrated iGPU) с передачей системных переменных окружения (`__NV_PRIME_RENDER_OFFLOAD`, `DRI_PRIME` на Linux; `UserGpuPreferences` / `SHIM_MCCOMPAT` на Windows).
  - Потоковый перехват `stdout` / `stderr` игры и автоматический анализ причин крашей.

- **Менеджер модов Modrinth (`/mods`)**
  - Поиск и установка модов с фильтрацией по версии Minecraft и загрузчику + автоустановка обязательных зависимостей.
  - Проверка и обновление установленных `.jar`-модов по хэшу **SHA-1**.

- **Автообновление (`/update`)**
  - Проверка новых версий и обновление бинарника через GitHub Releases API.

## Команды

| Команда | Описание |
| :--- | :--- |
| `/help` | Список всех команд |
| `/auth` | Вход и переключение аккаунта (Offline / Microsoft / Ely.by) |
| `/instances` | Список созданных сборок и выбор активной |
| `/create` | Мастер создания новой сборки |
| `/play [имя\|номер]` | Проверка файлов, подготовка Java и запуск игры |
| `/mods` | Менеджер модов Modrinth для активной сборки |
| `/settings` | Настройки: Theme, RAM, GPU, Java / JVM |
| `/update` | Проверка и установка обновлений через GitHub Releases |
| `/clear` | Перерисовать главный экран с баннером |
| `/exit` | Выход из лаунчера |

## Установка и сборка

Официальный сайт: **https://cli-creator.github.io/mc-cli-launcher/**

### Готовые сборки ([Releases](https://github.com/cli-creator/mc-cli-launcher/releases))

- **Windows x64 (Установщик)**: скачайте `mc-cli-launcher-setup-windows-x86_64.exe` — кастомный загрузчик установит лаунчер, добавит `mc-cli-launcher` в `PATH` и создаст ярлык.
- **Windows x64 (Portable)**: `mc-cli-launcher-windows-x86_64.exe`.
- **Linux x64 (AppImage)**:
  ```bash
  chmod +x mc-cli-launcher-linux-x86_64.AppImage
  ./mc-cli-launcher-linux-x86_64.AppImage
  ```
- **Arch Linux (`.pkg.tar.zst` / `PKGBUILD`)**:
  ```bash
  sudo pacman -U mc-cli-launcher-0.2.0-1-x86_64.pkg.tar.zst
  ```
  Или сборка из исходников через [packaging/arch/PKGBUILD](packaging/arch/PKGBUILD) (`makepkg -si`).

### Сборка из исходников

Требуется установленный [Rust](https://rustup.rs/) (`cargo`, `rustc`) и C/C++ компилятор (MSVC Build Tools / MinGW на Windows или `build-essential` на Linux):

```bash
git clone https://github.com/cli-creator/mc-cli-launcher.git
cd mc-cli-launcher
cargo build --release
```

Готовый бинарник будет находиться в `target/release/mc-cli-launcher` (или `target\release\mc-cli-launcher.exe` на Windows).

## Лицензия

[MIT](LICENSE)
