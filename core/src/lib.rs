//! Coeur de CinnaSync, sans interface : ce que l'appli, le diagnostic et plus tard le
//! plugin Stream Deck partagent.
//!
//! | Module | Rôle |
//! |---|---|
//! | `hid` | inventaire des interfaces Corsair, en lecture seule |
//! | `icue` | le SDK de Corsair : lire les couleurs ; `Controle` pour peindre, régler le son et suivre les touches G |
//! | `lien` | envoyer une trame à la clé et lire sa réponse, seul accès en écriture |
//! | `pilote` | la Nightsword v2, à travers sa clé |
//! | `reglages_souris` | tout ce qui se règle sur la souris |
//! | `actions`, `touches` | ce que font ses boutons, clavier et souris simulés |
//! | `souris` | trames de la clé SLIPSTREAM v2 et de la Nightsword v2 (rien n'est envoyé ici) |
//! | `couleur` | couleurs, luminosité, moyenne |
//! | `ambiances` | la liste des ambiances et leur calcul |
//! | `appareil` | interface commune à toutes les familles d'appareils |
//! | `commandes` | **la** commande interne unique, et l'état qu'elle renvoie |
//! | `direct` | les appareils d'iCUE, lus et peints par un fil à part |
//! | `reglages_appareil`, `touches_g` | ce qui se règle sur ces appareils, touches G |
//! | `natif`, `k100`, `claviers`, `casque` | les claviers et le VIRTUOSO MAX sans iCUE : le fil, et leurs trames |
//! | `deck`, `streamdeck`, `dessin` | le Stream Deck sans l'appli Elgato : le fil, ses trames, ses images |
//! | `boitier` | les boîtiers de Corsair et la place des ventilos : un dessin, rien n'est envoyé |
//! | `micro` | coupe le micro de Windows |
//! | `demo` | faux appareils |
//! | `rgb` | effets lumineux d'OpenLinkHub |

pub mod actions;
pub mod ambiances;
pub mod appareil;
pub mod bascules;
pub mod boitier;
pub mod casque;
pub mod claviers;
pub mod com;
pub mod commandes;
pub mod couleur;
pub mod deck;
pub mod demo;
pub mod dessin;
pub mod discord;
pub mod direct;
pub mod hid;
pub mod icue;
pub mod journaux;
pub mod k100;
pub mod lien;
pub mod micro;
mod fenetre_spotify;
pub mod musique;
pub mod natif;
pub mod nebuleuse;
pub mod pilote;
pub mod presets;
pub mod pawnio;
pub mod ram;
pub mod reglages_appareil;
pub mod reglages_souris;
pub mod rgb;
pub mod securite;
pub mod sites;
pub mod souris;
pub mod streamdeck;
pub mod symboles;
pub mod touches;
pub mod virtuel;
pub mod touches_g;
