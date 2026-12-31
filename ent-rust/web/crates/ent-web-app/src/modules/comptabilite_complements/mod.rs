//! Comptabilité, compléments du socle 48 : demandes partagées et import de devis (CG3a), catégories et contrôles des fournisseurs
//! (CG5), réglages et revue des paiements (CG7a), devises (CG7b), analytique (CG11) et dossier des procédures (CG16b). Une seule
//! adresse, `/web/comptabilite/complements` : chaque section ne s'affiche qu'à qui en a le droit, et le serveur reste seul juge.

pub(crate) mod modele;
mod page;

pub use page::PageComplementsCompta;
