"""Render an HTML page to 1x and 2x PNGs and a HiDPI TIFF (macOS, needs tiffutil).

    uv run --project tools --only-group dmg python tools/dmg/render.py \
        [--page tools/dmg/background.html] [--width 660] [--height 420] --out <dir>

Writes <name>.png, <name>@2x.png and <name>.tiff into <dir>, where <name> is the page's
file name without the extension. The page must not load anything from the network.
"""

import argparse
import subprocess
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent


def render(page_path: Path, width: int, height: int, out: Path) -> Path:
    out.mkdir(parents=True, exist_ok=True)
    name = page_path.stem
    pngs = []
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            for scale in (1, 2):
                ctx = browser.new_context(
                    viewport={"width": width, "height": height},
                    device_scale_factor=scale,
                    offline=True,
                )
                page = ctx.new_page()
                page.goto(page_path.as_uri())
                page.evaluate("document.fonts.ready.then(() => true)")
                if page.evaluate("[...document.fonts].some(f => f.status !== 'loaded')"):
                    raise SystemExit(f"{page_path}: a font did not load")
                png = out / (f"{name}.png" if scale == 1 else f"{name}@2x.png")
                page.screenshot(path=str(png), full_page=False)
                pngs.append(png)
                ctx.close()
        finally:
            browser.close()
    tiff = out / f"{name}.tiff"
    subprocess.run(
        ["tiffutil", "-cathidpicheck", str(pngs[0]), str(pngs[1]), "-out", str(tiff)],
        check=True,
    )
    return tiff


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--page", type=Path, default=HERE / "background.html")
    ap.add_argument("--width", type=int, default=660)
    ap.add_argument("--height", type=int, default=420)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    print(render(args.page.resolve(), args.width, args.height, args.out.resolve()))


if __name__ == "__main__":
    main()
