// Thin client for the embedded supercelld server (127.0.0.1:8787).

const BASE = "http://127.0.0.1:8787";

async function req(path, options = {}) {
  const res = await fetch(`${BASE}${path}`, {
    headers: { "Content-Type": "application/json" },
    ...options,
  });
  const body = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(body.error || body.message || `${res.status} ${res.statusText}`);
  }
  return body;
}

export const api = {
  health: () => req("/health"),
  listCells: () => req("/cells").then((r) => r.cells),
  getCell: (id) => req(`/cells/${id}`),
  createCell: (name) =>
    req("/cells", { method: "POST", body: JSON.stringify({ name }) }),
  cellHealth: (id) => req(`/cells/${id}/health`),
  listNotes: (id) => req(`/cells/${id}/notes`).then((r) => r.notes),
  readNote: (id, note) => req(`/cells/${encodeURIComponent(id)}/notes/${encodeURIComponent(note)}`),
  deleteNote: (id, note) =>
    req(`/cells/${encodeURIComponent(id)}/notes/${encodeURIComponent(note)}`, {
      method: "DELETE",
    }),
  putNote: (id, path, content) =>
    req(`/cells/${id}/notes`, { method: "POST", body: JSON.stringify({ path, content }) }),
  publish: (id) => req(`/cells/${id}/publish`, { method: "POST" }),
  logs: (id) => req(`/cells/${id}/logs`).then((r) => r.logs),
  query: (id, question) =>
    req(`/cells/${id}/query`, { method: "POST", body: JSON.stringify({ question }) }),
};
