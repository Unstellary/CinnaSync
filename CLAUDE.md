# CinnaSync (nom provisoire)

Appli Windows de Luc : **une seule appli pour tout son matériel Corsair** (souris, ventilos, pompe, clavier, RAM), avec les couleurs synchronisées. Née parce que Corsair a séparé iCUE et le Web Hub : la Nightsword v2 n'apparaît pas dans iCUE. Gratuite, sans compte, sans pub, sans abonnement.

Le détail (étapes, protocole, interface, Stream Deck) est dans **CAHIER-DES-CHARGES.md**. L'avancement est dans **ETAT.md**. Les règles communes de `D:\work\CLAUDE.md` s'appliquent ; celles qui parlent de CurseForge et de Minecraft ne concernent pas ce projet.

## Règles de sécurité matérielle (obligatoires)
- **Jamais d'écriture de firmware**, jamais de réinitialisation d'usine, jamais d'appairage lancé tout seul.
- N'envoyer que des commandes HID documentées dans le code d'OpenLinkHub, ou par Elgato pour le Stream Deck (`docs/streamdeck-hid.md`). Pas de commande inventée ni d'essai au hasard sur un vrai appareil.
- RAM : rien d'autre que les adresses des lumières (0x58-0x5F en DDR4, 0x18-0x1F en DDR5). **Jamais 0x50-0x57** (carte d'identité des barrettes). Écrire : seulement les trames d'OpenLinkHub.
- **La pompe et les ventilos restent à iCUE** tant que l'étape 4 n'est pas validée par Luc. Un seul programme à la fois peut piloter le hub iCUE LINK.
- À la fermeture, au plantage rattrapé et à la mise en veille : rendre la main au matériel (mode matériel).
- La souris doit rester utilisable quoi qu'il arrive : mouvement, clics, molette, boutons latéraux, DPI.

## Règles d'appli
- Interface en français, sobre et violette, thème sombre ou clair, une page par catégorie.
- Légère : Luc joue avec. Rien de lourd en fond, l'interface libère sa mémoire quand on la ferme.
- Réseau : seulement `src/reseau.rs`, et seulement pour la mise à jour par GitHub (`src/maj.rs`), l'icône d'un site, prise une fois sur le site lui-même (`src/sites.rs`, demande de Luc du 28/12/2026) et l'accès donné par Discord (`src/discord.rs`, `discord.com/api/oauth2/token` seulement, demande de Luc du 28/12/2026). Aucun port ouvert, aucune télémétrie, aucun autre service sans l'accord de Luc.
- Tourne sans droits administrateur. **Seule exception, acceptée par Luc le 27/12/2026 : la RAM**, par une copie de l'appli lancée avec `--ram`, après un clic et l'accord de Windows. Luc a aussi accepté (27/12/2026, son PC gamer seulement) une tâche planifiée et une copie dans Program Files, posées par l'interrupteur « L'allumer toute seule » (`src/tache.rs`). Cette copie ne fait que la RAM et n'est jamais remplacée sans l'accord de Windows. Ne pas poser la tâche sur la S30.
- Licence : le code vient de projets **GPL-3.0**. Garder les licences et les auteurs d'origine. Dépôt public depuis le 28/12/2026 (accord de Luc) : ne rien y mettre de privé. Photos de Corsair dans l'exe (choix de Luc), jamais dans le dépôt.

## Matériel et machines
- La S30 (cette machine) n'a **ni la souris ni le hub** : on y code et on y compile, avec un mode démo.
- La Nightsword v2 est sur le PC gamer de Luc (UNSTELLARY-PC). Le hub iCUE LINK et le Titan 360 RX RGB sont sur le PC de Yujin.
- Tout essai réel est fait par Luc. Lui donner un exe prêt et des étapes courtes, à l'écran.

## Architecture
- `core/` (cinnasync-core) : tout sauf l'interface. `commandes.rs` est **la seule entrée** (`Coeur::executer`) pour la page, l'icône et plus tard le Stream Deck ; ne pas la contourner. Ambiances : `ambiances.rs` ; celles de l'utilisateur : `presets.rs`. Une famille d'appareils = un module qui respecte `appareil.rs`.
- Souris : `pilote.rs` (connexion, réglages), `lien.rs` (**seul** accès en écriture, limité aux appareils de `permis`), `souris.rs` (trames), `actions.rs`, `bascules.rs` (marche / arrêt) et `touches.rs` (boutons). Rien ne part sans `souris.pilotee`, que seul le bouton « Connecter ma souris » active.
- Sécurité : `securite.rs` (mode sans échec, note de ce qui est pris en main), `src/gardien.rs` (rend la main après un kill), `src/urgence.rs` (Ctrl + Alt + Maj + F11). Jamais de hook clavier ou souris, jamais de `SetCapture`. Rien vers la souris pendant 10 s après son retour, reprise au lancement seulement si elle était connectée (demande de Luc du 28/12/2026), 10 s après que le curseur a bougé, jamais en mode sans échec ni après un plantage. Personne depuis 5 min, ou souris sans réponse depuis 5 s : souris et clé rendues, reprises 10 s après que le curseur a bougé (`repos` dans `pilote.rs`).
- Sans iCUE : `natif.rs` (un fil par appareil), `k100.rs`, `claviers.rs` (ses cousins, une ligne par modèle) et `casque.rs` (trames). Rien ne part sans `sans_icue`, que seul l'utilisateur active, ni tant qu'iCUE.exe tourne. Mêmes noms et numéros de LED qu'iCUE, pour garder les réglages.
- RAM sans iCUE : `core/src/ram.rs` (barrettes vues par Windows, recherche, trames), `core/src/pawnio.rs` (pilote PawnIO ; n'écrit que les registres 0x31 et 0x32 des lumières), `src/ram.rs` (copie `--ram` avec les droits, qui ne reçoit que des couleurs par un canal nommé ; `/api/ram`), fichiers signés dans `outils/pawnio/`. Ne pas installer le pilote sur la S30.
- Lancement avec Windows : `src/lancement.rs`, éteint au départ, allumé seulement par un clic de l'utilisateur dans Réglages (demande de Luc du 29/12/2026).
- Appareils d'iCUE : `icue.rs` (`Icue` lit, `Controle` agit), `reglages_appareil.rs`, `touches_g.rs`. `Genre::laisse_a_icue` bloque ventilos et pompe.
- Boîtier du PC : `core/src/boitier.rs` (modèles, places, ventilos LINK) et la page Refroidissement. En 3D dans `web/pc3d.js` (`web/three.js` : construit par `outils/trois/`, ne pas le modifier). Un dessin : le hub est signalé d'après Windows, jamais ouvert.
- Stream Deck sans l'appli Elgato : `core/src/deck.rs` (le fil), `streamdeck.rs` (modèles, trames, réglages), `dessin.rs` (SVG puis JPEG, le même dessin dans la page). Rien ne part sans `stream_deck.pilote`, ni tant que StreamDeck.exe tourne. Rien qui reste dans la mémoire de l'appareil.
- Avec l'appli Elgato : `src/canal.rs` (canal nommé, liste blanche des commandes permises) et `streamdeck/` (plugin TypeScript, embarqué dans l'exe par `build.rs`). Sa version suit Cargo.toml dans `package.json` et `manifest.json`.
- Micro du casque sans iCUE : `core/src/micro.rs` (coupe et son). Spotify : `core/src/musique.rs`, par Windows seulement (ni compte, ni réseau). Icônes des touches : `core/src/symboles.rs`. Discord : `core/src/discord.rs`, par son canal local ; la demande d'autorisation ne part que d'un clic, jamais de `client_secret`.
- `diag/` : CinnaSync-diag, lecture seule (appareils ouverts sans droit d'écriture, hub jamais ouvert).
- `src/`, `web/index.html` : icône, fenêtre WebView2, page. L'exe suffit ; `--demo` : faux appareils (`CINNASYNC_CLAVIER="K70 CORE RGB"` : un autre clavier). La DLL de Corsair à côté ne sert qu'à passer par iCUE (`core/src/direct.rs`, SDK en mode partagé, jamais exclusif) ; sa licence interdit de la distribuer.
- Stream Deck à l'écran (bouton de la Nightsword) : `core/src/virtuel.rs` (état) et `src/virtuel.rs` (fenêtre Windows sans WebView2, qui ne prend jamais le clavier).
- Le code d'origine du hub, des courbes, des écrans et de l'installeur est dans le premier commit (`git show 6a637df:src/hub/mod.rs`), à reprendre à l'étape 4.

## Commandes
- `pwsh -File build.ps1` : tests, puis l'appli. `-Diag` : diagnostic et son zip dans `dist\`.
- `pwsh -File publier.ps1` : teste, compile et publie la version de Cargo.toml sur GitHub ; l'appli de Luc se met à jour toute seule. Augmenter la version avant.
- `node essai.mjs` dans `streamdeck/` : faux Stream Deck, avec `CinnaSync.exe --demo` lancé à côté.
- `python outils/photos.py` : prépare les photos des produits (à Corsair, jamais dans le dépôt).
- Essayer les commandes sans interface : exemple `core/examples/commande.rs`, avec `--direct` et `outils/faux-icue/compiler.ps1` pour un faux iCUE.
