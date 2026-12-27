// Le lien avec CinnaSync : un canal nommé Windows, une ligne JSON par demande et par réponse.
import { connect, type Socket } from "node:net";
import { userInfo } from "node:os";

export type Ambiance = { id: string; nom: string; apercu: string[] };
export type Etat = {
	ambiance: string;
	ambiances: Ambiance[];
	couleur: string;
	luminosite: number;
	allumees: boolean;
	palier_dpi: number;
	paliers: { dpi: number; couleur: string }[];
	/** CinnaSync pilote la souris. */
	souris: boolean;
	batterie: number | null;
};
export type Commande = { commande: string; [champ: string]: string | number | boolean | undefined };

const DELAI = 3000;

export class Canal {
	/** `null` : CinnaSync est fermé. */
	etat: Etat | null = null;
	#prise: Socket | null = null;
	#file: Promise<unknown> = Promise.resolve();

	constructor(
		private readonly version: string,
		private readonly change: () => void,
		private readonly chemin = `\\\\.\\pipe\\CinnaSync.${userInfo().username}`,
	) {}

	/** Demande l'état, ou agit. Les demandes passent une par une, dans l'ordre. */
	demander(commande?: Commande): Promise<void> {
		const r = this.#file.then(() => this.#echanger(commande));
		this.#file = r.catch(() => {});
		return r;
	}

	async #echanger(commande?: Commande): Promise<void> {
		let reponse: { etat: Etat | null; erreur?: string };
		try {
			reponse = JSON.parse(await this.#ligne(JSON.stringify({ plugin: this.version, commande })));
		} catch (e) {
			this.#prise?.destroy();
			this.#prise = null;
			this.#poser(null);
			throw e;
		}
		this.#poser(reponse.etat);
		if (reponse.erreur) throw new Error(reponse.erreur);
	}

	#poser(etat: Etat | null): void {
		const avant = JSON.stringify(this.etat);
		this.etat = etat;
		if (JSON.stringify(etat) !== avant) this.change();
	}

	#ligne(demande: string): Promise<string> {
		return new Promise((ok, rate) => {
			const prise = this.#prise && !this.#prise.destroyed ? this.#prise : (this.#prise = connect(this.chemin).setEncoding("utf8"));
			let recu = "";
			const finir = (f: () => void) => {
				clearTimeout(minuteur);
				prise.off("data", lire).off("close", ferme);
				f();
			};
			const lire = (t: string) => {
				recu += t;
				if (recu.endsWith("\n")) finir(() => ok(recu));
			};
			const ferme = () => finir(() => rate(new Error("CinnaSync est fermé.")));
			const minuteur = setTimeout(() => finir(() => rate(new Error("CinnaSync ne répond pas."))), DELAI);
			// Sans cet écouteur, une erreur du canal arrêterait le plugin. « close » suit toujours.
			if (!prise.listenerCount("error")) prise.on("error", () => {});
			prise.on("data", lire).on("close", ferme);
			prise.write(demande + "\n");
		});
	}
}
