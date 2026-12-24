import type * as ChildProcessModule from "node:child_process";
import { type ChildProcess, exec, execSync, spawn } from "node:child_process";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { copyToClipboard, formatAge, openInBrowser } from "../src/lib/utils";

vi.mock("node:child_process", () => ({
  exec: vi.fn<() => void>(),
  execSync: vi.fn<() => Buffer>(),
  spawn: vi.fn<() => ChildProcess>(),
}));

describe("formatAge", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  const NOW = new Date("2026-08-01T12:00:00.000Z");

  function ago(ms: number): string {
    return new Date(NOW.getTime() - ms).toISOString();
  }

  const MIN = 60_000;
  const HOUR = 3_600_000;
  const DAY = 86_400_000;

  it("returns '' for an empty string", () => {
    expect(formatAge("")).toBe("");
  });

  it("returns '' for a future date", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(new Date(NOW.getTime() + HOUR).toISOString())).toBe("");
  });

  it("formats sub-hour ages in minutes", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(5 * MIN))).toBe("5m");
  });

  it("formats sub-day ages in hours", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(21 * HOUR))).toBe("21h");
  });

  it("formats sub-month ages in days", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(3 * DAY))).toBe("3d");
  });

  it("formats sub-year ages in months", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(60 * DAY))).toBe("2mo");
  });

  it("formats year-plus ages in years", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(2 * 365 * DAY))).toBe("2y");
  });

  it("switches units exactly at each boundary", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(HOUR))).toBe("1h");
    expect(formatAge(ago(DAY))).toBe("1d");
    expect(formatAge(ago(30 * DAY))).toBe("1mo");
    expect(formatAge(ago(365 * DAY))).toBe("1y");
  });

  it("keeps the smaller unit just below a boundary", () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    expect(formatAge(ago(HOUR - MIN))).toBe("59m");
    expect(formatAge(ago(DAY - HOUR))).toBe("23h");
  });
});

function setPlatform(value: NodeJS.Platform): void {
  Object.defineProperty(process, "platform", { value, configurable: true });
}

describe("openInBrowser", async () => {
  // An unspawned instance: a real EventEmitter that starts no process.
  const { ChildProcess: RealChildProcess } = await vi.importActual<typeof ChildProcessModule>("node:child_process");
  const spawnMock = vi.mocked(spawn);
  const original = process.platform;
  let child: ChildProcess;

  beforeEach(() => {
    child = new RealChildProcess();
    spawnMock.mockReset().mockReturnValue(child);
    vi.mocked(exec).mockClear();
    vi.stubEnv("SystemRoot", "C:\\Windows");
  });

  afterEach(() => {
    setPlatform(original);
    vi.unstubAllEnvs();
  });

  const openers: [NodeJS.Platform, string, string[]][] = [
    ["win32", "C:\\Windows\\System32\\rundll32.exe", ["url.dll,FileProtocolHandler"]],
    ["darwin", "open", []],
    ["linux", "xdg-open", []],
  ];

  it.each(openers)("passes the URL as a single argument without a shell on %s", (platform, command, args) => {
    setPlatform(platform);
    openInBrowser("https://github.com/o/r/releases?a=1&b=2#top");
    expect(exec).not.toHaveBeenCalled();
    expect(spawnMock).toHaveBeenCalledExactlyOnceWith(
      command,
      [...args, "https://github.com/o/r/releases?a=1&b=2#top"],
      { stdio: "ignore" },
    );
  });

  it.each(openers)("does not let a crafted URL inject a command on %s", (platform, command, args) => {
    setPlatform(platform);
    openInBrowser('https://github.com/a/b"&echo INJECTED&"/releases');
    expect(exec).not.toHaveBeenCalled();
    expect(spawnMock).toHaveBeenCalledExactlyOnceWith(
      command,
      [...args, "https://github.com/a/b%22&echo%20INJECTED&%22/releases"],
      { stdio: "ignore" },
    );
  });

  it.each(["file:///C:/Windows/System32/calc.exe", "javascript:alert(1)", "--help", "calc.exe", ""])(
    "ignores the non-http(s) URL %j",
    (url) => {
      openInBrowser(url);
      expect(exec).not.toHaveBeenCalled();
      expect(spawnMock).not.toHaveBeenCalled();
    },
  );

  it("does not crash when the opener is missing", () => {
    setPlatform("linux");
    openInBrowser("https://github.com/o/r");
    expect(spawnMock).toHaveBeenCalledOnce();
    // EventEmitter throws on an "error" event that has no listener.
    expect(() => child.emit("error", new Error("spawn xdg-open ENOENT"))).not.toThrow();
  });
});

describe("copyToClipboard", () => {
  const execSyncMock = vi.mocked(execSync);
  const original = process.platform;

  afterEach(() => {
    setPlatform(original);
  });

  it("pipes text to clip on Windows", () => {
    setPlatform("win32");
    copyToClipboard("cmd text");
    expect(execSyncMock).toHaveBeenCalledWith("clip", { input: "cmd text" });
  });

  it("pipes text to pbcopy on macOS", () => {
    setPlatform("darwin");
    copyToClipboard("cmd text");
    expect(execSyncMock).toHaveBeenCalledWith("pbcopy", { input: "cmd text" });
  });

  it("falls back from xclip to xsel on Linux", () => {
    setPlatform("linux");
    execSyncMock.mockImplementationOnce(() => {
      throw new Error("xclip not found");
    });
    copyToClipboard("cmd text");
    expect(execSyncMock).toHaveBeenNthCalledWith(1, "xclip -selection clipboard", { input: "cmd text" });
    expect(execSyncMock).toHaveBeenNthCalledWith(2, "xsel --clipboard --input", { input: "cmd text" });
  });

  it("swallows errors when no clipboard tool is available", () => {
    setPlatform("linux");
    execSyncMock.mockImplementation(() => {
      throw new Error("nope");
    });
    expect(() => copyToClipboard("x")).not.toThrow();
  });
});
