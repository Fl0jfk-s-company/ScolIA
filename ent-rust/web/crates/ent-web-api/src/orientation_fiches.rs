//! Fiches de dialogue d'orientation (socle 23) : campagnes, saisie des familles, avis, décision, appel.
//! Le serveur décide des droits et des actions ouvertes ; ce client ne fait qu'appeler.

use ent_types::orientation::{
    AvisSaisieDto, CampagneCopieDto, CampagneDto, CampagneSaisieDto, CodeLienBody,
    CommissionPublicDto, DefiOrientationDto, DepotSaisieDto, DestinationDto, DestinationMajDto,
    DestinationSaisieDto, EntretienSaisieDto, EnvoiDto, EtapeSaisieDto, FicheDto, FicheLigneDto,
    GenerationDto, JetonLienBody, LienPublicDto, MaFicheDto, ModeleCampagneDto, ModeleSaisieDto,
    PreuvePasskeyDto, QuestionDto, QuestionSaisieDto, RedoublementSaisieDto, ReglagesCampagneDto,
    RemiseSaisieDto, ReponsePapierDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/orientation/dialogue";

#[derive(serde::Deserialize)]
struct Nombre {
    nombre: i64,
}

impl ApiClient {
    async fn fdo_post(&self, chemin: String, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, &chemin, Some(corps)).await?;
        Ok(())
    }

    fn fdo_corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
        serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
    }

    // ── Lien personnel d'un responsable sans compte : aucune session. ──

    pub async fn fdo_lien_consulter(
        &self,
        id: Uuid,
        b: &JetonLienBody,
    ) -> Result<LienPublicDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/lien/{id}/consulter"),
            Some(Self::fdo_corps(b)?),
        )
        .await
    }

    pub async fn fdo_lien_code(&self, id: Uuid, b: &JetonLienBody) -> Result<(), ApiError> {
        self.fdo_post(format!("/orientation/lien/{id}/code"), Self::fdo_corps(b)?)
            .await
    }

    pub async fn fdo_lien_fiche(&self, id: Uuid, b: &CodeLienBody) -> Result<FicheDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/lien/{id}/fiche"),
            Some(Self::fdo_corps(b)?),
        )
        .await
    }

    pub async fn fdo_modeles(&self) -> Result<Vec<ModeleCampagneDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/modeles"), None)
            .await
    }

    pub async fn fdo_depuis_modele(&self, s: &ModeleSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/modeles"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_redoublement(
        &self,
        id: Uuid,
        s: &RedoublementSaisieDto,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/redoublement"),
            Self::fdo_corps(s)?,
        )
        .await
    }

    pub async fn fdo_destinations(&self) -> Result<Vec<DestinationDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/destinations"), None)
            .await
    }

    pub async fn fdo_destination_creer(&self, s: &DestinationSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/destinations"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_destination_modifier(
        &self,
        id: Uuid,
        s: &DestinationMajDto,
    ) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/destinations/{id}"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_campagnes(&self) -> Result<Vec<CampagneDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/campagnes"), None)
            .await
    }

    pub async fn fdo_campagne(&self, id: Uuid) -> Result<CampagneDto, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/campagnes/{id}"), None)
            .await
    }

    pub async fn fdo_campagne_creer(&self, s: &CampagneSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/campagnes"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_campagne_copier(
        &self,
        id: Uuid,
        s: &CampagneCopieDto,
    ) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/campagnes/{id}/copie"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_etape(&self, id: Uuid, s: &EtapeSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/campagnes/{id}/etapes"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_activer(&self, id: Uuid) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/campagnes/{id}/activation"),
            serde_json::json!({}),
        )
        .await
    }

    pub async fn fdo_abandonner(&self, id: Uuid) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/campagnes/{id}/abandon"),
            serde_json::json!({}),
        )
        .await
    }

    pub async fn fdo_reglages(&self, id: Uuid) -> Result<ReglagesCampagneDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{BASE}/campagnes/{id}/reglages"),
            None,
        )
        .await
    }

    pub async fn fdo_regler(&self, id: Uuid, s: &ReglagesCampagneDto) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/campagnes/{id}/reglages"),
            Self::fdo_corps(s)?,
        )
        .await
    }

    pub async fn fdo_questions(&self, id: Uuid) -> Result<Vec<QuestionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{BASE}/campagnes/{id}/questions"),
            None,
        )
        .await
    }

    pub async fn fdo_question_creer(
        &self,
        id: Uuid,
        s: &QuestionSaisieDto,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/campagnes/{id}/questions"),
            Self::fdo_corps(s)?,
        )
        .await
    }

    pub async fn fdo_question_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("{BASE}/questions/{id}"), None)
            .await?;
        Ok(())
    }

    pub async fn fdo_generer(&self, id: Uuid) -> Result<GenerationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/campagnes/{id}/generation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `tous` : renvoie aussi aux familles déjà prévenues ; sinon seulement les fiches jamais envoyées.
    pub async fn fdo_envoyer(
        &self,
        id: Uuid,
        fiches: Option<Vec<Uuid>>,
        tous: bool,
    ) -> Result<EnvoiDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/campagnes/{id}/envoi"),
            Some(serde_json::json!({ "fiches": fiches, "tous": tous })),
        )
        .await
    }

    /// `geste` : `geler`, `degeler` ou `clore`.
    pub async fn fdo_passer(&self, id: Uuid, geste: &str) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/campagnes/{id}/etat"),
            serde_json::json!({ "geste": geste }),
        )
        .await
    }

    pub async fn fdo_tableau(&self, id: Uuid) -> Result<Vec<FicheLigneDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/campagnes/{id}/fiches"), None)
            .await
    }

    pub async fn fdo_fiche_ajouter(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/campagnes/{id}/fiches"),
            serde_json::json!({ "eleve_id": eleve }),
        )
        .await
    }

    pub async fn fdo_avis_publier(
        &self,
        campagne: Uuid,
        moment: &str,
        fiche: Option<Uuid>,
    ) -> Result<i64, ApiError> {
        let n: Nombre = self
            .appel(
                Methode::Post,
                &format!("{BASE}/campagnes/{campagne}/avis-publication"),
                Some(serde_json::json!({ "moment": moment, "fiche_id": fiche })),
            )
            .await?;
        Ok(n.nombre)
    }

    pub async fn fdo_decisions_conformes(&self, campagne: Uuid) -> Result<i64, ApiError> {
        let n: Nombre = self
            .appel(
                Methode::Post,
                &format!("{BASE}/campagnes/{campagne}/decisions-conformes"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(n.nombre)
    }

    pub async fn fdo_mes_fiches(&self) -> Result<Vec<MaFicheDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/mes-fiches"), None)
            .await
    }

    pub async fn fdo_fiche(&self, id: Uuid) -> Result<FicheDto, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/fiches/{id}"), None)
            .await
    }

    pub async fn fdo_fiche_retirer(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/retrait"),
            serde_json::json!({ "motif": motif }),
        )
        .await
    }

    pub async fn fdo_deposer(&self, id: Uuid, s: &DepotSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/fiches/{id}/voeux"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_confirmer(
        &self,
        id: Uuid,
        accord: bool,
        motif: Option<String>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/confirmation"),
            serde_json::json!({ "accord": accord, "motif": motif }),
        )
        .await
    }

    /// `resolution` : `maintien_famille` ou `avis_conseil`.
    pub async fn fdo_resoudre(
        &self,
        id: Uuid,
        resolution: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/resolution"),
            serde_json::json!({ "resolution": resolution, "motif": motif }),
        )
        .await
    }

    pub async fn fdo_avis_eleve(&self, id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/avis-eleve"),
            serde_json::json!({ "texte": texte }),
        )
        .await
    }

    /// `moment` : `provisoire` ou `proposition`.
    pub async fn fdo_avis_preparer(
        &self,
        id: Uuid,
        moment: &str,
        avis: &[AvisSaisieDto],
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/avis"),
            serde_json::json!({ "moment": moment, "avis": avis }),
        )
        .await
    }

    pub async fn fdo_entretien(&self, id: Uuid, s: &EntretienSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/entretiens"),
            Self::fdo_corps(s)?,
        )
        .await
    }

    pub async fn fdo_decider(
        &self,
        id: Uuid,
        destination: Uuid,
        motivation: Option<String>,
        motif_avenant: Option<String>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/decision"),
            serde_json::json!({ "destination_id": destination, "motivation": motivation, "motif_avenant": motif_avenant }),
        )
        .await
    }

    pub async fn fdo_repondre(
        &self,
        id: Uuid,
        accepte: bool,
        motif: Option<String>,
        preuve: Option<PreuvePasskeyDto>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/reponse"),
            serde_json::json!({ "accepte": accepte, "motif": motif, "preuve": preuve }),
        )
        .await
    }

    pub async fn fdo_remise(&self, id: Uuid, s: &RemiseSaisieDto) -> Result<(), ApiError> {
        self.fdo_post(format!("{BASE}/fiches/{id}/remise"), Self::fdo_corps(s)?)
            .await
    }

    pub async fn fdo_reponse_papier(&self, id: Uuid, s: &ReponsePapierDto) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/reponse-papier"),
            Self::fdo_corps(s)?,
        )
        .await
    }

    pub async fn fdo_constater(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/constat"),
            serde_json::json!({ "motif": motif }),
        )
        .await
    }

    /// Le défi à signer avant un geste sur une décision.
    pub async fn fdo_defi(&self, id: Uuid, geste: &str) -> Result<DefiOrientationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/fiches/{id}/defi"),
            Some(serde_json::json!({ "geste": geste })),
        )
        .await
    }

    pub async fn fdo_appel_retirer(
        &self,
        id: Uuid,
        preuve: Option<PreuvePasskeyDto>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/appel/retrait"),
            serde_json::json!({ "preuve": preuve }),
        )
        .await
    }

    pub async fn fdo_appel_dossier(
        &self,
        id: Uuid,
        commission: Option<String>,
        commission_le: Option<chrono::NaiveDate>,
        piece_attendue: Option<String>,
        piece_recue: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/appel/dossier"),
            serde_json::json!({
                "commission": commission, "commission_le": commission_le,
                "piece_attendue": piece_attendue, "piece_recue": piece_recue,
            }),
        )
        .await
    }

    /// `geste` : `transmettre` ou `clore`.
    pub async fn fdo_appel_passer(&self, id: Uuid, geste: &str) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/appel/etat"),
            serde_json::json!({ "geste": geste }),
        )
        .await
    }

    pub async fn fdo_commission_ajouter(
        &self,
        id: Uuid,
        nom: &str,
        qualite: &str,
        courriel: Option<String>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/appel/membres"),
            serde_json::json!({ "nom": nom, "qualite": qualite, "courriel": courriel }),
        )
        .await
    }

    pub async fn fdo_commission_envoyer(&self, id: Uuid, membre: Uuid) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/commission/{membre}/envoyer"),
            serde_json::json!({}),
        )
        .await
    }

    pub async fn fdo_piece_sous_pli(
        &self,
        id: Uuid,
        piece: Uuid,
        sous_pli: bool,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/appel/pieces/{piece}/sous-pli"),
            serde_json::json!({ "sous_pli": sous_pli }),
        )
        .await
    }

    // ── Membre de la commission d'appel sans compte. ──

    pub async fn fdo_commission_consulter(
        &self,
        id: Uuid,
        b: &JetonLienBody,
    ) -> Result<CommissionPublicDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/commission/{id}/consulter"),
            Some(Self::fdo_corps(b)?),
        )
        .await
    }

    pub async fn fdo_commission_code(&self, id: Uuid, b: &JetonLienBody) -> Result<(), ApiError> {
        self.fdo_post(
            format!("/orientation/commission/{id}/code"),
            Self::fdo_corps(b)?,
        )
        .await
    }

    pub async fn fdo_commission_dossier(
        &self,
        id: Uuid,
        b: &CodeLienBody,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets_post(
            &self.url(&format!("/orientation/commission/{id}/dossier")),
            self.auth(),
            Some(Self::fdo_corps(b)?),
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

    pub async fn fdo_commission_retirer(&self, id: Uuid, membre: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("{BASE}/fiches/{id}/appel/membres/{membre}"),
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn fdo_maintien(&self, id: Uuid, accorder: bool) -> Result<(), ApiError> {
        let suite = if accorder { "/accord" } else { "" };
        self.fdo_post(
            format!("{BASE}/fiches/{id}/maintien{suite}"),
            serde_json::json!({}),
        )
        .await
    }

    pub async fn fdo_appel_decider(
        &self,
        id: Uuid,
        destination: Option<Uuid>,
        observations: Option<String>,
    ) -> Result<(), ApiError> {
        self.fdo_post(
            format!("{BASE}/fiches/{id}/appel/decision"),
            serde_json::json!({ "destination_id": destination, "observations": observations }),
        )
        .await
    }

    /// PDF `fiche`, `decision` ou `appel`, produit à la demande.
    pub async fn fdo_document(&self, id: Uuid, sorte: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("{BASE}/fiches/{id}/documents/{sorte}")),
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

    pub async fn fdo_tableur(&self, campagne: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("{BASE}/campagnes/{campagne}/tableur")),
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
}
