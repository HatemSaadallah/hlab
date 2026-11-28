// Fake Rust side for Playwright and browser design work. Each area adds
// `mocks/areas/<area>.ts` exporting `handlers` (command name → function of its arguments);
// they are picked up here, so areas never edit each other's mocks.
import { mockIPC } from "@tauri-apps/api/mocks";

export type Handler = (args: Record<string, unknown>) => unknown;

const areas = import.meta.glob<{ handlers: Record<string, Handler> }>("./areas/*.ts", { eager: true });

const CHAINED = new Set(["plugin:clipboard-manager|write_text", "plugin:opener|open_url"]);

export function installMocks() {
  const handlers: Record<string, Handler> = {};
  const chained = new Map<string, Handler[]>();
  for (const area of Object.values(areas)) {
    for (const [name, fn] of Object.entries(area.handlers)) {
      if (CHAINED.has(name)) {
        const list = chained.get(name) ?? [];
        list.push(fn);
        chained.set(name, list);
      } else {
        handlers[name] = fn;
      }
    }
  }
  for (const [name, list] of chained) {
    handlers[name] = (args) => {
      let last: unknown;
      for (const fn of list) last = fn(args);
      return last;
    };
  }
  mockIPC(
    (command, args) => {
      const handler = handlers[command];
      if (!handler) throw new Error(`No mock for the command \`${command}\``);
      return handler((args ?? {}) as Record<string, unknown>);
    },
    { shouldMockEvents: true },
  );
}
