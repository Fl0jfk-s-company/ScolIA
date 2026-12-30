//! Socle 40 (restauration), lot R0 — service : correction d'un passage, consignes alimentaires au passage.
//!
//! * R-RS11 : annuler un passage est un fait correctif motivé (cause codée), par le personnel de gestion ;
//! * R-RS15 : au passage, seules les consignes publiées par la santé pour l'audience « restauration » sont
//!   rendues, **codées**, sans source ni diagnostic ; chaque lecture est journalisée ; si le module santé est
//!   désactivé, le passage porte un bandeau (« la liste de l'infirmerie fait foi ») et **aucune saisie de
//!   remplacement** n'existe côté restauration.

use domain_eleve::{
    plan_annuler_passage, CausePassage, DomainError, NatureRefus, PassageRepas, RefusRepas,
};
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::sante_acc::Audience;
use crate::service::{EntDbError, PgEnt, RefusMetier};

/// Une consigne alimentaire : le code du catalogue et son libellé, rien d'autre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConsigneAlimentaire {
    pub code: String,
    pub libelle: String,
}

/// Ce que le self voit des consignes d'un élève au passage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "etat", rename_all = "snake_case")]
pub enum ConsignesPassage {
    /// Consignes publiées (liste éventuellement vide = aucune consigne).
    Disponibles { consignes: Vec<ConsigneAlimentaire> },
    /// Module santé désactivé : « consignes alimentaires non gérées dans ScolIA : la liste de l'infirmerie fait foi ».
    SanteDesactivee,
    /// Lecture impossible (droit ou panne) : le surveillant consulte la liste de l'infirmerie.
    Indisponibles,
}

/// Convertit un refus de règle du domaine en refus métier de la couche base.
pub(crate) fn refus_repas(r: RefusRepas) -> EntDbError {
    let nature = match r.nature() {
        NatureRefus::Invalide => RefusMetier::Invalide,
        NatureRefus::Conflit => RefusMetier::Conflit,
        NatureRefus::Interdit => RefusMetier::Interdit,
    };
    EntDbError::Refus(nature, r.message())
}

impl PgEnt {
    /// Annule un passage au self (R-RS11) : cause codée obligatoire, droit de gestion du repas.
    pub async fn annuler_passage_repas_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        passage_id: Uuid,
        cause: &str,
    ) -> Result<PassageRepas, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let cause =
            CausePassage::parse(cause).ok_or_else(|| refus_repas(RefusRepas::CauseInvalide))?;
        let courant = self
            .repas
            .get_passage(etablissement_id, passage_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if courant.annule {
            return Err(refus_repas(RefusRepas::PassageDejaAnnule));
        }
        let annule = plan_annuler_passage(&courant, etablissement_id, passage_id, cause)?;
        self.repas
            .annuler_passage(&annule, Some(actor_user_id))
            .await?;
        // Socle 25, P9 : le repas n'a pas eu lieu, son débit éventuel est contre-passé (au mieux).
        if let Err(e) = self
            .porte_monnaie_rembourser_passage(etablissement_id, passage_id)
            .await
        {
            tracing::warn!(error = %e, "contre-passation du porte-monnaie impossible");
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_REPAS_PASSAGE_ANNULE.to_string(),
                aggregate: AggregateKind::Repas,
                aggregate_id: annule.id,
                eleve_id: Some(annule.eleve_id),
                payload: json!({
                    "activite_id": annule.activite_id.to_string(),
                    "jour": annule.jour.to_string(),
                    "cause": cause.as_str(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(annule)
    }

    /// Consignes alimentaires d'un élève, pour le bandeau du self (R-RS15). Ne remonte jamais d'erreur : un échec
    /// devient `Indisponibles` (le passage n'est pas bloqué, le surveillant est prévenu).
    pub(crate) async fn consignes_pour_passage(
        &self,
        etablissement_id: Uuid,
        role: &str,
        lecteur: Uuid,
        eleve_id: Uuid,
    ) -> ConsignesPassage {
        match self.module_sante_actif(etablissement_id).await {
            Ok(false) => return ConsignesPassage::SanteDesactivee,
            Ok(true) => {}
            Err(_) => return ConsignesPassage::Indisponibles,
        }
        let liste = match self
            .contraintes_eleve_for_actor(
                etablissement_id,
                lecteur,
                role,
                eleve_id,
                Some(Audience::Restauration),
            )
            .await
        {
            Ok(l) => l,
            Err(_) => return ConsignesPassage::Indisponibles,
        };
        let consignes: Vec<ConsigneAlimentaire> = liste
            .into_iter()
            .map(|c| ConsigneAlimentaire {
                code: c.code,
                libelle: c.libelle,
            })
            .collect();
        // Journal en ajout seul : si l'écriture échoue, la consigne n'est PAS affichée (pas de lecture sans trace).
        if self
            .repas
            .journaliser_lecture_consignes(
                etablissement_id,
                Some(eleve_id),
                lecteur,
                "passage",
                1,
                i32::try_from(consignes.len()).unwrap_or(i32::MAX),
            )
            .await
            .is_err()
        {
            return ConsignesPassage::Indisponibles;
        }
        ConsignesPassage::Disponibles { consignes }
    }

    /// Liste du jour des élèves à consigne alimentaire pour la cuisine et le self (audience « restauration »).
    /// Lecture journalisée ; module santé désactivé : bandeau, jamais de liste de remplacement.
    pub async fn consignes_du_jour_repas_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        lecteur: Uuid,
    ) -> Result<Result<Vec<crate::sante_acc::ContraintesEleve>, ()>, EntDbError> {
        if !Self::role_can_scan_repas(role) && !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        if !self.module_sante_actif(etablissement_id).await? {
            return Ok(Err(()));
        }
        let liste = self
            .contraintes_liste_for_actor(etablissement_id, lecteur, role, Audience::Restauration)
            .await?;
        let nb_consignes: usize = liste.iter().map(|e| e.contraintes.len()).sum();
        self.repas
            .journaliser_lecture_consignes(
                etablissement_id,
                None,
                lecteur,
                "liste_jour",
                i32::try_from(liste.len()).unwrap_or(i32::MAX),
                i32::try_from(nb_consignes).unwrap_or(i32::MAX),
            )
            .await?;
        Ok(Ok(liste))
    }
}
