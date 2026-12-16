import { api, type Account, type Profile, type Settings } from "./api";
import { buildTree, flatten, type Node } from "./accounts";

interface Toast {
  id: number;
  text: string;
  tone: "info" | "good" | "bad";
}

export const app = $state({
  accounts: [] as Account[],
  tree: [] as Node[],
  flat: [] as Node[],
  byId: {} as Record<number, Account>,
  profiles: [] as Profile[],
  classes: [] as [number, string][],
  settings: { api_url: "http://localhost:8088", company: "", last_sync: "" } as Settings,
  counts: { pending: 0, approved: 0 },
  toasts: [] as Toast[],
  busy: "" as string,
});

let toastId = 0;
export function toast(text: string, tone: Toast["tone"] = "info", ms = 4500) {
  const id = ++toastId;
  app.toasts.push({ id, text, tone });
  setTimeout(() => (app.toasts = app.toasts.filter((t) => t.id !== id)), tone === "bad" ? ms * 2 : ms);
}

/** Runs an action, showing a busy label and turning errors into toasts. */
export async function run<T>(label: string, fn: () => Promise<T>): Promise<T | undefined> {
  app.busy = label;
  try {
    return await fn();
  } catch (e) {
    toast(String(e), "bad");
  } finally {
    app.busy = "";
  }
}

/** Like run, but for actions without a result: true when it succeeded. */
export async function attempt(label: string, fn: () => Promise<unknown>): Promise<boolean> {
  app.busy = label;
  try {
    await fn();
    return true;
  } catch (e) {
    toast(String(e), "bad");
    return false;
  } finally {
    app.busy = "";
  }
}

export async function loadRefs() {
  const [accounts, profiles, classes, settings] = await Promise.all([api.listAccounts(), api.listProfiles(), api.listClasses(), api.getSettings()]);
  app.accounts = accounts;
  app.tree = buildTree(accounts);
  app.flat = flatten(app.tree);
  app.byId = Object.fromEntries(accounts.map((a) => [a.id, a]));
  app.profiles = profiles;
  app.classes = classes;
  app.settings = settings;
}

export async function loadCounts() {
  const [p, a] = await Promise.all([api.listTxns("pending"), api.listTxns("approved")]);
  app.counts = { pending: p.length, approved: a.length };
}

export function profileName(id: number): string {
  return app.profiles.find((p) => p.id === id)?.name ?? "?";
}
