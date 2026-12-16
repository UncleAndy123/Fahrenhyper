# Fahrenhyper

An offline companion for **Fahrenheit** accounting. It imports your bank's CSV downloads, guesses the Fahrenheit account for every line, lets you review and approve them quickly, and posts them into Fahrenheit in one batch. It also adds drilldown reports, budgets and a cash-flow forecast.

## Security

- **No internet.** The only connection the app can make is to Fahrenheit's API on your own computer (`http://localhost`, `127.0.0.1` or `::1`). Any other address is refused in code, the HTTP client is built without HTTPS support, and the window's content security policy blocks every outside request. There is no auto-updater, and no fonts or scripts are loaded from the web.
- **Right books only.** Before every sync, post or account change, Fahrenhyper checks that the books open in Fahrenheit have the company name you entered in Settings. If they don't, it stops without reading or writing anything.
- **No direct file edits.** Fahrenhyper never opens Fahrenheit's database. Everything goes through Fahrenheit's own API, so its autofill and posting rules run as usual.
- Your imports, rules and report cache are kept in a local SQLite file in your user app-data folder.

## Workflow

1. In Fahrenheit, open your books and choose **Server › Start API Server**.
2. In **Settings**, enter the company name exactly as it appears in Fahrenheit and press **Save and test**.
3. Download a CSV from your bank and click **Import CSV…** in the Inbox. The first time, you link the file to a Fahrenheit bank account; after that, the card number picks the account for you. Lines you've already imported are skipped, so date ranges can overlap.
4. Review the **Inbox**. Every line has a guessed account, type and confidence. Edit anything inline, or press **E** for splits, memo, class and date.
   - **Enter** approves the highlighted line, **Space** selects, **X** ignores, and ↑/↓ move between lines.
   - **Approve those N** approves every line guessed at or above the confidence you choose.
   - Each approval teaches the app, and the rest of the Inbox is re-guessed immediately.
5. **Ready to post** collects approved lines. **Post to Fahrenheit** creates each record (checks, received checks, transfers or journal entries) and reads it back to confirm the amount. It flags anything that looks like it's already in your books.
6. **Imports** shows which dates each account covers, any gaps, and a balance check: it compares the bank's daily balances with your imported lines to spot missing transactions.

## Reports

Press **Sync from Fahrenheit** in the sidebar to pull your books into the report cache. Use **Full resync** after editing older entries in Fahrenheit.

- **Overview**: income, spending, net savings and cash on hand compared with the previous period, monthly bars, top categories and top payees.
- **Explore**: drill down through your chart of accounts with a treemap and a months-by-account table. Click any cell to see its transactions, or group them by payee.
- **Budget**: set a standing monthly budget per account, override it for single months, and track spending against how far into the month you are. Parent accounts add up their sub-accounts.
- **Plan**: a cash forecast built from recurring bills and income it finds in your books, plus planned one-off or repeating items you add, and optionally your budgets.

## How guessing works

In priority order:

1. Your own rules, matching text that *contains* a phrase or fits a *regex*.
2. Transfers matched by the account number in the description (set **Institutional Account Number** on the account in Fahrenheit).
3. Payees learned from your approvals, with fuzzy matching for names the bank truncates differently each time.
4. The bank's own category, once you've mapped it.

Lines you edit by hand are never re-guessed.

## Building

Requires Node 22 and Rust stable. On Linux you also need the WebKitGTK development packages (see `.github/workflows/ci.yml`).

```bash
npm ci
npm run tauri dev          # run locally
npm run tauri build        # installers in src-tauri/target/release/bundle
cargo test --manifest-path src-tauri/Cargo.toml
```

Push a tag such as `v0.1.0` and GitHub Actions builds the Windows installers (`.exe`, `.msi`) and the Ubuntu `.deb` into a draft release.

`tests/ui/` holds a dev-only mock backend and a screenshot script for checking the UI with made-up data. It is never bundled into the app.
