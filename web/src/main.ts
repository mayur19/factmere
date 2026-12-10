// Explorer shell: lists generated workloads and shows their programs.
// Relation browser, stream player and explain view are pending
// (FM-1304, FM-1305, FM-1307).

import { listWorkloads, startSession, RequestFailed, type WorkloadInfo } from "./api.js";

function el<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing #${id}`);
  return node as T;
}

const list = el<HTMLUListElement>("workloads");
const title = el<HTMLHeadingElement>("title");
const program = el<HTMLPreElement>("program");
const status = el<HTMLParagraphElement>("status");
const run = el<HTMLButtonElement>("run");

let current: WorkloadInfo | null = null;

function select(w: WorkloadInfo, button: HTMLButtonElement): void {
  current = w;
  for (const b of list.querySelectorAll("button")) b.setAttribute("aria-current", "false");
  button.setAttribute("aria-current", "true");
  title.textContent = w.name;
  program.textContent = w.program;
  status.textContent = "";
  run.disabled = false;
}

async function init(): Promise<void> {
  try {
    const workloads = await listWorkloads();
    for (const w of workloads) {
      const li = document.createElement("li");
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = w.name;
      b.addEventListener("click", () => select(w, b));
      li.appendChild(b);
      list.appendChild(li);
    }
    const first = list.querySelector("button");
    if (first && workloads[0]) select(workloads[0], first);
  } catch (e) {
    status.textContent = e instanceof Error ? `Could not load workloads: ${e.message}` : "Could not load workloads.";
  }
}

run.addEventListener("click", async () => {
  if (!current) return;
  status.textContent = "Starting…";
  try {
    const s = await startSession(current.name);
    status.textContent = `Session ${s.id} started.`;
  } catch (e) {
    status.textContent = e instanceof RequestFailed ? e.message : "Request failed.";
  }
});

void init();
