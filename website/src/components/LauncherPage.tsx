"use client";

import { useEffect, useState, type CSSProperties } from "react";
import {
  Boxes,
  Check,
  Copy,
  Cpu,
  Download,
  KeyRound,
  Package,
  ShieldAlert,
  Terminal,
  Zap,
} from "lucide-react";
import {
  ACCENT_THEMES,
  ARCH_PKGBUILD_URL,
  ARCH_PKG_URL,
  GITHUB_RELEASES_URL,
  GITHUB_REPO_URL,
  LINUX_APPIMAGE_URL,
  LINUX_DOWNLOAD_URL,
  SLASH_COMMANDS,
  WINDOWS_PORTABLE_URL,
  WINDOWS_SETUP_URL,
  type AccentId,
} from "@/lib/launcher-data";
import { TerminalPreview } from "./TerminalPreview";

function GitHubIcon({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
      className={className}
    >
      <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.56 0-.28-.01-1.02-.02-2-3.2.69-3.88-1.54-3.88-1.54-.52-1.33-1.28-1.69-1.28-1.69-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.19-3.1-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.18 1.18a11.1 11.1 0 0 1 5.79 0c2.21-1.49 3.18-1.18 3.18-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.84 1.19 3.1 0 4.42-2.69 5.39-5.26 5.68.41.36.78 1.06.78 2.14 0 1.55-.01 2.8-.01 3.18 0 .31.21.67.8.56A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
    </svg>
  );
}

type DetectedOs = "windows" | "linux";

export function LauncherPage() {
  const [accentId, setAccentId] = useState<AccentId>("cyan");
  const [os, setOs] = useState<DetectedOs>("windows");
  const [copiedHero, setCopiedHero] = useState(false);
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null);

  useEffect(() => {
    const ua = navigator.userAgent.toLowerCase();
    if (ua.includes("linux") && !ua.includes("android")) {
      setOs("linux");
    } else {
      setOs("windows");
    }
  }, []);

  const activeTheme =
    ACCENT_THEMES.find((t) => t.id === accentId) ?? ACCENT_THEMES[0];

  const themeVars = {
    "--accent": activeTheme.hex,
    "--accent-soft": activeTheme.soft,
    "--accent-glow": activeTheme.glow,
    "--accent-border": activeTheme.border,
  } as CSSProperties;

  const quickCommand =
    os === "linux"
      ? "chmod +x mc-cli-launcher-linux-x86_64.AppImage && ./mc-cli-launcher-linux-x86_64.AppImage"
      : ".\\mc-cli-launcher-setup-windows-x86_64.exe";

  const primaryDownloadUrl =
    os === "linux" ? LINUX_APPIMAGE_URL : WINDOWS_SETUP_URL;

  const copyText = async (text: string, key: "hero" | string) => {
    try {
      await navigator.clipboard.writeText(text);
      if (key === "hero") {
        setCopiedHero(true);
        setTimeout(() => setCopiedHero(false), 1800);
      } else {
        setCopiedCmd(key);
        setTimeout(() => setCopiedCmd(null), 1600);
      }
    } catch {
      // Clipboard API unavailable
    }
  };

  return (
    <div style={themeVars} className="min-h-screen bg-[#09090b] text-zinc-100">
      {/* Navbar */}
      <header className="sticky top-0 z-40 border-b border-zinc-800/80 bg-[#09090b]/85 backdrop-blur-md">
        <div className="mx-auto flex max-w-6xl items-center justify-between gap-4 px-5 py-3.5">
          <a href="#" className="flex items-center gap-2.5">
            <span
              className="flex h-8 w-8 items-center justify-center rounded-lg border border-zinc-800 bg-[#111113]"
              style={{ borderColor: "var(--accent-border)" }}
            >
              <Terminal className="h-4 w-4" style={{ color: "var(--accent)" }} />
            </span>
            <span className="font-mono text-sm font-semibold tracking-tight text-zinc-100">
              mc-cli-launcher
            </span>
          </a>

          <nav className="hidden items-center gap-7 text-sm text-zinc-400 md:flex">
            <a href="#features" className="transition-colors hover:text-zinc-100">
              Возможности
            </a>
            <a href="#commands" className="transition-colors hover:text-zinc-100">
              Команды
            </a>
            <a href="#download" className="transition-colors hover:text-zinc-100">
              Скачать
            </a>
          </nav>

          <div className="flex items-center gap-3">
            {/* Accent Color Switcher */}
            <div
              className="flex items-center gap-1.5 rounded-full border border-zinc-800 bg-[#111113] px-2.5 py-1.5"
              title="Акцентный цвет"
            >
              {ACCENT_THEMES.map((theme) => {
                const selected = theme.id === accentId;
                return (
                  <button
                    key={theme.id}
                    type="button"
                    aria-label={`Выбрать цвет ${theme.label}`}
                    onClick={() => setAccentId(theme.id)}
                    className={`h-3.5 w-3.5 rounded-full transition-transform cursor-pointer ${
                      selected
                        ? "scale-115 ring-2 ring-zinc-100 ring-offset-2 ring-offset-[#111113]"
                        : "opacity-70 hover:opacity-100"
                    }`}
                    style={{ backgroundColor: theme.hex }}
                  />
                );
              })}
            </div>

            <a
              href={GITHUB_REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-2 rounded-lg border border-zinc-800 bg-[#111113] px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-700 hover:text-white"
            >
              <GitHubIcon className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">GitHub</span>
            </a>
          </div>
        </div>
      </header>

      <main>
        {/* Hero */}
        <section className="mx-auto max-w-6xl px-5 pt-14 pb-20 lg:pt-20 lg:pb-24">
          <div className="grid items-center gap-12 lg:grid-cols-12">
            <div className="space-y-6 lg:col-span-5">
              <div
                className="inline-flex items-center gap-2 rounded-full border px-3 py-1 font-mono text-xs"
                style={{
                  borderColor: "var(--accent-border)",
                  backgroundColor: "var(--accent-soft)",
                  color: "var(--accent)",
                }}
              >
                <span>v0.2.1</span>
                <span className="text-zinc-500">•</span>
                <span>Pure Rust CLI</span>
              </div>

              <h1 className="text-4xl font-semibold tracking-tight text-zinc-50 sm:text-5xl">
                Minecraft-лаунчер прямо в{" "}
                <span style={{ color: "var(--accent)" }}>терминале</span>
              </h1>

              <p className="text-base leading-relaxed text-zinc-400">
                Лёгкий консольный лаунчер на чистом Rust без GUI-окон и браузерных
                движков. Мгновенный старт, встроенный Modrinth, автоподбор Java и
                3 способа авторизации.
              </p>

              <div className="flex flex-wrap items-center gap-3 pt-1">
                <a
                  href={primaryDownloadUrl}
                  className="inline-flex items-center gap-2 rounded-xl px-5 py-3 text-sm font-semibold text-zinc-950 transition-opacity hover:opacity-90"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  <Download className="h-4 w-4" />
                  {os === "linux"
                    ? "Скачать AppImage (Linux)"
                    : "Скачать установщик (Windows)"}
                </a>

                <a
                  href={GITHUB_RELEASES_URL}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-2 rounded-xl border border-zinc-800 bg-[#111113] px-4 py-3 text-sm font-medium text-zinc-200 transition-colors hover:border-zinc-700 hover:text-white"
                >
                  Все релизы
                </a>
              </div>

              {/* Quick Run Command */}
              <div className="space-y-1.5 pt-2">
                <div className="text-xs text-zinc-500">Быстрый запуск:</div>
                <div className="flex items-center justify-between gap-2 rounded-xl border border-zinc-800 bg-[#111113] px-3.5 py-2.5 font-mono text-xs text-zinc-300">
                  <code className="truncate">{quickCommand}</code>
                  <button
                    type="button"
                    onClick={() => copyText(quickCommand, "hero")}
                    className="shrink-0 rounded-md p-1.5 text-zinc-400 transition-colors hover:bg-zinc-800 hover:text-zinc-100 cursor-pointer"
                    aria-label="Скопировать команду запуска"
                  >
                    {copiedHero ? (
                      <Check className="h-3.5 w-3.5 text-emerald-400" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                  </button>
                </div>
              </div>
            </div>

            <div className="lg:col-span-7">
              <TerminalPreview />
            </div>
          </div>
        </section>

        {/* Features 2x3 */}
        <section id="features" className="mx-auto max-w-6xl px-5 py-16">
          <div className="mb-10 max-w-2xl space-y-2">
            <h2 className="text-2xl font-semibold tracking-tight text-zinc-50 sm:text-3xl">
              Всё нужное — в одной консоли
            </h2>
            <p className="text-sm text-zinc-400">
              Никакого Electron и лишних фоновых процессов. Только быстрый нативный
              бинарник на Rust.
            </p>
          </div>

          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            <div className="feature-card rounded-2xl p-6">
              <Zap className="mb-4 h-5 w-5" style={{ color: "var(--accent)" }} />
              <h3 className="mb-2 text-base font-semibold text-zinc-100">
                Чистый Rust
              </h3>
              <p className="text-sm leading-relaxed text-zinc-400">
                Мгновенный запуск, минимальное потребление оперативной памяти и
                многопоточная загрузка файлов с проверкой SHA-1.
              </p>
            </div>

            <div className="feature-card rounded-2xl p-6">
              <KeyRound
                className="mb-4 h-5 w-5"
                style={{ color: "var(--accent)" }}
              />
              <h3 className="mb-2 text-base font-semibold text-zinc-100">
                3 вида авторизации
              </h3>
              <p className="text-sm leading-relaxed text-zinc-400">
                Offline по нику, Microsoft OAuth 2.0 (Device Code) и Ely.by с
                поддержкой 2FA и автоподключением <code className="text-zinc-300">authlib-injector</code>.
              </p>
            </div>

            <div className="feature-card rounded-2xl p-6">
              <Boxes
                className="mb-4 h-5 w-5"
                style={{ color: "var(--accent)" }}
              />
              <h3 className="mb-2 text-base font-semibold text-zinc-100">
                Сборки и модлоадеры
              </h3>
              <p className="text-sm leading-relaxed text-zinc-400">
                Изолированные профили для Vanilla, Fabric, Quilt, Forge и NeoForge
                с автоподбором рекомендуемой версии.
              </p>
            </div>

            <div className="feature-card rounded-2xl p-6">
              <Package
                className="mb-4 h-5 w-5"
                style={{ color: "var(--accent)" }}
              />
              <h3 className="mb-2 text-base font-semibold text-zinc-100">
                Встроенный Modrinth
              </h3>
              <p className="text-sm leading-relaxed text-zinc-400">
                Поиск, установка модов с обязательными зависимостями и массовое
                обновление установленных модов по SHA-1.
              </p>
            </div>

            <div className="feature-card rounded-2xl p-6">
              <Cpu className="mb-4 h-5 w-5" style={{ color: "var(--accent)" }} />
              <h3 className="mb-2 text-base font-semibold text-zinc-100">
                Контроль железа и Java
              </h3>
              <p className="text-sm leading-relaxed text-zinc-400">
                Автоскачивание нужной Java (Adoptium API), настройка RAM, выбор
                dGPU/iGPU и кастомных JVM-аргументов.
              </p>
            </div>

            <div className="feature-card rounded-2xl p-6">
              <ShieldAlert
                className="mb-4 h-5 w-5"
                style={{ color: "var(--accent)" }}
              />
              <h3 className="mb-2 text-base font-semibold text-zinc-100">
                Умный разбор крашей
              </h3>
              <p className="text-sm leading-relaxed text-zinc-400">
                Перехват логов и отчётов об ошибках с понятным объяснением причины
                вылета без чтения длинных стектрейсов.
              </p>
            </div>
          </div>
        </section>

        {/* Commands */}
        <section id="commands" className="mx-auto max-w-6xl px-5 py-16">
          <div className="mb-8 max-w-2xl space-y-2">
            <h2 className="text-2xl font-semibold tracking-tight text-zinc-50 sm:text-3xl">
              Основные слэш-команды
            </h2>
            <p className="text-sm text-zinc-400">
              Все действия выполняются из единой командной строки с подсказками и
              автодополнением по <code className="text-zinc-300">Tab</code>.
            </p>
          </div>

          <div className="divide-y divide-zinc-800/80 overflow-hidden rounded-2xl border border-zinc-800 bg-[#111113]">
            {SLASH_COMMANDS.map((item) => (
              <div
                key={item.cmd}
                className="flex flex-col justify-between gap-3 px-5 py-4 transition-colors hover:bg-zinc-900/50 sm:flex-row sm:items-center"
              >
                <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:gap-5">
                  <div className="w-44 shrink-0 font-mono text-sm font-semibold">
                    <span style={{ color: "var(--accent)" }}>{item.cmd}</span>
                    {item.args && (
                      <span className="ml-1.5 font-normal text-zinc-500">
                        {item.args}
                      </span>
                    )}
                  </div>
                  <p className="text-sm text-zinc-400">{item.description}</p>
                </div>

                <button
                  type="button"
                  onClick={() => copyText(item.cmd, item.cmd)}
                  className="inline-flex w-fit shrink-0 items-center gap-1.5 rounded-lg border border-zinc-800 px-2.5 py-1 font-mono text-xs text-zinc-400 transition-colors hover:border-zinc-700 hover:text-zinc-100 cursor-pointer"
                >
                  {copiedCmd === item.cmd ? (
                    <>
                      <Check className="h-3.5 w-3.5 text-emerald-400" />
                      <span>Скопировано</span>
                    </>
                  ) : (
                    <>
                      <Copy className="h-3.5 w-3.5" />
                      <span>Копировать</span>
                    </>
                  )}
                </button>
              </div>
            ))}
          </div>
        </section>

        {/* Download */}
        <section id="download" className="mx-auto max-w-6xl px-5 py-16">
          <div className="mb-8 max-w-2xl space-y-2">
            <h2 className="text-2xl font-semibold tracking-tight text-zinc-50 sm:text-3xl">
              Скачать mc-cli-launcher
            </h2>
            <p className="text-sm text-zinc-400">
              Установщик для Windows, портативные бинарники, Linux AppImage и
              пакет для Arch Linux.
            </p>
          </div>

          <div className="grid gap-4 md:grid-cols-3">
            {/* Windows Card */}
            <div className="feature-card flex flex-col justify-between rounded-2xl p-6">
              <div>
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-lg font-semibold text-zinc-100">
                    Windows x64
                  </h3>
                  <span className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-0.5 font-mono text-xs text-zinc-400">
                    Setup .exe
                  </span>
                </div>
                <p className="mb-4 text-sm text-zinc-400">
                  Кастомный загрузчик: скачает актуальный релиз, добавит в PATH и
                  создаст ярлык в меню «Пуск».
                </p>
                <div className="mb-5 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2 font-mono text-xs text-zinc-300">
                  .\mc-cli-launcher-setup-windows-x86_64.exe
                </div>
              </div>
              <div className="flex flex-col gap-2">
                <a
                  href={WINDOWS_SETUP_URL}
                  className="inline-flex items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-sm font-semibold text-zinc-950 transition-opacity hover:opacity-90"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  <Download className="h-4 w-4" />
                  Скачать установщик (.exe)
                </a>
                <a
                  href={WINDOWS_PORTABLE_URL}
                  className="inline-flex items-center justify-center gap-2 rounded-xl border border-zinc-800 bg-zinc-900/60 px-4 py-2 text-xs font-medium text-zinc-300 transition-colors hover:border-zinc-700 hover:text-white"
                >
                  Portable версия (.exe)
                </a>
              </div>
            </div>

            {/* Linux AppImage Card */}
            <div className="feature-card flex flex-col justify-between rounded-2xl p-6">
              <div>
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-lg font-semibold text-zinc-100">
                    Linux AppImage
                  </h3>
                  <span className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-0.5 font-mono text-xs text-zinc-400">
                    .AppImage
                  </span>
                </div>
                <p className="mb-4 text-sm text-zinc-400">
                  Универсальный портативный образ для Ubuntu, Debian, Fedora и
                  других дистрибутивов без установки.
                </p>
                <div className="mb-5 truncate rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2 font-mono text-xs text-zinc-300">
                  ./mc-cli-launcher-linux-x86_64.AppImage
                </div>
              </div>
              <div className="flex flex-col gap-2">
                <a
                  href={LINUX_APPIMAGE_URL}
                  className="inline-flex items-center justify-center gap-2 rounded-xl border border-zinc-700 bg-zinc-900 px-4 py-2.5 text-sm font-semibold text-zinc-100 transition-colors hover:border-zinc-500 hover:bg-zinc-800"
                >
                  <Download className="h-4 w-4" />
                  Скачать AppImage
                </a>
                <a
                  href={LINUX_DOWNLOAD_URL}
                  className="inline-flex items-center justify-center gap-2 rounded-xl border border-zinc-800 bg-zinc-900/60 px-4 py-2 text-xs font-medium text-zinc-300 transition-colors hover:border-zinc-700 hover:text-white"
                >
                  Голый бинарник ELF x64
                </a>
              </div>
            </div>

            {/* Arch Linux Card */}
            <div className="feature-card flex flex-col justify-between rounded-2xl p-6">
              <div>
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-lg font-semibold text-zinc-100">
                    Arch Linux
                  </h3>
                  <span className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-0.5 font-mono text-xs text-zinc-400">
                    .pkg.tar.zst
                  </span>
                </div>
                <p className="mb-4 text-sm text-zinc-400">
                  Готовый пакет для <code className="text-zinc-300">pacman</code>{" "}
                  и <code className="text-zinc-300">PKGBUILD</code> для сборки из
                  исходников через <code className="text-zinc-300">makepkg</code>.
                </p>
                <div className="mb-5 truncate rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2 font-mono text-xs text-zinc-300">
                  sudo pacman -U mc-cli-launcher-*.pkg.tar.zst
                </div>
              </div>
              <div className="flex flex-col gap-2">
                <a
                  href={ARCH_PKG_URL}
                  className="inline-flex items-center justify-center gap-2 rounded-xl border border-zinc-700 bg-zinc-900 px-4 py-2.5 text-sm font-semibold text-zinc-100 transition-colors hover:border-zinc-500 hover:bg-zinc-800"
                >
                  <Download className="h-4 w-4" />
                  Скачать .pkg.tar.zst
                </a>
                <a
                  href={ARCH_PKGBUILD_URL}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center justify-center gap-2 rounded-xl border border-zinc-800 bg-zinc-900/60 px-4 py-2 text-xs font-medium text-zinc-300 transition-colors hover:border-zinc-700 hover:text-white"
                >
                  Открыть PKGBUILD
                </a>
              </div>
            </div>
          </div>
        </section>
      </main>

      {/* Footer */}
      <footer className="border-t border-zinc-800/80 py-8">
        <div className="mx-auto flex max-w-6xl flex-col items-center justify-between gap-4 px-5 text-xs text-zinc-500 sm:flex-row">
          <div className="font-mono">
            mc-cli-launcher • Pure Rust Terminal Minecraft Launcher
          </div>
          <div className="flex items-center gap-5">
            <a
              href={GITHUB_REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 transition-colors hover:text-zinc-200"
            >
              <GitHubIcon className="h-3.5 w-3.5" />
              GitHub
            </a>
            <a
              href={GITHUB_RELEASES_URL}
              target="_blank"
              rel="noreferrer"
              className="transition-colors hover:text-zinc-200"
            >
              Releases
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
