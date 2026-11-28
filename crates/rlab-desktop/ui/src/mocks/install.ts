// Fake Rust side for Playwright and browser design work. Each area adds
// `mocks/areas/<area>.ts` exporting `handlers` (command name → function of its arguments);
// they are picked up here, so areas never edit each other's mocks.
import { mockIPC } from "@tauri-apps/api/mocks";

export type Handler = (args: Record<string, unknown>) => unknown;

const areas = import.meta.glob<{ handlers: Record<string, Handler> }>("./areas/*.ts", { eager: true });

export function installMocks() {
  const handlers: Record<string, Handler> = Object.assign({}, ...Object.values(areas).map((area) => area.handlers));
  mockIPC(
    (command, args) => {
      const handler = handlers[command];
      if (!handler) throw new Error(`No mock for the command \`${command}\``);
      return handler((args ?? {}) as Record<string, unknown>);
    },
    { shouldMockEvents: true },
  );
}
