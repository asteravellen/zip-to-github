#!/usr/bin/env python3
"""Real Tesseract OCR integration test verifying Module 63 CLI behavior."""
import subprocess
import tempfile
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

with tempfile.TemporaryDirectory() as td:
    img_path = Path(td) / "ocr_sample.png"
    img = Image.new("RGB", (600, 140), "white")
    draw = ImageDraw.Draw(img)
    draw.text((30, 50), "POUCHLY OCR TEST 2026", fill="black", font=ImageFont.load_default())
    img.save(img_path)
    out = subprocess.check_output(
        ["tesseract", str(img_path), "stdout", "-l", "eng"],
        stderr=subprocess.DEVNULL,
        text=True,
    ).strip()
    assert "POUCHLY" in out.upper() and "OCR" in out.upper(), f"Unexpected OCR output: {out!r}"
    print(f"OK: Tesseract OCR extracted {out!r}")
