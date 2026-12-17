import type { Metadata } from "next";
import { Inter, JetBrains_Mono } from "next/font/google";
import "./globals.css";

const inter = Inter({
  variable: "--font-inter",
  subsets: ["latin", "cyrillic"],
});

const jetbrainsMono = JetBrains_Mono({
  variable: "--font-jetbrains",
  subsets: ["latin", "cyrillic"],
});

export const metadata: Metadata = {
  title: "mc-cli-launcher — Терминальный Minecraft-лаунчер на Rust",
  description:
    "Лёгкий консольный Minecraft-лаунчер на чистом Rust: мгновенный запуск, встроенный Modrinth, 3 способа авторизации и умный разбор крашей.",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html
      lang="ru"
      className={`${inter.variable} ${jetbrainsMono.variable} dark scroll-smooth`}
    >
      <body className="min-h-screen bg-[#09090b] font-sans text-zinc-100 antialiased selection:bg-cyan-400/20 selection:text-cyan-200">
        {children}
      </body>
    </html>
  );
}
