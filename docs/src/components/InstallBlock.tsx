"use client";

import { useState } from "react";
import { CopyButton } from "./CopyButton";

const releases = "https://github.com/yusifaliyevpro/ripen/releases/latest/download";
const ways = [
  { label: "Cargo", command: "cargo install ripencli" },
  { label: "pnpm crate", command: "pnpm add -g crate:ripencli" },
  { label: "pnpm release", command: "pnpm add -g ripen@gh-release:yusifaliyevpro/ripen" },
  { label: "curl", command: `curl -fsSL ${releases}/install.sh | sh` },
  { label: "PowerShell", command: `irm ${releases}/install.ps1 | iex` },
  { label: "npm", command: "pnpm add -g ripencli" },
] as const;

export function InstallBlock() {
  const [active, setActive] = useState(0);

  return (
    <div className="w-full max-w-[min(36rem,calc(100vw-3rem))]">
      {/* Tabs */}
      <div className="flex gap-0 overflow-x-auto rounded-t-xl border border-b-0 border-border bg-surface/50">
        {ways.map((way, i) => (
          <button
            key={way.label}
            onClick={() => setActive(i)}
            className={`relative cursor-pointer px-3 py-2 font-mono text-sm font-medium whitespace-nowrap transition-colors ${
              active === i ? "text-orange" : "text-text-dim hover:text-text-muted"
            }`}
          >
            {way.label}
            {active === i && <span className="absolute right-0 bottom-0 left-0 h-0.5 rounded-full bg-orange" />}
          </button>
        ))}
      </div>

      {/* Command */}
      <div className="flex items-center gap-3 rounded-b-xl border border-t-0 border-border bg-surface px-4 py-3">
        <code className="min-w-0 flex-1 overflow-x-auto text-left font-mono text-sm whitespace-nowrap text-text-muted">
          <span className="text-green select-none">$ </span>
          {ways[active].command}
        </code>
        <CopyButton text={ways[active].command} />
      </div>
    </div>
  );
}
