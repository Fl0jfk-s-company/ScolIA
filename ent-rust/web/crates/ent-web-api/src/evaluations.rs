//! Évaluations, conseils de classe, bulletins et livrets (socle 2, lot S2-7).
//! Routes `/evaluations/*` d'`ent-api/src/evaluations.rs`. Les droits (`notes.saisir`,
//! `conseils.gerer`, `bulletins.publier`, `livrets.exporter`…) et **tous les calculs de
//! moyennes** sont faits par le serveur : le client n'affiche que ce qu'il reçoit.

use ent_types::bulletin_reglages::{
    EcranReglagesBulletinDto, EnregistrerReglagesBulletinBody, TypeClasseBulletinBody,
};
use ent_types::evaluations::{
    AppreciationBody, AppreciationDto, AvisVoeuBody, BulletinDetailDto, BulletinDto,
    CoefClasseMatiereDto, CoefMatiereBody, ConseilDto, CreerConseilBody, CreerDevoirGrilleBody,
    DecisionConseilBody, DecisionConseilDto, DemandeATraiterDto, DemandeExplicationDto,
    DemandeExplicationSaisieDto, DevoirGrilleDto, ExportLivretDto, GenererBulletinsBody, GrilleDto,
    PeriodeNotesDto, PreparationConseilDto, PublierBulletinsBody, RapportBulletinsDto,
    RapportSaisieDto, ReleveEleveDto, ReponseDemandeDto, SaisieGrilleBody, ServiceEvaluationDto,
    TenirConseilBody, VoeuAvisDto, VueClasseDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Remplace l'identifiant de chaque période de notes par celui de sa période de l'année ; écarte celles qui n'en ont pas.
fn vers_periodes_annee(periodes: Vec<PeriodeNotesDto>) -> Vec<PeriodeNotesDto> {
    periodes
        .into_iter()
        .filter_map(|p| p.periode_annee_id.map(|id| PeriodeNotesDto { id, ..p }))
        .collect()
}

impl ApiClient {
    /// `GET /evaluations/services` : services que la personne peut évaluer ou consulter.
    pub async fn services_evaluables(&self) -> Result<Vec<ServiceEvaluationDto>, ApiError> {
        self.appel(Methode::Get, "/evaluations/services", None)
            .await
    }

    /// `GET /evaluations/periodes`.
    pub async fn periodes_notes(&self) -> Result<Vec<PeriodeNotesDto>, ApiError> {
        self.appel(Methode::Get, "/evaluations/periodes", None)
            .await
    }

    /// Les mêmes périodes, désignées par la **période de l'année** : ce qu'attendent les routes `/eva/v7`, `/eva/v8` et
    /// `/eva/v10`. Leur passer l'identifiant d'une période de notes répond 404.
    pub async fn periodes_notes_annee(&self) -> Result<Vec<PeriodeNotesDto>, ApiError> {
        Ok(vers_periodes_annee(self.periodes_notes().await?))
    }

    /// `PUT /evaluations/periodes/{id}/statut` (`ouverte`, `partielle_appreciations`, `fermee`).
    /// Le `motif` est **obligatoire pour rouvrir** une période (journalisé côté serveur).
    pub async fn changer_statut_periode(
        &self,
        periode: Uuid,
        statut: &str,
        motif: Option<&str>,
    ) -> Result<PeriodeNotesDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/evaluations/periodes/{periode}/statut"),
            Some(json!({ "statut": statut, "motif": motif })),
        )
        .await
    }

    /// `GET /evaluations/grille?service_id=&periode_id=`.
    pub async fn grille_notes(&self, service: Uuid, periode: Uuid) -> Result<GrilleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/grille?service_id={service}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /evaluations/devoirs`.
    pub async fn creer_devoir_grille(
        &self,
        body: &CreerDevoirGrilleBody,
    ) -> Result<DevoirGrilleDto, ApiError> {
        self.appel(Methode::Post, "/evaluations/devoirs", Some(corps(body)?))
            .await
    }

    /// `PUT /evaluations/devoirs/{id}/resultats` : seulement les cellules modifiées.
    pub async fn saisir_resultats(
        &self,
        devoir: Uuid,
        body: &SaisieGrilleBody,
    ) -> Result<RapportSaisieDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/evaluations/devoirs/{devoir}/resultats"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /evaluations/devoirs/{id}/publier`.
    pub async fn publier_devoir(&self, devoir: Uuid) -> Result<DevoirGrilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/devoirs/{devoir}/publier"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /evaluations/classes/{id}?periode_id=`.
    pub async fn vue_classe(&self, classe: Uuid, periode: Uuid) -> Result<VueClasseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/classes/{classe}?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /evaluations/eleves/{id}/releve?periode_id=` : évaluations publiées (familles).
    pub async fn releve_eleve(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<ReleveEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/eleves/{eleve}/releve?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /evaluations/appreciations`.
    pub async fn saisir_appreciation(
        &self,
        body: &AppreciationBody,
    ) -> Result<AppreciationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/evaluations/appreciations",
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /evaluations/conseils`.
    pub async fn conseils_evaluation(&self) -> Result<Vec<ConseilDto>, ApiError> {
        self.appel(Methode::Get, "/evaluations/conseils", None)
            .await
    }

    /// `POST /evaluations/conseils`.
    pub async fn creer_conseil(&self, body: &CreerConseilBody) -> Result<ConseilDto, ApiError> {
        self.appel(Methode::Post, "/evaluations/conseils", Some(corps(body)?))
            .await
    }

    /// `GET /evaluations/conseils/{id}/preparation`.
    pub async fn preparation_conseil(
        &self,
        conseil: Uuid,
    ) -> Result<PreparationConseilDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/conseils/{conseil}/preparation"),
            None,
        )
        .await
    }

    /// `PUT /evaluations/conseils/{id}/decisions`.
    pub async fn decider_conseil(
        &self,
        conseil: Uuid,
        body: &DecisionConseilBody,
    ) -> Result<DecisionConseilDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/evaluations/conseils/{conseil}/decisions"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /evaluations/conseils/{id}/tenir` : fige les décisions (sans effet si le conseil est déjà tenu).
    pub async fn tenir_conseil(
        &self,
        conseil: Uuid,
        body: &TenirConseilBody,
    ) -> Result<ConseilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/conseils/{conseil}/tenir"),
            Some(corps(body)?),
        )
        .await
    }

    /// `PUT /evaluations/conseils/{id}/avis-voeux`.
    pub async fn avis_voeu(
        &self,
        conseil: Uuid,
        body: &AvisVoeuBody,
    ) -> Result<VoeuAvisDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/evaluations/conseils/{conseil}/avis-voeux"),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /evaluations/eleves/{id}/orientation`.
    pub async fn orientation_eleve(&self, eleve: Uuid) -> Result<Vec<VoeuAvisDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/eleves/{eleve}/orientation"),
            None,
        )
        .await
    }

    /// `POST /evaluations/avis/{id}/reponse` (`accord` | `desaccord`).
    pub async fn repondre_avis(&self, avis: Uuid, reponse: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/avis/{avis}/reponse"),
            Some(json!({ "reponse": reponse })),
        )
        .await
    }

    /// `GET /evaluations/bulletins?classe_id=&periode_id=`.
    pub async fn bulletins_classe(
        &self,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<Vec<BulletinDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/bulletins?classe_id={classe}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /evaluations/bulletins/generer`.
    pub async fn generer_bulletins(
        &self,
        body: &GenererBulletinsBody,
    ) -> Result<RapportBulletinsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/evaluations/bulletins/generer",
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /evaluations/bulletins/publier`.
    pub async fn publier_bulletins(
        &self,
        body: &PublierBulletinsBody,
    ) -> Result<RapportBulletinsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/evaluations/bulletins/publier",
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /evaluations/bulletins/reglages?type_classe=`.
    pub async fn reglages_bulletin(
        &self,
        type_classe: &str,
    ) -> Result<EcranReglagesBulletinDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/bulletins/reglages?type_classe={type_classe}"),
            None,
        )
        .await
    }

    /// `PUT /evaluations/bulletins/reglages`.
    pub async fn enregistrer_reglages_bulletin(
        &self,
        body: &EnregistrerReglagesBulletinBody,
    ) -> Result<EcranReglagesBulletinDto, ApiError> {
        self.appel(
            Methode::Put,
            "/evaluations/bulletins/reglages",
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /evaluations/coefficients?classe=`.
    pub async fn coefficients_classe(
        &self,
        classe: Uuid,
    ) -> Result<Vec<CoefClasseMatiereDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/coefficients?classe={classe}"),
            None,
        )
        .await
    }

    /// `PUT /evaluations/coefficients`.
    pub async fn definir_coefficient(&self, body: &CoefMatiereBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            "/evaluations/coefficients",
            Some(corps(body)?),
        )
        .await
    }

    /// `PUT /evaluations/bulletins/reglages/classe`.
    pub async fn type_classe_bulletin(
        &self,
        body: &TypeClasseBulletinBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            "/evaluations/bulletins/reglages/classe",
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /evaluations/bulletins/reglages/apercu` : PDF d'un élève fictif.
    pub async fn apercu_bulletin(
        &self,
        body: &EnregistrerReglagesBulletinBody,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets_post(
            &self.url("/evaluations/bulletins/reglages/apercu"),
            self.auth(),
            Some(corps(body)?),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `GET /evaluations/eleves/{id}/bulletins` (familles : version publiée seulement).
    pub async fn bulletins_eleve(&self, eleve: Uuid) -> Result<Vec<BulletinDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/eleves/{eleve}/bulletins"),
            None,
        )
        .await
    }

    /// `GET /evaluations/bulletins/{id}`.
    pub async fn bulletin(&self, id: Uuid) -> Result<BulletinDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/evaluations/bulletins/{id}"), None)
            .await
    }

    /// `GET /evaluations/bulletins/{id}/pdf` : octets du PDF.
    pub async fn bulletin_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/evaluations/bulletins/{id}/pdf")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `POST /evaluations/exports` (`lsu` | `lsl`).
    pub async fn exporter_livret(
        &self,
        format: &str,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<ExportLivretDto, ApiError> {
        self.appel(
            Methode::Post,
            "/evaluations/exports",
            Some(json!({ "format": format, "classe_id": classe, "periode_id": periode })),
        )
        .await
    }

    /// `GET /evaluations/bulletins/{id}/demandes` : demandes d'explication du demandeur (tout le personnel qui lit les notes).
    pub async fn demandes_bulletin(
        &self,
        id: Uuid,
    ) -> Result<Vec<DemandeExplicationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/bulletins/{id}/demandes"),
            None,
        )
        .await
    }

    /// `POST /evaluations/bulletins/{id}/demandes` : demande une explication sur un bulletin publié.
    pub async fn demander_explication(
        &self,
        id: Uuid,
        saisie: &DemandeExplicationSaisieDto,
    ) -> Result<DemandeExplicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bulletins/{id}/demandes"),
            Some(corps(saisie)?),
        )
        .await
    }

    /// `GET /evaluations/demandes/a-traiter` : demandes ouvertes des élèves dont le personnel lit les notes.
    pub async fn demandes_a_traiter(&self) -> Result<Vec<DemandeATraiterDto>, ApiError> {
        self.appel(Methode::Get, "/evaluations/demandes/a-traiter", None)
            .await
    }

    /// `POST /evaluations/demandes/{id}/reponse` : répond (une fois).
    pub async fn repondre_demande(
        &self,
        id: Uuid,
        saisie: &ReponseDemandeDto,
    ) -> Result<DemandeExplicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/demandes/{id}/reponse"),
            Some(corps(saisie)?),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// Le relevé, la fin de période et le pilotage lisent la période de l'année, pas la période de notes (404 sinon).
    #[test]
    fn les_periodes_de_l_annee_portent_leur_propre_identifiant() {
        let p = |id: u128, annee: Option<u128>| PeriodeNotesDto {
            id: Uuid::from_u128(id),
            periode_annee_id: annee.map(Uuid::from_u128),
            code: "T1".into(),
            libelle: "Trimestre 1".into(),
            date_debut: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            date_fin: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            statut: "ouverte".into(),
        };
        let l = vers_periodes_annee(vec![p(1, Some(10)), p(2, None)]);
        assert_eq!(l.len(), 1, "sans correspondance : rien à demander");
        assert_eq!(l[0].id, Uuid::from_u128(10));
    }
}
