/**
 * In-memory Tauri IPC / window / event mocks for page-level Vitest tests.
 *
 * Tests configure responses through `setInvokeHandler(s)` and inspect
 * `mockState.invocations` instead of touching the real RPC layer.
 */

export interface Invocation {
  command: string;
  args: Record<string, unknown> | undefined;
}

type InvokeHandler = (args: Record<string, unknown>) => unknown;
type EventHandler = (event: { event: string; id: number; payload: unknown }) => void;

export const mockState = {
  windowLabel: "main",
  windowMaximized: false,
  windowCalls: [] as string[],
  resizeHandlers: [] as Array<() => void>,
  invokeHandlers: new Map<string, InvokeHandler>(),
  invocations: [] as Invocation[],
  listenCalls: [] as string[],
  eventListeners: new Map<string, Set<EventHandler>>(),
  dialogCalls: [] as Array<Record<string, unknown>>,
  dialogResults: [] as Array<string | string[] | null>,
  saveDialogCalls: [] as Array<Record<string, unknown>>,
  saveDialogResults: [] as Array<string | null>,
  autostartEnabled: false,
  autostartCalls: [] as string[],
  version: "0.4.1",
  updaterResult: null as unknown,
  relaunchCalls: 0,
  dragDropHandlers: [] as Array<(event: { payload: Record<string, unknown> }) => void>,
};

export function resetTauriMocks(): void {
  mockState.windowLabel = "main";
  mockState.windowMaximized = false;
  mockState.windowCalls = [];
  mockState.resizeHandlers = [];
  mockState.invokeHandlers.clear();
  mockState.invocations = [];
  mockState.listenCalls = [];
  mockState.eventListeners.clear();
  mockState.dialogCalls = [];
  mockState.dialogResults = [];
  mockState.saveDialogCalls = [];
  mockState.saveDialogResults = [];
  mockState.autostartEnabled = false;
  mockState.autostartCalls = [];
  mockState.version = "0.4.1";
  mockState.updaterResult = null;
  mockState.relaunchCalls = 0;
  mockState.dragDropHandlers = [];
}

export function setInvokeHandler(command: string, handler: InvokeHandler | unknown): void {
  mockState.invokeHandlers.set(
    command,
    typeof handler === "function" ? (handler as InvokeHandler) : () => handler,
  );
}

export function setInvokeHandlers(handlers: Record<string, InvokeHandler | unknown>): void {
  for (const [command, handler] of Object.entries(handlers)) setInvokeHandler(command, handler);
}

export async function invokeMock(command: string, args?: Record<string, unknown>): Promise<unknown> {
  mockState.invocations.push({ command, args });
  const handler = mockState.invokeHandlers.get(command);
  if (handler) return handler(args ?? {});
  return { ok: true };
}

export function invocationsOf(command: string): Invocation[] {
  return mockState.invocations.filter((call) => call.command === command);
}

export function listenMock(event: string, handler: EventHandler): Promise<() => void> {
  mockState.listenCalls.push(event);
  let listeners = mockState.eventListeners.get(event);
  if (!listeners) {
    listeners = new Set();
    mockState.eventListeners.set(event, listeners);
  }
  listeners.add(handler);
  return Promise.resolve(() => {
    listeners?.delete(handler);
  });
}

export function emitTauriEvent(event: string, payload: unknown): void {
  const listeners = mockState.eventListeners.get(event);
  if (!listeners) return;
  for (const handler of [...listeners]) handler({ event, id: 1, payload });
}

export function getCurrentWindowMock() {
  return {
    label: mockState.windowLabel,
    isMaximized: (): Promise<boolean> => Promise.resolve(mockState.windowMaximized),
    minimize: (): Promise<void> => {
      mockState.windowCalls.push("minimize");
      return Promise.resolve();
    },
    hide: (): Promise<void> => {
      mockState.windowCalls.push("hide");
      return Promise.resolve();
    },
    toggleMaximize: (): Promise<void> => {
      mockState.windowCalls.push("toggleMaximize");
      mockState.windowMaximized = !mockState.windowMaximized;
      return Promise.resolve();
    },
    close: (): Promise<void> => {
      mockState.windowCalls.push("close");
      return Promise.resolve();
    },
    startDragging: (): Promise<void> => {
      mockState.windowCalls.push("startDragging");
      return Promise.resolve();
    },
    onResized: (handler: () => void): Promise<() => void> => {
      mockState.resizeHandlers.push(handler);
      return Promise.resolve(() => undefined);
    },
  };
}

export function getCurrentWebviewWindowMock() {
  return {
    onDragDropEvent: (
      handler: (event: { payload: Record<string, unknown> }) => void,
    ): Promise<() => void> => {
      mockState.dragDropHandlers.push(handler);
      return Promise.resolve(() => undefined);
    },
  };
}

export function openMock(options: Record<string, unknown>): Promise<string | string[] | null> {
  mockState.dialogCalls.push(options);
  const next = mockState.dialogResults.length ? mockState.dialogResults.shift() : null;
  return Promise.resolve(next ?? null);
}

export function saveMock(options: Record<string, unknown>): Promise<string | null> {
  mockState.saveDialogCalls.push(options);
  const next = mockState.saveDialogResults.length ? mockState.saveDialogResults.shift() : null;
  return Promise.resolve(next ?? null);
}

export function isEnabledMock(): Promise<boolean> {
  return Promise.resolve(mockState.autostartEnabled);
}

export function enableMock(): Promise<void> {
  mockState.autostartCalls.push("enable");
  mockState.autostartEnabled = true;
  return Promise.resolve();
}

export function disableMock(): Promise<void> {
  mockState.autostartCalls.push("disable");
  mockState.autostartEnabled = false;
  return Promise.resolve();
}

export function getVersionMock(): Promise<string> {
  return Promise.resolve(mockState.version);
}

export function checkMock(): Promise<unknown> {
  return Promise.resolve(mockState.updaterResult);
}

export function relaunchMock(): Promise<void> {
  mockState.relaunchCalls += 1;
  return Promise.resolve();
}
