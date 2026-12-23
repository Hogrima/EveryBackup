"""에브리백업 아이콘 생성: 소문자 e의 눈(닫힌 공간)이 백업 폴더 모양이다.

실행: python scripts/generate-icons.py  (Pillow 필요, 결과 파일은 저장소에 포함)
작은 크기는 e를 더 크게 그린 별도 도안을 사용해 트레이에서도 읽히게 한다.
"""
import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
TOP, BOTTOM = (18, 178, 148), (10, 58, 98)


def draw(small):
    middle = tuple((a + b) // 2 for a, b in zip(TOP, BOTTOM))
    gradient = Image.new("RGB", (2, 2))
    gradient.putdata([TOP, middle, middle, BOTTOM])
    gradient = gradient.resize((SIZE, SIZE), Image.BICUBIC)

    margin = 0 if small else 32
    tile = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(tile).rounded_rectangle(
        (margin, margin, SIZE - margin - 1, SIZE - margin - 1), 220, fill=255
    )
    icon = Image.new("RGBA", (SIZE, SIZE))
    icon.paste(gradient, (0, 0), tile)

    scale = 1.2 if small else 1.0

    def box(*values):
        return tuple(512 + (v - 512) * scale for v in values)

    letter = Image.new("L", (SIZE, SIZE), 0)
    d = ImageDraw.Draw(letter)
    d.ellipse(box(162, 162, 862, 862), fill=255)
    # The mouth of the e, open to the right.
    d.ellipse(box(349, 604, 451, 706), fill=0)
    d.rectangle(box(400, 604, 1000, 706), fill=0)
    # The eye of the e: a folder with a tab.
    d.rounded_rectangle(box(336, 300, 505, 420), 26 * scale, fill=0)
    d.polygon([box(480, 300), box(500, 304), box(545, 350), box(480, 350)], fill=0)
    d.rounded_rectangle(box(336, 344, 688, 500), 26 * scale, fill=0)
    icon.paste((255, 255, 255, 255), (0, 0), letter)
    return icon


def dib(image):
    """32-bit BMP icon entry; older shell code does not read small PNG entries."""
    n = image.width
    pixels = image.transpose(Image.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    mask = bytes((n + 31) // 32 * 4 * n)
    header = struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, len(pixels), 0, 0, 0, 0)
    return header + pixels + mask


def png(image):
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def main():
    resources = Path(__file__).resolve().parent.parent / "resources"
    large, small = draw(False), draw(True)
    entries = []
    for n in SIZES:
        image = (small if n <= 32 else large).resize((n, n), Image.LANCZOS)
        entries.append((n, png(image) if n == 256 else dib(image)))
    offset = 6 + 16 * len(entries)
    head = struct.pack("<HHH", 0, 1, len(entries))
    for n, data in entries:
        head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    (resources / "icon.ico").write_bytes(head + b"".join(data for _, data in entries))
    (resources / "icon.png").write_bytes(png(large.resize((256, 256), Image.LANCZOS)))
    print("Created resources/icon.png and resources/icon.ico")


main()
