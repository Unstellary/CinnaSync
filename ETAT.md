# État de CinnaSync

Mis à jour le 29/12/2026. Dernière version publiée : **0.18.3** (fuite de threads de la musique, à confirmer chez Luc ; 0.18.2 : PC en 3D, à voir par Luc ; personne pour l'instant pour essayer avec un boîtier Corsair et un hub, Luc le dira plus tard ; 0.18.1 : vue du boîtier, RAM qui repart seule, à essayer par Luc ; 0.18.0 : lancement avec Windows, à essayer par Luc ; 0.17.2 : RAM de deux modèles, à essayer par Luc ; 0.17.1 : souris bloquée, voir plus bas ; logo Discord ; vrai motif quand la RAM est refusée ; 0.17.0 : pings Discord, mise à jour plus solide ; 0.16.4 : la souris se reconnecte toute seule au lancement, à essayer par Luc). À essayer par Luc sur son matériel : le correctif de la souris (0.13.1), les macros et les titres japonais (0.14.0), Discord (0.15.0).

## Blocage du 28/12/2026 (0.13.1, publiée le 28/12/2026 à la demande de Luc)
Chez Luc vers 1h10 : souris figée, Alt+Tab mort jusqu'à la fermeture de l'appli. Cause **probable, pas prouvée** (aucun journal du moment).
- Souris : reprise en mode logiciel dès son rallumage, alors qu'OpenLinkHub attend 10 s (`connectDelay`) ; réglages redits sans pause après un silence ; un seul essai pour rendre la main. Maintenant : 10 s de calme après tout retour (rallumage, réveil, veille du PC, clé rebranchée), 2 s entre deux reprises, abandon après 8 silences en une minute, trois essais pour rendre la main.
- Alt+Tab : une touche simulée restait enfoncée si la souris se taisait. Maintenant tout est relâché dès qu'elle se tait, à la fermeture et après un kill. Plus de `SetCapture` dans le panneau à l'écran. Aucun hook dans l'appli.
- **Gardien** (`src/gardien.rs`) : petit processus qui rend la main si l'appli est tuée. La note `en-main.txt` (`core/src/securite.rs`) dit à qui ; le lancement suivant s'en sert aussi.
- **Arrêt d'urgence** : Ctrl + Alt + Maj + F11 (`src/urgence.rs`, `RegisterHotKey`). **Mode sans échec** : Réglages, ou `--sans-echec`.
- Reprise au lancement : coupée dans la 0.13.1, **remise dans la 0.16.4 à la demande de Luc**. Si la souris était connectée, elle est reprise 10 s après que le curseur a bougé. Un clic reste nécessaire après un arrêt d'urgence, le mode sans échec ou un vrai plantage (le gardien le note ; une « Fin de tâche » ne compte pas).
- Journaux datés, cinq gardés (`souris.1.log` à `souris.5.log`), avec les boutons et les départs et retours de la souris.
- Essayé sur la S30 sans matériel : fermeture, kill, relance, arrêt d'urgence, mode sans échec. **Reste l'essai de Luc sur la vraie souris.**

## Troisième blocage, 29/12/2026 à 2h26 (0.16.4, retouché dans la 0.17.1)
- Lancement et mise à jour automatiques (0.16.4 vers 0.17.0) réussis chez Luc ; repos de 5 min réussi trois fois dans la soirée.
- En 7 h, quatre silences de la souris. À 21h12, 1h19 et 1h33 : liaison coupée moins d'une seconde, reprise 10 s après. À 2h26 : elle bougeait et cliquait encore, mais n'obéissait plus ; Luc a dû l'éteindre et la rallumer.
- Cause **pas prouvée** : trame de couleur identique à celles d'OpenLinkHub (qui en envoie jusqu'à 25 par seconde, nous 5), aucune lenteur avant, batterie correcte.
- Pendant ce blocage, CinnaSync reprenait et rendait la clé toutes les 17 s. Maintenant il attend 10, 30 puis 60 s, la clé restant sur ses réglages internes, et la page dit de l'éteindre et de la rallumer.
- À essayer par Luc : une soirée avec une couleur fixe sur la souris (donc presque aucun envoi). Plus de coupure = les couleurs animées sont en cause.
- Casque : 27 extinctions en 8 h, souvent pile 5 min après l'allumage. Sans doute sa propre mise en veille, réglable dans sa page.

## Deuxième blocage, 28/12/2026 (corrigé dans la 0.16.0, pas encore validé par Luc)
Curseur figé à 14h33, avec la 0.15.0. Cette fois le journal existe (`souris.1.log`) :
- Dernier clic à 5h13. Les couleurs (jusqu'à 20 par seconde) ont continué, la souris n'a pas dormi. À 8h06 elle a perdu sa clé et n'est revenue qu'à 14h33, la clé étant restée en mode logiciel. Arrêt d'urgence réussi en 2 s.
- Deux autres coupures d'une seconde la même nuit (4h09, 4h23), et une dans le journal de la 0.13.0 : le correctif de la 0.13.1 ne visait donc sans doute pas la bonne cause. Pourquoi la liaison tombe n'est **pas prouvé**.
- Maintenant : 5 couleurs par seconde au plus ; souris et clé rendues après 5 min sans personne, après 5 s sans réponse, et au réveil du PC ; reprises seulement 10 s après que le curseur a bougé, donc quand la souris marche. Pendant le repos, ses propres lumières et boutons.
- Journaux : lenteurs de la souris notées, battements du clavier et du casque retirés (le journal était plein en 6 h).
- **Premier essai réel réussi** (0.16.0, 28/12, 15h34) : rendue après 5 min, curseur bougé 1 min 49 plus tard, reprise 10 s après, clics reçus, aucun envoi sans réponse. Reste à voir : une nuit entière.
- Éclairci : la session de 14h35 s'arrête net à 14h38, sans « main rendue » ni « se ferme ». Luc a coupé CinnaSync par erreur, puis l'a relancé (pas de redémarrage du PC). Sans doute « Fin de tâche » (déduit du journal). Relu : dans ce cas le gardien rend la souris, sinon le lancement suivant ; rien à corriger.
- **RAM qui repart seule** (0.18.1, demande de Luc du 29/12/2026) : cause probable chez lui, pas encore confirmée : la copie de Program Files date d'avant les deux modèles, et le clic manuel ne la réparait pas. Maintenant, un clic sur « Allumer ma RAM » ou « Réessayer » (avec l'accord de Windows) la remet à jour si la tâche est posée. Au démarrage, 12 essais sur dix minutes au lieu de 3 en 45 secondes. Si « L'allumer toute seule » est éteint chez lui, il doit l'allumer une fois.
- **Fuite de threads** (0.18.3, publiée ; à confirmer chez Luc). 25 392 threads et 176 876 poignées après 22 h sur son PC, dont 24 577 partis de `shcore.dll`, presque tous en attente d'une réponse de Windows, pendant que `musique.log` notait des délais expirés : c'est `musique.rs`, qui redemandait la liste des lecteurs et le morceau toutes les 600 ms. Pas reproduit sur la S30. Maintenant : liste gardée 10 min, morceau relu quand Windows annonce un changement (sinon une fois par minute), jamais deux fois la même demande en attente, et un frein : au-delà de 400 threads, plus aucune demande jusqu'au prochain lancement, la fenêtre de Spotify prend le relais (noté dans `musique.log`). Pourquoi Windows ne répond pas chez Luc : inconnu. Vérifier avec `outils/threads.ps1` (lecture seule).
- **PC en 3D** (0.18.2, demande de Luc du 29/12/2026, « les vrais modèles 3D ») : 26 boîtiers modelés d'après leurs dimensions et les photos des guides Corsair, façade par façade ; ventilos, pompe, tuyaux et radiateur en relief. On tourne, on zoome, on clique un ventilo, noir ou blanc (olive pour le WARTHOG), PC ouvert ou fermé, plan à plat gardé. Se dessine seulement quand la page est regardée. Carte mère, carte graphique et mémoire sont génériques ; la vitesse des pales est décorative. Essayé dans la vraie appli en démo sur la S30 (58 images par seconde).
- **Vue du boîtier** (0.18.1, demande de Luc du 29/12/2026 ; lui n'a pas de hub, Yujin si) : page Refroidissement, toujours visible. 21 entrées de boîtiers Corsair (`core/src/boitier.rs`), places de ventilos dépliées autour du boîtier, ventilos iCUE LINK à poser et nommer, sens de l'air, refroidisseur à eau. Le nombre de places est vérifié. Hub signalé d'après Windows, **jamais ouvert** ; la couleur montrée vient d'iCUE s'il tourne. Essayé au banc de la page seulement.
- Boîtiers laissés de côté, faute de places de ventilos sûres : 1000D, 5000T, 220T, 275R, 280X. FRAME 5000D : longueur et hauteur (542 et 556) données dans les deux sens par Corsair, sans effet sur les places. 5000X rangé avec le 5000D, places déduites du même châssis.
- **À demander à Luc, rien de commencé** : lire tout seul la liste des ventilos sur le hub. OpenLinkHub ne la lit qu'après être passé en mode logiciel, donc en prenant la main une ou deux secondes, pompe comprise. Puis le pilotage (étape 4).
- **Lancer CinnaSync avec Windows** (0.18.0, demande de Luc du 29/12/2026) : interrupteur dans Réglages > Démarrage, **éteint tant que Luc ne clique pas** (il avait fait retirer le lancement automatique le 28/12). `src/lancement.rs` : entrée ordinaire de l'utilisateur (`Run`), sans droits, sans fenêtre. Suit l'exe s'il est déplacé, et montre « éteint » s'il l'a été dans Windows. À vérifier chez lui : PC allumé, session ouverte, clavier et Stream Deck marchent seuls ; la souris attend 10 s après le premier mouvement, comme à chaque lancement.
- **Pings Discord** (0.17.0, demande de Luc ; logo de Discord sur la touche depuis la 0.17.1, à sa demande) : la touche « Discord et tes pings » montre combien et de qui (`NOTIFICATION_CREATE`, droit `rpc.notifications.read`) ; un appui ouvre Discord sur le message (`SELECT_TEXT_CHANNEL`). Discord ne dit pas quand un message est lu : le compteur repart à zéro quand il passe devant. Le texte du message n'est jamais gardé. Déjà connecté : cliquer une fois sur « Autoriser les pings ». Si Discord refuse ce droit, le reste marche comme avant. Essayé avec un faux Discord seulement, **pas encore avec le vrai**.
- **Mise à jour 0.16.2 vers 0.16.4 ratée chez Luc** (28/12, « fichier introuvable », erreur 2) : l'exe déplacé ou supprimé pendant que l'appli tournait, ou le nouveau retiré par l'antivirus ; pas encore su. Corrigé pour la suite (`remplacer` dans `src/maj.rs`), mais une 0.16.2 doit être remplacée à la main.
- **Spotify réglé en le relançant** (Luc, 28/12) : pochette et « suivant » étaient perdus, au clavier aussi. Spotify s'était donc détaché des commandes de lecture de Windows ; pourquoi, on ne sait pas. Dans cet état, la voie par la fenêtre donne le titre, mais « suivant » n'a pas marché avec le vrai Spotify. Si ça revient : lire `musique.log` avant de relancer. Idée proposée à Luc : l'appli dit « Relance Spotify » dans ce cas.
- **0.16.2** : si Windows ne reconnaît pas Spotify (absent, ou sans nom de programme, panne signalée chez spytify), CinnaSync passe par sa fenêtre (`fenetre_spotify.rs`) : titre, artiste, pause, suivant, précédent ; ni pochette, ni aléatoire, ni répéter. Essayé contre `outils/faux-spotify`, pas contre le vrai.
- Spotify « Rien ne joue » alors qu'il jouait (Luc) : cause **inconnue**. Une demande à Windows ne peut plus bloquer le fil (3 s au plus), et `musique.log` note ce que Windows répond, sans titre ni artiste.

## Fait
- Base OpenLinkHubWindows reprise (commit ff8c391b), licences et auteurs dans AUTEURS.md. Dépôt Unstellary/CinnaSync, public depuis le 28/12/2026 (accord de Luc).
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
- 170 tests automatiques (157 pour le cœur, 13 pour l'appli), dont le pilote contre une fausse clé. Les frappes simulées sont vérifiées pour de vrai (test `vraie_touche`, à lancer à la main).

- **Souris réelle** (journal de Luc, 0.5.2) : la clé donne bien la 2B1C, mode logiciel accepté, batterie lue (91 %), main rendue à la fermeture. Reste à savoir si couleurs, boutons et vitesses font ce qu'il faut.
- **Sans iCUE** (0.6.0) : le K100 (1B7C) et le VIRTUOSO MAX (2A02) pilotés directement, trames d'OpenLinkHub (`core/src/k100.rs`, `casque.rs`, fil dans `natif.rs`). Lumières touche par touche, touches G, molette = volume, cadenas = touche Windows coupée, réduction de bruit, retour de voix, veille, batterie. Rien ne part sans le bouton « Me passer d'iCUE », ni tant qu'iCUE.exe tourne. Échanges dans `%APPDATA%\CinnaSync\sans-icue.log`.
- **Nouvelle interface** (0.6.0) : catégories à gauche, une page par catégorie, thème sombre ou clair, plus violet et plus sobre.
- **Couleur du produit** (0.6.0) : K100 doré (Midnight Gold, proposé d'office) ou noir, VIRTUOSO MAX carbone ou argent. Elle se choisit dans l'onglet Lumières : ni le protocole d'OpenLinkHub ni le SDK d'iCUE ne la donnent.
- **Stream Deck, pages et dossiers** (0.9.0) : voir `docs/streamdeck-parite.md`. L'endroit affiché (`Lieu`) vit dans `core/src/deck.rs` et n'est pas enregistré ; une touche de navigation agit sans attendre le cœur. Les anciens réglages deviennent la première page. Dans un dossier, la touche 1 est toujours « Retour ».
- **Presets** (0.10.0, `core/src/presets.rs`) : bouton « Créer un preset » ; nom, 1 à 8 couleurs, mouvement (immobile, défile, respire, fondu, nuages), vitesse, aperçus animés. Un preset est une ambiance comme les autres : menu de l'icône, touches, plugin. 40 au plus. Supprimé, il laisse ses touches sans effet.
- **Stream Deck Neo** (0.10.0) : le modèle de Luc. Petit écran (heure, date, page, batterie de la souris, lumières, texte ; une ou deux moitiés) et capteurs = page précédente / suivante, ou sortir du dossier. La démo montre un Neo.
- **Japonais, coréen, chinois** (0.14.0, signalé par Luc en photo) : des carrés sur le vrai petit écran, car seule Segoe UI était chargée. Polices de secours de Windows dans `core/src/dessin.rs`, lues au besoin. Images d'essai : exemple `ecran_musique`.
- **Discord en direct** (0.16.0, demande de Luc : « fais comme Elgato », les raccourcis de la 0.15.0 sont retirés). Canal local de l'appli Discord (`core/src/discord.rs`), accès gardé chiffré (`src/discord.rs`). Micro, casque, parler, se taire, quitter le vocal, ouvrir ; la touche montre le vrai état. Discord n'ouvre ça qu'au propriétaire de l'application et à ses testeurs (50 au plus) : l'application CinnaSync est créée sur le compte Discord de Luc (28/12/2026, Public Client, son numéro public est dans `APPLI`), donc depuis la 0.16.1 il n'y a plus qu'un bouton « Connecter » (demande de Luc). Yujin et les autres : à ajouter un par un dans App Testers, sur le site de Discord ; ouvrir à tous demande l'accord de Discord. **Validé par Luc avec le vrai Discord le 28/12/2026 (« impec »).** Ensuite possible : rejoindre un salon, volume de chaque personne, volume du micro. Caméra, partage d'écran et soundboard : absents de la doc de Discord.
- **Plantage rare corrigé** (0.15.0) : le bouton micro du casque pouvait fermer COM pendant que la musique s'en servait (`core/src/com.rs`). Depuis la 0.12.0. Reproduit 7 fois sur 304, puis 0 sur 304.
- **Macros** (0.14.0, demande de Luc) : clics dans les macros, étapes « Maintenir », et trois façons de lancer : une fois, tant qu'on appuie, marche / arrêt (`core/src/bascules.rs`). Vaut aussi pour une touche (Z + D) ou un clic seul. L'enregistreur prend les clics. Sécurités : tout s'arrête au changement de fenêtre, à la veille, à la fermeture, à l'arrêt d'urgence ou si le bouton change de rôle ; Alt et Windows ne peuvent pas être maintenues ; après un kill, le gardien relâche toutes les touches. La veille de la souris ne l'arrête pas.
- **Icônes des sites** (0.14.0, demande de Luc) : une touche « Site web » prend l'icône du site une fois, sur le site lui-même, puis la garde dans `%APPDATA%\CinnaSync\sites`. 12 vrais sites essayés, CurseForge compris.
- **Mêmes touches que sur le bureau** (0.14.0, demande de Luc) : le Stream Deck à l'écran peut montrer les touches et la page du vrai.
- **Les autres claviers sans iCUE** (0.13.0, demande de Luc) : K70 CORE (et SE), K70 CORE TKL (et WIRELESS en câble), K70 PRO, K70 MAX, K70 PRO TKL, K70 RGB TKL, K70 PRO MINI, K65 RGB MINI, K65 PRO MINI, K65 PLUS WIRELESS et K100 AIR en câble. Reconnus au branchement par leur numéro ; un seul langage, une ligne par modèle dans `core/src/claviers.rs`. Aucun rôle de touche envoyé. K70 CORE en photo, cinq couleurs : noir, gris, blanc SE, Sakura et Sakura de nuit ; les autres sont dessinés. Un appareil Corsair branché mais pas géré est nommé avec son numéro (Réglages, et page vide).
- **Son du bouton micro du casque** (0.12.0, demandé par Luc) : deux notes qui descendent quand le micro se coupe, qui montent quand il se rallume ; aucun, doux, normal ou fort, page Casque. Sans iCUE seulement : c'est CinnaSync qui coupe le micro (`core/src/micro.rs`). Pas essayé sur le vrai casque.
- **Batterie de la souris** (0.12.0, signalée par Luc) : elle s'effaçait dès que la souris dormait, et « ? » ne disait pas pourquoi. Maintenant la dernière valeur reste, en gris, et sans valeur le petit écran dit « À connecter » ou « Introuvable », avec le bouton pour connecter juste dessous.
- **Spotify** (0.12.0) : « Lecture en cours » avec pochette, titre et artiste, sur une touche ou sur le petit écran du Neo ; lecture, suivant, précédent, aléatoire, répéter, ouvrir. Sans compte ni réseau : c'est Windows qui dit ce qui joue (`core/src/musique.rs`). Luc l'a vu marcher sur son PC (pochette, titre, artiste). 0.12.1 : deux fois la même chose sur le petit écran prend toute la largeur, et la musique a plus de place que le reste. Titres likés et playlists demanderaient un compte et le réseau : accord de Luc avant.
- **Allure des touches** (0.12.0) : 42 icônes dessinées pour CinnaSync (`core/src/symboles.rs`), emojis de Windows, fonds en dégradé, titre en haut ou en bas, dossiers blancs avec leur symbole.
- **Stream Deck à l'écran** (0.11.0) : le bouton Stream Deck de la Nightsword v2 ouvre un panneau de touches sous le curseur, avec ses propres pages. Six grilles, taille, place fixe ou non, fermeture après une touche. Essayé pour de vrai sur la S30 en démo : ouverture, clic, déplacement, clic droit, clavier jamais pris.
- **Les deux Stream Deck synchronisés** (0.14.0, demande de Luc) : interrupteur « Mêmes touches que sur le bureau » pour celui de l'écran. Mêmes touches et même grille des deux côtés, et il suit la page du bureau. Éteint, il retrouve ses propres touches.
- **LED des capteurs du Neo** (0.11.0) : suivent l'ambiance, ont leur couleur ou s'éteignent. Commande documentée par Elgato pour colorer une touche, numéros 8 et 9 d'après python-elgato-streamdeck.
- **Bibliothèque d'actions** (0.11.0) : rayons, icônes, recherche, glisser sur une touche. La même pour les touches du Stream Deck, les boutons de la souris et les touches G.
- **Un seul exe** (0.11.0, demande de Luc) : la DLL du SDK n'est plus nécessaire. Sa licence (EULA de cue-sdk) ne permet pas de la distribuer : ne jamais l'embarquer.
- **Rendu réaliste** (0.8.3, clavier refait en 0.9.0) : Luc trouvait que l'écran ne montrait pas le vrai rendu. Chaque appareil est en photo éclairée dans sa page (`vitrine`). Son verdict : souris et casque « impec », ne plus y toucher ; le clavier dessiné était « atroce ». Le K100 est donc sa vraie photo, avec les touches françaises de la photo du noir posées sur le châssis doré (`greffe` dans `outils/photos.py`). Le dessin ne sert plus qu'aux autres claviers. Les couleurs passent par `vu()` : une LED faible paraît plus claire à l'œil que le même nombre à l'écran.
- **Nébuleuse** (refaite en 0.8.2, `core/src/nebuleuse.rs`) : Luc trouvait l'ancienne fixe et sans intérêt. De vrais nuages, d'après la place de chaque lumière, qui dérivent, se déforment et ne se répètent pas ; un test vérifie qu'aucune touche ne saute. Aperçu en images : exemple `nebuleuse`.
- **RAM sans iCUE** (0.6.2 puis 0.7.0) : la page RAM montre les barrettes vues par Windows. « Allumer ma RAM » installe le pilote signé PawnIO (accord de Windows demandé), cherche les barrettes, puis leur envoie les couleurs. Elles suivent l'ambiance, ont leur propre couleur ou se peignent LED par LED. À refaire à chaque démarrage de CinnaSync. Résultat de la recherche dans `%APPDATA%\CinnaSync\ram.json`. **Chez Luc, la 0.6.2 a installé le pilote et trouvé ses 2 barrettes sur 2** : DOMINATOR PLATINUM RGB, DDR4, CMT16GX4M2C3600C18 (un seul modèle, pas deux kits).
- **Stream Deck sans l'appli Elgato** (0.8.0) : bouton « Utiliser avec CinnaSync », grille de touches réglable, dessinée pareil dans la page et sur l'appareil, luminosité, nom de touche au choix. Actions : les mêmes que la souris et les touches G, plus une ambiance précise. Modèles : 15 touches, XL, Neo, + et + XL (reconnus tout seuls). Message si l'appli Elgato est ouverte. Logo remis à la fermeture, à la veille et après un plantage.
- **RAM allumée toute seule** (0.8.1) : interrupteur sur la page RAM. Une question de Windows, une fois : copie dans `Program Files\CinnaSync\CinnaSync-RAM.exe` et tâche « CinnaSync RAM », sans déclencheur, que seul un administrateur peut changer. CinnaSync la lance à son démarrage, si « Me passer d'iCUE » est allumé et iCUE fermé. L'éteindre retire tout. Si le protocole change (`PROTOCOLE` dans `src/ram.rs`), l'appli demande d'éteindre et rallumer l'interrupteur.

## Pas testé
- **Aucun des claviers ajoutés en 0.13.0 sur un vrai appareil** : trames comparées à la lecture du code d'OpenLinkHub, avec un faux lien. À vérifier : le clavier tape, les couleurs sont sur les bonnes touches, la molette règle le volume. Le K70 CORE SE est supposé porter un des trois numéros du K70 CORE.
- **Spotify** (0.12.0) : boutons de lecture, aléatoire, ouverture quand il est fermé.
- **Le bouton Stream Deck de la vraie Nightsword** (0.11.0) : ouvre-t-il bien le panneau ? En jeu plein écran exclusif, Windows peut cacher le panneau.
- **Les deux LED du vrai Neo** (0.11.0).
- **La tâche planifiée pour de vrai** (0.8.1) : Windows accepte sa définition (relecture sans installer), mais elle n'a jamais été posée ni lancée. À vérifier chez Luc.
- **Le Stream Deck natif sur un vrai appareil** (0.8.0) : trames tirées de la doc d'Elgato et essayées avec un faux. À vérifier chez Luc : images à l'endroit, touches dans le bon ordre (la doc n'en dit rien), appuis.
- **Les couleurs de la RAM sur de vraies barrettes** (0.7.0) : trames comparées à OpenLinkHub, canal essayé avec un faux bus. À vérifier chez Luc : elles s'allument, dans le bon sens (haut et bas), et reprennent après une mise en veille du PC. À la fermeture, elles gardent leur dernière couleur : aucune commande connue ne les rend à leur effet d'origine.
- **Tout le « sans iCUE » sur le vrai clavier et le vrai casque.** Testé contre un faux lien seulement. À vérifier en premier : le clavier tape normalement, la molette règle le volume, le bouton micro du casque coupe bien le micro (CinnaSync coupe celui de Windows, comme OpenLinkHub sous Linux).
- Le plugin dans la **vraie appli Stream Deck** : installation, aspect sur l'appareil, molettes. Essayé seulement avec un faux Stream Deck (`streamdeck/essai.mjs`) et validé par l'outil d'Elgato.
- Le bouton Stream Deck de la Nightsword v2 : CinnaSync n'y touche pas tant que la souris n'est pas connectée ; à vérifier ensuite.
- **Neo** (0.10.0) : l'image du petit écran à l'endroit, et quel capteur est à gauche (la doc d'Elgato ne le dit pas : supposé le premier).
- Peindre, régler le son et suivre les touches G avec un **vrai** iCUE : seulement chez Luc. Les changements de son dépendent de ce qu'iCUE autorise pour chaque casque.
- Les couleurs en direct avec un vrai iCUE : seulement chez Luc. La S30 dit bien « iCUE ne répond pas ». À vérifier : la place des LED du K100, l'ordre des LED de la RAM et du casque.
- Le menu de l'icône près de l'horloge, à la main.
- La création du code GitHub depuis l'appli (page préremplie), et le bouton Redémarrer.
- **Souris réelle** : couleurs, vitesses, boutons, changement de fréquence, réveil, veille du PC. Les tests comparent à une recopie de `transfer()` lue dans le code Go, pas au programme Go exécuté.

## Reste à faire
Claviers, plus tard : barre lumineuse du haut des K70 PRO et MAX, bord du K70 PRO MINI, sans-fil par clé, anciens modèles (K70 LUX, MK.2, K95… : autre langage), K55, K57 et K60.

Demandes de Luc des 27 et 28/12/2026, dans cet ordre :
0. Photos des produits téléchargées seulement pour les appareils branchés (le traitement d'image est commencé, jamais compilé : branche `photos-a-la-demande`).
1. **Volume par appli** (Discord compris).
   - **Discord pour tout le monde** : la doc réserve `rpc.voice.*` aux « approved partners », sans formulaire ni critères. Décision de Luc (28/12/2026) : on garde le vrai compte, **pas** de mode qui couperait Discord par Windows. 50 testeurs au plus ; Yujin est invitée (en attente de son accord). Texte de demande à Discord donné à Luc, qui l'enverra s'il veut.
2. Cliquer sur la photo de la souris pour choisir un bouton (« que tout soit bien visuel »).

Avant ça :
1. Luc essaie « Me passer d'iCUE ». En cas de souci : lire son `sans-icue.log`.
1. **Stream Deck natif, la suite**, après l'essai de Luc : pages et dossiers de touches, images à soi, icône du programme à ouvrir, molettes et écran du +, capteurs du Neo, touches qui montrent la batterie ou l'heure. Mini et tout premier modèle : la doc d'Elgato ne suffit pas.
1. **RAM, deux modèles mélangés** (0.17.2, demande de Luc du 29/12/2026) : à essayer chez lui. Il a une VENGEANCE RGB PRO (DIMM 0) et deux DOMINATOR PLATINUM RGB (DIMM 1). `demeler` (`core/src/ram.rs`) déduit qui est où du nom des emplacements, des adresses qui répondent et de l'ancien `ram.json` (ses DOMINATOR à 0x5A et 0x5B, donc numérotation A0 B0 A1 B1) ; au moindre doute, rien n'est envoyé. Aucun registre nouveau. Résultat dans `ram-melange.json`. DDR4 et emplacements « DIMM 0 / DIMM 1 » seulement. Autre moyen, pas codé : OpenRGB écrit aux registres 0x61 et 0x21, accord de Luc avant. FACEIT refuse PawnIO selon des utilisateurs de FanControl (tickets 4114 et 3548) ; rien trouvé pour Vanguard.
1. Luc dit ce qui marche sur la souris. En cas de souci : lire son `souris.log`.
1. Idée, pas codée : reconnaître la couleur de la RAM par sa référence, que Windows peut donner sans droits administrateur, si elle diffère selon la couleur.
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

- CinnaSync remplace l'appli Elgato, pour faire plus que l'origine (27/12/2026).
- CinnaSync doit tout faire marcher sans iCUE (27/12/2026).
- D'accord pour le pilote PawnIO et les droits administrateur sur son PC gamer, uniquement pour la RAM (27/12/2026).
- Stream Deck : il veut toutes les options d'Elgato, « sinon pas d'intérêt » (27/12/2026). Liste et avancement dans `docs/streamdeck-parite.md`.
- D'accord pour la tâche planifiée et la copie dans Program Files, sur son PC gamer, uniquement pour la RAM (27/12/2026).
- Son K100 n'est pas noir (27/12/2026). La seule autre couleur trouvée est la Midnight Gold : à confirmer par Luc.
- Interface par catégories, plus sobre, thème sombre ou clair, plus violette (27/12/2026).

## À décider avec Luc
- Dépôt public depuis le 28/12/2026 : les mises à jour arrivent sans code, chez Yujin aussi. Luc a choisi de garder les photos de Corsair dans l'exe, en sachant que Corsair peut en demander le retrait. Elles restent hors du dépôt.
- Les couleurs des ventilos et de la pompe, à travers iCUE : CinnaSync sait faire, mais c'est bloqué (`Genre::laisse_a_icue`) tant que Luc n'a pas dit oui.
- Le nom définitif (« CinnaSync » est provisoire).
- La DLL du SDK iCUE : la licence de Corsair n'autorise pas à la transmettre à quelqu'un d'autre. Usage perso seulement.
