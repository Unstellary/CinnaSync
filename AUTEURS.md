# Auteurs et licences

CinnaSync est sous **GPL-3.0-or-later** (voir `LICENSE`), parce qu'il est dérivé de projets sous cette licence.
Si l'appli est donnée ou publiée un jour, son code source doit l'être aussi.

| Projet d'origine | Auteurs | Licence | Ce qui en vient |
|---|---|---|---|
| [OpenLinkHubWindows](https://github.com/CodeCat04/OpenLinkHubWindows), commit `ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55` | CodeCat04 et contributeurs | GPL-3.0-or-later | La base de l'appli : icône, fenêtre WebView2, réglages, journal, effets lumineux |
| [OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub), commit `4bf0a064de6a4540d3480e85c2b7d1e39951d601` | Nikola Jurkovic et contributeurs | GPL-3.0-or-later | Le protocole de la clé SLIPSTREAM v2 et de la Nightsword v2 ; les effets lumineux d'origine |
| [icue-evga-sync](https://github.com/brents-org/icue-evga-sync), commit `50d560774f96ba14d274198cf3c349dba0d7ff42` | brents-org | MIT, © 2026 brents-org (texte dans `docs/LICENSE-icue-evga-sync.txt`) | Le principe du pont en lecture seule et la moyenne quadratique des couleurs |

La RAM sans iCUE passe par [PawnIO](https://pawnio.eu) de namazso (GPL-2.0-or-later) et ses modules SMBus (LGPL-2.1-or-later), livrés sans modification dans `outils/pawnio/`. La signature des barrettes Corsair et le sens de leurs LED viennent d'[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (Adam Honse, Erik Gilling, GPL-2.0-or-later).

Le plugin Stream Deck (`streamdeck/`) embarque le SDK d'Elgato ([@elgato/streamdeck](https://github.com/elgatosf/streamdeck), MIT) et ses dépendances. Leurs licences sont dans le plugin (`LICENCES-BIBLIOTHEQUES.txt`), écrites à la construction.

Le SDK iCUE (`iCUESDK.x64_2019.dll`, version 4.0.84) appartient à Corsair. Il n'est **pas** dans ce dépôt.

Corsair et iCUE sont des marques de Corsair Gaming, Inc. Ce projet n'est ni affilié à Corsair, ni approuvé par Corsair.

Le logo de Discord appartient à Discord Inc. Il ne sert qu'à montrer la touche qui ouvre Discord. CinnaSync n'est ni affilié à Discord, ni approuvé par Discord.

Le PC en 3D est affiché par [three.js](https://github.com/mrdoob/three.js) 0.188.0 (MIT, © 2010-2026 three.js authors, texte dans `docs/LICENSE-three.txt`), réduit dans `web/three.js`. Les boîtiers sont modelés pour CinnaSync (`web/pc3d.js`), d'après leurs dimensions et leur apparence ; aucun modèle ni aucune image de Corsair n'y est.

Les images des touches sont dessinées par [resvg](https://github.com/linebender/resvg) (Apache-2.0 ou MIT) et [jpeg-encoder](https://github.com/vstroebel/jpeg-encoder) (MIT ou Apache-2.0, et IJG).
