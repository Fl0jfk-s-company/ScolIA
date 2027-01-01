//! Messagerie, compléments (socle 16) : suivi d'une conversation (participants, lecture, relance, clôture), écrire à
//! un service, message téléphonique, réglages d'une boîte, modèles, envois différés, absence et retour.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParticipantFil {
    pub id: Uuid,
    pub personne_id: Option<Uuid>,
    pub nom: String,
    pub cote: String,
    pub boite: bool,
    pub moi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PassageFil {
    pub de: String,
    pub vers: String,
    pub note: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RedirectionAbsence {
    pub absent: String,
    pub jusqu_au: NaiveDate,
    pub vers: String,
    pub vers_boite_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviFil {
    pub etat: String,
    pub sensible: bool,
    pub peut_ajouter: bool,
    pub peut_clore: bool,
    pub peut_dire_regle: bool,
    pub peut_marquer_sensible: bool,
    pub peut_relancer: bool,
    pub relancee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub participants: Vec<ParticipantFil>,
    #[serde(default)]
    pub passages: Vec<PassageFil>,
    #[serde(default)]
    pub redirections: Vec<RedirectionAbsence>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LectureParticipant {
    pub libelle: String,
    pub lu_depuis: Option<DateTime<Utc>>,
    pub lu_jusqua_message_id: Option<Uuid>,
    pub non_lu_apres_3_jours: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LectureMessage {
    pub message_id: Uuid,
    pub lu: bool,
    pub lu_par: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PriseEnCharge {
    pub libelle: String,
    pub pris_par: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DisponibiliteFil {
    pub libelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LectureFil {
    #[serde(default)]
    pub messages: Vec<LectureMessage>,
    #[serde(default)]
    pub participants: Vec<LectureParticipant>,
    pub prise_en_charge: Option<PriseEnCharge>,
    pub disponibilite: Option<DisponibiliteFil>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CollegueAjoutable {
    pub personne_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EchangeFamille {
    pub fil_id: Uuid,
    pub sujet: String,
    pub famille: String,
    pub dernier_message_le: DateTime<Utc>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EnvoiDiffere {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub sujet: String,
    pub corps: String,
    pub remise_prevue_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttenteRetour {
    pub fil_id: Uuid,
    pub sujet: String,
    pub nouveaux: i64,
    pub dernier_message_le: DateTime<Utc>,
    pub attend_reponse: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DelaisBoite {
    pub ouverts: i64,
    pub plus_ancien_le: Option<DateTime<Utc>>,
    pub mediane_heures: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaRedirection {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub vers: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ServiceEcrivable {
    pub boite_id: Uuid,
    pub libelle: String,
    pub delai_vise_jours: i16,
    pub message_accueil: Option<String>,
    pub ouverte_maintenant: bool,
    pub bandeau_urgence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilDeService {
    pub fil_id: Uuid,
    pub message_id: Uuid,
    pub reponse_auto: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageTelephonique {
    pub boite_libelle: String,
    pub appelant_libelle: Option<String>,
    pub rappel_demande: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModelePortee {
    pub id: Uuid,
    pub titre: String,
    pub sujet: String,
    pub corps: String,
    pub portee: String,
}

impl ApiClient {
    /// Vrai pendant une intrusion ou un confinement : la messagerie n'envoie alors aucun avis.
    pub async fn messagerie_en_crise(&self) -> Result<bool, ApiError> {
        let v: serde_json::Value = self.appel(Methode::Get, "/messagerie/etat", None).await?;
        Ok(v["crise"].as_bool().unwrap_or(false))
    }

    pub async fn suivi_fil(&self, fil: Uuid) -> Result<SuiviFil, ApiError> {
        self.appel(Methode::Get, &format!("/messagerie/fils/{fil}/suivi"), None)
            .await
    }

    pub async fn lecture_fil(&self, fil: Uuid) -> Result<LectureFil, ApiError> {
        self.appel(Methode::Get, &format!("/messages/fils/{fil}/lecture"), None)
            .await
    }

    pub async fn collegues_ajoutables(
        &self,
        fil: Uuid,
    ) -> Result<Vec<CollegueAjoutable>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/fils/{fil}/collegues"),
            None,
        )
        .await
    }

    pub async fn ajouter_participant_fil(&self, fil: Uuid, personne: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/fils/{fil}/participants"),
            Some(json!({ "personne_id": personne })),
        )
        .await
    }

    pub async fn retirer_participant_fil(
        &self,
        fil: Uuid,
        participant: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/messagerie/fils/{fil}/participants/{participant}"),
            None,
        )
        .await
    }

    pub async fn passer_la_main(
        &self,
        fil: Uuid,
        personne: Uuid,
        note: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/fils/{fil}/passer"),
            Some(json!({ "personne_id": personne, "note": note })),
        )
        .await
    }

    pub async fn marquer_fil_sensible(&self, fil: Uuid, sensible: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/messagerie/fils/{fil}/sensible"),
            Some(json!({ "sensible": sensible })),
        )
        .await
    }

    pub async fn clore_fil_messages(&self, fil: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/fils/{fil}/clore"),
            None,
        )
        .await
    }

    pub async fn dire_fil_regle(&self, fil: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/fils/{fil}/regle"),
            None,
        )
        .await
    }

    pub async fn relancer_fil(&self, fil: Uuid) -> Result<usize, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/messagerie/fils/{fil}/relance"),
                None,
            )
            .await?;
        Ok(v["relances"].as_u64().unwrap_or(0) as usize)
    }

    /// Direction : remise immédiate pendant la plage calme, avec un motif tracé.
    pub async fn repondre_en_urgence(
        &self,
        fil: Uuid,
        corps: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messages/fils/{fil}/repondre"),
            Some(json!({ "corps": corps, "urgence_motif": motif })),
        )
        .await
        .map(|_| ())
    }

    pub async fn historique_familles(&self, eleve: Uuid) -> Result<Vec<EchangeFamille>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/eleves/{eleve}/historique"),
            None,
        )
        .await
    }

    pub async fn envois_differes(&self) -> Result<Vec<EnvoiDiffere>, ApiError> {
        self.appel(Methode::Get, "/messagerie/envois-differes", None)
            .await
    }

    pub async fn annuler_envoi_differe(&self, message: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/messages/{message}/annuler"), None)
            .await
    }

    pub async fn modeles_portee(&self) -> Result<Vec<ModelePortee>, ApiError> {
        self.appel(Methode::Get, "/messagerie/modeles", None).await
    }

    /// `portee` : `personnel` ou `etablissement`.
    pub async fn creer_modele_portee(
        &self,
        titre: &str,
        sujet: &str,
        corps: &str,
        portee: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/messagerie/modeles",
            Some(json!({ "titre": titre, "sujet": sujet, "corps": corps, "portee": portee })),
        )
        .await
        .map(|_| ())
    }

    pub async fn retirer_modele(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/messagerie/modeles/{id}"), None)
            .await
    }

    pub async fn delais_boite(&self, boite: Uuid) -> Result<DelaisBoite, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/boites/{boite}/delais"),
            None,
        )
        .await
    }

    pub async fn ma_redirection(&self) -> Result<Option<MaRedirection>, ApiError> {
        self.appel(Methode::Get, "/messagerie/redirection", None)
            .await
    }

    pub async fn poser_redirection(
        &self,
        du: NaiveDate,
        au: NaiveDate,
        personne: Option<Uuid>,
        boite: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/messagerie/redirection",
            Some(json!({ "du": du, "au": au, "personne_id": personne, "boite_id": boite })),
        )
        .await
    }

    pub async fn annuler_redirection(&self) -> Result<(), ApiError> {
        self.appel(Methode::Delete, "/messagerie/redirection", None)
            .await
    }

    pub async fn resume_retour(&self, depuis: NaiveDate) -> Result<Vec<AttenteRetour>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/retour?depuis={depuis}"),
            None,
        )
        .await
    }

    /// Les services à qui l'on peut écrire à propos de cet élève.
    pub async fn services_ecrivables(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ServiceEcrivable>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/eleves/{eleve}/boites"),
            None,
        )
        .await
    }

    /// Les professeurs à qui une famille peut écrire à propos de cet enfant.
    pub async fn professeurs_joignables(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ent_types::messagerie_boites::ProfesseurJoignableDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/eleves/{eleve}/professeurs"),
            None,
        )
        .await
    }

    /// Ouvre un fil avec un professeur ; rend l'identifiant du fil.
    pub async fn ecrire_a_un_professeur(
        &self,
        eleve: Uuid,
        professeur: Uuid,
        sujet: &str,
        corps: &str,
    ) -> Result<Uuid, ApiError> {
        #[derive(serde::Deserialize)]
        struct Id {
            id: Uuid,
        }
        let r: Id = self
            .appel(
                Methode::Post,
                &format!("/messagerie/eleves/{eleve}/professeurs/{professeur}/fils"),
                Some(json!({ "sujet": sujet, "corps": corps })),
            )
            .await?;
        Ok(r.id)
    }

    pub async fn ecrire_a_un_service(
        &self,
        boite: Uuid,
        eleve: Uuid,
        sujet: &str,
        corps: &str,
    ) -> Result<FilDeService, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils"),
            Some(json!({ "eleve_id": eleve, "sujet": sujet, "corps": corps })),
        )
        .await
    }

    pub async fn mes_messages_telephoniques(&self) -> Result<Vec<MessageTelephonique>, ApiError> {
        self.appel(Methode::Get, "/messagerie/messages-telephoniques", None)
            .await
    }

    pub async fn saisir_message_telephonique(
        &self,
        boite: Uuid,
        eleve: Uuid,
        appelant: &str,
        motif: &str,
        rappel: bool,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/messagerie/messages-telephoniques",
            Some(json!({
                "boite_id": boite, "eleve_id": eleve, "appelant_libelle": appelant,
                "motif_code": motif, "rappel_demande": rappel, "texte": texte,
            })),
        )
        .await
        .map(|_| ())
    }

    /// Accueil, réponse automatique (vides : effacés), délai visé et activation d'une boîte.
    pub async fn parametrer_boite(
        &self,
        boite: Uuid,
        accueil: &str,
        reponse_auto: &str,
        delai_jours: i16,
        actif: bool,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/parametres"),
            Some(json!({
                "message_accueil": accueil, "reponse_auto": reponse_auto,
                "delai_vise_jours": delai_jours, "actif": actif,
            })),
        )
        .await
        .map(|_| ())
    }

    /// Remplace les horaires : `(jour 1–7, "HH:MM:SS", "HH:MM:SS")`.
    pub async fn horaires_boite(
        &self,
        boite: Uuid,
        plages: &[(u8, String, String)],
    ) -> Result<(), ApiError> {
        let horaires: Vec<_> = plages
            .iter()
            .map(|(j, d, f)| json!({ "jour_iso": j, "debut": d, "fin": f }))
            .collect();
        self.appel(
            Methode::Put,
            &format!("/messagerie/boites/{boite}/horaires"),
            Some(json!({ "horaires": horaires })),
        )
        .await
    }

    pub async fn mission_boite(&self, boite: Uuid, mission_type: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/missions"),
            Some(json!({ "mission_type": mission_type, "rattacher": true })),
        )
        .await
    }

    pub async fn astreinte_boite(
        &self,
        boite: Uuid,
        personne: Uuid,
        du: DateTime<Utc>,
        au: DateTime<Utc>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/astreinte"),
            Some(json!({ "personne_id": personne, "du": du, "au": au })),
        )
        .await
    }

    pub async fn etiquette_boite(
        &self,
        boite: Uuid,
        code: &str,
        libelle: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/etiquettes"),
            Some(json!({ "code": code, "libelle": libelle })),
        )
        .await
        .map(|_| ())
    }

    pub async fn etiqueter_fil_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
        code: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils/{fil}/etiquette"),
            Some(json!({ "code": code, "poser": true })),
        )
        .await
    }

    pub async fn echeance_fil_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
        echeance: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils/{fil}/echeance"),
            Some(json!({ "echeance": echeance })),
        )
        .await
    }
}
