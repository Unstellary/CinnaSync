# État de CinnaSync

Mis à jour le 27/12/2026. Étape 1 en cours.

## Fait
- Base OpenLinkHubWindows reprise (commit ff8c391b), licences et auteurs dans AUTEURS.md. Dépôt privé Unstellary/CinnaSync.
- **CinnaSync-diag 0.1.0** livré et lancé par Luc sur son PC gamer : clé 2B1B trouvée, iCUE lisible. Détail dans docs/materiel-luc.md.
- Cœur : couleurs, ambiances, commande unique (JSON), annuler, faux appareils, trames de la clé et de la souris.
- Accueil avec les **vraies photos** des produits : chaque photo est séparée en produit éteint et lumière, recolorée LED par LED (`outils/photos.py`, `web/index.html`).
- **Couleurs d'iCUE en direct**, en lecture seule, quand la DLL de Corsair est à côté de l'exe (`core/src/direct.rs`).
- **Mise à jour par GitHub** (`src/maj.rs`, `publier.ps1`). Essai réel réussi sur la S30 : une 0.1.9 s'est remplacée par la 0.2.0 et a redémarré.
- La fenêtre et l'arrêt marchent sur la S30. Fenêtre fermée : 5 Mo, 0 % de processeur. Ouverte : environ 290 Mo (WebView2) et 4 % du processeur de la S30.
- 48 tests automatiques (42 pour le cœur, 6 pour l'appli).

## Pas testé
- Les couleurs en direct avec un vrai iCUE : seulement chez Luc. La S30 dit bien « iCUE ne répond pas ». À vérifier : la place des LED du K100, l'ordre des LED de la RAM et du casque.
- Le menu de l'icône près de l'horloge, à la main.
- La création du code GitHub depuis l'appli (page préremplie), et le bouton Redémarrer.
- Aucune trame n'a été envoyée à un appareil. Les tests comparent à une recopie de `transfer()` lue dans le code Go, pas au programme Go exécuté.

## Reste à faire dans l'étape 1
1. Confirmer le modèle de la souris (2B1C). Luc ne l'a qu'en sans fil : il faut demander à la clé la liste de ses appareils (`souris::demander_appareils`), **avec son accord**.
2. Pilote de la souris et pont iCUE. Rendre la main à la fermeture, à la veille et au plantage (la version finale est en `panic = "abort"` : prévoir ce cas).
3. Canal nommé, premier lancement en 3 écrans, casque dans la vue du setup (Luc a un VIRTUOSO MAX).
4. Installeur.

## Machine S30
- Installés le 27/12/2026 à la demande de Luc : Visual Studio Build Tools 2022 (C++), Inno Setup 6. Rust msvc, pour ce dossier seulement (`rustup override`).
- Aucun périphérique HID actif, pas d'iCUE.

## Décisions de Luc
- Une seule appli pour tout, intuitive et facile à prendre en main.
- Compatible Stream Deck, c'est important.
- Développement sur la S30, avec Claude Code.
- La souris n'est utilisée qu'en sans fil.
- Vrais visuels des produits, avec leurs couleurs en direct (27/12/2026).
- Appli en Rust qui se met à jour par GitHub (27/12/2026).

## À décider avec Luc
- Le dépôt reste privé, donc chaque PC a besoin d'un code GitHub en lecture seule. Le passer en public demanderait d'abord de retirer les photos de Corsair de l'exe.
- Poser la question à la clé (point 1).
- Vitesses de curseur (DPI) de la souris, à remettre en mode logiciel.
- Tant qu'iCUE garde le clavier et la RAM (étapes 1 à 3), une ambiance autre que « Suivre iCUE », la luminosité et « tout éteindre » n'agiront que sur la souris. Est-ce que ça convient ?
- Le nom définitif (« CinnaSync » est provisoire).
- La DLL du SDK iCUE : la licence de Corsair n'autorise pas à la transmettre à quelqu'un d'autre. Usage perso seulement.
