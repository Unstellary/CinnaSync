// Le PC en 3D : les boîtiers de Corsair modelés d'après leurs dimensions et leurs photos,
// avec les ventilos posés dedans. Un dessin : rien ne part vers le matériel.
// Unité : le millimètre. x vers l'avant du PC, y vers le haut, z vers la vitre.
import {
  WebGLRenderer, Scene, PerspectiveCamera, Group, Mesh, MeshStandardMaterial, MeshBasicMaterial, BoxGeometry, CylinderGeometry, TorusGeometry,
  PlaneGeometry, ExtrudeGeometry, Shape, Path, BufferGeometry, Float32BufferAttribute, TubeGeometry, CatmullRomCurve3, Vector2, Vector3, Color, CanvasTexture,
  PMREMGenerator, Raycaster, DirectionalLight, PointLight, LineSegments, EdgesGeometry, LineBasicMaterial, Sprite, SpriteMaterial, AdditiveBlending,
  DoubleSide, NeutralToneMapping, RepeatWrapping, SRGBColorSpace, OrbitControls, RoomEnvironment, RoundedBoxGeometry, mergeGeometries,
} from "./three.js";

const CARTES = { atx: [244, 305], matx: [244, 244], itx: [170, 170] };
// face : `maille`, `verre`, `lattes`, `chevrons`, `angle` (vitre qui tourne) ou `blinde`.
// mur : où est la carte mère, en part de la largeur ; au-delà de 0,3 il y a une deuxième chambre.
const MAILLE = { face: "maille", trame: "tri" }, FRAME = { trame: "y", cadre: true, prises: "bas", bandeau: true };
const STYLES = {
  "frame-4000d": { face: "maille", ...FRAME }, "frame-4000d-lcd": { face: "maille", ...FRAME, ecran: true }, "frame-4000x": { face: "chevrons", ...FRAME }, "frame-4000d-wood": { face: "lattes", ...FRAME },
  "frame-5000d": { face: "maille", ...FRAME }, "frame-5000d-wood": { face: "lattes", ...FRAME }, "frame-4500x": { face: "angle", rayon: 38, prises: "bas" }, warthog: { face: "blinde", trame: "tri", prises: "bas" },
  "air-5400": { face: "angle", rayon: 62, mur: 0.37, avant: "chambre", trame: "fin" }, "2000d": { face: "maille", trame: "fin", cote: "maille", prises: "bas" },
  "2500x": { face: "angle", mur: 0.33 }, "2500d": { face: "maille", trame: "fin", mur: 0.33 }, "2800x": { face: "angle" }, "3500x": { face: "angle", surCaisson: true }, "3000d": MAILLE,
  "4000d": MAILLE, "4000x": { face: "verre" }, "5000d": MAILLE, "5000x": { face: "verre" }, "6500x": { face: "angle", mur: 0.33 }, "6500d": { face: "maille", trame: "fin", mur: 0.33 },
  "7000d": MAILLE, "7000x": { face: "verre" }, "9000d": { face: "maille", trame: "fin", fente: true }, "465x": { face: "verre" }, "680x": { face: "verre", mur: 0.36 },
};
const TEINTES = { noir: [0x232328, 0x141418, 0.45], blanc: [0xc3c5ca, 0xa2a4ab, 0.08], olive: [0x4b4e36, 0x2c2e20, 0.35] };
export const placesDe = (b, face, taille) => { const p = b.places.find((x) => x.face === face); return p ? (taille === 140 ? p.p140 : p.p120) : 0; };

// ---------------------------------------------------------------- matières
function toile(l, h, f) { const c = document.createElement("canvas"); c.width = l; c.height = h; f(c.getContext("2d"), l, h); return c; }
/** Une grille percée, en transparence : `pas` mm par motif. */
function trame(genre) {
  const t = new CanvasTexture(toile(128, 128, (x) => {
    x.fillStyle = "#fff"; x.fillRect(0, 0, 128, 128); x.fillStyle = "#1a1a1a";
    const tri = (cx, cy, r, s) => { x.beginPath(); for (let i = 0; i < 3; i++) x.lineTo(cx + r * Math.sin((i * 2 * Math.PI) / 3) * s, cy - r * Math.cos((i * 2 * Math.PI) / 3) * s); x.closePath(); x.fill(); };
    if (genre === "tri") for (const [cx, cy, s] of [[32, 40, 1], [96, 40, 1], [0, 24, -1], [64, 24, -1], [128, 24, -1], [0, 104, 1], [64, 104, 1], [128, 104, 1], [32, 88, -1], [96, 88, -1]]) tri(cx, cy, 27, s);
    else if (genre === "y") {
      x.strokeStyle = "#1a1a1a"; x.lineWidth = 17; x.lineCap = "round";
      for (const [cx, cy, s] of [[32, 32, 1], [96, 32, -1], [0, 96, -1], [64, 96, 1], [128, 96, -1]]) for (let i = 0; i < 3; i++) { x.beginPath(); x.moveTo(cx, cy); const a = (i * 2 * Math.PI) / 3; x.lineTo(cx + 23 * Math.sin(a) * s, cy - 23 * Math.cos(a) * s); x.stroke(); }
    } else for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) { x.beginPath(); x.arc(16 + i * 32 + (j % 2) * 16, 16 + j * 32, 11.5, 0, 7); x.arc(16 + i * 32 + (j % 2) * 16 - 128, 16 + j * 32, 11.5, 0, 7); x.fill(); }
  }));
  t.wrapS = t.wrapT = RepeatWrapping; t.anisotropy = 8;
  return t;
}
const PAS = { tri: 26, y: 30, fin: 16 };
let communs = null;
function matieres() {
  if (communs) return communs;
  const std = (couleur, roughness, metalness, plus) => new MeshStandardMaterial({ color: couleur, roughness, metalness, ...plus });
  const halo = new CanvasTexture(toile(128, 128, (x) => { const g = x.createRadialGradient(64, 64, 0, 64, 64, 64); g.addColorStop(0, "rgba(255,255,255,.9)"); g.addColorStop(0.35, "rgba(255,255,255,.34)"); g.addColorStop(1, "rgba(255,255,255,0)"); x.fillStyle = g; x.fillRect(0, 0, 128, 128); }));
  const bois = new CanvasTexture(toile(64, 512, (x) => { x.fillStyle = "#9a6a43"; x.fillRect(0, 0, 64, 512); for (let i = 0; i < 46; i++) { x.fillStyle = `rgba(${i % 3 ? "70,35,12" : "215,155,100"},${0.08 + (i % 5) * 0.03})`; x.fillRect((i * 37) % 64, 0, 1 + (i % 3), 512); } }));
  bois.wrapS = RepeatWrapping; bois.colorSpace = SRGBColorSpace;
  const ailettes = new CanvasTexture(toile(64, 64, (x) => { x.fillStyle = "#26262c"; x.fillRect(0, 0, 64, 64); x.fillStyle = "#08080a"; for (let i = 0; i < 8; i++) x.fillRect(i * 8 + 2, 0, 5, 64); x.fillStyle = "#3a3a42"; x.fillRect(0, 0, 64, 5); x.fillRect(0, 32, 64, 5); }));
  ailettes.wrapS = ailettes.wrapT = RepeatWrapping; ailettes.colorSpace = SRGBColorSpace;
  communs = {
    trames: { tri: trame("tri"), y: trame("y"), fin: trame("fin") }, halo, ailettes,
    verre: new MeshStandardMaterial({ color: 0x8f95a8, roughness: 0.04, metalness: 0.2, transparent: true, opacity: 0.1, depthWrite: false, side: DoubleSide, envMapIntensity: 1.6 }),
    lisere: std(0x070709, 0.25, 0.3), pcb: std(0x14141a, 0.7, 0.1), alu: std(0x50525c, 0.35, 0.85), sombre: std(0x0c0c0f, 0.6, 0.3), noir: std(0x17171b, 0.5, 0.35), acier: std(0x8d9099, 0.3, 0.9),
    ventilo: std(0x1c1c21, 0.55, 0.15, { side: DoubleSide }), clair: std(0xc6c8ce, 0.5, 0.05, { side: DoubleSide }), tuyau: std(0x111114, 0.8, 0.05), bois: std(0xffffff, 0.6, 0, { map: bois }),
    rouge: std(0xc8323c, 0.6, 0), or: std(0xb79a5a, 0.35, 0.8),
  };
  return communs;
}

// ---------------------------------------------------------------- pièces
/** Un bâti où chaque matière finit en un seul maillage : beaucoup de détails, peu de dessin. */
class Atelier {
  constructor() { this.lots = new Map(); this.groupe = new Group(); this.neufs = []; }
  geo(matiere, g, x = 0, y = 0, z = 0, rot) {
    if (rot) { g.rotateX(rot[0]); g.rotateY(rot[1]); g.rotateZ(rot[2]); }
    g.translate(x, y, z); g = g.index ? g.toNonIndexed() : g;
    if (!this.lots.has(matiere)) this.lots.set(matiere, []);
    this.lots.get(matiere).push(g);
  }
  boite(m, l, h, p, x, y, z, rayon = 0) { this.geo(m, rayon ? new RoundedBoxGeometry(l, h, p, 2, Math.min(rayon, l / 2.01, h / 2.01, p / 2.01)) : new BoxGeometry(l, h, p), x, y, z); }
  /** Un panneau percé, tourné comme `sens` : `x`, `y` ou `z`. */
  grille(genre, couleur, l, h, x, y, z, sens) {
    const g = new PlaneGeometry(l, h), uv = g.attributes.uv, pas = PAS[genre];
    for (let i = 0; i < uv.count; i++) uv.setXY(i, (uv.getX(i) * l) / pas, (uv.getY(i) * h) / pas);
    const cle = genre + couleur;
    this.grilles ??= {};
    const m = (this.grilles[cle] ??= this.neuf(new MeshStandardMaterial({ color: couleur, roughness: 0.55, metalness: 0.3, alphaMap: matieres().trames[genre], transparent: true, side: DoubleSide, depthWrite: false })));
    this.geo(m, g, x, y, z, sens === "x" ? [0, Math.PI / 2, 0] : sens === "y" ? [-Math.PI / 2, 0, 0] : null);
  }
  neuf(m) { this.neufs.push(m); return m; }
  finir() {
    for (const [m, gs] of this.lots) { const g = mergeGeometries(gs); gs.forEach((x) => x.dispose()); const o = new Mesh(g, m); if (m.transparent) o.renderOrder = m === communs.verre ? 6 : 3; this.groupe.add(o); }
    this.lots.clear();
    return this.groupe;
  }
}
const rond = (l, h, r, forme = new Shape()) => {
  const x = -l / 2, y = -h / 2;
  forme.moveTo(x + r, y).lineTo(x + l - r, y).absarc(x + l - r, y + r, r, -Math.PI / 2, 0).lineTo(x + l, y + h - r).absarc(x + l - r, y + h - r, r, 0, Math.PI / 2).lineTo(x + r, y + h).absarc(x + r, y + h - r, r, Math.PI / 2, Math.PI).lineTo(x, y + r).absarc(x + r, y + r, r, Math.PI, Math.PI * 1.5);
  return forme;
};
const extruder = (forme, depth, plus) => new ExtrudeGeometry(forme, { depth, bevelEnabled: false, curveSegments: 24, ...plus });
/** Une pale vrillée, du moyeu au bord. */
function pale(r0, r1, pas) {
  const n = 9, m = 6, p = [], idx = [];
  for (let i = 0; i <= n; i++) {
    const u = i / n, r = r0 + (r1 - r0) * u, large = 0.62 + 0.2 * u, penche = -0.5 * u * u, haut = 9 - 2 * u;
    for (let j = 0; j <= m; j++) { const v = j / m - 0.5, a = penche + v * large; p.push(r * Math.cos(a), r * Math.sin(a), -v * 2 * haut + 2.2 * Math.cos(v * Math.PI)); }
  }
  for (let i = 0; i < n; i++) for (let j = 0; j < m; j++) { const a = i * (m + 1) + j, b = a + m + 1; idx.push(a, b, a + 1, b, b + 1, a + 1); }
  const g = new BufferGeometry(); g.setAttribute("position", new Float32BufferAttribute(p, 3)); g.setIndex(idx); g.rotateZ(pas); g.computeVertexNormals();
  return g;
}
const gabarits = new Map();
/** Les formes d'un ventilo de `t` mm, faites une seule fois. L'axe est z. */
function gabarit(t) {
  if (gabarits.has(t)) return gabarits.get(t);
  const R = t * 0.475, moyeu = t * 0.165, cadre = rond(t - 1, t - 1, 7);
  cadre.holes.push(new Path().absarc(0, 0, R, 0, Math.PI * 2));
  for (const [x, y] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) cadre.holes.push(new Path().absarc(x * (t / 2 - 7.5), y * (t / 2 - 7.5), 2.4, 0, Math.PI * 2));
  const corps = [extruder(cadre, 25).translate(0, 0, -12.5)];
  for (let i = 0; i < 4; i++) corps.push(new BoxGeometry(R, 4, 3).translate(R / 2, 0, -11).rotateZ(0.5 + (i * Math.PI) / 2).toNonIndexed());
  corps.push(new CylinderGeometry(moyeu, moyeu, 4, 32).rotateX(Math.PI / 2).translate(0, 0, -11).toNonIndexed());
  const sans = (g) => { g.deleteAttribute("uv"); return g.index ? g.toNonIndexed() : g; };
  const v = {
    cadre: mergeGeometries(corps.map(sans)),
    pales: mergeGeometries(Array.from({ length: 7 }, (_, i) => sans(Object.assign(pale(moyeu - 1, R - 2, (i * 2 * Math.PI) / 7), {})))),
    moyeu: new CylinderGeometry(moyeu, moyeu, 19, 40).rotateX(Math.PI / 2), bouton: new CylinderGeometry(moyeu * 0.72, moyeu * 0.72, 1, 40).rotateX(Math.PI / 2).translate(0, 0, 10),
    bord: mergeGeometries([12.6, -12.6].map((z) => new TorusGeometry(R + 1.2, 1.9, 8, 72).translate(0, 0, z))), centre: mergeGeometries([9.6, -9].map((z) => new TorusGeometry(moyeu, 1.7, 8, 48).translate(0, 0, z))),
  };
  gabarits.set(t, v);
  return v;
}
function ventilo(m, t, blanc, led) {
  const c = matieres(), f = gabarit(t), g = new Group(), rotor = new Group(), lumineux = m.anneau !== "aucun";
  g.add(new Mesh(f.cadre, blanc ? c.clair : c.ventilo));
  rotor.add(new Mesh(f.pales, m.anneau === "moyeu" ? led.pales : lumineux && blanc ? c.clair : c.ventilo), new Mesh(f.moyeu, blanc ? c.clair : c.ventilo), new Mesh(f.bouton, c.lisere));
  if (/bord|double/.test(m.anneau)) g.add(new Mesh(f.bord, led.vif));
  if (/moyeu|double/.test(m.anneau)) g.add(new Mesh(f.centre, led.vif));
  if (lumineux) { const h = new Sprite(led.halo); h.scale.setScalar(t * 1.75); h.renderOrder = 5; g.add(h); }
  g.add(rotor); g.userData.rotor = rotor;
  return g;
}

/** Tout ce qui se déduit des dimensions : où sont le mur, la carte mère et chaque place. */
function plan(b, r) {
  const [L, W, H] = b.taille, s = STYLES[b.id] || MAILLE, [cl, ch] = CARTES[b.carte], sol = 22;
  const mur = s.mur ? -W / 2 + W * s.mur : -W / 2 + 30, vitre = W / 2 - 5, milieu = (mur + vitre) / 2 + 4;
  const caisson = placesDe(b, "cache", 120) > 0 || (!s.mur && placesDe(b, "bas", 120) < 2) || !!s.surCaisson, toit = H - 10, plancher = sol + 8, cache = caisson ? plancher + (b.carte === "itx" ? 80 : 92) : plancher;
  const carteY = Math.min(toit - 28, Math.max(cache + ch + 8, (toit + cache + ch) / 2 + 10)), carteX = -L / 2 + 14;
  const p = { L, W, H, s, cl, ch, sol, mur, vitre, milieu, caisson, toit, plancher, cache, carteX, carteY, places: [] };
  for (const { face } of b.places) {
    const t = r.faces[face]?.taille || 120, n = placesDe(b, face, t), ligne = n > 4 ? n / 2 : n, rad = r.radiateur?.face === face ? 28 : 0;
    for (let i = 0; i < n; i++) {
      const j = i % ligne, k = Math.floor(i / ligne) - (n / ligne - 1) / 2, c = { face, i, t, rot: [0, 0, 0] };
      const centre = (min, max) => (min + max) / 2 + (j - (ligne - 1) / 2) * t;
      if (face === "avant") { const haut = Math.min(toit - 6, plancher + (toit - plancher) / 2 + (ligne * t) / 2 + 12); Object.assign(c, { x: L / 2 - 34, y: haut - (j + 0.5) * t, z: s.avant === "chambre" ? (-W / 2 + mur) / 2 + 2 : milieu + k * t, rot: [0, Math.PI / 2, 0], vers: [-1, 0, 0] }); }
      else if (face === "arriere") Object.assign(c, { x: -L / 2 + 18, y: toit - 14 - (j + 0.5) * t, z: milieu + 4, rot: [0, -Math.PI / 2, 0], vers: [1, 0, 0] });
      else if (face === "dessus") Object.assign(c, { x: centre(-L / 2 + 20, L / 2 - 46), y: toit - 17 - rad, z: milieu + 6 + k * t, rot: [Math.PI / 2, 0, 0], vers: [0, -1, 0] });
      else if (face === "bas" && s.surCaisson) Object.assign(c, { x: centre(-L / 2 + 20, L / 2 - 40), y: cache + 14 + rad, z: milieu, rot: [-Math.PI / 2, 0, 0], vers: [0, 1, 0] });
      else if (face === "bas") Object.assign(c, { x: s.mur || n > 2 ? centre(-L / 2 + 20, L / 2 - 40) : L / 2 - 60 - (n - j - 0.5) * t, y: plancher + 14 + rad, z: milieu + k * t, rot: [-Math.PI / 2, 0, 0], vers: [0, 1, 0] });
      else if (face === "cache") Object.assign(c, { x: L / 2 - 64 - (n - i - 0.5) * 120, y: cache + 14, z: milieu, rot: [-Math.PI / 2, 0, 0], vers: [0, 1, 0] });
      else {
        const bas = (caisson ? cache : plancher) + 4, e = Math.min(1, (toit - 8 - bas) / (n * t)), devant = placesDe(b, "avant", 120) && s.avant !== "chambre" ? 52 : 26;
        Object.assign(c, { x: b.carte === "itx" ? 12 : Math.max(L / 2 - devant - (t * e) / 2, carteX + cl + (t * e) / 2 + 4), y: (toit - 4 + bas) / 2 + ((n - 1) / 2 - i) * t * e, z: b.carte === "itx" ? vitre - 22 : mur + 16 + rad, e, vers: [0, 0, 1] });
      }
      p.places.push(c);
    }
  }
  return p;
}

/** Des points d'un trait, avec un angle arrondi : le tour d'une vitre vue de dessus. */
const tour = (L, z0, z1, r) => {
  const p = [[-L / 2 + 6, z1], [L / 2 - r, z1]];
  for (let i = 1; i < 12; i++) { const a = Math.PI / 2 - (i / 12) * (Math.PI / 2); p.push([L / 2 - r + r * Math.cos(a), z1 - r + r * Math.sin(a)]); }
  p.push([L / 2, z1 - r], [L / 2, z0]);
  return p;
};
function paroi(points, y0, y1, decale = 0) {
  const p = [], idx = [];
  points.forEach(([x, z], i) => { p.push(x + decale, y0, z + decale, x + decale, y1, z + decale); if (i) { const a = 2 * i; idx.push(a - 2, a, a - 1, a, a + 1, a - 1); } });
  const g = new BufferGeometry(); g.setAttribute("position", new Float32BufferAttribute(p, 3)); g.setAttribute("uv", new Float32BufferAttribute(new Array((p.length / 3) * 2).fill(0), 2)); g.setIndex(idx); g.computeVertexNormals();
  return g;
}

function construire(b, r, cat, led, ouvert) {
  const c = matieres(), p = plan(b, r), { L, W, H, s, cl, ch, sol, mur, vitre, milieu, toit, plancher, cache } = p;
  const [teinte, fonce, metal] = TEINTES[r.couleur] || TEINTES.noir, blanc = r.couleur === "blanc";
  const a = new Atelier(), coque = a.neuf(new MeshStandardMaterial({ color: teinte, roughness: 0.46, metalness: metal })), dedans = a.neuf(new MeshStandardMaterial({ color: fonce, roughness: 0.62, metalness: metal * 0.6 }));
  const rayon = s.rayon || 5, ferme = !ouvert, h = toit - plancher, my = (toit + plancher) / 2;

  // --- châssis : pieds, plancher, toit, fond, mur de la carte mère
  if (b.id !== "warthog") for (const x of s.cadre ? [-1] : [-1, 1]) for (const z of [-1, 1]) a.boite(coque, 46, sol, 30, x * (L / 2 - 34), sol / 2, z * (W / 2 - 22), 5);
  const socle = (epais, y, trou) => {
    const f = new Shape(), x0 = -L / 2, x1 = L / 2, z0 = -W / 2, z1 = W / 2;
    f.moveTo(x0, z0).lineTo(x1, z0).lineTo(x1, z1 - rayon).absarc(x1 - rayon, z1 - rayon, rayon, 0, Math.PI / 2).lineTo(x0, z1).lineTo(x0, z0);
    if (trou) f.holes.push(new Path().moveTo(trou[0], trou[2]).lineTo(trou[1], trou[2]).lineTo(trou[1], trou[3]).lineTo(trou[0], trou[3]));
    a.geo(coque, extruder(f, epais, { curveSegments: 12 }), 0, y + epais, 0, [Math.PI / 2, 0, 0]);
  };
  const ouverture = [-L / 2 + 26, L / 2 - 44, mur + 12, vitre - 14], grilleHaut = s.trame || "tri";
  const zo = (ouverture[2] + ouverture[3]) / 2, lo = ouverture[1] - ouverture[0], po = ouverture[3] - ouverture[2], xo = (ouverture[0] + ouverture[1]) / 2;
  const dessus = placesDe(b, "dessus", 120) > 0, dessous = placesDe(b, "bas", 120) > 2;
  socle(10, H - 10, dessus && ouverture); socle(8, sol, dessous && ouverture);
  if (dessus) a.grille(grilleHaut, teinte, lo, po, xo, H - 4, zo, "y");
  if (dessous) a.grille(grilleHaut, teinte, lo, po, xo, sol + 4, zo, "y");
  a.boite(dedans, L - 30, h, 2.5, -8, my, mur, 0);
  // Passages de câbles entre la carte mère et l'avant.
  for (let i = 0; i < 3; i++) a.boite(c.lisere, 20, 62, 1, p.carteX + cl + 18, p.carteY - 50 - i * 88, mur + 1.6, 0);
  // Fond : grille du ventilo, plaque de la carte mère, équerres.
  const fond = -L / 2 + 2;
  a.boite(dedans, 3, h, W - 8, fond, my, 0);
  const ar = p.places.filter((x) => x.face === "arriere");
  for (const x of ar) a.grille("tri", 0x4a4a55, x.t - 8, x.t - 8, fond - 2, x.y, x.z, "x");
  a.boite(c.alu, 3, Math.min(160, ch - 6), 44, fond - 1, p.carteY - 84, mur + 32);
  const nbEq = b.carte === "itx" ? 2 : b.carte === "matx" ? 5 : 7;
  for (let i = 0; i < nbEq; i++) a.boite(coque, 4, 15, 104, fond - 0.5, p.carteY - ch * 0.56 - i * 20.3, mur + 64, 2);
  // Côté caché.
  const flanc = -W / 2 + 2;
  a.boite(coque, L - 8, h + 6, 4, 0, my, flanc, 2);
  if (!s.mur && placesDe(b, "cote", 120)) a.grille(grilleHaut, blanc ? 0x9a9ba2 : 0x3a3a42, 128, h - 60, L / 2 - 96, my, flanc - 2.6);
  // Caisson de l'alimentation.
  if (p.caisson) {
    const fin = L / 2 - (placesDe(b, "avant", 120) ? 56 : s.surCaisson ? 22 : s.face === "angle" ? 130 : 40), long = fin + L / 2 - 6, xc = (fin - L / 2 + 6) / 2, hc = cache - plancher;
    a.boite(dedans, long, 3, vitre - mur - 4, xc, cache - 2, (vitre + mur) / 2); if (ferme) a.boite(dedans, long, hc, 3, xc, plancher + hc / 2, vitre - 5); else a.boite(c.noir, 150, hc - 8, Math.min(140, vitre - mur - 24), -L / 2 + 92, plancher + hc / 2 - 3, (vitre + mur) / 2, 3); a.boite(dedans, 3, hc, vitre - mur - 4, fin, plancher + hc / 2, (vitre + mur) / 2);
    if (placesDe(b, "cache", 120)) a.grille("tri", blanc ? 0x8f9098 : 0x4a4a55, 244, 122, L / 2 - 184, cache + 0.4, milieu, "y");
    if (s.surCaisson) a.grille("tri", blanc ? 0x8f9098 : 0x4a4a55, 364, 122, -10, cache + 0.4, milieu, "y");
    if (s.bandeau && ferme) a.grille("fin", blanc ? 0x9a9ba2 : 0x3a3a42, long - 30, hc - 26, xc, plancher + hc / 2, vitre - 3);
    if (s.ecran && ferme) { a.boite(c.lisere, 178, 76, 4, xc + 30, plancher + hc / 2 + 2, vitre - 3, 3); a.geo(led.vif, new PlaneGeometry(166, 2), xc + 30, plancher + hc / 2 - 24, vitre - 0.6); }
  }

  // --- carte mère, mémoire, carte graphique, processeur
  const cx = p.carteX + cl / 2, cy = p.carteY - ch / 2, z0 = mur + 9;
  a.boite(c.pcb, cl, ch, 3, cx, cy, z0, 0);
  a.boite(c.alu, 34, Math.min(130, ch * 0.5), 34, p.carteX + 20, p.carteY - Math.min(130, ch * 0.5) / 2 - 6, z0 + 18, 5); a.boite(c.alu, 92, 24, 26, p.carteX + 88, p.carteY - 18, z0 + 14, 5);
  const cpu = new Vector3(p.carteX + (b.carte === "itx" ? 84 : 100), p.carteY - (b.carte === "itx" ? 74 : 88), z0);
  a.boite(c.acier, 44, 44, 6, cpu.x, cpu.y, z0 + 4, 1);
  for (let i = 0; i < (b.carte === "itx" ? 2 : 4); i++) { const x = p.carteX + (b.carte === "itx" ? 134 : 160) + i * 10; a.boite(c.noir, 6, 134, 34, x, p.carteY - (b.carte === "itx" ? 78 : 90), z0 + 20, 1); a.boite(led.vif, 6.4, 130, 4, x, p.carteY - (b.carte === "itx" ? 78 : 90), z0 + 39, 1.5); }
  const gy = p.carteY - ch * (b.carte === "atx" ? 0.6 : b.carte === "matx" ? 0.7 : 0.94), gl = Math.min(304, L - 74 - (placesDe(b, "avant", 120) ? 40 : 0)), gp = Math.min(124, vitre - mur - 28);
  a.boite(c.alu, 88, 22, 8, p.carteX + 104, gy + 38, z0 + 6, 2);
  if (b.carte !== "itx") a.boite(c.alu, 84, 84, 14, p.carteX + cl - 52, p.carteY - ch + 52, z0 + 9, 6);
  const gx = p.carteX + 6 + gl / 2, gz = z0 + 12 + gp / 2;
  a.boite(c.noir, gl, 42, gp, gx, gy - 4, gz, 8); a.boite(c.alu, gl - 4, 3, gp - 4, gx, gy + 18.5, gz, 1); a.boite(led.vif, gl * 0.34, 3, 1.5, gx + gl * 0.2, gy + 4, gz + gp / 2);
  for (let i = 0; i < 3; i++) { const x = gx + (i - 1) * gl * 0.31; a.geo(c.sombre, new CylinderGeometry(gl * 0.135, gl * 0.135, 2, 36), x, gy - 25.4, gz); a.geo(c.alu, new CylinderGeometry(15, 15, 4, 24), x, gy - 26, gz); }

  // --- refroidisseur : pompe, tuyaux et radiateur, ou une simple tour
  const w = r.radiateur && cat.refroidisseurs.find((x) => x.id === r.radiateur.modele), rad = w ? p.places.filter((x) => x.face === r.radiateur.face).slice(0, w.nb) : [];
  if (rad.length) {
    const un = rad[0], der = rad[rad.length - 1], mil = new Vector3((un.x + der.x) / 2, (un.y + der.y) / 2, (un.z + der.z) / 2), e = un.e || 1, long = w.nb * w.taille * e + 34 * e, large = w.taille * e, f = un.face;
    const pos = { avant: [mil.x - 27, mil.y, mil.z], dessus: [mil.x, mil.y + 28, mil.z], bas: [mil.x, mil.y - 28, mil.z], cote: [mil.x, mil.y, mil.z - 28], arriere: [mil.x + 27, mil.y, mil.z] }[f];
    const dim = { avant: [27, long, large], dessus: [long, 27, large], bas: [long, 27, large], cote: [large, long, 27], arriere: [27, long, large] }[f];
    a.boite(c.noir, ...dim, ...pos, 3);
    const ail = a.neuf(new MeshStandardMaterial({ map: c.ailettes, roughness: 0.6, metalness: 0.5 })), couche = f === "dessus" || f === "bas", vert = f === "avant" || f === "arriere";
    for (const cote of [-1, 1]) { const g = new PlaneGeometry(large - 10, long - 40), uv = g.attributes.uv; for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * 5, (uv.getY(i) * long) / 34); if (couche) { g.rotateZ(Math.PI / 2); g.rotateX((-cote * Math.PI) / 2); } else if (vert) g.rotateY((cote * Math.PI) / 2); else if (cote < 0) g.rotateY(Math.PI); a.geo(ail, g, pos[0] + (vert ? cote * 13.8 : 0), pos[1] + (couche ? cote * 13.8 : 0), pos[2] + (!vert && !couche ? cote * 13.8 : 0)); }
    const tete = z0 + 34;
    a.geo(c.noir, new CylinderGeometry(33, 36, 44, 48).rotateX(Math.PI / 2), cpu.x, cpu.y, z0 + 28); a.geo(c.lisere, new CylinderGeometry(27, 27, 2, 48).rotateX(Math.PI / 2), cpu.x, cpu.y, z0 + 50.5); a.geo(led.vif, new TorusGeometry(29.5, 2.2, 10, 64), cpu.x, cpu.y, z0 + 50);
    for (const k of [-1, 1]) {
      const d = k * 13, bout = couche ? new Vector3(pos[0] + long / 2 - 20, pos[1] + (f === "dessus" ? -10 : 10), pos[2] - 22 * k + 8) : f === "cote" ? new Vector3(pos[0] - large / 2 + 24 + d, pos[1] + long / 2 - 14, pos[2] + 14) : new Vector3(pos[0] - (f === "avant" ? 12 : -12), pos[1] + long / 2 - 16, pos[2] + d);
      const depart = new Vector3(cpu.x + 30, cpu.y + d * 0.8, tete), sort = couche ? new Vector3(bout.x + 6, bout.y + (f === "dessus" ? -46 : 46), bout.z + 10) : f === "cote" ? new Vector3(bout.x - 10, bout.y + 6, bout.z + 46) : new Vector3(bout.x - (f === "avant" ? 48 : -48), bout.y - 4, bout.z + 16);
      a.geo(c.tuyau, new TubeGeometry(new CatmullRomCurve3([depart, new Vector3(cpu.x + 62, cpu.y + d * 0.8, tete + 14), new Vector3((cpu.x + 62 + sort.x) / 2, (cpu.y + sort.y) / 2, Math.min(vitre - 14, Math.max(tete, sort.z) + 24)), sort, bout]), 48, 6.2, 12));
    }
  } else {
    const ht = Math.min(118, vitre - z0 - 26);
    for (let i = 0; i < 26; i++) a.boite(c.alu, 46, 110, 1.4, cpu.x, cpu.y, z0 + ht - i * (ht - 34) / 26);
    a.boite(c.noir, 48, 112, 4, cpu.x, cpu.y, z0 + ht + 3, 2); a.boite(c.noir, 22, 108, ht - 30, cpu.x + 36, cpu.y, z0 + (ht + 34) / 2, 5);
    for (const y of [-34, -12, 12, 34]) a.geo(c.or, new CylinderGeometry(3, 3, ht, 10).rotateX(Math.PI / 2), cpu.x, cpu.y + y, z0 + ht / 2);
  }

  // --- façade
  const f = new Atelier(); f.neufs = a.neufs;
  const xf = L / 2, zA = s.mur ? mur : -W / 2, zB = W / 2, largeF = zB - zA, zf = (zA + zB) / 2, pris = s.prises === "bas" ? 30 : 12;
  if (s.mur && s.avant !== "chambre") a.boite(coque, 34, H - sol, W * s.mur, xf - 17, (H + sol) / 2, (-W / 2 + mur) / 2, 5);
  if (s.avant === "chambre") { a.boite(coque, 10, H - sol, 7, xf - 5, (H + sol) / 2, -W / 2 + 4, 3); a.boite(coque, 16, H - sol, 7, xf - 8, (H + sol) / 2, mur, 3); f.grille("fin", teinte, mur + W / 2 - 8, h, xf - 2, my, (mur - W / 2) / 2, "x"); }
  const bord = (epais, prof, retrait = 0) => { a.boite(coque, prof, H - sol, epais, xf - prof / 2 - retrait, (H + sol) / 2, zA + epais / 2, 3); a.boite(coque, prof, H - sol, epais, xf - prof / 2 - retrait, (H + sol) / 2, zB - epais / 2, 3); a.boite(coque, prof, epais, largeF, xf - prof / 2 - retrait, H - epais / 2, zf, 3); a.boite(coque, prof, pris + 6, largeF, xf - prof / 2 - retrait, sol + (pris + 6) / 2, zf, 3); };
  const hf = H - sol - pris - 24, yf = sol + pris + 6 + hf / 2 + 1;
  if (s.face === "angle") {
    const verre = paroi(tour(L - 1, zA + (s.mur ? 2 : 4), W / 2 - 1, rayon), plancher, toit);
    if (ferme) f.geo(c.verre, verre);
    if (!s.mur) a.boite(coque, 30, H - sol, 6, xf - 15, (H + sol) / 2, -W / 2 + 3, 2);
  } else if (s.face === "blinde") {
    bord(20, 26); f.grille("tri", 0x3a3a40, largeF - 40, hf, xf - 14, yf, zf, "x");
    for (const k of [-1, 1]) for (const v of [-1, 1]) { const g = new BoxGeometry(8, 178, 22); g.rotateX(k * v * 0.62); a.geo(coque, g, xf - 6, yf + v * hf * 0.27, zf + k * largeF * 0.2); }
    a.boite(coque, 10, 44, largeF - 30, xf - 5, yf, zf, 4); a.boite(c.rouge, 6, 26, 16, xf + 1, yf, zB - 18, 2);
    for (const y of [0, 1]) for (const x of [-1, 1]) {
      const yy = y ? H - 8 : sol + 4, dy = y ? 34 : -26, pts = [[x * (L / 2 - 26), yy, -W / 2 + 14], [x * (L / 2 + 6), yy + dy, -W / 2 + 18], [x * (L / 2 + 6), yy + dy, W / 2 - 18], [x * (L / 2 - 26), yy, W / 2 - 14]].map((q) => new Vector3(...q));
      for (let i = 0; i < 3; i++) { const m = pts[i].clone().add(pts[i + 1]).multiplyScalar(0.5), long = pts[i].distanceTo(pts[i + 1]) + 10, o = new Mesh(new RoundedBoxGeometry(16, 11, long, 2, 4), coque); o.position.copy(m); o.lookAt(pts[i + 1]); a.groupe.add(o); }
    }
  } else {
    bord(s.cadre ? 17 : 13, s.cadre ? 30 : 24);
    if (s.cadre) for (const z of [zA + 9, zB - 9]) a.boite(coque, 34, sol + 40, 18, xf - 17, (sol + 40) / 2, z, 4);
    if (s.face === "maille") { f.grille(s.trame, teinte, largeF - 30, hf, xf - (s.cadre ? 3 : 5), yf, zf, "x"); if (s.fente) for (const k of [-1, 1]) a.boite(coque, 22, hf + 10, 5, xf - 26, yf, zf + k * (largeF / 2 - 22), 2); }
    if (s.face === "verre" && ferme) { f.boite(c.verre, 4, hf + 14, largeF - 12, xf + 3, yf, zf, 0); }
    if (s.face === "lattes") { const n = Math.round((largeF - 40) / 24); for (let i = 0; i < n; i++) f.boite(c.bois, 20, hf - 2, 13, xf - 4, yf, zf + (i - (n - 1) / 2) * ((largeF - 40) / (n - 0.2)), 3); }
    if (s.face === "chevrons") {
      // Panneau du FRAME 4000X : des V lumineux en haut, des traits droits en bas, un Y au milieu.
      const demi = (largeF - 90) / 2, haut = yf + hf / 2 - 24, bas = yf - hf / 2 + 26, noeud = yf - hf * 0.1, pente = 0.56;
      const trait = (m, d0, y0, d1, y1, k, ep, prof, x) => { const long = Math.hypot(d1 - d0, y1 - y0), g = new BoxGeometry(prof, ep, long); g.rotateX(-k * Math.atan2(y1 - y0, d1 - d0)); f.geo(m, g, x, (y0 + y1) / 2, zf + (k * (d0 + d1)) / 2); };
      f.boite(c.lisere, 3, hf, largeF - 36, xf - 16, yf, zf);
      for (const k of [-1, 1]) {
        f.boite(coque, 14, hf, 28, xf - 7, yf, zf + k * (demi + 14), 3);
        for (let y = noeud + 22; y < haut; y += 15) { const d = Math.min(demi, (haut - y) / pente); if (d > 6) trait(led.vif, 2, y, d, y + d * pente, k, 3.4, 4, xf - 9); }
        for (let d = 13; d < demi - 2; d += 10) f.boite(led.vif, 1, noeud + d * pente - 14 - bas, 2.6, xf - 12, (noeud + d * pente - 14 + bas) / 2, zf + k * d);
        trait(coque, 0, noeud, demi + 6, noeud + (demi + 6) * pente, k, 12, 13, xf - 6.5);
      }
      f.boite(coque, 14, 26, largeF - 40, xf - 7, yf + hf / 2 - 12, zf, 3); f.boite(coque, 14, 26, largeF - 40, xf - 7, yf - hf / 2 + 13, zf, 3); f.boite(coque, 13, noeud - bas, 12, xf - 6.5, (noeud + bas) / 2, zf);
      f.geo(c.acier, new CylinderGeometry(13, 13, 5, 40).rotateZ(Math.PI / 2), xf + 1, noeud, zf);
    }
  }
  // Bouton et prises.
  const basse = s.prises === "bas", xi = basse ? xf + 0.6 : xf - 30, yi = basse ? sol + 17 : H + 0.3, tourne = basse ? [0, Math.PI / 2, 0] : [-Math.PI / 2, 0, 0];
  const zi = (k) => (basse ? [xi, yi, zf + largeF * 0.3 - k] : [xi, yi, zB - 34 - k]);
  a.geo(c.lisere, new CylinderGeometry(6, 6, 1.4, 28).rotateX(Math.PI / 2), ...zi(0), tourne); a.geo(led.blanc, new TorusGeometry(6.4, 0.9, 8, 32), ...zi(0), tourne);
  for (const [k, l] of [[24, 13], [42, 13], [58, 9], [70, 5]]) a.geo(c.lisere, extruder(rond(l, 5, 2.4), 0.9), ...zi(k), tourne);

  // --- côté vitré
  if (ferme && s.face !== "angle") {
    const bas = s.bandeau ? cache : plancher, lv = L - (s.mur ? 26 : 38), xv = -((L - lv) / 2) + 4;
    if (s.cote === "maille") { f.grille("fin", teinte, L - 40, h - 14, -4, my, W / 2 - 1); for (const k of [-1, 1]) { a.boite(coque, L - 6, 9, 5, 0, my + k * (h / 2 - 4), W / 2 - 3, 2); } a.boite(coque, 9, h, 5, -L / 2 + 6, my, W / 2 - 3, 2); }
    else if (s.face === "blinde") { f.boite(c.verre, lv, h, 3, xv, my, W / 2 - 3); a.boite(coque, lv, 20, 6, xv, toit - 8, W / 2 - 2, 2); a.boite(coque, lv, 34, 6, xv, plancher + 14, W / 2 - 2, 2); for (const x of [-0.5, 0.5]) { a.boite(coque, 26, h, 6, xv + x * (lv - 26), my, W / 2 - 2, 2); } for (const x of [-52, 6]) { const g = new BoxGeometry(17, h * 1.02, 6); g.rotateZ(0.42); a.geo(coque, g, xv + x, my, W / 2 - 2); } }
    else { f.boite(c.verre, lv, toit - bas, 4, xv, (toit + bas) / 2, W / 2 - 2); f.boite(c.lisere, lv, 7, 0.6, xv, toit - 4, W / 2 - 4.4); f.boite(c.lisere, lv, 7, 0.6, xv, bas + 4, W / 2 - 4.4); }
  }

  const tout = new Group(), chassis = a.finir(), facade = f.finir();
  tout.add(chassis); if (ferme) tout.add(facade); else facade.traverse((o) => o.geometry?.dispose());

  // --- ventilos et places libres
  const rotors = [], cibles = [];
  for (const q of p.places) {
    const v = r.faces[q.face]?.ventilos[q.i], m = v && cat.ventilos.find((x) => x.id === v.modele), g = new Group();
    g.position.set(q.x, q.y, q.z); g.rotation.set(...q.rot); g.scale.setScalar(q.e || 1);
    if (m) { const o = ventilo(m, q.t, blanc, led); g.add(o); rotors.push(o.userData.rotor); }
    const cible = new Mesh(new BoxGeometry(q.t - 4, q.t - 4, 26), led.cache); cible.userData = { face: q.face, i: q.i, plein: !!m }; g.add(cible); cibles.push(cible);
    const cadre = new LineSegments(new EdgesGeometry(new BoxGeometry(q.t - 3, q.t - 3, 25)), led.libre); cadre.visible = !m; cadre.renderOrder = 8; g.add(cadre); cible.userData.cadre = cadre;
    tout.add(g);
  }
  tout.position.set(0, -H / 2, 0);
  tout.userData = { rotors, cibles, neufs: a.neufs, plan: p };
  return tout;
}
const jeter = (g) => { const garde = new Set([...gabarits.values()].flatMap((x) => Object.values(x))); g.traverse((o) => { if (o.geometry && !garde.has(o.geometry) && !o.isSprite) o.geometry.dispose(); }); g.userData.neufs?.forEach((m) => m.dispose()); };

/** La vue 3D dans `boite`. `choisir(face, i)` : on a cliqué une place. */
export function creer(boite, choisir) {
  const rendu = new WebGLRenderer({ antialias: true, alpha: true, powerPreference: "low-power" });
  rendu.setPixelRatio(Math.min(devicePixelRatio, 2)); rendu.toneMapping = NeutralToneMapping; rendu.toneMappingExposure = 1.15;
  const toileGL = rendu.domElement; toileGL.setAttribute("role", "img"); boite.append(toileGL);
  const scene = new Scene(), camera = new PerspectiveCamera(26, 1, 50, 9000), pmrem = new PMREMGenerator(rendu), salle = new RoomEnvironment();
  scene.environment = pmrem.fromScene(salle, 0.04).texture; scene.environmentIntensity = 0.85; salle.dispose(); pmrem.dispose();
  const cle = new DirectionalLight(0xffffff, 1.5); cle.position.set(900, 1300, 1200); const contre = new DirectionalLight(0xc4b5fd, 1.7); contre.position.set(-1300, 600, -500);
  const lueur = new PointLight(0x8b5cf6, 0, 900, 1.4); scene.add(cle, contre, lueur);
  const c = matieres(), led = {
    vif: new MeshBasicMaterial({ color: 0x8b5cf6, toneMapped: false }), blanc: new MeshBasicMaterial({ color: 0xdfe3ff }),
    pales: new MeshStandardMaterial({ color: 0xb9bcc8, roughness: 0.45, transparent: true, opacity: 0.86, emissive: 0x8b5cf6, emissiveIntensity: 0.75, side: DoubleSide }),
    halo: new SpriteMaterial({ map: c.halo, color: 0x8b5cf6, transparent: true, opacity: 0.34, blending: AdditiveBlending, depthWrite: false }),
    libre: new LineBasicMaterial({ color: 0x9b84e0, transparent: true, opacity: 0.6 }), choisi: new LineBasicMaterial({ color: 0xffffff, depthTest: false }), cache: new MeshBasicMaterial({ visible: false }),
  };
  const ombre = new Mesh(new PlaneGeometry(1, 1).rotateX(-Math.PI / 2), new MeshBasicMaterial({ map: c.halo, color: 0x000000, transparent: true, opacity: 0.6, depthWrite: false })); scene.add(ombre);
  const mains = new OrbitControls(camera, toileGL); mains.enableDamping = true; mains.enablePan = false; mains.minPolarAngle = 0.25; mains.maxPolarAngle = 1.72; mains.rotateSpeed = 0.8;
  let pc = null, modele = "", actif = false, demande = 0, dernier = 0, choisie = null, survol = null;
  const calme = matchMedia("(prefers-reduced-motion: reduce)");

  /** Recule juste assez pour que tout le boîtier tienne. */
  function cadrer([L, W, H], garder) {
    const dir = garder ? camera.position.clone().normalize() : new Vector3(0.72, 0.3, 1).normalize(), r = Math.hypot(L, W, H) / 2, v = (camera.fov * Math.PI) / 360, d = (r / Math.sin(Math.min(v, Math.atan(Math.tan(v) * camera.aspect)))) * 0.94;
    camera.position.copy(dir.multiplyScalar(d)); mains.minDistance = d * 0.35; mains.maxDistance = d * 1.4; mains.target.set(0, 0, 0); mains.update();
  }
  function placer(g, b) {
    const [L, W, H] = b.taille, q = g.userData.plan;
    scene.add(g); ombre.position.y = -H / 2 - 1; ombre.scale.set(L * 1.7, 1, W * 2.4); lueur.position.set(L * 0.12, H * 0.12, q.milieu + 20);
    const n = g.userData.cibles.filter((x) => x.userData.plein).length; lueur.intensity = n ? 900 + n * 160 : 0;
  }
  function marquer() {
    for (const x of pc?.userData.cibles || []) {
      const u = x.userData, ici = choisie && choisie.face === u.face && choisie.i === u.i, dessus = survol === x;
      u.cadre.visible = ici || dessus || !u.plein; u.cadre.material = ici || dessus ? led.choisi : led.libre;
    }
  }
  function dessiner(t) {
    demande = 0;
    const tourne = actif && !document.hidden && document.hasFocus() && !calme.matches && pc?.userData.rotors.length;
    // 30 images par seconde suffisent, et rien ne tourne quand on regarde ailleurs.
    if (tourne && t - dernier < 30) return redessiner();
    const dt = Math.min(t - dernier, 60); dernier = t;
    if (tourne) for (const x of pc.userData.rotors) x.rotation.z -= dt * 0.006;
    const bouge = mains.update(); rendu.render(scene, camera);
    if (tourne || bouge) redessiner();
  }
  function redessiner() { if (!demande && actif) demande = requestAnimationFrame(dessiner); }
  mains.addEventListener("change", redessiner); addEventListener("focus", redessiner); document.addEventListener("visibilitychange", redessiner);
  const taille = new ResizeObserver(() => { const l = boite.clientWidth, h = boite.clientHeight; if (!l || !h) return; rendu.setSize(l, h); camera.aspect = l / h; camera.updateProjectionMatrix(); if (pc) cadrer(pc.userData.taille, true); redessiner(); });
  taille.observe(boite);

  const rayonne = new Raycaster(), vise = (ev) => {
    const q = toileGL.getBoundingClientRect(); rayonne.setFromCamera(new Vector2(((ev.clientX - q.left) / q.width) * 2 - 1, 1 - ((ev.clientY - q.top) / q.height) * 2), camera);
    return pc ? rayonne.intersectObjects(pc.userData.cibles, false)[0]?.object || null : null;
  };
  let depart = null;
  toileGL.addEventListener("pointerdown", (ev) => { depart = [ev.clientX, ev.clientY]; });
  toileGL.addEventListener("pointerup", (ev) => { const x = depart && Math.hypot(ev.clientX - depart[0], ev.clientY - depart[1]) < 5 ? vise(ev) : null; depart = null; if (x) choisir(x.userData.face, x.userData.i); });
  toileGL.addEventListener("pointermove", (ev) => { if (ev.buttons) return; const x = vise(ev); if (x !== survol) { survol = x; toileGL.style.cursor = x ? "pointer" : "grab"; marquer(); redessiner(); } });
  toileGL.addEventListener("pointerleave", () => { survol = null; marquer(); redessiner(); });

  const teindre = (x) => { led.vif.color.copy(x); led.halo.color.copy(x); led.pales.emissive.copy(x); lueur.color.copy(x); };
  return {
    montrer(b, r, cat, ouvert) {
      if (pc) { scene.remove(pc); jeter(pc); }
      survol = null; pc = construire(b, r, cat, led, ouvert); pc.userData.taille = b.taille; placer(pc, b);
      if (modele !== b.id) { modele = b.id; cadrer(b.taille); }
      marquer(); redessiner();
    },
    choisir(place) { choisie = place; marquer(); redessiner(); },
    /** Vraie couleur donnée par iCUE, ou violet. */
    couleur(css) { const x = new Color(css); if (x.equals(led.vif.color)) return; teindre(x); redessiner(); },
    actif(oui) { actif = oui; redessiner(); },
    /** Regarde le PC depuis cette direction. */
    tourner(x, y, z) { camera.position.set(x, y, z); if (pc) cadrer(pc.userData.taille, true); redessiner(); },
    recadrer() { if (pc) { cadrer(pc.userData.taille); redessiner(); } },
    /** Une image du boîtier avec quelques ventilos, pour la liste. */
    vignette(b, r, cat, l, h) {
      const teinte = led.vif.color.clone(); teindre(new Color("#8b5cf6"));
      const avant = pc, vieux = [camera.position.clone(), camera.aspect, rendu.getPixelRatio()], minmax = [mains.minDistance, mains.maxDistance]; if (avant) scene.remove(avant);
      const g = construire(b, r, cat, led, false); g.userData.cibles.forEach((x) => { x.userData.cadre.visible = false; }); placer(g, b);
      rendu.setPixelRatio(1); rendu.setSize(l, h, false); camera.aspect = l / h; camera.updateProjectionMatrix(); cadrer(b.taille); rendu.render(scene, camera);
      const image = toileGL.toDataURL("image/webp", 0.85); scene.remove(g); jeter(g); teindre(teinte);
      rendu.setPixelRatio(vieux[2]); camera.aspect = vieux[1]; camera.position.copy(vieux[0]); [mains.minDistance, mains.maxDistance] = minmax; if (boite.clientWidth) rendu.setSize(boite.clientWidth, boite.clientHeight); camera.updateProjectionMatrix(); mains.update();
      if (avant) placer(avant, { taille: avant.userData.taille });
      return image;
    },
  };
}
