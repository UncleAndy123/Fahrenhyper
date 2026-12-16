"""Dev-only: screenshots each view with mock data. Usage: python3 -I tests/ui/screens.py <out_dir> [dark]"""
import sys, subprocess, time, pathlib
from playwright.sync_api import sync_playwright

root = pathlib.Path(__file__).resolve().parents[2]
out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
dark = len(sys.argv) > 2
server = subprocess.Popen(["npx", "vite", "preview", "--port", "4173", "--host", "127.0.0.1"], cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    time.sleep(2.5)
    with sync_playwright() as p:
        b = p.chromium.launch(executable_path="/usr/bin/google-chrome")
        pg = b.new_page(viewport={"width": 1400, "height": 900}, color_scheme="dark" if dark else "light")
        errors = []
        pg.on("pageerror", lambda e: errors.append(str(e)))
        pg.on("console", lambda m: m.type == "error" and errors.append(m.text))
        pg.add_init_script(path=str(root / "tests/ui/mock.js"))
        pg.goto("http://127.0.0.1:4173/")
        pg.wait_for_timeout(800)
        for name in ["Inbox", "Ready to post", "Imports", "Overview", "Explore", "Budget", "Plan", "Rules", "Settings"]:
            pg.locator("nav.side button.item", has=pg.get_by_text(name, exact=True)).first.click()
            pg.wait_for_timeout(900)
            pg.screenshot(path=str(out / f"{name.lower().replace(' ', '_')}{'_dark' if dark else ''}.png"), full_page=True)
        print("errors:", errors)
        b.close()
finally:
    server.terminate()
