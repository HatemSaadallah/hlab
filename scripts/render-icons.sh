#!/usr/bin/env bash
# Render assets/brand/rlab.svg into the PNG sizes desktops use, the Windows .ico, and the
# raw 32x32 RGBA bytes the tray icon embeds. Needs uv (uvx runs cairosvg and Pillow without installing).
set -euo pipefail

brand="$(cd "$(dirname "$0")/../assets/brand" && pwd)"
for size in 16 22 32 48 64 128 256 512 1024; do
    uvx --quiet --from cairosvg cairosvg "$brand/rlab.svg" -o "$brand/rlab-$size.png" \
        --output-width "$size" --output-height "$size"
done
uvx --quiet --from pillow python - "$brand" <<'PY'
import sys
from pathlib import Path

from PIL import Image

brand = Path(sys.argv[1])
pixels = Image.open(brand / "rlab-32.png").convert("RGBA").tobytes()
(brand / "rlab-32.rgba").write_bytes(pixels)
# Windows icon with the sizes Explorer and the taskbar use.
largest = Image.open(brand / "rlab-256.png").convert("RGBA")
largest.save(brand / "rlab.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
PY
echo "Rendered icons into $brand"
