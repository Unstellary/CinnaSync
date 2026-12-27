# CinnaSync : cahier des charges

## 1. Ce que Luc veut
Ouvrir **une** appli, choisir une ambiance, et que tout suive : souris, ventilos, pompe, clavier, RAM. Régler la souris au même endroit. Piloter le tout depuis un Stream Deck. « Vraiment un truc intuitif et user-friendly. »

## 2. Base de départ
| Source | À quoi elle sert | Licence |
|---|---|---|
| https://github.com/CodeCat04/OpenLinkHubWindows (commit ff8c391b) | **La base de l'appli.** Rust, icône près de l'horloge, tableau de bord WebView2 qui libère sa mémoire, courbes, effets, sécurités de la pompe, installeur Inno Setup. Gère le hub iCUE LINK seulement. | GPL-3.0 |
| https://github.com/jurkovic-nikola/OpenLinkHub (commit 4bf0a064) | **Le protocole de la souris** (Go, Linux). `src/devices/slipstreamV2/`, `src/devices/nightswordv2W/` (via la clé), `src/devices/nightswordv2WU/` (en câble). | GPL-3.0 |
| https://github.com/brents-org/icue-evga-sync (commit 50d56077) | **Le modèle du pont** : lit les couleurs d'iCUE en lecture seule, environ 20 fois par seconde, et les recopie sur un autre appareil. | MIT |
| https://github.com/CorsairOfficial/cue-sdk (releases) | SDK officiel iCUE v4 (`CorsairGetDevices`, `CorsairGetLedColors`). Vérifier les conditions de redistribution de la DLL avant toute diffusion. | voir la release |

Tout ceci a été **lu, pas exécuté**. Le README de la version Windows annonce que certains morceaux (écrans LCD, LINK Adapter) n'ont pas été testés sur du vrai matériel.

## 3. Deux modes
- **Avec iCUE (par défaut).** iCUE garde le hub, la pompe, la RAM et le clavier. CinnaSync lit ses couleurs et les recopie sur la souris. Ne jamais ouvrir le hub iCUE LINK dans ce mode.
- **Sans iCUE (étape 4).** CinnaSync pilote tout. À n'activer que si iCUE est fermé, avec un écran d'explication.

## 4. Étapes. Livrer une étape, puis attendre l'accord de Luc
**Étape 1 : la souris suit iCUE.** Fini quand, sur le PC de Luc, un changement de couleur dans iCUE se voit sur la souris en moins d'une demi-seconde, et que tous ses boutons marchent normalement.
1. `CinnaSync-diag.exe` : **lecture seule**. Liste les interfaces HID Corsair (VID 1B1C : PID, usage page, usage, tailles des rapports d'entrée et de sortie), les appareils vus par le SDK iCUE et le nombre de LED. Écrit un rapport texte à côté de l'exe. N'envoie aucun changement à la souris.
2. Avec ce rapport, le pilote de la souris et le pont, plus une petite interface : interrupteur « Synchroniser », appareil iCUE à suivre, luminosité, bouton « Rendre la main à la souris ».

**Étape 2 : régler la souris.** Paliers de DPI et leur couleur, boutons, fréquence, veille, batterie visible dans l'icône. Remplace le Web Hub.

**Étape 3 : le Stream Deck** (voir 7).

**Étape 4 : se passer d'iCUE.** Hub iCUE LINK, courbes, pompe, puis clavier et RAM. Commencer sur le PC de Yujin seulement avec l'accord de Luc, et garder toutes les sécurités du projet d'origine.

## 5. Souris : ce que dit le code d'OpenLinkHub
- VID `1B1C`. Clé SLIPSTREAM v2 : PID 11035 (`0x2B1B`). Nightsword v2 en câble : PID 11036 (`0x2B1C`).
- 3 LED, 9 octets. Attention, l'ordre est **par couleur, pas par LED** : rouge = 0,1,2 ; vert = 3,4,5 ; bleu = 6,7,8.
- Écriture d'une couleur : ouvrir l'accès aux LED avec `0D 00 01`, puis `06 00` + longueur (2 octets, petit-boutiste) + 2 octets à zéro + données.
- Séquence de connexion : battement `12`, identification `1B 01` + 4 octets aléatoires, mode logiciel `01 03 00 02`. Retour au mode matériel : `01 03 00 01`.
- Batterie : `02 0F`, valeur en dixièmes de pour cent. DPI : `01 20 00` + valeur sur 2 octets. 100 à 26000.
- Battement régulier toutes les 10 s pour la clé et la souris.
- **Lire `transfer()`, `getDevices()` et `Connect()` en entier avant d'écrire du code** : l'en-tête des trames diffère entre la clé et la souris.

### Pièges à vérifier
1. **Mode logiciel = la souris perd ses réglages internes.** Le DPI et les boutons sont alors gérés par l'appli. OpenLinkHub renvoie une table de 11 boutons (`setupKeyAssignment`) et le DPI (`toggleDPI`). Avant d'activer, prévoir de remettre les boutons et le DPI de Luc, et vérifier s'il est possible d'écrire les LED sans quitter le mode matériel.
2. **Tailles des rapports.** Le code Linux utilise 64 octets pour la clé et 512 pour la souris. Windows refuse une taille fausse : utiliser les tailles données par `HidP_GetCaps`, jamais en dur.
3. **Bonne interface.** Plusieurs interfaces portent le même PID. Prendre celle du constructeur, pas celle de la souris système, que Windows verrouille.
4. **Partage.** iCUE ou un onglet Web Hub peuvent déjà parler à la clé. Détecter le conflit et l'expliquer clairement.
5. **Veille.** Ne pas empêcher la souris de s'endormir : arrêter d'écrire quand elle dort, reprendre à son réveil. Écrire seulement quand la couleur change, 20 fois par seconde au maximum.
6. **Batterie.** Mesurer si la synchro la vide plus vite et proposer un mode économe.
7. Le modèle d'OpenLinkHub s'appelle « NIGHTSWORD v2 WIRELESS SD ». Confirmer que le PID de Luc est le même avant toute écriture.

## 6. Interface
Une personne qui n'y connaît rien doit y arriver sans mode d'emploi.
- **Accueil** : une vue simple du setup, avec chaque appareil dans sa couleur réelle, son état et sa batterie. Un clic ouvre ses réglages.
- **Ambiances** : de grandes vignettes. Un clic applique à tout. « Suivre iCUE » est la première.
- **Un interrupteur général** pour éteindre toutes les lumières, et une luminosité commune.
- Chaque changement se voit tout de suite, avec **Annuler**. Pas de bouton « Appliquer » caché.
- Pas de jargon : « Vitesse du curseur (DPI) », « Fréquence », avec une phrase d'aide.
- Les messages d'erreur disent quoi faire : « iCUE est fermé : ouvre-le ou choisis une couleur fixe. »
- Premier lancement en 3 écrans : appareils trouvés, activer le SDK dans iCUE (Réglages > Général), choisir une ambiance.
- Icône près de l'horloge : ambiances, tout éteindre, batterie, quitter.
- Un **mode démo** avec de faux appareils, pour travailler l'interface sur la S30.

## 7. Stream Deck
À prévoir dans l'architecture **dès l'étape 1**, même si le plugin arrive à l'étape 3.
- Le cœur de l'appli expose toutes ses actions par une commande interne unique, que l'interface, l'icône et le plugin utilisent tous.
- Communication locale par **canal nommé Windows** (`\\.\pipe\...`), réservé à l'utilisateur courant. Pas de port réseau.
- Plugin officiel : SDK `@elgato/streamdeck`, TypeScript, Node.js 24 et Stream Deck 7.1 ou plus récents. Doc : https://docs.elgato.com/streamdeck/sdk/
- Actions : changer d'ambiance, tout éteindre ou rallumer, luminosité (touche et molette), couleur fixe, palier de DPI, batterie de la souris affichée sur la touche, suivre iCUE oui/non.
- Les touches affichent l'état réel et la bonne couleur. Si CinnaSync est fermé, elles l'indiquent au lieu de ne rien faire.
- Regarder ce que fait le bouton Stream Deck de la Nightsword v2, sans casser son usage dans l'appli Elgato.

## 8. Technique
- Rust, en gardant l'architecture de la base : cœur léger toujours actif, interface ouverte à la demande.
- Un module par famille (souris, hub, SDK iCUE, ambiances, commandes, canal nommé), derrière une interface commune, pour ajouter un appareil sans toucher au reste.
- Tests automatiques sur la construction des trames (comparées au code d'OpenLinkHub), l'ordre des couleurs et la moyenne des couleurs. Le transport HID est remplaçable par un faux.
- Mesurer la mémoire et le processeur en fond, et noter les chiffres dans ETAT.md.
