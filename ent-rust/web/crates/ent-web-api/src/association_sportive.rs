//! Association sportive (socle 43, lot PS4) : routes `/association-sportive/…` d'`ent-api`. Le serveur décide des
//! droits (gestion, encadrant, famille, élève) ; types d'`ent-types::association_sportive`.

use ent_types::association_sportive::{
    AccesAsDto, AdhesionAsDto, ConvocationAsDto, EquipeAsDto, MembreAsDto, MesAsDto,
    RencontreAsDto, ResultatConvocationAsDto, SaisonAsDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const AS: &str = "/association-sportive";

impl ApiClient {
    pub async fn as_acces(&self) -> Result<AccesAsDto, ApiError> {
        self.appel(Methode::Get, &format!("{AS}/acces"), None).await
    }

    pub async fn as_saison(&self) -> Result<SaisonAsDto, ApiError> {
        self.appel(Methode::Get, &format!("{AS}/saison"), None)
            .await
    }

    pub async fn as_fixer_cotisation(
        &self,
        centimes: Option<i32>,
    ) -> Result<SaisonAsDto, ApiError> {
        let corps = json!({ "cotisation_centimes": centimes });
        self.appel(Methode::Post, &format!("{AS}/saison"), Some(corps))
            .await
    }

    pub async fn as_fixer_reglage(&self, deux_titulaires: bool) -> Result<(), ApiError> {
        let corps = json!({ "deux_titulaires": deux_titulaires });
        self.appel(Methode::Post, &format!("{AS}/reglage"), Some(corps))
            .await
    }

    pub async fn as_adhesions(&self) -> Result<Vec<AdhesionAsDto>, ApiError> {
        self.appel(Methode::Get, &format!("{AS}/adhesions"), None)
            .await
    }

    /// `autorisation` : (date `AAAA-MM-JJ`, `secretariat` ou `majeur`).
    pub async fn as_adherer(
        &self,
        eleve: Uuid,
        autorisation: Option<(String, &str)>,
    ) -> Result<AdhesionAsDto, ApiError> {
        let corps = match autorisation {
            Some((date, source)) => {
                json!({ "eleve_id": eleve, "autorisee_le": date, "autorisation_source": source })
            }
            None => json!({ "eleve_id": eleve }),
        };
        self.appel(Methode::Post, &format!("{AS}/adhesions"), Some(corps))
            .await
    }

    pub async fn as_autoriser(
        &self,
        id: Uuid,
        date: &str,
        source: &str,
    ) -> Result<AdhesionAsDto, ApiError> {
        let corps = json!({ "autorisee_le": date, "autorisation_source": source });
        self.appel(
            Methode::Post,
            &format!("{AS}/adhesions/{id}/autorisation"),
            Some(corps),
        )
        .await
    }

    pub async fn as_retirer_adhesion(&self, id: Uuid) -> Result<AdhesionAsDto, ApiError> {
        self.appel(Methode::Post, &format!("{AS}/adhesions/{id}/retrait"), None)
            .await
    }

    pub async fn as_equipes(&self) -> Result<Vec<EquipeAsDto>, ApiError> {
        self.appel(Methode::Get, &format!("{AS}/equipes"), None)
            .await
    }

    /// Corps : `CreerEquipeAsBody`.
    pub async fn as_creer_equipe(&self, corps: Value) -> Result<EquipeAsDto, ApiError> {
        self.appel(Methode::Post, &format!("{AS}/equipes"), Some(corps))
            .await
    }

    /// Corps : `CreerCreneauAsBody`.
    pub async fn as_ajouter_creneau(
        &self,
        equipe: Uuid,
        corps: Value,
    ) -> Result<EquipeAsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/equipes/{equipe}/creneaux"),
            Some(corps),
        )
        .await
    }

    pub async fn as_retirer_creneau(&self, id: Uuid) -> Result<EquipeAsDto, ApiError> {
        self.appel(Methode::Post, &format!("{AS}/creneaux/{id}/retrait"), None)
            .await
    }

    pub async fn as_membres(&self, equipe: Uuid) -> Result<Vec<MembreAsDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{AS}/equipes/{equipe}/membres"),
            None,
        )
        .await
    }

    pub async fn as_ajouter_membre(
        &self,
        equipe: Uuid,
        eleve: Uuid,
    ) -> Result<MembreAsDto, ApiError> {
        let corps = json!({ "eleve_id": eleve });
        self.appel(
            Methode::Post,
            &format!("{AS}/equipes/{equipe}/membres"),
            Some(corps),
        )
        .await
    }

    pub async fn as_retirer_membre(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("{AS}/membres/{id}/retrait"), None)
            .await
    }

    pub async fn as_rencontres(&self) -> Result<Vec<RencontreAsDto>, ApiError> {
        self.appel(Methode::Get, &format!("{AS}/rencontres"), None)
            .await
    }

    /// Corps : `CreerRencontreAsBody`.
    pub async fn as_creer_rencontre(
        &self,
        equipe: Uuid,
        corps: Value,
    ) -> Result<RencontreAsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/equipes/{equipe}/rencontres"),
            Some(corps),
        )
        .await
    }

    pub async fn as_annuler_rencontre(&self, id: Uuid) -> Result<RencontreAsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/rencontres/{id}/annulation"),
            None,
        )
        .await
    }

    pub async fn as_convocations(
        &self,
        rencontre: Uuid,
    ) -> Result<Vec<ConvocationAsDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{AS}/rencontres/{rencontre}/convocations"),
            None,
        )
        .await
    }

    /// `eleves` : (élève, `participant` ou `officiel`).
    pub async fn as_convoquer(
        &self,
        rencontre: Uuid,
        eleves: &[(Uuid, &str)],
    ) -> Result<ResultatConvocationAsDto, ApiError> {
        let eleves: Vec<Value> = eleves
            .iter()
            .map(|(e, r)| json!({ "eleve_id": e, "role": r }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("{AS}/rencontres/{rencontre}/convocations"),
            Some(json!({ "eleves": eleves })),
        )
        .await
    }

    pub async fn as_annuler_convocation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/convocations/{id}/annulation"),
            None,
        )
        .await
    }

    /// Corps : `PresencesAsBody`.
    pub async fn as_presences(
        &self,
        rencontre: Uuid,
        corps: Value,
    ) -> Result<Vec<ConvocationAsDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/rencontres/{rencontre}/presences"),
            Some(corps),
        )
        .await
    }

    pub async fn as_resultat(
        &self,
        rencontre: Uuid,
        resultat: &str,
        classement: Option<i16>,
    ) -> Result<RencontreAsDto, ApiError> {
        let corps = json!({ "resultat": resultat, "classement": classement });
        self.appel(
            Methode::Post,
            &format!("{AS}/rencontres/{rencontre}/resultat"),
            Some(corps),
        )
        .await
    }

    pub async fn as_mes(&self) -> Result<MesAsDto, ApiError> {
        self.appel(Methode::Get, &format!("{AS}/mes"), None).await
    }

    pub async fn as_mon_adhesion(&self, eleve: Uuid) -> Result<AdhesionAsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/mes/adhesions"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn as_mon_retrait(&self, eleve: Uuid) -> Result<AdhesionAsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/mes/adhesions/retrait"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn as_repondre(&self, convocation: Uuid, reponse: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{AS}/mes/convocations/{convocation}/reponse"),
            Some(json!({ "reponse": reponse })),
        )
        .await
    }
}
