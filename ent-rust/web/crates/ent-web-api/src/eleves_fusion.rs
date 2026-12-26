//! Service « fusion de fiches et réglages des champs » (socle 2, lots E5 et E6) : routes
//! `/eleves/fusions…` et `/eleves/parametrage…` d'`ent-api`. Droits, conflits et délai
//! d'annulation sont décidés par le serveur ; ce client transporte.

use ent_types::fusion::{
    ApercuFusionBody, ApercuFusionDto, FusionDto, FusionnerBody, ResultatDefusionDto,
    ResultatFusionDto,
};
use ent_types::propositions::{
    AppliquerProfilBody, ChampParametreDto, ModifierChampBody, ParametrageEleveDto, RegleAutoBody,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Une fusion refusée avec des conflits non acquittés répond 409 avec la liste : ce n'est pas un
/// échec de transport. Tout autre 409 (texte simple) reste une erreur.
pub fn lire_fusion(r: Result<ResultatFusionDto, ApiError>) -> Result<ResultatFusionDto, ApiError> {
    match r {
        Err(ApiError::Conflit(texte)) => match serde_json::from_str::<ResultatFusionDto>(&texte) {
            Ok(v) if !v.conflits_a_resoudre.is_empty() => Ok(v),
            _ => Err(ApiError::Conflit(texte)),
        },
        autre => autre,
    }
}

/// Même règle pour l'annulation : 409 avec les lignes modifiées depuis la fusion.
pub fn lire_defusion(
    r: Result<ResultatDefusionDto, ApiError>,
) -> Result<ResultatDefusionDto, ApiError> {
    match r {
        Err(ApiError::Conflit(texte)) => {
            match serde_json::from_str::<ResultatDefusionDto>(&texte) {
                Ok(v) if !v.lignes_modifiees.is_empty() => Ok(v),
                _ => Err(ApiError::Conflit(texte)),
            }
        }
        autre => autre,
    }
}

impl ApiClient {
    /// `POST /eleves/fusions/apercu` : ce que la fusion ferait ; rien n'est écrit.
    pub async fn apercu_fusion_eleves(
        &self,
        absorbe_id: Uuid,
        conserve_id: Uuid,
    ) -> Result<ApercuFusionDto, ApiError> {
        let b = ApercuFusionBody {
            absorbe_id,
            conserve_id,
        };
        self.appel(Methode::Post, "/eleves/fusions/apercu", Some(corps(&b)?))
            .await
    }

    /// `POST /eleves/fusions` (ELV-23).
    pub async fn fusionner_eleves(
        &self,
        body: &FusionnerBody,
    ) -> Result<ResultatFusionDto, ApiError> {
        let r = self
            .appel(Methode::Post, "/eleves/fusions", Some(corps(body)?))
            .await;
        lire_fusion(r)
    }

    /// `GET /eleves/fusions` (ELV-24).
    pub async fn fusions_eleves(&self, limite: u32) -> Result<Vec<FusionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/fusions?limite={limite}"),
            None,
        )
        .await
    }

    /// `POST /eleves/fusions/{id}/annuler` (30 jours).
    pub async fn annuler_fusion_eleves(
        &self,
        fusion: Uuid,
    ) -> Result<ResultatDefusionDto, ApiError> {
        let r = self
            .appel(
                Methode::Post,
                &format!("/eleves/fusions/{fusion}/annuler"),
                None,
            )
            .await;
        lire_defusion(r)
    }

    /// `GET /eleves/parametrage` (ELV-26).
    pub async fn parametrage_eleve(&self) -> Result<ParametrageEleveDto, ApiError> {
        self.appel(Methode::Get, "/eleves/parametrage", None).await
    }

    /// `PUT /eleves/parametrage/champs/{champ}` : modification partielle.
    pub async fn parametrer_champ_eleve(
        &self,
        champ: &str,
        body: &ModifierChampBody,
    ) -> Result<ChampParametreDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/eleves/parametrage/champs/{champ}"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /eleves/parametrage/profil` : remplace les réglages par un préréglage.
    pub async fn appliquer_profil_eleve(
        &self,
        profil: &str,
    ) -> Result<ParametrageEleveDto, ApiError> {
        let b = AppliquerProfilBody {
            profil: profil.to_string(),
        };
        self.appel(
            Methode::Post,
            "/eleves/parametrage/profil",
            Some(corps(&b)?),
        )
        .await
    }

    /// `PUT /eleves/parametrage/regles-auto` (204).
    pub async fn definir_regle_auto_eleve(
        &self,
        champ: &str,
        source: &str,
        actif: bool,
    ) -> Result<(), ApiError> {
        let b = RegleAutoBody {
            champ: champ.to_string(),
            source: source.to_string(),
            actif,
        };
        self.appel::<()>(
            Methode::Put,
            "/eleves/parametrage/regles-auto",
            Some(corps(&b)?),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_409_avec_conflits_est_une_reponse_un_409_texte_reste_une_erreur() {
        let corps = r#"{"conflits_a_resoudre":[{"table":"t","cle":{},"domaine":"d"}]}"#;
        let r = lire_fusion(Err(ApiError::Conflit(corps.into()))).unwrap();
        assert_eq!(r.conflits_a_resoudre.len(), 1);
        assert!(lire_fusion(Err(ApiError::Conflit("déjà fusionnée".into()))).is_err());
        let corps =
            r#"{"lignes_modifiees":[{"domaine":"d","table":"t","cle":{},"raison":"absente"}]}"#;
        let r = lire_defusion(Err(ApiError::Conflit(corps.into()))).unwrap();
        assert_eq!(r.lignes_modifiees.len(), 1);
        assert!(lire_defusion(Err(ApiError::Conflit("délai dépassé".into()))).is_err());
    }
}
