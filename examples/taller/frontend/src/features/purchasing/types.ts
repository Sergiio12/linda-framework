import type { State } from "../../core/models";
export interface PurchasingContext {
  state: State;
  query: string;
  filter: string;
  matches: (...values: unknown[]) => boolean;
  searchBar: (placeholder: string, extra?: string) => string;
  action: (input: Record<string, unknown>) => Promise<void>;
  toast: (message: string) => void;
}
