// Construit le plugin et son paquet, dans sortie/. La version est celle de Cargo.toml.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";

const S = "com.unstellary.cinnasync.sdPlugin";
const { version } = JSON.parse(readFileSync("package.json", "utf8"));
const attendue = /^version = "(.+)"/m.exec(readFileSync("../Cargo.toml", "utf8"))[1];
if (version !== attendue) throw new Error(`package.json est en ${version}, Cargo.toml en ${attendue}`);
if (JSON.parse(readFileSync(`${S}/manifest.json`, "utf8")).Version !== `${version}.0`) throw new Error("manifest.json : mauvaise version");
const { metafile } = await build({
	metafile: true,
	entryPoints: ["src/plugin.ts"], outfile: `${S}/bin/plugin.cjs`, bundle: true, platform: "node", target: "node24", format: "cjs",
	define: { VERSION: JSON.stringify(version) }, legalComments: "inline", minify: false,
});
// Les licences des bibliothèques embarquées voyagent avec le plugin.
const paquets = [...new Set(Object.keys(metafile.inputs).map((f) => /.*node_modules\/(@[^/]+\/[^/]+|[^/]+)/.exec(f)?.[0]).filter(Boolean))].sort();
writeFileSync(`${S}/LICENCES-BIBLIOTHEQUES.txt`, paquets.map((p) => {
	const { name, version: v, license } = JSON.parse(readFileSync(`${p}/package.json`, "utf8"));
	const texte = ["LICENSE", "LICENSE.md", "LICENSE.txt", "license"].map((n) => `${p}/${n}`).find(existsSync);
	return `${name} ${v} (${license})\n\n${texte ? readFileSync(texte, "utf8").trim() : "Texte de licence non fourni par le paquet."}\n`;
}).join("\n----------------------------------------\n\n"));
copyFileSync("../LICENSE", `${S}/LICENSE`);
execFileSync(process.execPath, ["node_modules/@elgato/cli/bin/streamdeck.mjs", "pack", S, "--output", "sortie", "--force", "--no-update-check"], { stdio: "inherit" });
