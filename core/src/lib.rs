//! Coeur de CinnaSync, sans interface : ce que l'appli, le diagnostic et plus tard le
//! plugin Stream Deck partagent.
//!
//! | Module | Rôle |
//! |---|---|
//! | `hid` | inventaire des interfaces Corsair, en lecture seule |
//! | `icue` | couleurs affichées par iCUE, en lecture seule |
//! | `lien` | envoyer une trame à la clé et lire sa réponse, seul accès en écriture |
//! | `pilote` | la Nightsword v2, à travers sa clé |
//! | `reglages_souris` | tout ce qui se règle sur la souris |
//! | `actions`, `touches` | ce que font ses boutons, clavier et souris simulés |
//! | `souris` | trames de la clé SLIPSTREAM v2 et de la Nightsword v2 (rien n'est envoyé ici) |
//! | `couleur` | couleurs, luminosité, moyenne |
//! | `ambiances` | la liste des ambiances et leur calcul |
//! | `appareil` | interface commune à toutes les familles d'appareils |
//! | `commandes` | **la** commande interne unique, et l'état qu'elle renvoie |
//! | `direct` | couleurs d'iCUE en direct, lues par un fil à part |
//! | `demo` | faux appareils |
//! | `rgb` | effets lumineux d'OpenLinkHub |

pub mod actions;
pub mod ambiances;
pub mod appareil;
pub mod commandes;
pub mod couleur;
pub mod demo;
pub mod direct;
pub mod hid;
pub mod icue;
pub mod lien;
pub mod pilote;
pub mod reglages_souris;
pub mod rgb;
pub mod souris;
pub mod touches;
