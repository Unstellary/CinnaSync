# État de CinnaSync

Mis à jour le 27/12/2026. Étape 1 livrée. Étapes 2 (souris) et 3 (Stream Deck) écrites, mais **jamais essayées sur le vrai matériel**.

## Fait
- Base OpenLinkHubWindows reprise (commit ff8c391b), licences et auteurs dans AUTEURS.md. Dépôt privé Unstellary/CinnaSync.
- **CinnaSync-diag 0.1.0** livré et lancé par Luc sur son PC gamer : clé 2B1B trouvée, iCUE lisible. Détail dans docs/materiel-luc.md.
- Cœur : couleurs, ambiances, commande unique (JSON), annuler, faux appareils, trames de la clé et de la souris.
- Accueil avec les **vraies photos** des produits : chaque photo est séparée en produit éteint et lumière, recolorée LED par LED (`outils/photos.py`, `web/index.html`).
- **Couleurs d'iCUE en direct**, en lecture seule, quand la DLL de Corsair est à côté de l'exe (`core/src/direct.rs`).
- **Mise à jour par GitHub** (`src/maj.rs`, `publier.ps1`). Essai réel réussi sur la S30 : une 0.1.9 s'est remplacée par la 0.2.0 et a redémarré.
- La fenêtre et l'arrêt marchent sur la S30. Fenêtre fermée : 5 Mo, 0 % de processeur. Ouverte : environ 290 Mo (WebView2) et 4 % du processeur de la S30.
- **Réglage complet de la souris** (0.3.0) : 1 à 5 vitesses avec leur couleur, mode précision, 10 boutons sur 11 (touche, clic, son, programme, texte, macro enregistrable), couleur par zone, fréquence, veille, capteur. Tout est essayable en démo.
- **Pilote de la souris** (`core/src/pilote.rs`) : rien n'est ouvert ni envoyé avant un clic sur « Connecter ma souris ». Il lit la liste de la clé et s'arrête si la 2B1C n'y est pas. Souris rendue à la fermeture, à l'arrêt de Windows, à la veille et après un plantage du programme (`panic`).
- **Clavier, RAM, casque et tout appareil connu d'iCUE** (0.4.0) : suivent l'ambiance, ont leur propre couleur, ou se peignent touche par touche ; touches G programmables ; micro, retour de voix, surround et égaliseur du casque. Passe par le SDK d'iCUE en mode partagé. Rien n'est envoyé aux ventilos ni à la pompe, pas même une couleur.
- **Plugin Stream Deck** (0.5.0) : ambiance, ma couleur, suivre iCUE, éteindre ou rallumer, luminosité et vitesse (touche ou molette), batterie de la souris. Les touches montrent l'état réel, ou « CinnaSync fermé ». Il s'installe depuis la fenêtre (bouton « Stream Deck ») et passe par un canal nommé réservé à l'utilisateur courant. Une touche ne peut ni connecter la souris ni changer ses réglages.
- **Clavier dessiné** (0.5.2) : touches AZERTY nommées à leur vraie taille, placées par leur numéro du SDK ; bord, molette et logo à part. Remplace les carrés sur la photo (« c'est le bordel », Luc).
- **Relecture** (0.5.1) : CinnaSync relit les couleurs toutes les 2 s après les avoir envoyées. Si iCUE montre autre chose, c'est écrit sous l'appareil et dans `%APPDATA%\CinnaSync\icue.log`.
- `outils/faux-icue` : un faux iCUE compilé avec le vrai `iCUESDK.h`, pour essayer tout ça sur la S30.
- Échanges avec la clé notés dans `%APPDATA%\CinnaSync\souris.log`, sur le PC seulement.
- 73 tests automatiques (66 pour le cœur, 7 pour l'appli), dont le pilote contre une fausse clé. Les frappes simulées sont vérifiées pour de vrai (test `vraie_touche`, à lancer à la main).

## Pas testé
- Le plugin dans la **vraie appli Stream Deck** : installation, aspect sur l'appareil, molettes. Essayé seulement avec un faux Stream Deck (`streamdeck/essai.mjs`) et validé par l'outil d'Elgato.
- Le bouton Stream Deck de la Nightsword v2 : CinnaSync n'y touche pas tant que la souris n'est pas connectée ; à vérifier ensuite.
- Peindre, régler le son et suivre les touches G avec un **vrai** iCUE : seulement chez Luc. Les changements de son dépendent de ce qu'iCUE autorise pour chaque casque.
- Les couleurs en direct avec un vrai iCUE : seulement chez Luc. La S30 dit bien « iCUE ne répond pas ». À vérifier : la place des LED du K100, l'ordre des LED de la RAM et du casque.
- Le menu de l'icône près de l'horloge, à la main.
- La création du code GitHub depuis l'appli (page préremplie), et le bouton Redémarrer.
- **Toute la souris réelle** : connexion, couleurs, vitesses, boutons, changement de fréquence, réveil, veille du PC, main rendue. Aucune trame n'a été envoyée à un appareil. Les tests comparent à une recopie de `transfer()` lue dans le code Go, pas au programme Go exécuté.

## Reste à faire
1. **Retour de Luc (27/12/2026) : ni le Virtuoso Max ni la RAM** ne marchent avec la 0.5.0. Même code que le clavier, cause inconnue : lire son `icue.log`. Pistes non prouvées : option « contrôle logiciel complet » de la RAM dans iCUE, luminosité du casque à zéro (ses LED étaient noires dans le premier rapport).
1. Luc connecte sa souris et dit ce qui marche. En cas de souci : lire son `souris.log`.
2. « Tout pouvoir configurer comme Corsair, voire plus », la suite : profils (un par jeu, changés tout seuls).
3. Premier lancement en 3 écrans, installeur.
4. Hub, pompe et ventilos (étape 4) : pas sans la validation de Luc.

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
- Il remettra lui-même ses vitesses et ses boutons : on part de 400/800/1200/1600/3200, modifiables (27/12/2026).
- Tout doit pouvoir se régler comme chez Corsair, voire plus (27/12/2026).
- Les autres appareils Corsair et le Stream Deck aussi (27/12/2026).

## À décider avec Luc
- **Stream Deck en natif** (question de Luc du 27/12/2026) : possible par le protocole HID publié par Elgato, mais il faut fermer l'appli Elgato et refaire toutes les touches dans CinnaSync. Le plugin reste conseillé si d'autres plugins servent.
- Le dépôt reste privé, donc chaque PC a besoin d'un code GitHub en lecture seule. Le passer en public demanderait d'abord de retirer les photos de Corsair de l'exe.
- Les couleurs des ventilos et de la pompe, à travers iCUE : CinnaSync sait faire, mais c'est bloqué (`Genre::laisse_a_icue`) tant que Luc n'a pas dit oui.
- Le nom définitif (« CinnaSync » est provisoire).
- La DLL du SDK iCUE : la licence de Corsair n'autorise pas à la transmettre à quelqu'un d'autre. Usage perso seulement.
