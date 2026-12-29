//! Pièces entrantes de la comptabilité (socle 48, lots CG20 et CG21 réduit) : `/web/comptabilite/pieces`.
//!
//! Dépôt d'une facture reçue (PDF, photo), file « à valider », écran de validation **à deux couches** (le texte du document avec la
//! zone surlignée | les champs éditables), pièces classées, quarantaine, exactitude de la lecture par fournisseur.
//! **L'écran n'ajoute aucune règle** : droits (`factures_fournisseurs.*`), antivirus, désarmement, doublon par empreinte, lecture et
//! contrôles sont ceux du serveur. Rien n'est validé sans un geste humain ; la valeur lue par la machine et la valeur validée sont deux
//! choses séparées ; l'IBAN imprimé n'est jamais affiché en clair ni utilisé pour payer. Un scan est lu quand le serveur a le lecteur de scans et que l'établissement le laisse activé ; sinon il se saisit à la main.

mod commun;
mod courriel;
mod ecran;
mod modele;

pub use ecran::PagePieces;
