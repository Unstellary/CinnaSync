// Les images des touches, dessinées en SVG à partir de l'état réel.
import type { Etat } from "./canal.js";

const FOND = "#0e0c14", ACCENT = "#8b5cf6", GRIS = "#8f8a9e";

const propre = (t: string) => t.replace(/[<>&"]/g, "");
const texte = (t: string, y: number, taille: number, couleur = "#ffffff") =>
	`<text x="72" y="${y}" font-family="Segoe UI, Arial, sans-serif" font-size="${taille}" font-weight="600" text-anchor="middle" fill="${couleur}">${propre(t)}</text>`;
const image = (dedans: string, active = false) =>
	"data:image/svg+xml," +
	encodeURIComponent(
		`<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="${FOND}"/>${dedans}${active ? `<rect x="4" y="4" width="136" height="136" rx="18" fill="none" stroke="${ACCENT}" stroke-width="7"/>` : ""}</svg>`,
	);
const soleil = (cx: number, cy: number, r: number, couleur: string) =>
	`<g stroke="${couleur}" stroke-width="7" stroke-linecap="round" fill="none"><circle cx="${cx}" cy="${cy}" r="${r}" fill="${couleur}"/>` +
	[0, 45, 90, 135, 180, 225, 270, 315]
		.map((a) => {
			const [x, y] = [Math.cos((a * Math.PI) / 180), Math.sin((a * Math.PI) / 180)];
			return `<path d="M${(cx + x * (r + 10)).toFixed(1)} ${(cy + y * (r + 10)).toFixed(1)}L${(cx + x * (r + 18)).toFixed(1)} ${(cy + y * (r + 18)).toFixed(1)}"/>`;
		})
		.join("") +
	"</g>";

export const fermee = () => image(texte("CinnaSync", 68, 22, GRIS) + texte("fermé", 98, 22, GRIS));

/** Un nom sur une ou deux lignes, jamais coupé au bord. */
function nom(t: string, y: number): string {
	const taille = Math.min(22, Math.floor(215 / Math.max(t.length, 1)));
	return texte(t, y, Math.max(taille, 14));
}

export function ambiance(e: Etat, id: string): string {
	const suivante = !id;
	const a = e.ambiances.find((x) => x.id === (id || e.ambiance));
	if (!a) return image(texte("Ambiance", 68, 22, GRIS) + texte("inconnue", 98, 22, GRIS));
	const c = a.apercu.length ? a.apercu : [e.couleur, e.couleur];
	const bandes = c.map((x, i) => `<stop offset="${(i / Math.max(c.length - 1, 1)).toFixed(2)}" stop-color="${propre(x)}"/>`).join("");
	const degrade = `<defs><linearGradient id="${a.id}" x1="0" y1="0" x2="1" y2="0">${bandes}</linearGradient></defs><rect x="20" y="22" width="104" height="62" rx="12" fill="url(#${a.id})" opacity="${e.allumees ? 1 : 0.35}"/>`;
	const fleche = suivante ? `<path d="M62 38L82 53L62 68Z" fill="#fff"/>` : "";
	return image(degrade + fleche + nom(a.nom, 116), !suivante && e.ambiance === id);
}

export const couleur = (e: Etat, c: string): string =>
	image(`<circle cx="72" cy="58" r="34" fill="${propre(c)}" opacity="${e.allumees ? 1 : 0.35}"/>` + nom("Ma couleur", 122), e.ambiance === "couleur-fixe" && e.couleur.toLowerCase() === c.toLowerCase());

export const icue = (e: Etat): string => {
	const oui = e.ambiance === "suivre-icue";
	return image(texte("iCUE", 66, 38, oui ? "#ffffff" : GRIS) + nom(oui ? "Suivi" : "Pas suivi", 108), oui);
};

export const lumieres = (e: Etat): string => image(soleil(72, 54, 16, e.allumees ? "#facc15" : "#4b4658") + nom(e.allumees ? "Allumées" : "Éteintes", 122), e.allumees);

/** `reglage` : « +10 », « -10 », ou une valeur précise. */
export const luminosite = (e: Etat, reglage: string): string =>
	image(
		(/^[+-]/.test(reglage)
			? soleil(50, 42, 11, "#facc15") + `<path d="M92 42H120${reglage[0] === "+" ? "M106 28V56" : ""}" stroke="#fff" stroke-width="7" stroke-linecap="round"/>` + texte(`${e.luminosite} %`, 102, 28)
			: soleil(72, 42, 11, "#facc15") + texte(`${reglage} %`, 102, 28)) +
			`<rect x="22" y="116" width="100" height="8" rx="4" fill="#2a2536"/><rect x="22" y="116" width="${e.luminosite}" height="8" rx="4" fill="${ACCENT}"/>`,
		!/^[+-]/.test(reglage) && e.luminosite === Number(reglage),
	);

export function dpi(e: Etat, palier: number | null): string {
	const p = e.paliers[palier ?? e.palier_dpi];
	if (!p) return image(texte("Vitesse", 68, 22, GRIS) + texte("inconnue", 98, 22, GRIS));
	const points = e.paliers.map((_, i) => `<circle cx="${72 + (i - (e.paliers.length - 1) / 2) * 20}" cy="116" r="6" fill="${i === (palier ?? e.palier_dpi) ? propre(p.couleur) : "#4b4658"}"/>`).join("");
	return image(texte(String(p.dpi), 72, 40, e.souris ? "#ffffff" : GRIS) + texte(e.souris ? "DPI" : "non connectée", 98, e.souris ? 18 : 15, GRIS) + points, palier !== null && e.palier_dpi === palier);
}

export function batterie(e: Etat): string {
	const b = e.batterie;
	const c = b === null ? "#4b4658" : b <= 15 ? "#ef4444" : b <= 35 ? "#f59e0b" : "#22c55e";
	return image(
		`<rect x="28" y="28" width="80" height="44" rx="9" fill="none" stroke="#d6d2e0" stroke-width="6"/><rect x="112" y="41" width="8" height="18" rx="3" fill="#d6d2e0"/>` +
			`<rect x="35" y="35" width="${((b ?? 0) * 0.66).toFixed(1)}" height="30" rx="4" fill="${c}"/>` +
			texte(b === null ? "?" : `${b} %`, 112, 30),
	);
}

/** Petite icône pour l'écran des molettes. */
export const iconeSoleil = (allumees: boolean) => image(soleil(72, 72, 24, allumees ? "#facc15" : "#4b4658"));
