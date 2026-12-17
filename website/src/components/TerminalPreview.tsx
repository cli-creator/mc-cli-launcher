"use client";

import { useState } from "react";
import { Terminal } from "lucide-react";

type TabId = "dashboard" | "create" | "settings" | "mods";

const TABS: { id: TabId; label: string }[] = [
  { id: "dashboard", label: "Главный экран" },
  { id: "create", label: "Создание сборки" },
  { id: "settings", label: "Настройки" },
  { id: "mods", label: "Поиск модов" },
];

const ASCII_BANNER = ` _   _ _____ _     _     ___    ____  _        _ __   _______ ____
| | | | ____| |   | |   / _ \\  |  _ \\| |      / \\\\ \\ / / ____|  _ \\
| |_| |  _| | |   | |  | | | | | |_) | |     / _ \\\\ V /|  _| | |_) |
|  _  | |___| |___| |__| |_| | |  __/| |___ / ___ \\| | | |___|  _ <
|_| |_|_____|_____|_____\\___/  |_|   |_____/_/   \\_\\_| |_____|_| \\_\\`;

export function TerminalPreview() {
  const [activeTab, setActiveTab] = useState<TabId>("dashboard");

  return (
    <div
      className="relative overflow-hidden rounded-2xl border border-zinc-800 bg-[#0d0d10] shadow-2xl"
      style={{
        boxShadow:
          "0 24px 60px -18px rgba(0, 0, 0, 0.85), 0 0 42px -16px var(--accent-glow)",
      }}
    >
      {/* Window Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-zinc-800/90 bg-[#111114] px-4 py-3">
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-zinc-700" />
          <span className="h-2.5 w-2.5 rounded-full bg-zinc-700" />
          <span className="h-2.5 w-2.5 rounded-full bg-zinc-700" />
          <span className="ml-2 flex items-center gap-1.5 font-mono text-xs text-zinc-400">
            <Terminal className="h-3.5 w-3.5" style={{ color: "var(--accent)" }} />
            mc-cli-launcher
          </span>
        </div>

        {/* Interactive Tabs */}
        <div className="flex flex-wrap gap-1">
          {TABS.map((tab) => {
            const isActive = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setActiveTab(tab.id)}
                className={`rounded-md px-2.5 py-1 font-mono text-[11px] transition-colors cursor-pointer ${
                  isActive
                    ? "text-zinc-950 font-medium"
                    : "text-zinc-400 hover:bg-zinc-800/70 hover:text-zinc-200"
                }`}
                style={
                  isActive
                    ? { backgroundColor: "var(--accent)" }
                    : undefined
                }
              >
                {tab.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Terminal Body */}
      <div className="min-h-[340px] p-5 font-mono text-xs leading-relaxed text-zinc-300 sm:text-[13px]">
        {activeTab === "dashboard" && (
          <div className="space-y-4">
            <pre
              className="overflow-x-auto text-[9px] leading-[1.15] sm:text-[10.5px]"
              style={{ color: "var(--accent)" }}
            >
              {ASCII_BANNER}
            </pre>

            <div className="border-y border-zinc-800/90 py-3 space-y-1">
              <div>
                <span style={{ color: "var(--accent)" }}>Account  :</span>{" "}
                <span className="text-zinc-100">Steve [Microsoft]</span>
              </div>
              <div>
                <span style={{ color: "var(--accent)" }}>Instance :</span>{" "}
                <span className="text-zinc-100">
                  SurvivalPack (1.21.11 • Fabric 0.20.1)
                </span>
              </div>
              <div>
                <span style={{ color: "var(--accent)" }}>Resources:</span>{" "}
                <span className="text-zinc-400">
                  RAM 1024-4096 MB | GPU: dGPU | Java: Auto
                </span>
              </div>
            </div>

            <div className="text-zinc-500 text-[11px]">
              Commands: /help  /auth  /instances  /create  /play  /mods  /settings
            </div>

            <div className="pt-1">
              <span className="font-semibold" style={{ color: "var(--accent)" }}>
                &gt;{" "}
              </span>
              <span className="text-zinc-100">/play</span>
              <span
                className="ml-1 inline-block h-3.5 w-1.5 animate-pulse align-middle"
                style={{ backgroundColor: "var(--accent)" }}
              />
            </div>
          </div>
        )}

        {activeTab === "create" && (
          <div className="space-y-3">
            <div>
              <span className="font-semibold" style={{ color: "var(--accent)" }}>
                &gt;{" "}
              </span>
              <span className="text-zinc-100">/create</span>
            </div>
            <div className="font-semibold" style={{ color: "var(--accent)" }}>
              Create New Minecraft Instance (/create)
            </div>
            <div className="space-y-1 text-zinc-300">
              <div>
                <span className="text-zinc-500">1/4 Instance name:</span>{" "}
                <span className="text-zinc-100">SurvivalPack</span>
              </div>
              <div>
                <span className="text-zinc-500">2/4 Minecraft:</span>{" "}
                <span className="text-zinc-100">1.21.11 [release]</span>
              </div>
              <div>
                <span className="text-zinc-500">3/4 Modloader:</span>{" "}
                <span className="text-zinc-100">
                  Fabric (0.20.1 [stable - recommended])
                </span>
              </div>
              <div>
                <span className="text-zinc-500">4/4 Directory:</span>{" "}
                <span className="text-zinc-400">
                  .../instances/survivalpack
                </span>
              </div>
            </div>
            <div className="pt-1 text-emerald-400">
              ✓ Instance &apos;SurvivalPack&apos; created and set active.
            </div>
            <div className="text-zinc-500">
              Type /play to download files and launch, or /mods to install mods.
            </div>
          </div>
        )}

        {activeTab === "settings" && (
          <div className="space-y-3">
            <div>
              <span className="font-semibold" style={{ color: "var(--accent)" }}>
                &gt;{" "}
              </span>
              <span className="text-zinc-100">/settings</span>
            </div>
            <div className="font-semibold" style={{ color: "var(--accent)" }}>
              Launcher Settings (/settings)
            </div>
            <div className="space-y-1.5">
              <div style={{ color: "var(--accent)" }}>
                › 1. Theme / Accent Color [Cyan]
              </div>
              <div className="text-zinc-300">
                {"  "}2. RAM Allocation [-Xms1024M / -Xmx4096M | 32471 MB total]
              </div>
              <div className="text-zinc-300">
                {"  "}3. GPU Selection [Discrete GPU (dGPU / High Performance)]
              </div>
              <div className="text-zinc-300">
                {"  "}4. Java / JVM Mode [Auto (System / Adoptium API)]
              </div>
              <div className="text-zinc-500">{"  "}5. Back</div>
            </div>
            <div className="pt-2 text-[11px] text-zinc-500">
              [Up/Down: move | 1-5: pick | Enter: confirm | Esc: cancel]
            </div>
          </div>
        )}

        {activeTab === "mods" && (
          <div className="space-y-3">
            <div>
              <span className="font-semibold" style={{ color: "var(--accent)" }}>
                &gt;{" "}
              </span>
              <span className="text-zinc-100">/mods</span>
            </div>
            <div className="text-zinc-400">
              Search Modrinth mods: <span className="text-zinc-100">sodium</span>
            </div>
            <div className="space-y-1">
              <div style={{ color: "var(--accent)" }}>
                › 1. Sodium (by jellysquid3) — Modern rendering engine
              </div>
              <div className="text-zinc-400">
                {"  "}2. Sodium Extra (by FlashyReese) — Extra video options
              </div>
              <div className="text-zinc-400">
                {"  "}3. Reese&apos;s Sodium Options — Alternative UI
              </div>
            </div>
            <div className="pt-1">
              Mods [
              <span style={{ color: "var(--accent)" }}>
                ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
              </span>
              ] 100% <span className="text-zinc-500">1/1 verified (SHA-1)</span>
            </div>
            <div className="text-emerald-400">
              ✓ Installed: sodium-fabric-0.8.15+mc1.21.11.jar
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
