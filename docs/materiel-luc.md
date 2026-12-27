# Matériel de Luc, d'après CinnaSync-diag 0.1.0 (27/12/2026, UNSTELLARY-PC)

Windows 10.0.26300, iCUE 5.54.46. Lecture seule, rien n'a été envoyé.

| Appareil | PID | Interface de commande | Écoute | Rapports (numéro compris) |
|---|---|---|---|---|
| Clé SLIPSTREAM v2 | 2B1B | interface 1, FF42/0001, rapport 0 | interface 2, FF42/0002 | 65 en entrée et en sortie |
| Clavier K100 RGB | 1B7C | interface 1, FF42/0001 | interface 2 | 1025 |
| Casque VIRTUOSO MAX | 2A02 | interface 4, FF42/0001 | interface 4 | 64 |
| Nightsword v2 | 2B1C attendu | sans fil seulement, par la clé (Luc, 27/12/2026) | | |

- La clé correspond à OpenLinkHub (interface 1 pour les commandes, 2 pour l'écoute, 64 octets + 1).
- Par la clé, Windows n'accepte que 65 octets, alors qu'OpenLinkHub en écrit 513 pour la souris. La trame de couleur en fait 19 : elle tient.

| Vu par le SDK iCUE | Type | LED | Lecture la plus lente |
|---|---|---|---|
| VENGEANCE RGB PRO | RAM | 20 | 0,9 ms |
| DOMINATOR PLATINUM RGB | RAM | 24 | 2,0 ms |
| K100 RGB | clavier | 174 | 2,7 ms |
| VIRTUOSO MAX WIRELESS | casque | 6 (noires pendant la lecture) | 0,7 ms |

La souris n'est pas dans iCUE, comme prévu.

Luc n'utilise pas la souris en câble. Son modèle est confirmé par son journal (0.5.2) : la clé donne bien la 2B1C.

Relevé par la 0.5.2 : K100, 174 LED (111 touches, 6 G, 44 de bord, 13 divers), autant que dans OpenLinkHub ; casque, sons en lecture seule dans iCUE ; RAM, iCUE ne liste plus que la DOMINATOR.
