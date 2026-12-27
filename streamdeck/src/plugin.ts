// Plugin Stream Deck de CinnaSync. Il ne fait que demander : tout se passe dans CinnaSync.
import streamDeck, { SingletonAction, type Action, type DialAction, type DialDownEvent, type DialRotateEvent, type DidReceiveSettingsEvent, type KeyDownEvent, type PropertyInspectorDidAppearEvent, type WillAppearEvent, type WillDisappearEvent } from "@elgato/streamdeck";
import { Canal, type Commande, type Etat } from "./canal.js";
import * as images from "./images.js";

declare const VERSION: string;

type Reglages = { ambiance?: string; couleur?: string; luminosite?: string; palier?: string };
type Type = {
	/** Ce que fait un appui. */
	appui(r: Reglages, e: Etat): Commande | null;
	image(r: Reglages, e: Etat): string;
	/** Ce que fait un cran de molette. */
	molette?(crans: number): Commande;
	ecran?(e: Etat): { value: string; indicator: number; icon: string };
};

const VIOLET = "#8b5cf6";
const palier = (r: Reglages) => (r.palier ? Number(r.palier) : null);
/** Le réglage de la touche : « +10 », « -10 », ou une valeur précise. */
const niveau = (r: Reglages) => r.luminosite || "+10";

const TYPES: Record<string, Type> = {
	ambiance: {
		appui: (r) => (r.ambiance ? { commande: "ambiance", id: r.ambiance } : { commande: "ambiance-suivante" }),
		image: (r, e) => images.ambiance(e, r.ambiance ?? ""),
	},
	couleur: {
		appui: (r) => ({ commande: "couleur-fixe", couleur: r.couleur ?? VIOLET }),
		image: (r, e) => images.couleur(e, r.couleur ?? VIOLET),
	},
	icue: {
		appui: (_, e) => ({ commande: "suivre-icue", actif: e.ambiance !== "suivre-icue" }),
		image: (_, e) => images.icue(e),
	},
	lumieres: {
		appui: () => ({ commande: "lumieres" }),
		image: (_, e) => images.lumieres(e),
	},
	luminosite: {
		appui: (r) => (/^[+-]/.test(niveau(r)) ? { commande: "luminosite-ecart", ecart: Number(niveau(r)) } : { commande: "luminosite", valeur: Number(niveau(r)) }),
		image: (r, e) => images.luminosite(e, niveau(r)),
		molette: (crans) => ({ commande: "luminosite-ecart", ecart: crans * 5 }),
		ecran: (e) => ({ value: e.allumees ? `${e.luminosite} %` : "Éteint", indicator: e.luminosite, icon: images.iconeSoleil(e.allumees) }),
	},
	vitesse: {
		appui: (r) => (palier(r) === null ? { commande: "palier-dpi-suivant" } : { commande: "palier-dpi", palier: palier(r)! }),
		image: (r, e) => images.dpi(e, palier(r)),
		molette: (crans) => ({ commande: "palier-dpi-ecart", ecart: crans }),
		ecran: (e) => ({ value: `${e.paliers[e.palier_dpi]?.dpi ?? "?"}`, indicator: Math.round(((e.palier_dpi + 1) / Math.max(e.paliers.length, 1)) * 100), icon: images.dpi(e, null) }),
	},
	batterie: { appui: () => null, image: (_, e) => images.batterie(e) },
};

const canal = new Canal(VERSION, () => void dessinerTout());
const touches: Touche[] = [];
/** Ce que chaque touche visible montre déjà, pour ne rien renvoyer d'inutile. */
const montre = new Map<string, string>();
const reglages = new Map<string, Reglages>();

class Touche extends SingletonAction<Reglages> {
	override readonly manifestId: string;
	/** Crans tournés pendant que la demande d'avant est en route. */
	#crans = 0;

	constructor(nom: string, private readonly type: Type) {
		super();
		this.manifestId = `com.unstellary.cinnasync.${nom}`;
	}

	dessiner(a: Action<Reglages>): Promise<void> | void {
		const e = canal.etat;
		if (a.isDial() && this.type.ecran) {
			const f = e ? this.type.ecran(e) : { value: "Fermé", indicator: 0, icon: images.fermee() };
			return this.#envoyer(a.id, JSON.stringify(f), () => a.setFeedback(f));
		}
		if (a.isKey()) {
			const i = e ? this.type.image(reglages.get(a.id) ?? {}, e) : images.fermee();
			return this.#envoyer(a.id, i, () => a.setImage(i));
		}
	}

	#envoyer(id: string, quoi: string, f: () => Promise<void>): Promise<void> | void {
		if (montre.get(id) === quoi) return;
		montre.set(id, quoi);
		return f();
	}

	async #agir(a: { showAlert(): Promise<void> }, commande: () => Commande | null): Promise<void> {
		try {
			// CinnaSync vient peut-être d'être ouvert : on regarde avant de renoncer.
			if (!canal.etat) await canal.demander();
			const c = commande();
			await canal.demander(c ?? undefined);
		} catch (e) {
			streamDeck.logger.warn(String(e));
			await a.showAlert();
		}
	}

	override onWillAppear(ev: WillAppearEvent<Reglages>): Promise<void> | void {
		montre.delete(ev.action.id);
		reglages.set(ev.action.id, ev.payload.settings);
		regarder();
		return this.dessiner(ev.action);
	}

	override onWillDisappear(ev: WillDisappearEvent<Reglages>): void {
		montre.delete(ev.action.id);
		reglages.delete(ev.action.id);
	}

	override onDidReceiveSettings(ev: DidReceiveSettingsEvent<Reglages>): Promise<void> | void {
		reglages.set(ev.action.id, ev.payload.settings);
		return this.dessiner(ev.action);
	}

	override onKeyDown(ev: KeyDownEvent<Reglages>): Promise<void> {
		return this.#agir(ev.action, () => canal.etat && this.type.appui(ev.payload.settings, canal.etat));
	}

	override onDialDown(ev: DialDownEvent<Reglages>): Promise<void> {
		const nom = this.manifestId.endsWith("luminosite") ? "lumieres" : "vitesse";
		return this.#agir(ev.action, () => canal.etat && TYPES[nom]!.appui({}, canal.etat));
	}

	override onTouchTap(ev: { action: DialAction<Reglages> }): Promise<void> {
		return this.onDialDown(ev as DialDownEvent<Reglages>);
	}

	override async onDialRotate(ev: DialRotateEvent<Reglages>): Promise<void> {
		const enRoute = this.#crans !== 0;
		this.#crans += ev.payload.ticks;
		if (enRoute) return;
		// Laisse les crans d'un même geste s'ajouter : une seule demande au lieu de vingt.
		await new Promise((r) => setTimeout(r, 40));
		const crans = Math.max(-20, Math.min(20, this.#crans));
		this.#crans = 0;
		if (crans) await this.#agir(ev.action, () => canal.etat && this.type.molette!(crans));
	}

	/** Donne à la fenêtre de réglage la liste des ambiances et des vitesses. */
	override onPropertyInspectorDidAppear(_: PropertyInspectorDidAppearEvent<Reglages>): Promise<void> {
		const e = canal.etat;
		return streamDeck.ui.sendToPropertyInspector({ ambiances: e?.ambiances.map((a) => ({ id: a.id, nom: a.nom })) ?? [], paliers: e?.paliers.map((p) => p.dpi) ?? [], ferme: !e });
	}
}

async function dessinerTout(): Promise<void> {
	await Promise.all(touches.flatMap((t) => [...t.actions].map((a) => t.dessiner(a))));
}

let attente: NodeJS.Timeout | undefined;
/** Demande l'état chaque seconde quand une touche se voit, sinon toutes les dix secondes. */
function regarder(): void {
	clearTimeout(attente);
	void canal
		.demander()
		.catch(() => {})
		.finally(() => {
			clearTimeout(attente);
			attente = setTimeout(regarder, reglages.size ? 1000 : 10_000);
		});
}

for (const [nom, type] of Object.entries(TYPES)) {
	const t = new Touche(nom, type);
	touches.push(t);
	streamDeck.actions.registerAction(t);
}
void streamDeck.connect().then(regarder);
