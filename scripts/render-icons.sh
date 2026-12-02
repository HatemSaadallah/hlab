#!/usr/bin/env bash
# Render assets/brand/hlab.svg into the PNG sizes desktops use, the Windows .ico, and the
# raw 32x32 RGBA bytes the tray icon embeds. Needs uv (uvx runs cairosvg and Pillow without installing).
set -euo pipefail

brand="$(cd "$(dirname "$0")/../assets/brand" && pwd)"
for size in 16 22 32 48 64 128 256 512 1024; do
    uvx --quiet --from cairosvg cairosvg "$brand/hlab.svg" -o "$brand/hlab-$size.png" \
        --output-width "$size" --output-height "$size"
done
uvx --quiet --from pillow python - "$brand" <<'PY'
import sys
from pathlib import Path

from PIL import Image

brand = Path(sys.argv[1])
pixels = Image.open(brand / "hlab-32.png").convert("RGBA").tobytes()
(brand / "hlab-32.rgba").write_bytes(pixels)
# Windows icon with the sizes Explorer and the taskbar use.
largest = Image.open(brand / "hlab-256.png").convert("RGBA")
largest.save(brand / "hlab.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
PY
echo "Rendered icons into $brand"
