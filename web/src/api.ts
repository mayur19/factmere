// Typed wrappers for the local server's JSON API (docs/SPEC.md §7).

export interface WorkloadInfo {
  name: string;
  program: string;
}

export interface ApiError {
  code: string;
  message: string;
}

export class RequestFailed extends Error {
  constructor(readonly status: number, readonly body: ApiError) {
    super(`${body.code}: ${body.message}`);
  }
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, init);
  const text = await res.text();
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new RequestFailed(res.status, { code: "BAD_RESPONSE", message: "server did not return JSON" });
  }
  if (!res.ok) {
    const err = (parsed as { error?: ApiError }).error ?? { code: "HTTP_" + res.status, message: res.statusText };
    throw new RequestFailed(res.status, err);
  }
  return parsed as T;
}

export async function listWorkloads(): Promise<WorkloadInfo[]> {
  const body = await call<{ workloads: WorkloadInfo[] }>("/api/workloads");
  return body.workloads;
}

// Live sessions are pending on the server (FM-1203); the call is wired so
// the explorer shows the server's answer.
export async function startSession(workload: string): Promise<{ id: string }> {
  return call<{ id: string }>("/api/sessions", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ workload, profile: "smoke" }),
  });
}
