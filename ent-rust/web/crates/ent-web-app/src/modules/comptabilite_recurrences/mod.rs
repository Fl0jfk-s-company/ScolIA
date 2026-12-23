//! Comptabilité, achats récurrents, relances et regroupements (socle 48, lot CG3b) : `/web/comptabilite/recurrences`. Le demandeur
//! prépare un modèle (« lait le lundi ») : à chaque échéance un **brouillon** l'attend, qu'il relit puis soumet ; il relance à la main
//! une demande restée sans décision ; le valideur voit les demandes en attente ; qui commande voit les demandes d'un même fournisseur
//! qu'il peut regrouper en un seul bon. L'écran n'ajoute aucune règle : droits, visibilité et séparation des tâches sont ceux du
//! serveur. Aucun nom de personne : les demandeurs ne s'affichent que par leur numéro de demande.

pub(crate) mod modele;
mod page;

pub use page::PageRecurrences;
