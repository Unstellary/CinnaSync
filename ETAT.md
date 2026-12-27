# État de CinnaSync

Mis à jour le 27/12/2026. Étape 1 en cours.

## Fait
- Base OpenLinkHubWindows reprise (commit ff8c391b), licences et auteurs dans AUTEURS.md. Dépôt privé Unstellary/CinnaSync.
- **CinnaSync-diag 0.1.0** livré et lancé par Luc sur son PC gamer : clé 2B1B trouvée, iCUE lisible. Détail dans docs/materiel-luc.md.
- Cœur : couleurs, ambiances, commande unique (JSON), annuler, faux appareils, trames de la clé et de la souris. 37 tests.
- Accueil et ambiances en mode démo. Page essayée dans Edge invisible, reliée au vrai cœur : ambiances, luminosité, éteindre, annuler, fiche souris, DPI, rendre la main.

## Pas testé
- **La fenêtre et l'icône près de l'horloge n'ont jamais été lancées** : elles compilent, mais l'exe plante au démarrage avec la chaîne Rust gnu de la S30 (l'éditeur de liens GNU oublie un bloc `kernel32.dll` dans la table des imports). Trois essais, abandonné : il faut les Build Tools C++.
- Aucune trame n'a été envoyée à un appareil. Les tests comparent à une recopie de `transfer()` lue dans le code Go, pas au programme Go exécuté.
- Mémoire et processeur en fond : à mesurer avec le vrai exe.

## Reste à faire dans l'étape 1
1. Confirmer le modèle de la souris (2B1C). Luc ne l'a qu'en sans fil : il faut demander à la clé la liste de ses appareils (`souris::demander_appareils`), **avec son accord**.
2. Pilote de la souris et pont iCUE. Rendre la main à la fermeture, à la veille et au plantage (la version finale est en `panic = "abort"` : prévoir ce cas).
3. Canal nommé, premier lancement en 3 écrans, casque dans la vue du setup (Luc a un VIRTUOSO MAX).
4. Installeur.

## Machine S30
- Présents : Rust 1.100.1 (chaîne gnu), Git, gh, Node, WebView2.
- Manquent : Visual Studio Build Tools C++, Inno Setup, runtime Visual C++. Rien n'a été installé.
- Aucun périphérique HID actif : la lecture des tailles de rapport n'est vérifiée que par le rapport de Luc.

## Décisions de Luc
- Une seule appli pour tout, intuitive et facile à prendre en main.
- Compatible Stream Deck, c'est important.
- Développement sur la S30, avec Claude Code.
- La souris n'est utilisée qu'en sans fil.

## À décider avec Luc
- Installer les Build Tools C++ (et Inno Setup pour l'installeur).
- Poser la question à la clé (point 1).
- Vitesses de curseur (DPI) de la souris, à remettre en mode logiciel.
- Tant qu'iCUE garde le clavier et la RAM (étapes 1 à 3), une ambiance autre que « Suivre iCUE », la luminosité et « tout éteindre » n'agiront que sur la souris. Est-ce que ça convient ?
- Le nom définitif (« CinnaSync » est provisoire).
- La DLL du SDK iCUE : la licence de Corsair n'autorise pas à la transmettre à quelqu'un d'autre. Usage perso seulement.
