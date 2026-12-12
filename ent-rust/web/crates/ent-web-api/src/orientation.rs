//! Orientation (socle 37, lot OR1) : paramètres de l'année, calendrier daté et sourcé, types d'activités, référentiel de la
//! fiche Avenir, catalogue des formations cibles. Le serveur décide des droits (`orientation.plan_gerer`,
//! `orientation.catalogue_gerer`) ; ce client ne fait qu'appeler.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParametreAnneeOri {
    pub annee_id: Uuid,
    pub existe: bool,
    pub demi_journees_prevues_defaut: i16,
    pub date_controle_sans_solution: Option<NaiveDate>,
    pub date_cloture_suivi: Option<NaiveDate>,
    /// `doublon` (aucun envoi aux familles) ou `reel`.
    pub mode_campagne: String,
    pub mode_decide_le: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DateCalendrierOri {
    pub nature: String,
    pub libelle: String,
    pub groupe: String,
    pub le: Option<NaiveDate>,
    pub heure: Option<NaiveTime>,
    pub source: Option<String>,
    pub a_verifier: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TypeActiviteOri {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub compte_demi_journee: bool,
    pub ordre: i16,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChampAvenirOri {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
    pub ordre: i16,
    pub a_verifier: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AvisChefOri {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub rang: i16,
    pub exige_relecture: bool,
    pub a_verifier: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReferentielAvenirOri {
    pub champs: Vec<ChampAvenirOri>,
    pub avis: Vec<AvisChefOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FormationCibleOri {
    pub id: Uuid,
    pub libelle: String,
    pub code_bcn: Option<String>,
    pub uai: Option<String>,
    pub etablissement_libelle: String,
    pub commune: Option<String>,
    pub statut: String,
    pub voie: Option<String>,
    pub recrutement_particulier: bool,
    pub origine: String,
    pub archive: bool,
    pub version: i32,
}

/// Saisie d'une formation cible (création ou modification : `version` = version lue).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieFormationOri {
    pub libelle: String,
    pub code_bcn: String,
    pub uai: String,
    pub etablissement_libelle: String,
    pub commune: String,
    pub statut: String,
    pub voie: String,
    pub recrutement_particulier: bool,
    pub version: i32,
}

fn opt(t: &str) -> Option<&str> {
    let t = t.trim();
    (!t.is_empty()).then_some(t)
}

impl ApiClient {
    /// `GET /orientation/annees/{annee}/parametres`.
    pub async fn ori_parametre(&self, annee: Uuid) -> Result<ParametreAnneeOri, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/annees/{annee}/parametres"),
            None,
        )
        .await
    }

    /// `PUT /orientation/annees/{annee}/parametres` (version lue ; 0 si aucune ligne).
    pub async fn ori_modifier_parametre(
        &self,
        annee: Uuid,
        demi_journees: i16,
        controle: Option<NaiveDate>,
        cloture: Option<NaiveDate>,
        version: i32,
    ) -> Result<ParametreAnneeOri, ApiError> {
        let corps = serde_json::json!({
            "demi_journees_prevues_defaut": demi_journees, "date_controle_sans_solution": controle,
            "date_cloture_suivi": cloture, "version": version,
        });
        self.appel(
            Methode::Put,
            &format!("/orientation/annees/{annee}/parametres"),
            Some(corps),
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/mode` : `reel` exige `confirme`.
    pub async fn ori_decider_mode(
        &self,
        annee: Uuid,
        mode: &str,
        version: i32,
        confirme: bool,
    ) -> Result<ParametreAnneeOri, ApiError> {
        let corps = serde_json::json!({ "mode": mode, "version": version, "confirme": confirme });
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/mode"),
            Some(corps),
        )
        .await
    }

    /// `GET /orientation/annees/{annee}/calendrier` : les dix-huit dates, posées ou non.
    pub async fn ori_calendrier(&self, annee: Uuid) -> Result<Vec<DateCalendrierOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/annees/{annee}/calendrier"),
            None,
        )
        .await
    }

    /// `PUT /orientation/annees/{annee}/calendrier/{nature}`.
    pub async fn ori_poser_date(
        &self,
        annee: Uuid,
        nature: &str,
        le: NaiveDate,
        source: &str,
        a_verifier: bool,
    ) -> Result<Vec<DateCalendrierOri>, ApiError> {
        let corps = serde_json::json!({ "le": le, "source": source, "a_verifier": a_verifier });
        self.appel(
            Methode::Put,
            &format!("/orientation/annees/{annee}/calendrier/{nature}"),
            Some(corps),
        )
        .await
    }

    /// `DELETE /orientation/annees/{annee}/calendrier/{nature}`.
    pub async fn ori_retirer_date(
        &self,
        annee: Uuid,
        nature: &str,
    ) -> Result<Vec<DateCalendrierOri>, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/orientation/annees/{annee}/calendrier/{nature}"),
            None,
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/calendrier/reprise` : dates de l'année précédente, décalées, « à vérifier ».
    pub async fn ori_reprendre_calendrier(
        &self,
        annee: Uuid,
        depuis: Uuid,
    ) -> Result<Vec<DateCalendrierOri>, ApiError> {
        let corps = serde_json::json!({ "depuis_annee_id": depuis });
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/calendrier/reprise"),
            Some(corps),
        )
        .await
    }

    /// `GET /orientation/types-activite`.
    pub async fn ori_types(&self, archives: bool) -> Result<Vec<TypeActiviteOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/types-activite?archives={archives}"),
            None,
        )
        .await
    }

    /// `POST /orientation/types-activite/prereglages` : ajoute les dix types préréglés manquants.
    pub async fn ori_preregler_types(&self) -> Result<Vec<TypeActiviteOri>, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/types-activite/prereglages",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /orientation/types-activite`.
    pub async fn ori_creer_type(
        &self,
        code: &str,
        libelle: &str,
        compte_demi_journee: bool,
    ) -> Result<TypeActiviteOri, ApiError> {
        let corps = serde_json::json!({ "code": code, "libelle": libelle, "compte_demi_journee": compte_demi_journee });
        self.appel(Methode::Post, "/orientation/types-activite", Some(corps))
            .await
    }

    /// `POST /orientation/types-activite/{id}/archivage`.
    pub async fn ori_archiver_type(
        &self,
        id: Uuid,
        archiver: bool,
    ) -> Result<TypeActiviteOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/types-activite/{id}/archivage"),
            Some(serde_json::json!({ "archiver": archiver })),
        )
        .await
    }

    /// `GET /orientation/annees/{annee}/fiche-avenir/champs`.
    pub async fn ori_champs_avenir(&self, annee: Uuid) -> Result<Vec<ChampAvenirOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/annees/{annee}/fiche-avenir/champs"),
            None,
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/fiche-avenir/champs/prereglages`.
    pub async fn ori_preregler_champs(&self, annee: Uuid) -> Result<Vec<ChampAvenirOri>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/fiche-avenir/champs/prereglages"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/fiche-avenir/champs`.
    pub async fn ori_creer_champ(
        &self,
        annee: Uuid,
        code: &str,
        libelle: &str,
        longueur_max: i16,
        ordre: i16,
    ) -> Result<ChampAvenirOri, ApiError> {
        let corps = serde_json::json!({ "code": code, "libelle": libelle, "longueur_max": longueur_max, "ordre": ordre, "a_verifier": false });
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/fiche-avenir/champs"),
            Some(corps),
        )
        .await
    }

    /// `PUT /orientation/annees/{annee}/fiche-avenir/champs/{id}`.
    pub async fn ori_modifier_champ(
        &self,
        annee: Uuid,
        c: &ChampAvenirOri,
        longueur_max: i16,
        a_verifier: bool,
    ) -> Result<ChampAvenirOri, ApiError> {
        let corps = serde_json::json!({ "code": c.code, "libelle": c.libelle, "longueur_max": longueur_max, "ordre": c.ordre, "a_verifier": a_verifier });
        self.appel(
            Methode::Put,
            &format!("/orientation/annees/{annee}/fiche-avenir/champs/{}", c.id),
            Some(corps),
        )
        .await
    }

    /// `DELETE /orientation/annees/{annee}/fiche-avenir/champs/{id}`.
    pub async fn ori_retirer_champ(&self, annee: Uuid, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/orientation/annees/{annee}/fiche-avenir/champs/{id}"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `GET /orientation/annees/{annee}/fiche-avenir/avis`.
    pub async fn ori_avis_chef(&self, annee: Uuid) -> Result<Vec<AvisChefOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/annees/{annee}/fiche-avenir/avis"),
            None,
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/fiche-avenir/avis`.
    pub async fn ori_creer_avis(
        &self,
        annee: Uuid,
        code: &str,
        libelle: &str,
        rang: i16,
        exige_relecture: bool,
    ) -> Result<AvisChefOri, ApiError> {
        let corps = serde_json::json!({ "code": code, "libelle": libelle, "rang": rang, "exige_relecture": exige_relecture, "a_verifier": false });
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/fiche-avenir/avis"),
            Some(corps),
        )
        .await
    }

    /// `DELETE /orientation/annees/{annee}/fiche-avenir/avis/{id}`.
    pub async fn ori_retirer_avis(&self, annee: Uuid, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/orientation/annees/{annee}/fiche-avenir/avis/{id}"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `POST /orientation/annees/{annee}/fiche-avenir/reprise`.
    pub async fn ori_reprendre_referentiel(
        &self,
        annee: Uuid,
        depuis: Uuid,
    ) -> Result<ReferentielAvenirOri, ApiError> {
        let corps = serde_json::json!({ "depuis_annee_id": depuis });
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/fiche-avenir/reprise"),
            Some(corps),
        )
        .await
    }

    /// `GET /orientation/formations?q=&statut=&archivees=`.
    pub async fn ori_formations(
        &self,
        q: &str,
        statut: &str,
        archivees: bool,
    ) -> Result<Vec<FormationCibleOri>, ApiError> {
        let mut chemin = format!("/orientation/formations?archivees={archivees}");
        if let Some(q) = opt(q) {
            chemin.push_str(&format!("&q={}", urlencoding_minimal(q)));
        }
        if !statut.is_empty() {
            chemin.push_str(&format!("&statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /orientation/formations`.
    pub async fn ori_creer_formation(
        &self,
        s: &SaisieFormationOri,
    ) -> Result<FormationCibleOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/formations",
            Some(corps_formation(s)),
        )
        .await
    }

    /// `POST /orientation/formations/{id}/archivage`.
    pub async fn ori_archiver_formation(
        &self,
        id: Uuid,
        archiver: bool,
    ) -> Result<FormationCibleOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/formations/{id}/archivage"),
            Some(serde_json::json!({ "archiver": archiver })),
        )
        .await
    }
}

fn corps_formation(s: &SaisieFormationOri) -> serde_json::Value {
    serde_json::json!({
        "libelle": s.libelle.trim(), "code_bcn": opt(&s.code_bcn), "uai": opt(&s.uai),
        "etablissement_libelle": s.etablissement_libelle.trim(), "commune": opt(&s.commune), "statut": s.statut,
        "voie": opt(&s.voie), "recrutement_particulier": s.recrutement_particulier, "version": s.version,
    })
}

/// Encodage pour une valeur de requête (RFC 3986, caractères non réservés conservés).
fn urlencoding_minimal(t: &str) -> String {
    let mut s = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_recherche_est_encodee() {
        assert_eq!(
            urlencoding_minimal("lycée Saint-Jean"),
            "lyc%C3%A9e%20Saint-Jean"
        );
        assert_eq!(urlencoding_minimal("a&b=c%"), "a%26b%3Dc%25");
    }

    #[test]
    fn le_corps_de_formation_omet_les_champs_vides() {
        let c = corps_formation(&SaisieFormationOri {
            libelle: " 2de GT ".into(),
            etablissement_libelle: "Lycée".into(),
            statut: "public".into(),
            ..Default::default()
        });
        assert_eq!(c["libelle"], "2de GT");
        assert!(c["uai"].is_null() && c["commune"].is_null());
    }
}
