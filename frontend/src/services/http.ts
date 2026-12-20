const API_BASE = (import.meta.env.VITE_API_BASE_URL || "").replace(/\/+$/, "");

export async function request<T>(path: string, options: RequestInit = {}): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    cache: "no-store",
    headers: { "Content-Type": "application/json", ...(options.headers || {}) },
    ...options,
  });
  let payload: unknown = null;
  try {
    payload = await response.json();
  } catch {
    throw new Error("本地服务返回了无法识别的内容");
  }
  if (!response.ok) {
    const errorPayload = payload as { error?: string; detail?: unknown } | null;
    const detail = typeof errorPayload?.detail === "string" ? errorPayload.detail : "";
    throw new Error(errorPayload?.error || detail || `请求失败（HTTP ${response.status}）`);
  }
  return payload as T;
}
