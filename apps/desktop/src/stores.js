// Shared UI state.
import { writable } from "svelte/store";

/** Currently selected cell id, e.g. "kb_rust-kb". */
export const selectedCell = writable(null);
