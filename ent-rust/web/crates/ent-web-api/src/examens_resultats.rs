//! Examens (socle 38), lot EX13 : résultats officiels, publication à la date nationale, diplômes.
//! Routes d'`ent-api/src/examens_ex13.rs`, inchangées ; types repris d'`ent-db::examens_ex13`. Le serveur décide de tout
//! (droits, date nationale, versions, remise unique) ; aucun résultat n'est calculé ici.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LigneResultatDto {
    pub ine: Option<String>,
    pub eleve_id: Option<Uuid>,
    pub decision: String,
    pub mention: Option<String>,
    pub moyenne: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LotResultatsDto {
    pub examen_code: String,
    pub session_libelle: String,
    pub date_resultat: NaiveDate,
    pub tableur: bool,
    pub lignes: Vec<LigneResultatDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RejetDto {
    pub ligne: usize,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanLotDto {
    pub crees: i64,
    pub mis_a_jour: i64,
    pub rejetes: Vec<RejetDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatOfficielDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub decision: String,
    pub mention: Option<String>,
    pub moyenne: Option<f64>,
    pub date_resultat: NaiveDate,
    pub publie_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonResultatDto {
    pub eleve_id: Uuid,
    pub examen_code: String,
    pub session_libelle: String,
    pub decision: String,
    pub mention: Option<String>,
    pub moyenne: Option<f64>,
    pub date_resultat: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DiplomeDto {
    pub id: Uuid,
    pub resultat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub recu_le: NaiveDate,
    pub remis_le: Option<DateTime<Utc>>,
    pub mode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NombreDto {
    nombre: i64,
}

fn encoder(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl ApiClient {
    /// `GET /examens/resultats?examen_code=&session_libelle=` (gestion).
    pub async fn examens_resultats(
        &self,
        examen: &str,
        session: &str,
    ) -> Result<Vec<ResultatOfficielDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/examens/resultats?examen_code={}&session_libelle={}",
                encoder(examen),
                encoder(session)
            ),
            None,
        )
        .await
    }

    /// `POST /examens/resultats/lot` : import ; les lignes refusées sont rendues avec leur motif.
    pub async fn examens_resultats_importer(
        &self,
        lot: &LotResultatsDto,
    ) -> Result<BilanLotDto, ApiError> {
        let corps = serde_json::to_value(lot).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/examens/resultats/lot", Some(corps))
            .await
    }

    /// `POST /examens/resultats/publication` : refusé avant la date nationale ; rend le nombre de résultats publiés.
    pub async fn examens_resultats_publier(
        &self,
        examen: &str,
        session: &str,
    ) -> Result<i64, ApiError> {
        let r: NombreDto = self
            .appel(
                Methode::Post,
                "/examens/resultats/publication",
                Some(serde_json::json!({ "examen_code": examen, "session_libelle": session })),
            )
            .await?;
        Ok(r.nombre)
    }

    /// `GET /examens/mes-resultats` : l'élève et ses titulaires, résultats publiés seulement.
    pub async fn examens_mes_resultats(&self) -> Result<Vec<MonResultatDto>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-resultats", None)
            .await
    }

    /// `GET /examens/diplomes?examen_code=&session_libelle=&non_retires=`.
    pub async fn examens_diplomes(
        &self,
        examen: &str,
        session: &str,
        non_retires: bool,
    ) -> Result<Vec<DiplomeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/examens/diplomes?examen_code={}&session_libelle={}&non_retires={non_retires}",
                encoder(examen),
                encoder(session)
            ),
            None,
        )
        .await
    }

    /// `POST /examens/diplomes/reception` : réceptionne les diplômes des admis publiés ; rend le nombre ajouté.
    pub async fn examens_diplomes_recevoir(
        &self,
        examen: &str,
        session: &str,
    ) -> Result<i64, ApiError> {
        let r: NombreDto = self
            .appel(
                Methode::Post,
                "/examens/diplomes/reception",
                Some(serde_json::json!({ "examen_code": examen, "session_libelle": session })),
            )
            .await?;
        Ok(r.nombre)
    }

    /// `POST /examens/diplomes/{id}/remise` (204) : une seule fois ; `mandataire` exige le nom du tiers.
    pub async fn examens_diplome_remettre(
        &self,
        id: Uuid,
        mode: &str,
        tiers_nom: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/diplomes/{id}/remise"),
            Some(serde_json::json!({ "mode": mode, "tiers_nom": tiers_nom })),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::encoder;

    #[test]
    fn les_parametres_sont_encodes() {
        assert_eq!(encoder("dnb"), "dnb");
        assert_eq!(
            encoder("Session 2027/été"),
            "Session%202027%2F%C3%A9t%C3%A9"
        );
    }
}
