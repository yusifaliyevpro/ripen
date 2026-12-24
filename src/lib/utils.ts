import { execSync, spawn } from "node:child_process";

/** Open an http(s) URL in the default browser. Never goes through a shell: URLs come from untrusted package metadata. */
export function openInBrowser(url: string): void {
  const parsed = URL.parse(url);
  if (parsed?.protocol !== "https:" && parsed?.protocol !== "http:") return;

  const [command, args] = browserOpener();
  const child = spawn(command, [...args, parsed.href], { stdio: "ignore" });
  // Without a listener, a missing opener (e.g. no xdg-open) would crash the app.
  child.on("error", () => {});
  child.unref();
}

function browserOpener(): [command: string, args: string[]] {
  if (process.platform === "win32") {
    // Absolute path: Windows would otherwise look for rundll32.exe in the project directory first.
    const systemRoot = process.env.SystemRoot ?? "C:\\Windows";
    return [`${systemRoot}\\System32\\rundll32.exe`, ["url.dll,FileProtocolHandler"]];
  }
  return [process.platform === "darwin" ? "open" : "xdg-open", []];
}

/** Copy text to the system clipboard (best-effort, silently fails if unavailable). */
export function copyToClipboard(text: string): void {
  try {
    if (process.platform === "win32") {
      execSync("clip", { input: text });
    } else if (process.platform === "darwin") {
      execSync("pbcopy", { input: text });
    } else {
      try {
        execSync("xclip -selection clipboard", { input: text });
      } catch {
        execSync("xsel --clipboard --input", { input: text });
      }
    }
  } catch {
    // clipboard not available — caller prints command to terminal as fallback
  }
}

/** Convert an ISO date string to a human-readable relative age like "21h", "3d", "1mo", "2y". */
export function formatAge(dateStr: string): string {
  if (!dateStr) return "";
  const ms = Date.now() - new Date(dateStr).getTime();
  if (ms < 0) return "";
  const min = 60_000,
    hour = 3_600_000,
    day = 86_400_000;
  if (ms < hour) return `${Math.floor(ms / min)}m`;
  if (ms < day) return `${Math.floor(ms / hour)}h`;
  if (ms < 30 * day) return `${Math.floor(ms / day)}d`;
  if (ms < 365 * day) return `${Math.floor(ms / (30 * day))}mo`;
  return `${Math.floor(ms / (365 * day))}y`;
}
