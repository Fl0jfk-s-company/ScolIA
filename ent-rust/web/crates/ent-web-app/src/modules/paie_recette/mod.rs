//! Recette parallèle de la paie (socle 49, lots RH5 et RH22) à `/web/paie/recette` : coller le résultat du logiciel de
//! paie de référence pour un calcul, voir le tableau de conformité (K-RH1 net à payer, K-RH2 lignes, K-RH3 cumuls et
//! net imposable), expliquer chaque écart puis clore. Le serveur reste l'autorité (droits, écarts non effaçables).

pub mod modele;

mod page;

pub use page::PageRecettePaie;
