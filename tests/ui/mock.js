// Dev-only stand-in for the Rust backend so the UI can be screenshotted in a plain
// browser with made-up data. Never bundled into the app.
(() => {
  const A = (id, number, name, kind, parent) => ({ id, number, name, kind, parent, inst_number: id === 139 ? "9990001" : "" });
  const accounts = [
    A(1, "10000", "Assets", "Assets", -1), A(2, "11000", "Checking Accounts", "Assets", 1), A(131, "11010", "Main Checking", "Assets", 2), A(139, "11200", "Savings", "Assets", 2),
    A(15, "20000", "Liabilities", "Liabilities", -1), A(155, "21200", "Visa Card", "Liabilities", 15),
    A(9, "40000", "Revenue", "Revenue", -1), A(145, "40100", "Paychecks", "Revenue", 9), A(152, "40150", "Interest", "Revenue", 9),
    A(13, "50000", "Expenses", "Expenses", -1), A(200, "50100", "Vehicle", "Expenses", 13), A(143, "50125", "Fuel", "Expenses", 200), A(149, "50130", "Truck Repairs", "Expenses", 200),
    A(148, "50070", "Food", "Expenses", 13), A(147, "50129", "Clothing & Living", "Expenses", 13), A(161, "50200", "Phone & Internet", "Expenses", 13),
    A(210, "50210", "Software Subscriptions", "Expenses", 13), A(142, "50015", "Tools", "Expenses", 13), A(160, "50300", "Giving", "Expenses", 13), A(141, "50060", "Misc", "Expenses", 13),
  ];
  const profiles = [{ id: 1, name: "Main Checking", account_id: 131, card_hint: "1234", invert_sign: false, is_cash: true }, { id: 2, name: "Savings", account_id: 139, card_hint: "", invert_sign: false, is_cash: true }];
  const S = (a, amt) => [{ account_id: a, amount: Math.abs(amt), memo: "" }];
  const T = (id, date, amount, raw, payee, acct, conf, src, kind = amount < 0 ? "expense" : "income") => ({
    id, profile_id: 1, date, amount, raw_desc: raw, reference: "", bank_category: "", payee, memo: "", kind, status: "pending", class_id: null,
    guess_source: src, confidence: conf, note: "", error: "", allow_dup: false, posted_table: null, posted_id: null, posted_at: null, splits: S(acct, amount),
  });
  let pending = [
    T(1, "2026-12-14", -18.74, "POS Purchase Non-PIN AMAZON.COM*AB12CD34E AMAZON.COM SEATTLE WA *****1234 12/11 14:34", "Amazon.com Amazon.com Seattle", 147, 0.9, "Learned payee (6 approvals)"),
    T(2, "2026-12-14", -100, "Internet Transfer to 9990001", "Internet Transfer To 9990001", 139, 0.85, "Transfer: account number matched", "transfer"),
    T(3, "2026-12-11", -10, "POS Purchase Non-PIN EXAMPLE MOBILE NEW YORK NY *****1234 12/11 05:07", "Example Mobile New York", 161, 0.9, "Learned payee (8 approvals)"),
    T(4, "2026-12-10", -95.4, "POS Purchase With PIN SAMPLE GARAGE FREDERICKSBU PA *****1234 12/10 17:43", "Sample Garage Fredericksbu", 149, 0.62, "Similar payee (2 approvals)"),
    T(5, "2026-12-09", -44.32, "POS Purchase Non-PIN SAMPLE FUEL STOP ANYTOWN PA *****1234 12/09 06:40", "Sample Fuel Stop Anytown", 143, 0.9, "Learned payee (12 approvals)"),
    T(6, "2026-12-07", -46.68, "POS Purchase Non-PIN SAMPLE FUEL STOP ANYTOWN PA *****1234 12/07 06:37", "Sample Fuel Stop Anytown", 143, 0.9, "Learned payee (12 approvals)"),
    T(7, "2026-12-03", -26.49, "POS CARD TRANSFER ADOBE INC ADOBE ADOBE.COM SAN JOSE CA *****1234 11/15 20:15", "Adobe Inc Adobe Adobe.com San Jose", null, 0, "No match yet"),
    T(8, "2026-12-01", 2150, "Payroll Deposit SAMPLE EMPLOYER", "Payroll Deposit Sample Employer", 145, 0.95, "Rule #2: contains \"SAMPLE EMPLOYER\""),
  ];
  const months = []; for (let i = 11; i >= 0; i--) { const d = new Date(2026, 11 - i, 1); months.push(`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`); }
  const spend = { 143: 190, 149: 60, 148: 420, 147: 150, 161: 65, 210: 27, 142: 45, 160: 200, 141: 35 };
  const totals = [];
  months.forEach((m, i) => {
    let out = 0;
    for (const [a, base] of Object.entries(spend)) { const v = Math.round(base * (0.7 + ((i * 7 + Number(a)) % 9) / 15) * 100) / 100 + (a === "149" && i === 8 ? 640 : 0); out += v; totals.push({ account_id: Number(a), month: m, amount: v, count: 3 }); }
    totals.push({ account_id: 145, month: m, amount: -4300, count: 2 }, { account_id: 152, month: m, amount: -12.5, count: 1 });
    totals.push({ account_id: 131, month: m, amount: 4312.5 - out - 300, count: 30 }, { account_id: 139, month: m, amount: 300, count: 1 });
  });
  const lines = [];
  let n = 1;
  for (const [a, base] of Object.entries(spend)) for (const m of months.slice(-3)) lines.push({ src_table: 28, src_id: n++, date: `${m}-0${(n % 9) + 1}`, account_id: Number(a), amount: base / 2, payee: { 143: "Sample Fuel Stop", 148: "Corner Grocery", 161: "Example Mobile", 210: "Adobe", 147: "Amazon.com" }[a] ?? "Local Store", memo: "", counter: [131] });
  const recurring = [
    { key: "example mobile", payee: "Example Mobile", account_id: 161, cadence: "monthly", amount: -55, variable: false, count: 11, last_date: "2026-11-25", next_date: "2026-12-25" },
    { key: "adobe", payee: "Adobe", account_id: 210, cadence: "monthly", amount: -26.49, variable: false, count: 12, last_date: "2026-11-15", next_date: "2026-12-15" },
    { key: "payroll", payee: "Sample Employer", account_id: 145, cadence: "biweekly", amount: 2150, variable: false, count: 26, last_date: "2026-12-01", next_date: "2026-12-15" },
    { key: "sample fuel stop", payee: "Sample Fuel Stop", account_id: 143, cadence: "weekly", amount: -45.5, variable: true, count: 40, last_date: "2026-12-09", next_date: "2026-12-16" },
  ];
  const series = []; let b = 3480; for (let i = 0; i <= 90; i++) { const d = new Date(2026, 11, 15 + i); if (i % 14 === 0) b += 2150; if (i % 7 === 1) b -= 45.5; if (d.getDate() === 25) b -= 55; if (d.getDate() === 15) b -= 26.49; if (i === 40) b -= 1800; series.push([d.toISOString().slice(0, 10), Math.round(b * 100) / 100]); }
  const handlers = {
    get_settings: () => ({ api_url: "http://localhost:8088", company: "Claude API Dev", last_sync: "2026-12-15 19:30:02" }),
    list_accounts: () => accounts, list_profiles: () => profiles, list_classes: () => [],
    list_txns: ({ status }) => (status === "pending" ? pending : status === "approved" ? [{ ...pending[7], id: 20, status: "approved" }] : status === "posted" ? [{ ...pending[4], id: 30, status: "posted", posted_table: 28, posted_id: 1042, posted_at: "2026-12-12 10:04:11" }] : []),
    ledger_range: () => [months[0] + "-01", "2026-12-14"],
    month_totals: () => totals, balances: () => ({ 131: 2180.4, 139: 1300 }), ledger_lines: () => lines,
    recurring: () => recurring, list_plans: () => [{ id: 1, name: "Truck registration", account_id: 149, amount: -180, start: "2027-01-20", every: "yearly", until: null, enabled: true }],
    forecast: () => ({ start_balance: 3480.4, cash_accounts: [131, 139], series, events: recurring.map((r) => ({ date: r.next_date, name: r.payee, amount: r.amount, source: "recurring" })), low_point: ["2026-12-16", 3388.9], budget_daily: 0 }),
    list_budgets: () => [[143, "*", 200], [148, "*", 450], [161, "*", 60], [210, "*", 30], [160, "*", 200], [147, "*", 120]],
    get_pref: () => null, set_pref: () => null,
    coverage: () => [{ profile_id: 1, profile: "Main Checking", ranges: [["2026-06-01", "2026-09-30"], ["2026-10-15", "2026-12-14"]], last_date: "2026-12-14", last_import: "2026-12-15 19:05:00", latest_balance: ["2026-12-14", 686.26], gaps: [], suggest_from: "2026-12-14" }],
    list_imports: () => [{ id: 3, profile: "Main Checking", file_name: "download.csv", imported_at: "2026-12-15 19:05:00", date_from: "2026-11-15", date_to: "2026-12-14", rows_total: 20, rows_new: 8, rows_dup: 12, pending: 8 }],
    list_rules: () => [
      { id: 2, matcher: "contains", pattern: "SAMPLE EMPLOYER", account_id: 145, kind: null, payee_name: "Sample Employer", class_id: null, priority: 0, learned: false, hits: 0 },
      { id: 5, matcher: "payee", pattern: "SAMPLE FUEL STOP ANYTOWN", account_id: 143, kind: null, payee_name: "Sample Fuel Stop", class_id: null, priority: 0, learned: true, hits: 12 },
    ],
  };
  window.__TAURI_INTERNALS__ = {
    invoke: async (cmd, args) => (handlers[cmd] ? handlers[cmd](args ?? {}) : null),
    transformCallback: (cb) => cb,
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
  };
})();
