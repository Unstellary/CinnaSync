# Stream Deck : ce que fait l'appli d'Elgato, et où en est CinnaSync

Demande de Luc du 27/12/2026 : « rajouter toutes les options que offre Elgato, sinon pas d'intérêt ».
Relevé fait le 27/12/2026 sur la version 7.6.1 (notes de version, elgato.com, docs.elgato.com). Elgato ne publie pas de liste complète des actions : il peut en manquer. [?] = pas confirmé par une page officielle lue en entier.

Fait = dans CinnaSync. Le reste est à faire, dans l'ordre des lots.

## Lot 1 : ranger
- [x] 0.9.0 : pages (20 au plus ; 10 par profil chez Elgato [?]), nom de page, page suivante, précédente, aller à une page, numéro de page
- [x] 0.9.0 : dossiers, dans des dossiers aussi ; touche retour
- [x] 0.9.0 : touches épinglées sur toutes les pages
- [x] 0.9.0 : glisser-déposer, copier (avec le contenu du dossier), coller, vider
- [ ] Sortir d'un dossier tout seul après un délai ; appui long sur Retour pour tout remonter

## Lot 2 : l'apparence
- [ ] Ses propres images : PNG, JPEG, GIF, BMP, WEBP, animées aussi ; icône du programme
- [ ] Titre : police, taille, style, couleur, haut / milieu / bas, caché
- [x] 0.12.0 : icônes, emojis, fonds en dégradé, titre en haut ou en bas
- [ ] Une image par état
- [ ] Image de fond étalée sur les touches, par page ; écran de veille (image, GIF)

## Lot 3 : les actions
- [x] Raccourci, ouvrir un programme, un fichier, un dossier ou un site, multimédia, texte tapé, macro avec pauses, ambiances et lumières
- [ ] Raccourci à deux états ; fermer un programme ; texte collé, avec Entrée
- [ ] Appui long sur un programme : rien, fermer, forcer
- [ ] Action multiple avec délais ; action multiple à deux états ; action au hasard ; appui / double appui / appui long
- [ ] Minuteur ; luminosité ; mise en veille
- [ ] Sons : lire/arrêter, superposer, recommencer, en boucle ; fondu, volume, sortie audio ; MP3, WAV, FLAC, M4A

## Lot 4 : profils et appareil
- [ ] Plusieurs profils ; changement tout seul selon le programme au premier plan ; action « changer de profil »
- [ ] Export, import, sauvegarde complète
- [ ] Veille après un temps sans appui ; rotation 0/90/180/270 (pas sur Neo, + et + XL)

## Lot 5 : molettes, bande tactile, Neo
- [ ] Molette : tourner à gauche, à droite, appuyer ; pile d'actions ; roue d'actions
- [ ] Bande tactile : toucher, appui long, glisser pour changer de page, fond
- [x] 0.10.0 : Neo, écran d'info (heure, date, page, batterie, lumières, texte), deux capteurs pour changer de page

## Lot 6 : au-delà
- [x] 0.11.0 : Stream Deck virtuel à l'écran, ouvert par le bouton Stream Deck de la Nightsword v2
- [x] 0.12.0 : Spotify (lecture en cours avec pochette, commandes), touche et petit écran du Neo
- [ ] Extensions (volume par programme, OBS, Discord, météo, horloge…)

## Les extensions de la boutique d'Elgato
Une extension est un programme à part (Node.js 24 ou 26, ou un exe) lancé avec `-port -pluginUUID -registerEvent -info` ; elle parle par WebSocket sur `127.0.0.1`.
**La boutique les chiffre** : d'après Elgato, pour « prevent unauthorized vendors from executing your plugin without your consent ». C'est obligatoire pour les nouvelles depuis le 19/01/2026 et pour les mises à jour depuis le 19/02/2026. OpenDeck confirme qu'il ne peut plus les lire. On ne contourne pas cette protection.
Restent possibles : refaire nous-mêmes les plus utiles, ou lancer celles que leurs auteurs donnent hors de la boutique (pas essayé ; il faudrait ouvrir un port local, ce que CLAUDE.md interdit aujourd'hui : accord de Luc avant).

Sources : https://docs.elgato.com/streamdeck/sdk/introduction/distribution/ , https://docs.elgato.com/streamdeck/sdk/references/websocket/plugin , https://github.com/nekename/OpenDeck/wiki/0.-Elgato-Marketplace , https://edge.elgato.com/egc/sd_content/releasenotes/7.0.0.html
