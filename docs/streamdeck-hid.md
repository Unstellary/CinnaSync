# Stream Deck en USB direct : ce que dit la doc officielle d'Elgato

Relevé le 27/12/2026 sur https://docs.elgato.com/streamdeck/hid/ (general, classic, xl, neo, plus, plus-xl, mini). Rien d'autre n'est permis. Aucune commande de firmware n'y figure.

| Modèle | PID (VID 0FD9) | Touches | Image | Rotation | Molettes, écran |
|---|---|---|---|---|---|
| Classic / MK.2 / module 15 | 006D, 0080, 00A5, 00B9 | 5x3 | 72 JPEG | 180° | |
| XL / module 32 | 006C, 008F, 00BA | 8x4 | 96 JPEG | 180° | |
| Neo | 009A | 4x2 + 2 capteurs (à la fin de la liste) | 96 JPEG | 180° | fenêtre 248x58 |
| + | 0084 | 4x2 | 120 JPEG | aucune | 4 molettes, fenêtre tactile 800x100 |
| + XL | 00C6 | 9x4 | 112 JPEG | 90° anti-horaire | 6 molettes, fenêtre tactile 1200x100 |
| Mini / module 6 | 0063, 0090, 00B3, 00B8 | 3x2 | 80 BMP | 90° horaire | |

Le premier modèle (0060) a un autre protocole, non documenté.

**Tous sauf Mini.** Nombres en petit-boutiste.
- Entrée (rapport 01, 512 octets) : `[1]` commande, `[2..3]` longueur, puis les données. Commande 00 : un octet par touche. 02 : écran (`[4]` 1 appui, 2 appui long, 3 glissé ; X `[6..7]`, Y `[8..9]`, fin X `[10..11]`, fin Y `[12..13]`). 03 : molettes (`[4]` 0 appuis, 1 rotation en octets signés, + = horaire).
- Sortie (rapport 02, 1024 octets) : `[1]` commande, `[2]` touche, `[3]` dernier morceau, `[4..5]` taille, `[6..7]` numéro du morceau, données à partir de 8. Commande 07 image de touche, 08 écran entier, 0B fenêtre. 0C partie de fenêtre : X `[2]`, Y `[4]`, largeur `[6]`, hauteur `[8]`, dernier `[10]`, numéro `[11..12]`, taille `[13..14]`, données à partir de 16.
- Réglage (rapport de fonction 03, 32 octets) : `02` logo, `05 r v b` tout l'écran, `06 touche r v b`, `08 n` luminosité 0 à 100, `0D` veille en secondes (4 octets, 0 = jamais).
- Lecture (rapport de fonction) : 06 numéro de série, 05 firmware, 08 dimensions (peu fiable selon la doc).
- À ne pas utiliser : 0D en sortie (fond d'écran), qui pourrait rester en mémoire.

**Mini.** Entrée rapport 01 : `[1..6]` touches. Image : rapport 02, `[1]` 01, `[2]` morceau, `[4]` 1 = afficher, `[5]` touche, données à partir de 16 (la doc ne dit pas comment marquer le dernier morceau). Luminosité : fonction 05, `55 AA D1 01 n`. Logo : fonction 0B, `63 00`.

Lire toutes les 50 ms. Avant de fermer, afficher le logo. La doc ne dit rien sur l'appli Elgato ouverte en même temps ni sur l'ordre des touches (dans une image).

Dessin des touches prévu : `resvg` 0.51 (SVG vers image, `text` et `raster-images`) et `jpeg-encoder` 0.7, avec les modèles de `streamdeck/src/images.ts`.

Capteurs du Neo : `06 numéro r v b` avec les numéros 8 et 9, comme `set_key_color` de python-elgato-streamdeck (MIT), https://github.com/abcminiuser/python-elgato-streamdeck . Ni la doc ni ce code ne disent lequel est à gauche.
