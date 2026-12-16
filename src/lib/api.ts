// Typed wrappers around the Rust commands. The UI never talks to the network itself.
import { invoke } from "@tauri-apps/api/core";

export type Kind = "expense" | "income" | "transfer" | "journal";
export type Status = "pending" | "approved" | "posted" | "ignored";

export interface Account {
  id: number;
  number: string;
  name: string;
  kind: string;
  parent: number;
  inst_number: string;
}

export interface Profile {
  id: number | null;
  name: string;
  account_id: number | null;
  card_hint: string;
  invert_sign: boolean;
  is_cash: boolean;
}

export interface Split {
  account_id: number | null;
  amount: number;
  memo: string;
}

export interface Txn {
  id: number;
  profile_id: number;
  date: string;
  amount: number;
  raw_desc: string;
  reference: string;
  bank_category: string;
  payee: string;
  memo: string;
  kind: Kind;
  status: Status;
  class_id: number | null;
  guess_source: string;
  confidence: number;
  note: string;
  error: string;
  allow_dup: boolean;
  posted_table: number | null;
  posted_id: number | null;
  posted_at: string | null;
  splits: Split[];
}

export interface TxnEdit {
  id: number;
  date: string;
  payee: string;
  memo: string;
  kind: Kind;
  class_id: number | null;
  allow_dup: boolean;
  splits: Split[];
}

export interface ImportResult {
  import_id: number;
  date_from: string | null;
  date_to: string | null;
  rows_total: number;
  rows_new: number;
  rows_dup: number;
  warnings: string[];
}

export interface FileGuess {
  profile_id: number | null;
  card_hint: string | null;
  date_from: string | null;
  date_to: string | null;
  rows: number;
}

export interface ImportRow {
  id: number;
  profile: string;
  file_name: string;
  imported_at: string;
  date_from: string | null;
  date_to: string | null;
  rows_total: number;
  rows_new: number;
  rows_dup: number;
  pending: number;
}

export interface Gap {
  from: string;
  to: string;
  bank_change: number;
  mismatch: number;
}

export interface Coverage {
  profile_id: number;
  profile: string;
  ranges: [string, string][];
  last_date: string | null;
  last_import: string | null;
  latest_balance: [string, number] | null;
  gaps: Gap[];
  suggest_from: string | null;
}

export interface Rule {
  id: number | null;
  matcher: "payee" | "contains" | "regex";
  pattern: string;
  account_id: number | null;
  kind: Kind | null;
  payee_name: string;
  class_id: number | null;
  priority: number;
  learned: boolean;
  hits: number;
}

export interface MonthTotal {
  account_id: number;
  month: string;
  amount: number;
  count: number;
}

export interface LedgerLine {
  src_table: number;
  src_id: number;
  date: string;
  account_id: number;
  amount: number;
  payee: string;
  memo: string;
  counter: number[];
}

export interface Recurring {
  key: string;
  payee: string;
  account_id: number;
  cadence: string;
  amount: number;
  variable: boolean;
  count: number;
  last_date: string;
  next_date: string;
}

export interface Plan {
  id: number;
  name: string;
  account_id: number | null;
  amount: number;
  start: string;
  every: "once" | "weekly" | "biweekly" | "monthly" | "quarterly" | "yearly";
  until: string | null;
  enabled: boolean;
}

export interface Forecast {
  start_balance: number;
  cash_accounts: number[];
  series: [string, number][];
  events: { date: string; name: string; amount: number; source: string }[];
  low_point: [string, number];
  budget_daily: number;
}

export interface SyncSummary {
  accounts: number;
  records: number;
  lines: number;
  removed: number;
  skipped: string[];
}

export interface PostSummary {
  posted: number;
  failed: number;
  errors: [number, string][];
}

export interface Settings {
  api_url: string;
  company: string;
  last_sync: string;
}

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (api_url: string, company: string) => invoke<void>("save_settings", { apiUrl: api_url, company }),
  testConnection: () => invoke<string>("test_connection"),

  listProfiles: () => invoke<Profile[]>("list_profiles"),
  saveProfile: (p: Profile) => invoke<number>("save_profile", { p }),
  deleteProfile: (id: number) => invoke<void>("delete_profile", { id }),

  inspectCsv: (path: string) => invoke<FileGuess>("inspect_csv", { path }),
  importCsv: (profileId: number, path: string) => invoke<ImportResult>("import_csv", { profileId, path }),
  listImports: () => invoke<ImportRow[]>("list_imports"),
  undoImport: (id: number) => invoke<number>("undo_import", { id }),
  coverage: () => invoke<Coverage[]>("coverage"),

  listTxns: (status: Status) => invoke<Txn[]>("list_txns", { status }),
  updateTxn: (e: TxnEdit) => invoke<void>("update_txn", { e }),
  approve: (ids: number[]) => invoke<number>("approve", { ids }),
  setStatus: (ids: number[], status: "pending" | "ignored") => invoke<number>("set_status", { ids, status }),
  reguess: () => invoke<number>("reguess"),
  postReady: () => invoke<PostSummary>("post_ready"),

  sync: (full: boolean) => invoke<SyncSummary>("sync_now", { full }),
  listAccounts: () => invoke<Account[]>("list_accounts"),
  listClasses: () => invoke<[number, string][]>("list_classes"),
  createAccount: (name: string, number: string, kind: string, parent: number) =>
    invoke<number>("create_account", { name, number, kind, parent }),

  listRules: () => invoke<Rule[]>("list_rules"),
  saveRule: (r: Rule) => invoke<void>("save_rule", { r }),
  deleteRule: (id: number) => invoke<void>("delete_rule", { id }),

  monthTotals: (from: string, to: string) => invoke<MonthTotal[]>("month_totals", { from, to }),
  balances: (asOf: string) => invoke<Record<string, number>>("balances", { asOf }),
  ledgerLines: (filter: { from: string; to: string; accounts?: number[]; text?: string; limit?: number }) =>
    invoke<LedgerLine[]>("ledger_lines", { filter }),
  ledgerRange: () => invoke<[string | null, string | null]>("ledger_range"),
  recurring: () => invoke<Recurring[]>("recurring"),
  forecast: (input: { days: number; excluded: string[]; include_budgets: boolean }) => invoke<Forecast>("forecast", { input }),
  listBudgets: () => invoke<[number, string, number][]>("list_budgets"),
  setBudget: (accountId: number, month: string, amount: number | null) => invoke<void>("set_budget", { accountId, month, amount }),
  listPlans: () => invoke<Plan[]>("list_plans"),
  savePlan: (p: Plan) => invoke<void>("save_plan", { p }),
  deletePlan: (id: number) => invoke<void>("delete_plan", { id }),

  getPref: (key: string) => invoke<string | null>("get_pref", { key }),
  setPref: (key: string, value: string) => invoke<void>("set_pref", { key, value }),
};

/** Fahrenheit table names for posted records. */
export const TABLE_NAMES: Record<number, string> = {
  28: "Check",
  48: "Received check",
  29: "Transfer",
  50: "Journal entry",
  45: "Deposit",
  34: "Card payment",
  35: "Loan",
};
