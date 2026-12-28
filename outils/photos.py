"""Prépare les photos des produits pour l'accueil de CinnaSync, dans web/photos/.

Chaque photo officielle est séparée en deux images de même taille :
- <nom>.webp        le produit, lumières éteintes ;
- <nom>-lumiere.webp  sa lumière seule, dans la transparence, que la page recolore en direct.

Les photos appartiennent à Corsair : usage personnel, jamais dans le dépôt ni dans une
version donnée à quelqu'un. Lancement, avec Pillow et numpy : python outils/photos.py
"""

import io
import sys
import urllib.request
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

BASE = "https://assets.corsair.com/image/upload/c_limit,h_2400,w_2400,f_png/products/"
SORTIE = Path(__file__).resolve().parent.parent / "web" / "photos"
CACHE = SORTIE / "originales"

K70 = "Gaming-Keyboards/k70-core/Gallery/"

# Les coordonnées sont en pixels d'une photo recadrée à `repere` pixels de large.
# forme : (genre, points, plafond). Le plafond est la clarté maximale de la matière éteinte ;
# ce qui dépasse est de la lumière. Les formes suivantes recouvrent les précédentes.
PHOTOS = {
    "k100": dict(
        url="Gaming-Keyboards/CH-912A014-FR/Gallery/K100_RGB_01.png", repere=1500, largeur=1500,
        formes=[
            ("rect", (0, 164, 1500, 592), 0.27),
            ("rect", (20, 190, 93, 575), 0.74),  # touches G, en métal clair
            ("rect", (84, 104, 300, 150), 0.50),
            ("rect", (90, 110, 294, 144), 0.35),
            ("ellipse", (138, 70, 243, 176), 0.90),
            ("ellipse", (144, 76, 237, 172), 0.30),
            ("ellipse", (154, 86, 227, 162), 0.40),
            ("rect", (545, 98, 955, 155), 0.10),
            ("rect", (1234, 104, 1294, 149), 0.30),
        ],
    ),
    # Corsair montre la même photo QWERTY pour toutes les langues de cette édition. Les touches
    # françaises viennent donc de la photo du noir : même cadrage, 8 pixels plus haut.
    "k100-or": dict(
        url="Gaming-Keyboards/CH-912A21A-FR/Gallery/K100_Midnight_FR_01.png", repere=1500, largeur=1500, rogne=82,
        metal=(0.78, 0.67, 0.54), zone=(0, 85, 1500, 584),
        formes=[("rect", (0, 175, 1500, 584), 0.27)],
        greffe=("k100", 8, [
            (108, 192, 174, 262), (212, 192, 456, 262), (495, 192, 737, 262), (777, 192, 1020, 262),
            (108, 260, 1020, 569),
            (1036, 192, 1220, 262), (1036, 260, 1220, 390), (1100, 444, 1160, 508), (1036, 505, 1220, 569),
            (1235, 260, 1478, 569),
        ]),
    ),
    "souris": dict(
        url="Gaming-Mice/NIGHTSWORD-v2-WIRELESS/Gallery/NIGHTSWORLD_v2_WIRELESS_SD_Artboard01_AA.png", repere=629, largeur=560,
        formes=[
            ("poly", (322, 975, 352, 912, 425, 880, 470, 905, 470, 945, 440, 968), 0.28),
            ("poly", (346, 150, 362, 150, 384, 215, 382, 270, 370, 262, 352, 205), 0.25),
        ],
    ),
    "casque": dict(
        url="Gaming-Headsets/VIRTUOSO%20MAX/gallery/carbon/VIRTUOSO_MAX_WIRELESS_CRBN_01.png", repere=1500, largeur=900,
        colore=0.16, formes=[("rect", (1070, 700, 1480, 1230), 0.25)],
    ),
    "casque-argent": dict(
        url="Gaming-Headsets/VIRTUOSO%20MAX/gallery/silver/VIRTUOSO_MAX_WIRELESS_SLVR_01.png", repere=1500, largeur=900,
        colore=0.16, formes=[("rect", (1070, 700, 1480, 1230), 0.25)],
    ),
    "titan": dict(
        url="Liquid-Cooling/titan-rx-rgb/Gallery/CW-9061018-WW/CW-9061018-WW_01.png", repere=1500, largeur=1300, reflets=True,
        formes=[
            ("ellipse", (110, 14, 543, 472), 0.20),
            ("ellipse", (555, 28, 938, 466), 0.20),
            ("ellipse", (950, 46, 1294, 450), 0.20),
            ("ellipse", (259, 166, 407, 321), 0.60),
            ("ellipse", (686, 174, 818, 321), 0.60),
            ("ellipse", (1067, 180, 1186, 320), 0.60),
            ("arrondi", (386, 257, 741, 612), 0.40),
            ("ellipse", (409, 279, 719, 589), 0.14),
        ],
    ),
    # Les K70 CORE ont tous les mêmes touches au même endroit (`touches_k70`). Sur le noir et le
    # gris les lettres s'éclairent ; sur les éditions spéciales, seulement les bords des touches.
    "k70core": dict(url=K70 + "CH-910971E/CH-910971E_01.webp", repere=1500, largeur=1500, rogne=139, k70=True),
    "k70core-gris": dict(url=K70 + "CH-9109B1E/NA/K70_CORE_CRBN_GRY_01.webp", repere=1500, largeur=1500, rogne=139, k70=True),
    "k70core-blanc": dict(url=K70 + "k70-core-se-white/K70_CORE_WHITE_SE_V2_01.webp", repere=1500, largeur=1500, rogne=162, k70=True, teintes=[], colorees=[(57, 62), (920, 260)]),
    "k70core-sakura": dict(url=K70 + "CH-9109C1E/K70_CORE_CHERRY_BLOSSOM_01.webp", repere=1500, largeur=1500, rogne=162, k70=True, teintes=[(318, 385)]),
    "k70core-nuit": dict(url=K70 + "CH-9109E1E-NA/K70_CORE_SE_DKCHERRY_01.webp", repere=1500, largeur=1500, rogne=162, k70=True, teintes=[(212, 252), (318, 385)], colorees=[(57, 62), (1104, 326), (1040, 392), (1104, 392), (1170, 392)]),
    "dominator": dict(
        url="Memory/CMT32GX4M2Z3600C18/Gallery/DOMINATOR_PLAT_RGB_08.png", repere=1500, largeur=900,
        formes=[("rect", (118, 60, 1384, 122), 0.16)],
    ),
    "vengeance": dict(
        url="Memory/CMW32GX4M2D3600C18/Gallery/Vengeance_RGB_Pro_03.png", repere=1500, largeur=900,
        colore=0.10, formes=[
            ("rect", (0, 0, 1500, 392), 0.24),
            ("rect", (695, 328, 892, 384), 1.0),  # logos imprimés, pas éclairés
            ("poly", (604, 240, 640, 206, 792, 196, 796, 232, 616, 274), 1.0),
        ],
    ),
}


def charger(nom, url):
    f = CACHE / f"{nom}.png"
    if not f.is_file():
        CACHE.mkdir(parents=True, exist_ok=True)
        demande = urllib.request.Request(BASE + url, headers={"User-Agent": "Mozilla/5.0"})
        f.write_bytes(urllib.request.urlopen(demande, timeout=60).read())
    im = Image.open(io.BytesIO(f.read_bytes())).convert("RGBA")
    return im.crop(im.getchannel("A").getbbox())


def metal(rvb, zone, teinte):
    """Un châssis coloré : ce qui dépasse de sa teinte est de la lumière. Rend aussi le masque
    du châssis, car les touches sombres suivent la règle habituelle."""
    sombre = Image.fromarray(((rvb.max(2) < 0.40) * 255).astype(np.uint8))
    # Les lettres claires font partie des touches, les petites ombres du châssis non.
    sombre = sombre.filter(ImageFilter.MaxFilter(13)).filter(ImageFilter.MinFilter(13))
    sombre = sombre.filter(ImageFilter.MinFilter(9)).filter(ImageFilter.MaxFilter(9)).filter(ImageFilter.GaussianBlur(1))
    chassis = zone * (1 - np.asarray(sombre, np.float32) / 255)
    teinte = np.array(teinte, np.float32)
    ombre = np.minimum((rvb / teinte).min(2), 1.0)
    lumiere = np.clip((rvb - teinte * ombre[..., None]).max(2) * 2.4 - 0.26, 0, 1)
    return chassis, teinte * np.maximum(ombre, 0.45 * (lumiere > 0))[..., None], lumiere


def greffer(base, lumiere, nom, decalage, zones):
    """Reprend des touches d'une autre photo du même clavier, aux bords légèrement fondus."""
    h, l = lumiere.shape
    q = PHOTOS[nom]
    autre, eclat = separer(charger(nom, q["url"]), {**q, "largeur": l})
    e = l / 1500
    masque = Image.new("L", (l, h))
    for z in zones:
        ImageDraw.Draw(masque).rounded_rectangle([z[0] * e, (z[1] + decalage) * e, z[2] * e, (z[3] + decalage) * e], radius=6 * e, fill=255)
    m = np.asarray(masque.filter(ImageFilter.GaussianBlur(1.2 * e)), np.float32) / 255
    pose = lambda im: np.asarray(im.transform((l, h), Image.AFFINE, (1, 0, 0, 0, 1, -decalage * e)), np.float32) / 255
    autre, eclat = pose(autre)[..., :3], pose(eclat)[..., 3]
    return base * (1 - m[..., None]) + autre * m[..., None], lumiere * (1 - m) + eclat * m


def touches_k70():
    """Le contour de chaque touche, sur 1500 de large : gauche, haut, droite, bas."""
    v = []

    def suite(x, y, tailles, h=1):
        for l in tailles:
            v.append((x + 2, y + 2, x + l * 64.6 - 2, y + 64.6 * h - 2))
            x += l * 64.6

    haut, r = 30, [102 + 64.6 * i for i in range(5)]
    for x, n in ((25.3, 1), (154.5, 4), (445.2, 4), (736, 4), (1008, 3)):
        suite(x, haut, [1] * n)
    for y, tailles in zip(r, ([1] * 13 + [2], [1.5] + [1] * 12 + [1.5], [1.75] + [1] * 11 + [2.25], [2.25] + [1] * 10 + [2.75], [1.25] * 3 + [6.25] + [1.25] * 4)):
        suite(25.3, y, tailles)
    for x, y, n in ((1008, r[0], 3), (1008, r[1], 3), (1072.6, r[3], 1), (1008, r[4], 3), (1214, r[0], 4), (1214, r[1], 3), (1214, r[2], 3), (1214, r[3], 3)):
        suite(x, y, [1] * n)
    suite(1214, r[4], [2, 1])
    suite(1407.8, r[1], [1], 2)
    suite(1407.8, r[3], [1], 2)
    return v


def separer_k70(im, p, e):
    """La lumière sort entre les touches, plus forte au ras de chacune ; les lettres en plus,
    si le modèle les éclaire."""
    def masque(rects, flou, rayon=0):
        m = Image.new("L", im.size)
        for z in rects:
            ImageDraw.Draw(m).rounded_rectangle([c * e for c in z], radius=rayon * e, fill=255)
        return np.asarray(m.filter(ImageFilter.GaussianBlur(flou * e)), np.float32) / 255

    a = np.asarray(im, np.float32) / 255
    rvb, alpha = a[..., :3], a[..., 3]
    touches = touches_k70()
    plaque = masque([(28, 30, 1210, 426), (1210, 104, 1472, 426)], 1.5)
    contour, dessus = masque(touches, 1.2, 8), masque([(x + 9, y + 5, X - 9, Y - 13) for x, y, X, Y in touches], 3, 8)
    pres = np.clip(masque(touches, 9, 8) * 1.7, 0, 1)
    lueur = plaque * pres * ((1 - contour) * 0.9 + contour * (1 - dessus) * 0.38)
    haut, bas = rvb.max(2), rvb.min(2)
    gris = np.repeat(bas[..., None], 3, 2)
    if "teintes" not in p:
        # Une lettre est plus claire que le dessus de sa touche, qu'elle soit noire ou grise.
        # Un minimum puis un maximum effacent les traits fins et gardent la touche.
        n = 2 * round(3.5 * e) + 1
        fond = Image.fromarray((bas * 255).astype(np.uint8)).filter(ImageFilter.MinFilter(n)).filter(ImageFilter.MaxFilter(n))
        fond = np.asarray(fond.filter(ImageFilter.GaussianBlur(e)), np.float32) / 255
        lettres = np.clip((haut - fond - 0.10) / (0.72 - fond), 0, 1) * dessus
        nu = np.minimum(bas, fond + 0.05) * (1 - lettres) + (fond * 0.6 + 0.04) * lettres
        base = np.where(dessus[..., None] > 0.5, nu[..., None], gris) * plaque[..., None] + rvb * (1 - plaque[..., None])
        lumiere = np.maximum(lettres, lueur * 0.8)
    else:
        # Les fleurs et les touches de couleur restent ; la lumière de la photo s'en va.
        ecart = haut - bas + 1e-6
        r, v, b = rvb[..., 0], rvb[..., 1], rvb[..., 2]
        teinte = np.where(haut == r, ((v - b) / ecart) % 6, np.where(haut == v, (b - r) / ecart + 2, (r - v) / ecart + 4)) * 60
        garde = sum((((teinte >= de) & (teinte <= a_)) | (teinte + 360 <= a_) for de, a_ in p["teintes"]), np.zeros(im.size[::-1], bool))
        garde = np.asarray(Image.fromarray((garde * 255).astype(np.uint8)).filter(ImageFilter.MedianFilter(5)).filter(ImageFilter.GaussianBlur(1)), np.float32) / 255
        # Les touches entièrement colorées, montrées par un point dedans.
        colorees = [t for t in touches if any(t[0] < x < t[2] and t[1] < y < t[3] for x, y in p.get("colorees", []))]
        garde = np.maximum(garde * contour, masque(colorees, 1, 8))
        neutre = np.repeat(((haut + bas) / 2)[..., None], 3, 2)
        base = (rvb * garde[..., None] + neutre * (1 - garde[..., None])) * plaque[..., None] + rvb * (1 - plaque[..., None])
        lumiere = lueur
    base = np.dstack([base, alpha])
    lum = np.dstack([np.ones_like(rvb), lumiere * alpha])
    vers = lambda t: Image.fromarray((np.clip(t, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")
    taille = (p["largeur"], round(im.height * p["largeur"] / im.width))
    return vers(base).resize(taille, Image.LANCZOS), vers(lum).resize(taille, Image.LANCZOS)


def separer(im, p):
    e = im.width / p["repere"]
    if "rogne" in p:
        im = im.crop((0, round(p["rogne"] * e), im.width, im.height))
    if "k70" in p:
        return separer_k70(im, p, e)
    plafond = np.ones((im.height, im.width), np.float32)
    for genre, points, valeur in p["formes"]:
        m = Image.new("L", im.size)
        d = ImageDraw.Draw(m)
        xy = [v * e for v in points]
        if genre == "rect":
            d.rectangle(xy, fill=255)
        elif genre == "arrondi":
            d.rounded_rectangle(xy, radius=90 * e, fill=255)
        elif genre == "ellipse":
            d.ellipse(xy, fill=255)
        else:
            d.polygon(xy, fill=255)
        m = np.asarray(m.filter(ImageFilter.GaussianBlur(1.2 * e)), np.float32) / 255
        plafond = plafond * (1 - m) + valeur * m
    a = np.asarray(im, np.float32) / 255
    rvb, alpha = a[..., :3], a[..., 3]
    haut, bas = rvb.max(2), rvb.min(2)
    if "colore" in p:
        # Seules les parties colorées sont éclairées : le métal gris à côté ne bouge pas.
        c = Image.fromarray(((haut - bas > p["colore"]) * 255).astype(np.uint8))
        c = c.filter(ImageFilter.MedianFilter(5)).filter(ImageFilter.MaxFilter(7)).filter(ImageFilter.GaussianBlur(2))
        c = np.asarray(c, np.float32) / 255
        plafond = 1 - (1 - plafond) * c
    touche = np.clip((1 - plafond) * 8, 0, 1)
    matiere = np.minimum(bas, plafond)
    lumiere = np.clip((haut - matiere) / (1 - matiere + 1e-6), 0, 1) * touche
    # Le gris neutre d'une matière sombre n'est pas de la lumière.
    lumiere = np.clip((lumiere - 0.03) / 0.97, 0, 1)
    # Éteint, un marquage lumineux est gris sombre, pas noir.
    eteint = matiere * (1 - lumiere) + np.maximum(matiere, 0.15) * lumiere
    gris = np.repeat(eteint[..., None], 3, 2)
    reste = np.repeat(bas[..., None], 3, 2) if p.get("reflets") else rvb
    base = gris * touche[..., None] + reste * (1 - touche[..., None])
    if "metal" in p:
        zone = Image.new("L", im.size)
        ImageDraw.Draw(zone).rectangle([v * e for v in p["zone"]], fill=255)
        chassis, nu, eclat = metal(rvb, np.asarray(zone, np.float32) / 255, p["metal"])
        base = nu * chassis[..., None] + base * (1 - chassis[..., None])
        lumiere = eclat * chassis + lumiere * (1 - chassis)
    if "greffe" in p:
        base, lumiere = greffer(base, lumiere, *p["greffe"])
    base = np.dstack([base, alpha])
    lum = np.dstack([np.ones_like(rvb), lumiere * alpha])
    vers = lambda t: Image.fromarray((np.clip(t, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")
    taille = (p["largeur"], round(im.height * p["largeur"] / im.width))
    return vers(base).resize(taille, Image.LANCZOS), vers(lum).resize(taille, Image.LANCZOS)


def main():
    for nom, p in PHOTOS.items():
        if sys.argv[1:] and nom not in sys.argv[1:]:
            continue
        base, lum = separer(charger(nom, p["url"]), p)
        base.save(SORTIE / f"{nom}.webp", quality=86, method=6)
        lum.save(SORTIE / f"{nom}-lumiere.webp", quality=80, alpha_quality=90, method=6)
        poids = [(SORTIE / f"{nom}{s}.webp").stat().st_size // 1024 for s in ("", "-lumiere")]
        print(f"{nom} : {base.width}x{base.height}, {poids[0]} + {poids[1]} Ko")


if __name__ == "__main__":
    main()
