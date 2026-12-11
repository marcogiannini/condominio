#!/usr/bin/env python3
"""Genera l'icona di Amministrabile: packaging/condominio.png (256 px) e packaging/condominio.ico (16-256 px)."""
from PIL import Image, ImageDraw
import os

S = 1024  # disegno ad alta risoluzione, poi ridotto
BLU_ALTO, BLU_BASSO = (0x2F, 0x78, 0xC4), (0x0F, 0x2F, 0x57)
ARANCIO = (0xF5, 0x9A, 0x23)
BIANCO = (0xFF, 0xFF, 0xFF)
FINESTRA = (0x1B, 0x4B, 0x86)


def sfondo():
    g = Image.new("RGB", (S, S))
    d = ImageDraw.Draw(g)
    for y in range(S):
        t = y / (S - 1)
        d.line([(0, y), (S, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(BLU_ALTO, BLU_BASSO)))
    m = Image.new("L", (S, S), 0)
    ImageDraw.Draw(m).rounded_rectangle([0, 0, S - 1, S - 1], radius=int(S * 0.22), fill=255)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(g, (0, 0), m)
    return out


def edificio(d, x, y, w, h, colonne, righe, colore=BIANCO):
    d.rounded_rectangle([x, y, x + w, y + h], radius=int(S * 0.012), fill=colore)
    mx, my = w * 0.16, h * 0.07
    cw = (w - 2 * mx - (colonne - 1) * w * 0.08) / colonne
    ch = min(cw * 1.1, (h * 0.78 - (righe - 1) * h * 0.05) / righe)
    for r in range(righe):
        for c in range(colonne):
            fx = x + mx + c * (cw + w * 0.08)
            fy = y + my + r * (ch + h * 0.05)
            d.rounded_rectangle([fx, fy, fx + cw, fy + ch], radius=int(S * 0.006), fill=FINESTRA)


def icona():
    img = sfondo()
    d = ImageDraw.Draw(img)
    base = int(S * 0.78)
    # edifici: sinistro basso, centrale alto, destro medio
    edificio(d, S * 0.15, base - S * 0.30, S * 0.19, S * 0.30, 2, 3, (0xDC, 0xE9, 0xF7))
    edificio(d, S * 0.66, base - S * 0.38, S * 0.19, S * 0.38, 2, 4, (0xDC, 0xE9, 0xF7))
    edificio(d, S * 0.33, base - S * 0.56, S * 0.33, S * 0.56, 3, 5)
    # tetto/antenna arancione e porta
    d.polygon([(S * 0.33, base - S * 0.56), (S * 0.66, base - S * 0.56), (S * 0.495, base - S * 0.66)], fill=ARANCIO)
    pw = S * 0.08
    d.rounded_rectangle([S * 0.495 - pw / 2, base - S * 0.10, S * 0.495 + pw / 2, base], radius=int(S * 0.01), fill=ARANCIO)
    # linea del suolo
    d.rounded_rectangle([S * 0.11, base, S * 0.89, base + S * 0.028], radius=int(S * 0.014), fill=ARANCIO)
    return img


if __name__ == "__main__":
    qui = os.path.dirname(os.path.abspath(__file__))
    big = icona()
    big.resize((256, 256), Image.LANCZOS).save(os.path.join(qui, "condominio.png"))
    big.save(os.path.join(qui, "condominio.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    big.resize((1024, 1024), Image.LANCZOS).save(os.path.join(qui, "condominio.icns"))
    print("icone create")
