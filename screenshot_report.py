"""Screenshot the audit report at flagship sizes, light and dark."""
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
OUT = HERE / "screenshots"
OUT.mkdir(exist_ok=True)

SIZES = [(360, 844), (390, 844), (1440, 900)]

with sync_playwright() as p:
    browser = p.chromium.launch()
    for theme in ("light", "dark"):
        for width, height in SIZES:
            page = browser.new_page(
                viewport={"width": width, "height": height},
                color_scheme=theme,
            )
            page.goto((HERE / "demo" / "report-bad.html").as_uri())
            page.wait_for_timeout(400)
            name = f"report-bad-{width}x{height}-{theme}.png"
            page.screenshot(path=str(OUT / name), full_page=True)
            print("wrote", name)
            page.close()
    browser.close()
print("done")
