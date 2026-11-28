#!/usr/bin/env bash
set -euo pipefail

TARGET_DIR="${1:-.}"
OUT_DIR="${TARGET_DIR%/}/flipped"
mkdir -p "$OUT_DIR"

python3 - "$TARGET_DIR" "$OUT_DIR" <<'EOF'
import os
import re
import sys
import xml.etree.ElementTree as ET

target_dir = sys.argv[1]
out_dir = sys.argv[2]

ET.register_namespace("", "http://w3.org")
ET.register_namespace("xlink", "http://w3.org")

# Case-insensitive match for .svg files
svg_files = sorted(
    os.path.join(target_dir, f)
    for f in os.listdir(target_dir)
    if f.lower().endswith(".svg") and os.path.isfile(os.path.join(target_dir, f))
)

if not svg_files:
    print(f"No .svg files found in '{target_dir}'")
    sys.exit(0)

for filepath in svg_files:
    filename = os.path.basename(filepath)
    out_path = os.path.join(out_dir, filename)

    try:
        tree = ET.parse(filepath)
        root = tree.getroot()

        # Check viewBox first, then fallback to width
        if "viewBox" in root.attrib:
            vb = [float(x) for x in re.split(r"[,\s]+", root.attrib["viewBox"].strip())]
            min_x = vb[0]
            width = vb[2]
            translate_x = 2 * min_x + width
        elif "width" in root.attrib:
            width_str = re.sub(r"[^0-9.]", "", root.attrib["width"])
            translate_x = float(width_str)
        else:
            print(f"Skipping {filename}: No viewBox or width attribute found.")
            continue

        skip_tags = {"defs", "style", "metadata", "title", "desc"}
        g = ET.Element("g", {"transform": f"translate({translate_x:g} 0) scale(-1 1)"})

        for child in list(root):
            local_name = child.tag.split("}")[-1] if "}" in child.tag else child.tag
            if local_name not in skip_tags:
                root.remove(child)
                g.append(child)

        root.append(g)
        tree.write(out_path, encoding="utf-8", xml_declaration=True)
        print(f"Mirrored: {filename} -> {out_path}")

    except Exception as e:
        print(f"Error processing {filename}: {e}")
EOF
