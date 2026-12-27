// Un faux Stream Deck, pour essayer le plugin sans l'appli d'Elgato ni l'appareil.
// CinnaSync doit tourner (CinnaSync.exe --demo). Usage : node essai.mjs [dossier des images]
import { spawn } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { WebSocketServer } from "ws";

const S = "com.unstellary.cinnasync.sdPlugin", U = "com.unstellary.cinnasync.", sortie = process.argv[2];
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const serveur = new WebSocketServer({ port: 0, host: "127.0.0.1" });
await new Promise((r) => serveur.on("listening", r));
const info = { application: { font: "Segoe UI", language: "en", platform: "windows", platformVersion: "10", version: "7.1.0.0" }, colors: {}, devicePixelRatio: 1, devices: [{ id: "d", name: "Essai", size: { columns: 5, rows: 3 }, type: 7 }], plugin: { uuid: U.slice(0, -1), version: "0.5.0.0" } };
const plugin = spawn(process.execPath, ["bin/plugin.cjs", "-port", serveur.address().port, "-pluginUUID", "p", "-registerEvent", "registerPlugin", "-info", JSON.stringify(info)], { cwd: S, stdio: "inherit" });
plugin.on("exit", (c) => { console.log("le plugin s'est arrêté", c); process.exit(1); });
const prise = await new Promise((r) => serveur.on("connection", r));
const vu = {}, alertes = [], messages = [];
prise.on("message", (m) => {
	const d = JSON.parse(m); messages.push(d);
	if (d.event === "setImage") vu[d.context] = decodeURIComponent(d.payload.image.replace("data:image/svg+xml,", ""));
	if (d.event === "setFeedback") vu[d.context] = d.payload;
	if (d.event === "showAlert") alertes.push(d.context);
});
await pause(300);
const envoyer = (event, ctx, action, plus = {}, settings = {}, controller = "Keypad") => prise.send(JSON.stringify({ event, context: ctx, device: "d", action: U + action, payload: { settings, controller, coordinates: { column: 0, row: 0 }, isInMultiAction: false, resources: {}, state: 0, ...plus } }));
const T = { suivante: ["ambiance"], pastel: ["ambiance", { ambiance: "pastel" }], rouge: ["couleur", { couleur: "#ff0000" }], icue: ["icue"], lum: ["lumieres"], plus: ["luminosite"], moins: ["luminosite", { luminosite: "-10" }], demi: ["luminosite", { luminosite: "50" }], dpi: ["vitesse"], dpi4: ["vitesse", { palier: "3" }], bat: ["batterie"] };
for (const [n, [a, s]] of Object.entries(T)) envoyer("willAppear", n, a, {}, s);
envoyer("willAppear", "m-lum", "luminosite", {}, {}, "Encoder");
envoyer("willAppear", "m-dpi", "vitesse", {}, {}, "Encoder");
const appui = async (n) => { envoyer("keyDown", n, T[n][0], {}, T[n][1]); await pause(250); };
const textes = (n) => (typeof vu[n] === "string" ? [...vu[n].matchAll(/<text[^>]*>([^<]*)/g)].map((x) => x[1]).join(" ") + (vu[n].includes('height="136"') ? " [actif]" : "") : vu[n] && `${vu[n].value} (${vu[n].indicator})`);
const montrer = (titre) => console.log(titre.padEnd(22), Object.keys(vu).map((n) => `${n}: ${textes(n)}`).join(" | "), alertes.length ? `ALERTES ${alertes.splice(0)}` : "");
const images = (nom) => { if (sortie) { mkdirSync(sortie, { recursive: true }); writeFileSync(`${sortie}/${nom}.html`, `<body style="background:#333;margin:12px">` + Object.values(vu).map((v) => `<span style="display:inline-block;margin:6px">${typeof v === "string" ? v : v.icon ? decodeURIComponent(v.icon.slice(19)) : ""}</span>`).join("")); } };
await pause(700); montrer("départ"); images("1");
await appui("pastel"); montrer("pastel");
await appui("suivante"); montrer("suivante");
await appui("rouge"); montrer("rouge"); images("2");
await appui("icue"); montrer("suivre icue"); await appui("icue"); montrer("retour");
await appui("lum"); montrer("éteint"); images("3"); await appui("lum");
await appui("demi"); await appui("plus"); montrer("50 puis +10");
for (let i = 0; i < 12; i++) envoyer("dialRotate", "m-lum", "luminosite", { ticks: -1, pressed: false }, {}, "Encoder");
await pause(400); montrer("molette -12 crans");
envoyer("dialRotate", "m-dpi", "vitesse", { ticks: 1, pressed: false }, {}, "Encoder"); await pause(250); await appui("dpi4"); montrer("vitesse");
const n = messages.length; await pause(3200); console.log("messages envoyés sans changement :", messages.length - n);
prise.send(JSON.stringify({ event: "propertyInspectorDidAppear", action: U + "ambiance", context: "pastel", device: "d" })); await pause(200);
console.log("fenêtre de réglage :", JSON.stringify(messages.findLast((m) => m.event === "sendToPropertyInspector")?.payload)?.slice(0, 160));
if (process.env.APRES) { console.log("(fermeture de CinnaSync)"); spawn(process.env.APRES, ["--stop"]); await pause(4000); montrer("fermé"); await appui("pastel"); montrer("appui, fermé"); images("4");
	spawn(process.env.APRES, ["--demo", "--background"], { detached: true, stdio: "ignore" }).unref(); await pause(4000); montrer("rouvert"); }
plugin.kill(); process.exit();
