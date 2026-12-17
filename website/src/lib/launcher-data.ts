export type AccentId = "cyan" | "emerald" | "amber" | "violet";

export interface AccentTheme {
  id: AccentId;
  label: string;
  hex: string;
  soft: string;
  glow: string;
  border: string;
}

export const ACCENT_THEMES: AccentTheme[] = [
  {
    id: "cyan",
    label: "Cyan",
    hex: "#22d3ee",
    soft: "rgba(34, 211, 238, 0.12)",
    glow: "rgba(34, 211, 238, 0.20)",
    border: "rgba(34, 211, 238, 0.48)",
  },
  {
    id: "emerald",
    label: "Emerald",
    hex: "#34d399",
    soft: "rgba(52, 211, 153, 0.12)",
    glow: "rgba(52, 211, 153, 0.20)",
    border: "rgba(52, 211, 153, 0.48)",
  },
  {
    id: "amber",
    label: "Amber",
    hex: "#fbbf24",
    soft: "rgba(251, 191, 36, 0.12)",
    glow: "rgba(251, 191, 36, 0.20)",
    border: "rgba(251, 191, 36, 0.48)",
  },
  {
    id: "violet",
    label: "Violet",
    hex: "#a78bfa",
    soft: "rgba(167, 139, 250, 0.12)",
    glow: "rgba(167, 139, 250, 0.20)",
    border: "rgba(167, 139, 250, 0.48)",
  },
];

export const GITHUB_REPO_URL = "https://github.com/cli-creator/mc-cli-launcher";
export const GITHUB_RELEASES_URL =
  "https://github.com/cli-creator/mc-cli-launcher/releases/latest";

export const WINDOWS_SETUP_URL =
  "https://github.com/cli-creator/mc-cli-launcher/releases/latest/download/mc-cli-launcher-setup-windows-x86_64.exe";
export const WINDOWS_PORTABLE_URL =
  "https://github.com/cli-creator/mc-cli-launcher/releases/latest/download/mc-cli-launcher-windows-x86_64.exe";
export const LINUX_APPIMAGE_URL =
  "https://github.com/cli-creator/mc-cli-launcher/releases/latest/download/mc-cli-launcher-linux-x86_64.AppImage";
export const LINUX_DOWNLOAD_URL =
  "https://github.com/cli-creator/mc-cli-launcher/releases/latest/download/mc-cli-launcher-linux-x86_64";
export const ARCH_PKG_URL =
  "https://github.com/cli-creator/mc-cli-launcher/releases/latest/download/mc-cli-launcher-0.2.0-1-x86_64.pkg.tar.zst";
export const ARCH_PKGBUILD_URL =
  "https://github.com/cli-creator/mc-cli-launcher/blob/main/packaging/arch/PKGBUILD";

export interface CommandItem {
  cmd: string;
  args?: string;
  description: string;
}

export const SLASH_COMMANDS: CommandItem[] = [
  {
    cmd: "/auth",
    description:
      "Интерактивный вход: Offline по нику, Microsoft OAuth 2.0 (Device Code) и Ely.by с автозагрузкой authlib-injector.jar.",
  },
  {
    cmd: "/instances",
    description:
      "Список созданных сборок с версией Minecraft, модлоадером и быстрым переключением активного профиля.",
  },
  {
    cmd: "/create",
    description:
      "Пошаговый мастер создания изолированной сборки: выбор версии (Release / Snapshot) и загрузчика.",
  },
  {
    cmd: "/play",
    args: "[имя|номер]",
    description:
      "Проверка файлов по SHA-1, автоскачивание нужной Java, запуск игры с выводом логов и разбором крашей.",
  },
  {
    cmd: "/mods",
    description:
      "Встроенный менеджер модов Modrinth: поиск, установка с зависимостями и обновление по хэшу SHA-1.",
  },
  {
    cmd: "/settings",
    description:
      "Выбор акцентного цвета, RAM (-Xms/-Xmx), видеокарты (dGPU/iGPU) и режима Java / JVM.",
  },
  {
    cmd: "/update",
    description:
      "Проверка и установка обновлений самого лаунчера напрямую через GitHub Releases API.",
  },
];
