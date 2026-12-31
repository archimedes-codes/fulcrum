import type { MailThreadSummary } from "../lib/tauri";

/** The search subject of the mail store, kept separate from the rest of the view. */
export interface MailSearchState {
  searchQuery: string;
  searchResults: MailThreadSummary[] | null;
  searchRemote?: boolean;
}
