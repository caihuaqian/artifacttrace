#!/usr/bin/env python3
"""Generate Tauri app icons from source image."""

import os
from PIL import Image

SOURCE_IMAGE = "/Users/huaqiancai/BDWare/03-27-artificaltrace/artifacttrace/frontend/public/fav-hd.png"
OUTPUT_DIR = "/Users/huaqiancai/BDWare/03-27-artificaltrace/artifacttrace/crates/tauri/icons"

def main():
    # Load source image
    img = Image.open(SOURCE_IMAGE)
    print(f"Source image: {img.size}, mode: {img.mode}")

    # Ensure RGBA mode for transparency
    if img.mode != 'RGBA':
        img = img.convert('RGBA')

    # Generate PNG icons at different sizes
    sizes = [
        (32, 32, "32x32.png"),
        (128, 128, "128x128.png"),
        (256, 256, "128x128@2x.png"),
    ]

    for width, height, filename in sizes:
        resized = img.resize((width, height), Image.Resampling.LANCZOS)
        output_path = os.path.join(OUTPUT_DIR, filename)
        resized.save(output_path, "PNG")
        print(f"Created: {output_path}")

    # Generate ICO for Windows (contains multiple sizes)
    ico_sizes = [(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico_images = [img.resize(s, Image.Resampling.LANCZOS) for s in ico_sizes]
    ico_path = os.path.join(OUTPUT_DIR, "icon.ico")
    # PIL saves ICO with all embedded sizes
    ico_images[0].save(ico_path, "ICO", sizes=[(s[0], s[1]) for s in ico_sizes])
    print(f"Created: {ico_path}")

    # Generate ICNS for macOS
    # macOS icns requires specific size set: 16, 32, 64, 128, 256, 512, 1024
    # We'll create iconset folder and use iconutil
    iconset_dir = os.path.join(OUTPUT_DIR, "icon.iconset")
    os.makedirs(iconset_dir, exist_ok=True)

    icns_sizes = [
        (16, "icon_16x16.png"),
        (32, "icon_16x16@2x.png"),
        (32, "icon_32x32.png"),
        (64, "icon_32x32@2x.png"),
        (128, "icon_128x128.png"),
        (256, "icon_128x128@2x.png"),
        (256, "icon_256x256.png"),
        (512, "icon_256x256@2x.png"),
        (512, "icon_512x512.png"),
        (1024, "icon_512x512@2x.png"),
    ]

    for size, filename in icns_sizes:
        resized = img.resize((size, size), Image.Resampling.LANCZOS)
        resized.save(os.path.join(iconset_dir, filename), "PNG")

    # Use macOS iconutil to create .icns
    icns_path = os.path.join(OUTPUT_DIR, "icon.icns")
    os.system(f'iconutil -c icns -o "{icns_path}" "{iconset_dir}"')
    print(f"Created: {icns_path}")

    # Cleanup iconset folder
    import shutil
    shutil.rmtree(iconset_dir)

    print("\nAll icons generated successfully!")
    print(f"Output directory: {OUTPUT_DIR}")

    # List final files
    for f in os.listdir(OUTPUT_DIR):
        fpath = os.path.join(OUTPUT_DIR, f)
        if os.path.isfile(fpath):
            size_kb = os.path.getsize(fpath) / 1024
            print(f"  - {f}: {size_kb:.1f} KB")

if __name__ == "__main__":
    main()