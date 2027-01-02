//! Inclusion (socle 35) : routes `/inclusion/…` d'`ent-api`, inchangées ; types d'`ent-types::inclusion`.

use ent_types::inclusion::{
    AccuserLectureDto, DonnerRetourDto, EleveAmenageDto, MaConvocationDto, MaMesureDto,
    MesAccesInclusionDto, MesureServieDto, ModeleTraduitDto, ModifierParametresInclusionDto,
    MonAccompagneDto, NoteAccompagnementDto, NouveauModeleTraduitDto, NouvelleNoteDto,
    ParametresInclusionDto,
};

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct BesoinInclusion {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub signale_le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VersionResumeInclusion {
    pub id: Uuid,
    pub numero: i32,
    pub soumise_le: Option<DateTime<Utc>>,
    pub abandonnee_le: Option<DateTime<Utc>>,
    pub en_vigueur_du: Option<NaiveDate>,
    pub en_vigueur_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DossierInclusion {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `ppre`, `pap` ou `mdph` (PPS).
    pub piste: String,
    /// `preparation`, `avis`, `redaction`, `signature`, `en_vigueur`, `revision` ou `clos`.
    pub etape: String,
    pub echeance: Option<NaiveDate>,
    pub clos_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub versions: Vec<VersionResumeInclusion>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MesureVersionInclusion {
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SignatureVersionInclusion {
    pub partie: String,
    pub signe_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VersionInclusion {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub piste: String,
    pub numero: i32,
    /// Empreinte du contenu lu : renvoyée telle quelle avec la signature (R-INC9).
    pub empreinte: String,
    pub soumise_le: Option<DateTime<Utc>>,
    pub abandonnee_le: Option<DateTime<Utc>>,
    pub en_vigueur_du: Option<NaiveDate>,
    pub mesures: Vec<MesureVersionInclusion>,
    pub signatures: Vec<SignatureVersionInclusion>,
    pub parties_manquantes: Vec<String>,
    pub vous_avez_signe: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AvisARendreInclusion {
    pub dossier_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub demande_le: DateTime<Utc>,
}

impl ApiClient {
    /// `GET /inclusion/mes-acces` : capacités de l'appelant (menu seulement, le serveur revérifie chaque route).
    pub async fn inclusion_mes_acces(&self) -> Result<MesAccesInclusionDto, ApiError> {
        self.appel(Methode::Get, "/inclusion/mes-acces", None).await
    }

    /// `GET /inclusion/modeles-traduits` : dernière version de chaque couple document × langue (200 au plus).
    /// Chaque lecture est tracée par le serveur : l'écran charge **une fois**, il ne rafraîchit pas.
    pub async fn inclusion_modeles_traduits(&self) -> Result<Vec<ModeleTraduitDto>, ApiError> {
        self.appel(Methode::Get, "/inclusion/modeles-traduits", None)
            .await
    }

    /// `POST /inclusion/modeles-traduits` (201) : valide la version suivante. Pas d'`Idempotency-Key` : deux envois
    /// font deux versions ; l'écran recharge la liste après une erreur réseau avant de proposer de réessayer.
    pub async fn inclusion_creer_modele_traduit(
        &self,
        n: &NouveauModeleTraduitDto,
    ) -> Result<ModeleTraduitDto, ApiError> {
        let corps = serde_json::to_value(n).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/inclusion/modeles-traduits", Some(corps))
            .await
    }

    /// `GET /inclusion/parametres` : direction ou référent ; la lecture est tracée (charger une fois).
    pub async fn inclusion_parametres(&self) -> Result<ParametresInclusionDto, ApiError> {
        self.appel(Methode::Get, "/inclusion/parametres", None)
            .await
    }

    /// `PUT /inclusion/parametres` : 409 si la version lue est périmée ; le mode du document est réservé à la direction.
    pub async fn inclusion_modifier_parametres(
        &self,
        m: &ModifierParametresInclusionDto,
    ) -> Result<ParametresInclusionDto, ApiError> {
        let corps = serde_json::to_value(m).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/inclusion/parametres", Some(corps))
            .await
    }
}

impl ApiClient {
    /// `GET /inclusion/mes-eleves-amenages` : mes élèves ayant des mesures en vigueur, avec l'état de lecture.
    /// Lecture tracée par le serveur : l'écran charge une fois, sans rafraîchissement automatique.
    pub async fn inclusion_mes_eleves_amenages(&self) -> Result<Vec<EleveAmenageDto>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mes-eleves-amenages", None)
            .await
    }

    /// La même liste pour les seuls élèves d'une feuille d'appel.
    pub async fn inclusion_amenages_parmi(
        &self,
        eleves: &[Uuid],
    ) -> Result<Vec<EleveAmenageDto>, ApiError> {
        let ids: Vec<String> = eleves.iter().map(Uuid::to_string).collect();
        self.appel(
            Methode::Get,
            &format!("/inclusion/mes-eleves-amenages?eleves={}", ids.join(",")),
            None,
        )
        .await
    }

    /// `POST /inclusion/mesures/lecture` : accuse lecture des mesures de l'élève et les renvoie.
    pub async fn inclusion_accuser_lecture(
        &self,
        eleve_id: uuid::Uuid,
    ) -> Result<Vec<MesureServieDto>, ApiError> {
        let corps = serde_json::to_value(AccuserLectureDto { eleve_id })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/inclusion/mesures/lecture", Some(corps))
            .await
    }

    /// `GET /inclusion/mes-accompagnes` : élèves que j'accompagne (affectation en cours).
    pub async fn inclusion_mes_accompagnes(&self) -> Result<Vec<MonAccompagneDto>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mes-accompagnes", None)
            .await
    }
}

impl ApiClient {
    /// `GET /inclusion/accompagnements/{id}/notes` : notes de l'accompagnement (lecture tracée : à la demande seulement).
    pub async fn inclusion_notes_accompagnement(
        &self,
        accompagnement_id: uuid::Uuid,
    ) -> Result<Vec<NoteAccompagnementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/accompagnements/{accompagnement_id}/notes"),
            None,
        )
        .await
    }

    /// `POST /inclusion/accompagnements/{id}/notes` (201) : ajoute une note. Pas d'`Idempotency-Key` : l'écran
    /// recharge les notes après une erreur réseau avant de proposer de réessayer.
    pub async fn inclusion_noter_accompagnement(
        &self,
        accompagnement_id: uuid::Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(NouvelleNoteDto {
            texte: texte.to_string(),
        })
        .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/accompagnements/{accompagnement_id}/notes"),
                Some(corps),
            )
            .await?;
        Ok(())
    }
}

impl ApiClient {
    /// `GET /inclusion/mes-mesures?eleve=` : mesures expliquées d'un élève (lecture tracée : une fois par ouverture).
    /// L'élève passe son propre identifiant, la famille celui de l'enfant choisi.
    pub async fn inclusion_mes_mesures(
        &self,
        eleve_id: uuid::Uuid,
    ) -> Result<Vec<MaMesureDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/mes-mesures?eleve={eleve_id}"),
            None,
        )
        .await
    }

    /// `POST /inclusion/mesures/retour` (201) : l'élève donne son avis sur une mesure. Pas d'`Idempotency-Key`.
    pub async fn inclusion_donner_retour(
        &self,
        eleve_id: uuid::Uuid,
        code: &str,
        avis: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(DonnerRetourDto {
            eleve_id,
            code: code.to_string(),
            avis: avis.to_string(),
        })
        .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(Methode::Post, "/inclusion/mesures/retour", Some(corps))
            .await?;
        Ok(())
    }

    /// `POST /inclusion/mes-convocations/{reunion}/accuse` : `convocation` ou `releve`.
    pub async fn inclusion_convocation_accuser(
        &self,
        reunion: Uuid,
        objet: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/mes-convocations/{reunion}/accuse"),
            Some(serde_json::json!({ "objet": objet })),
        )
        .await
    }

    /// `GET /inclusion/mes-convocations[?langue=xx]` : mes convocations ; avec `langue`, la famille et l'élève
    /// reçoivent en plus le modèle validé dans cette langue. **L'appelant ne passe qu'une langue déjà contrôlée**
    /// (2 ou 3 lettres ASCII minuscules) : elle est insérée telle quelle dans l'adresse.
    pub async fn inclusion_mes_convocations(
        &self,
        langue: Option<&str>,
    ) -> Result<Vec<MaConvocationDto>, ApiError> {
        let chemin = match langue {
            Some(l)
                if l.len() <= 3 && l.bytes().all(|b| b.is_ascii_lowercase()) && l.len() >= 2 =>
            {
                format!("/inclusion/mes-convocations?langue={l}")
            }
            _ => "/inclusion/mes-convocations".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /inclusion/besoins` (INC-110) : signaler une difficulté observée, sans diagnostic.
    pub async fn inclusion_besoin_signaler(
        &self,
        eleve: Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "texte": texte });
        let _: serde_json::Value = self
            .appel(Methode::Post, "/inclusion/besoins", Some(corps))
            .await?;
        Ok(())
    }

    /// `GET /inclusion/besoins` : besoins signalés, à traiter.
    pub async fn inclusion_besoins(&self) -> Result<Vec<BesoinInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/besoins", None).await
    }

    /// `POST /inclusion/besoins/{id}/sans-suite`.
    pub async fn inclusion_besoin_sans_suite(&self, id: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/inclusion/besoins/{id}/sans-suite");
        let _: serde_json::Value = self.appel(Methode::Post, &chemin, None).await?;
        Ok(())
    }

    /// `GET /inclusion/dossiers` : dossiers ouverts.
    pub async fn inclusion_dossiers(&self) -> Result<Vec<DossierInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/dossiers", None).await
    }

    /// `GET /inclusion/dossiers?eleve=`.
    pub async fn inclusion_dossiers_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DossierInclusion>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/dossiers?eleve={eleve}"),
            None,
        )
        .await
    }

    /// `POST /inclusion/dossiers`.
    pub async fn inclusion_dossier_ouvrir(
        &self,
        eleve: Uuid,
        piste: &str,
        besoin: Option<Uuid>,
    ) -> Result<DossierInclusion, ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "piste": piste, "besoin_id": besoin });
        self.appel(Methode::Post, "/inclusion/dossiers", Some(corps))
            .await
    }

    /// `POST /inclusion/dossiers/{id}/redaction` (hors PAP) ou `/avis` (PAP : avis du médecin d'abord).
    pub async fn inclusion_dossier_avancer(
        &self,
        id: Uuid,
        avis: bool,
    ) -> Result<DossierInclusion, ApiError> {
        let geste = if avis { "avis" } else { "redaction" };
        self.appel(
            Methode::Post,
            &format!("/inclusion/dossiers/{id}/{geste}"),
            None,
        )
        .await
    }

    /// `POST /inclusion/dossiers/{id}/reconduction` : nouvelle version reprise de la version en vigueur, à faire signer.
    pub async fn inclusion_dossier_reconduire(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/inclusion/dossiers/{id}/reconduction"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    /// `POST /inclusion/dossiers/{id}/cloture`.
    pub async fn inclusion_dossier_clore(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<DossierInclusion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/dossiers/{id}/cloture"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /inclusion/avis-a-rendre` : médecin du cercle de soins.
    pub async fn inclusion_avis_a_rendre(&self) -> Result<Vec<AvisARendreInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/avis-a-rendre", None)
            .await
    }

    /// `POST /inclusion/dossiers/{id}/avis/reponse` : `favorable` ou `defavorable`.
    pub async fn inclusion_avis_rendre(&self, dossier: Uuid, sens: &str) -> Result<(), ApiError> {
        let chemin = format!("/inclusion/dossiers/{dossier}/avis/reponse");
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &chemin,
                Some(serde_json::json!({ "sens": sens })),
            )
            .await?;
        Ok(())
    }

    /// `GET /inclusion/versions/{id}`.
    pub async fn inclusion_version(&self, id: Uuid) -> Result<VersionInclusion, ApiError> {
        self.appel(Methode::Get, &format!("/inclusion/versions/{id}"), None)
            .await
    }

    /// `POST /inclusion/dossiers/{id}/versions` : nouvelle version à partir des codes du catalogue.
    pub async fn inclusion_version_creer(
        &self,
        dossier: Uuid,
        codes: &[String],
    ) -> Result<VersionInclusion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/dossiers/{dossier}/versions"),
            Some(serde_json::json!({ "codes": codes })),
        )
        .await
    }

    /// `POST /inclusion/versions/{id}/soumission` ou `/abandon`.
    pub async fn inclusion_version_geste(
        &self,
        id: Uuid,
        soumettre: bool,
    ) -> Result<VersionInclusion, ApiError> {
        let geste = if soumettre { "soumission" } else { "abandon" };
        self.appel(
            Methode::Post,
            &format!("/inclusion/versions/{id}/{geste}"),
            None,
        )
        .await
    }

    /// `GET /inclusion/a-signer` : les versions qui attendent ma signature.
    pub async fn inclusion_a_signer(&self) -> Result<Vec<VersionInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/a-signer", None).await
    }

    /// `POST /inclusion/versions/{id}/signature`.
    pub async fn inclusion_version_signer(
        &self,
        id: Uuid,
        partie: &str,
        empreinte: &str,
    ) -> Result<VersionInclusion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/versions/{id}/signature"),
            Some(serde_json::json!({ "partie": partie, "empreinte": empreinte })),
        )
        .await
    }
}
