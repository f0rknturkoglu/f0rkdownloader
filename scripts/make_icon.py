"""ForkDownloader uygulama ikonunu üretir.

Çatal (fork) dişleri aşağıda bir indirme okuna birleşir. Çıktılar:
  assets/icon.ico      (16–256 px, exe kaynağı ve MSI kısayolu)
  assets/icon.png      (256 px, bildirim ikonu)
  assets/icon-32.png   (32 px, sistem tepsisi)

Kullanım: python scripts/make_icon.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets"
S = 4  # süper örnekleme katsayısı
N = 1024 * S


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def background() -> Image.Image:
    top_left = (255, 112, 67)  # mercan
    bottom_right = (214, 36, 94)  # kızıl pembe
    grad = Image.new("RGB", (N, N))
    px = grad.load()
    step = 8
    for y in range(0, N, step):
        for x in range(0, N, step):
            c = lerp(top_left, bottom_right, (x + y) / (2 * N))
            for dy in range(step):
                for dx in range(step):
                    px[x + dx, y + dy] = c
    mask = Image.new("L", (N, N), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [0, 0, N - 1, N - 1], radius=int(N * 0.23), fill=255
    )
    img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)
    return img


def glyph(img: Image.Image) -> None:
    d = ImageDraw.Draw(img)
    white = (255, 255, 255, 255)
    k = lambda v: int(v * S)  # noqa: E731

    w = 78  # diş kalınlığı
    cx = 512
    gap = 150  # dişler arası
    top = 190
    neck = 430  # dış dişlerin kıvrılmaya başladığı yükseklik

    # Dış dişler
    for x in (cx - gap, cx + gap):
        d.rounded_rectangle(
            [k(x - w / 2), k(top), k(x + w / 2), k(neck)], radius=k(w / 2), fill=white
        )
        # Alt ucu düz kes ki kavise çentiksiz bağlansın
        d.rectangle([k(x - w / 2), k(neck - w), k(x + w / 2), k(neck + 2)], fill=white)
    # Orta diş + sap (oka kadar kesintisiz)
    d.rounded_rectangle(
        [k(cx - w / 2), k(top), k(cx + w / 2), k(720)], radius=k(w / 2), fill=white
    )
    # Dış dişleri sapa bağlayan U kavis
    r = gap
    d.arc(
        [k(cx - r - w / 2), k(neck - r - w / 2), k(cx + r + w / 2), k(neck + r + w / 2)],
        start=0,
        end=180,
        fill=white,
        width=k(w),
    )
    # İndirme oku ucu
    d.polygon(
        [(k(cx - 165), k(660)), (k(cx + 165), k(660)), (k(cx), k(845))], fill=white
    )
    # Taban çizgisi (tepsi)
    d.rounded_rectangle(
        [k(cx - 230), k(872), k(cx + 230), k(872 + 62)], radius=k(31), fill=white
    )


def main() -> None:
    OUT.mkdir(exist_ok=True)
    img = background()
    glyph(img)
    big = img.resize((1024, 1024), Image.LANCZOS)
    big.resize((256, 256), Image.LANCZOS).save(OUT / "icon.png")
    big.resize((32, 32), Image.LANCZOS).save(OUT / "icon-32.png")
    big.save(
        OUT / "icon.ico",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    big.resize((512, 512), Image.LANCZOS).save(OUT / "icon-512.png")
    print("icons written:", OUT)


if __name__ == "__main__":
    main()
