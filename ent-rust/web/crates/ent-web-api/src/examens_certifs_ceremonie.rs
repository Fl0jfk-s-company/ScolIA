//! Examens (socle 38), lots EX14 et EX15 : certifications (passages, attestations) et cérémonie de remise.
//! Routes d'`ent-api/src/examens_ex14.rs` et `examens_ex15.rs`, inchangées ; les types JSON reprennent ceux du serveur
//! (`ent-db::examens_ex14` et `examens_ex15`). Le serveur décide de tout (droits, états, accord, opposition).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réponse d'une création : `{ "id": … }`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreePasDto {
    pub id: Uuid,
}

/// Une certification du référentiel (`GET /examens/certifications`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CertificationRefDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NouveauPassageDto {
    pub certification_id: Uuid,
    pub eleve_id: Uuid,
    pub passe_le: NaiveDate,
    pub resultat: String,
    pub niveau: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PassageDto {
    pub id: Uuid,
    pub certification_id: Uuid,
    pub certification: String,
    pub eleve_id: Uuid,
    pub passe_le: NaiveDate,
    pub resultat: String,
    pub niveau: Option<String>,
    pub annule: bool,
    pub attestation_version: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonPassageDto {
    pub passage_id: Uuid,
    pub eleve_id: Uuid,
    pub certification: String,
    pub passe_le: NaiveDate,
    pub resultat: String,
    pub niveau: Option<String>,
    pub attestation_id: Option<Uuid>,
    pub attestation_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NouvelleCeremonieDto {
    pub titre: String,
    pub lieu: Option<String>,
    pub a_lieu_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CeremonieDto {
    pub id: Uuid,
    pub titre: String,
    pub lieu: Option<String>,
    pub a_lieu_le: DateTime<Utc>,
    pub etat: String,
    pub invites: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneListeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListeImprimableDto {
    pub ceremonie_id: Uuid,
    pub titre: String,
    pub a_lieu_le: DateTime<Utc>,
    pub lignes: Vec<LigneListeDto>,
    pub non_listes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonInvitationDto {
    pub ceremonie_id: Uuid,
    pub titre: String,
    pub lieu: Option<String>,
    pub a_lieu_le: DateTime<Utc>,
    pub etat: String,
    pub presence: String,
    pub accord_responsable: bool,
    pub opposition: bool,
    pub majeur: bool,
}

#[derive(Debug, Deserialize)]
struct AjoutesDto {
    ajoutes: usize,
}

fn corps<T: Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

// ── EX14 : certifications ──────────────────────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/certifications` : le référentiel (archivées comprises).
    pub async fn examens_certifications_ref(&self) -> Result<Vec<CertificationRefDto>, ApiError> {
        self.appel(Methode::Get, "/examens/certifications", None)
            .await
    }

    /// `GET /examens/certification-passages` : passages (gestion), filtrables.
    pub async fn examens_passages(
        &self,
        certification: Option<Uuid>,
        eleve: Option<Uuid>,
    ) -> Result<Vec<PassageDto>, ApiError> {
        let mut q = Vec::new();
        if let Some(c) = certification {
            q.push(format!("certification_id={c}"));
        }
        if let Some(e) = eleve {
            q.push(format!("eleve_id={e}"));
        }
        let q = if q.is_empty() {
            String::new()
        } else {
            format!("?{}", q.join("&"))
        };
        self.appel(
            Methode::Get,
            &format!("/examens/certification-passages{q}"),
            None,
        )
        .await
    }

    /// `POST /examens/certification-passages` (201).
    pub async fn examens_passage_enregistrer(
        &self,
        n: &NouveauPassageDto,
    ) -> Result<Uuid, ApiError> {
        let r: CreePasDto = self
            .appel(Methode::Post, "/examens/certification-passages", corps(n)?)
            .await?;
        Ok(r.id)
    }

    /// `POST /examens/certification-passages/{id}/annulation` (204) : motif obligatoire.
    pub async fn examens_passage_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/certification-passages/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /examens/eleves/{id}/certifications` : l'élève et ses titulaires.
    pub async fn examens_mes_certifications(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<MonPassageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/certifications"),
            None,
        )
        .await
    }
}

// ── EX15 : cérémonie de remise ─────────────────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/ceremonies` (gestion).
    pub async fn examens_ceremonies(&self) -> Result<Vec<CeremonieDto>, ApiError> {
        self.appel(Methode::Get, "/examens/ceremonies", None).await
    }

    /// `POST /examens/ceremonies` (201).
    pub async fn examens_ceremonie_creer(
        &self,
        n: &NouvelleCeremonieDto,
    ) -> Result<Uuid, ApiError> {
        let r: CreePasDto = self
            .appel(Methode::Post, "/examens/ceremonies", corps(n)?)
            .await?;
        Ok(r.id)
    }

    /// `POST /examens/ceremonies/{id}/invites` : rend le nombre d'invitations ajoutées.
    pub async fn examens_ceremonie_inviter(
        &self,
        id: Uuid,
        eleves: &[Uuid],
    ) -> Result<usize, ApiError> {
        let r: AjoutesDto = self
            .appel(
                Methode::Post,
                &format!("/examens/ceremonies/{id}/invites"),
                Some(serde_json::json!({ "eleves": eleves })),
            )
            .await?;
        Ok(r.ajoutes)
    }

    /// `POST /examens/ceremonies/{id}/invites/laureats` : les admis publiés, hors opposants.
    pub async fn examens_ceremonie_inviter_laureats(
        &self,
        id: Uuid,
        examen_code: &str,
        session_libelle: &str,
    ) -> Result<usize, ApiError> {
        let r: AjoutesDto = self
            .appel(
                Methode::Post,
                &format!("/examens/ceremonies/{id}/invites/laureats"),
                Some(serde_json::json!({ "examen_code": examen_code, "session_libelle": session_libelle })),
            )
            .await?;
        Ok(r.ajoutes)
    }

    /// `POST /examens/ceremonies/{id}/etat` (204) : `convoquee`, `tenue` ou `annulee`.
    pub async fn examens_ceremonie_etat(&self, id: Uuid, vers: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/ceremonies/{id}/etat"),
            Some(serde_json::json!({ "vers": vers })),
        )
        .await
    }

    /// `GET /examens/ceremonies/{id}/liste` : liste imprimable filtrée (opposés et mineurs sans accord exclus).
    pub async fn examens_ceremonie_liste(&self, id: Uuid) -> Result<ListeImprimableDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/ceremonies/{id}/liste"),
            None,
        )
        .await
    }

    /// `POST /examens/ceremonies/{id}/eleves/{eleve}/accord` (204) : accord d'un responsable pour un mineur.
    pub async fn examens_ceremonie_accord(
        &self,
        id: Uuid,
        eleve: Uuid,
        donne: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/ceremonies/{id}/eleves/{eleve}/accord"),
            Some(serde_json::json!({ "donne": donne })),
        )
        .await
    }

    /// `POST /examens/ceremonies/{id}/eleves/{eleve}/presence` (204) : `confirmee` ou `declinee`.
    pub async fn examens_ceremonie_presence(
        &self,
        id: Uuid,
        eleve: Uuid,
        presence: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/ceremonies/{id}/eleves/{eleve}/presence"),
            Some(serde_json::json!({ "presence": presence })),
        )
        .await
    }

    /// `POST /examens/ceremonies/{id}/eleves/{eleve}/opposition` (204) : dépose ou lève l'opposition.
    pub async fn examens_ceremonie_opposition(
        &self,
        id: Uuid,
        eleve: Uuid,
        depose: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/ceremonies/{id}/eleves/{eleve}/opposition"),
            Some(serde_json::json!({ "depose": depose })),
        )
        .await
    }

    /// `GET /examens/eleves/{id}/invitations` : les invitations d'un élève, pour lui et ses titulaires.
    pub async fn examens_mes_invitations(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<MonInvitationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/invitations"),
            None,
        )
        .await
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienCeremonieDto {
    pub etablissement: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InvitationParLienDto {
    pub prenom: String,
    pub titre: String,
    pub a_lieu_le: DateTime<Utc>,
    pub lieu: Option<String>,
    pub presence: String,
    pub pour_responsable: bool,
    pub accord: bool,
}

#[derive(Deserialize)]
struct Partis {
    n: usize,
}

impl ApiClient {
    pub async fn examens_ceremonie_liens_envoyer(&self, id: Uuid) -> Result<usize, ApiError> {
        self.appel::<Partis>(
            Methode::Post,
            &format!("/examens/ceremonies/{id}/liens"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|p| p.n)
    }

    /// Sans compte : avant le code, l'établissement seulement.
    pub async fn examens_lien_ceremonie(
        &self,
        id: Uuid,
        jeton: &str,
    ) -> Result<LienCeremonieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/lien-ceremonie/{id}/consulter"),
            Some(serde_json::json!({ "jeton": jeton })),
        )
        .await
    }

    pub async fn examens_lien_ceremonie_code(&self, id: Uuid, jeton: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/lien-ceremonie/{id}/code"),
            Some(serde_json::json!({ "jeton": jeton })),
        )
        .await
    }

    pub async fn examens_lien_ceremonie_invitation(
        &self,
        id: Uuid,
        jeton: &str,
        code: &str,
    ) -> Result<InvitationParLienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/lien-ceremonie/{id}/invitation"),
            Some(serde_json::json!({ "jeton": jeton, "code": code })),
        )
        .await
    }

    pub async fn examens_lien_ceremonie_repondre(
        &self,
        id: Uuid,
        jeton: &str,
        code: &str,
        presence: &str,
        accord: Option<bool>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/lien-ceremonie/{id}/reponse"),
            Some(serde_json::json!({ "jeton": jeton, "code": code, "presence": presence, "accord": accord })),
        )
        .await
    }
}
