//! Apprentissage (socle 51, lots PBA9 et PBA10) : `/apprentissage/*` d'`ent-api`. Le serveur juge les droits
//! (`apprentissage.livret`, `apprentissage.derogations`) et toutes les règles ; ce client ne fait que transporter.
//! L'avis d'aptitude ne porte jamais de contenu médical : seulement des dates.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AlerteApprentissage {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub a: DateTime<Utc>,
    pub nature: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DerogationTravaux {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub declaree_le: NaiveDate,
    pub echeance: NaiveDate,
    pub retiree_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceDerogation {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub echeance: NaiveDate,
    pub jours_restants: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReferentApprentissage {
    pub id: Uuid,
    pub nature: String,
    pub personne_id: Uuid,
    #[serde(default)]
    pub nom: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContratSuiviApi {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EchangeCfa {
    pub id: Uuid,
    pub cfa_libelle: String,
    pub adaptateur_code: String,
    pub frequence: String,
    pub actif: bool,
}

/// Résultat d'un export figé (assiduité ou évaluations) : seule l'empreinte et le nombre de lignes sont affichés.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ExportCfa {
    pub id: Uuid,
    pub empreinte: String,
    pub lignes: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StatutEffectif {
    pub statut: String,
    pub effectif: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct IndicateursCalcules {
    pub jour: NaiveDate,
    pub effectifs_par_statut: Vec<StatutEffectif>,
    pub contrats_en_cours: i64,
    pub ruptures_sur_la_periode: i64,
    pub jours_centre_attendus: i64,
    pub jours_absents: i64,
    pub taux_presence_centre: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IndicateurPublieApi {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub valeur: String,
    pub unite: String,
    pub millesime: String,
    pub source_url: String,
    pub releve_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EssaiApprentissage {
    pub jours_comptes: i64,
    pub jours_restants: i64,
    pub fin_estimee: Option<NaiveDate>,
    pub terminee: bool,
    pub alerte: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TauxCentreApi {
    pub jours_centre: i64,
    pub jours_total: i64,
    pub pourcent: f64,
    pub sous_le_seuil: bool,
}

/// Lien ouvert pour un maître d'apprentissage : le jeton n'est rendu qu'une fois.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienOuvert {
    pub id: Uuid,
    pub jeton: String,
}

/// Contrat à signer par le titulaire d'un apprenti mineur.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContratASignerApi {
    pub contrat_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignatureTitulaireApi {
    pub personne_id: Uuid,
    pub nom: String,
    pub mode: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccompagnementApi {
    pub id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub ouvert_le: NaiveDate,
    pub echeance: NaiveDate,
    pub suivi: Option<String>,
    pub clos_le: Option<NaiveDate>,
}

/// Maître d'apprentissage déclaré sur un contrat.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaitreApprentissageApi {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub email: Option<String>,
}

/// Contact actif de l'entreprise employeuse.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactEmployeurApi {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub fonction: Option<String>,
    pub email: Option<String>,
}

/// Entreprise du carnet, à choisir sans identifiant.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EmployeurApprentissageApi {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siret: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AnneeOptionApi {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GroupeOptionApi {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CalendrierOptionApi {
    pub id: Uuid,
    pub libelle: String,
    pub annee_id: Uuid,
    pub version: i32,
    pub publie: bool,
}

/// Listes de choix des calendriers d'alternance.
#[derive(Clone, Debug, PartialEq, Eq, Default, Deserialize)]
pub struct OptionsAlternanceApi {
    pub annees: Vec<AnneeOptionApi>,
    pub groupes: Vec<GroupeOptionApi>,
    pub calendriers: Vec<CalendrierOptionApi>,
}

/// Désignation du maître : un contact de l'entreprise, ou un nom saisi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesignationMaitre {
    Contact(Uuid),
    Saisi {
        nom: String,
        prenom: String,
        email: Option<String>,
    },
}

impl ApiClient {
    pub async fn apprentissage_maitres(
        &self,
        contrat: Uuid,
    ) -> Result<Vec<MaitreApprentissageApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/contrats/{contrat}/maitres"),
            None,
        )
        .await
    }

    pub async fn apprentissage_declarer_maitre(
        &self,
        contrat: Uuid,
        designation: &DesignationMaitre,
        du: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let corps = match designation {
            DesignationMaitre::Contact(c) => serde_json::json!({ "contact_id": c, "du": du }),
            DesignationMaitre::Saisi { nom, prenom, email } => {
                serde_json::json!({ "nom": nom, "prenom": prenom, "email": email, "du": du })
            }
        };
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/maitres"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_terminer_maitre(
        &self,
        maitre: Uuid,
        au: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/maitres/{maitre}/terminer"),
            Some(serde_json::json!({ "au": au })),
        )
        .await
    }

    pub async fn apprentissage_contacts_employeur(
        &self,
        contrat: Uuid,
    ) -> Result<Vec<ContactEmployeurApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/contrats/{contrat}/contacts-employeur"),
            None,
        )
        .await
    }

    pub async fn apprentissage_employeurs(
        &self,
    ) -> Result<Vec<EmployeurApprentissageApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/employeurs", None)
            .await
    }

    pub async fn apprentissage_options_alternance(&self) -> Result<OptionsAlternanceApi, ApiError> {
        self.appel(Methode::Get, "/apprentissage/alternance-options", None)
            .await
    }

    pub async fn apprentissage_avancer_contrat(
        &self,
        contrat: Uuid,
        etape: &str,
        numero: Option<&str>,
        date_effet: NaiveDate,
        piece: Option<Uuid>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "etape": etape, "numero": numero, "date_effet": date_effet, "piece_objet_id": piece });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/etapes"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_avenant(
        &self,
        contrat: Uuid,
        date_effet: NaiveDate,
        nouvelle_fin: Option<NaiveDate>,
        detail: &str,
        duree_derogatoire: bool,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "date_effet": date_effet, "nouvelle_fin": nouvelle_fin, "detail": detail, "piece_objet_id": null, "duree_derogatoire": duree_derogatoire });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/avenants"),
            Some(corps),
        )
        .await
    }

    /// PBA-192 : contrats que la personne connectée doit signer pour son enfant mineur.
    pub async fn apprentissage_a_signer(&self) -> Result<Vec<ContratASignerApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/mes-contrats-a-signer", None)
            .await
    }

    pub async fn apprentissage_signer(&self, contrat: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/mes-contrats-a-signer/{contrat}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_signatures(
        &self,
        contrat: Uuid,
    ) -> Result<Vec<SignatureTitulaireApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/contrats/{contrat}/signatures"),
            None,
        )
        .await
    }

    pub async fn apprentissage_signature_papier(
        &self,
        contrat: Uuid,
        personne: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/signatures"),
            Some(serde_json::json!({ "personne_id": personne })),
        )
        .await
    }

    pub async fn apprentissage_accompagnements(&self) -> Result<Vec<AccompagnementApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/accompagnements", None)
            .await
    }

    pub async fn apprentissage_accompagnement_suivre(
        &self,
        id: Uuid,
        suivi: &str,
        clore: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/accompagnements/{id}"),
            Some(serde_json::json!({ "suivi": suivi, "clore": clore })),
        )
        .await
    }

    pub async fn apprentissage_terminer_contrat(
        &self,
        contrat: Uuid,
        date_effet: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/fin"),
            Some(serde_json::json!({ "date_effet": date_effet })),
        )
        .await
    }

    pub async fn apprentissage_essai(
        &self,
        contrat: Uuid,
        a: NaiveDate,
    ) -> Result<EssaiApprentissage, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/contrats/{contrat}/essai?a={a}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_ouvrir_lien(
        &self,
        contrat: Uuid,
        personne: Uuid,
        jours: i64,
    ) -> Result<LienOuvert, ApiError> {
        let corps = serde_json::json!({ "personne_id": personne, "valide_jours": jours });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/liens"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_publier_calendrier(&self, calendrier: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/alternances/{calendrier}/publier"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn apprentissage_taux_centre(
        &self,
        calendrier: Uuid,
        seuil: Option<f64>,
    ) -> Result<TauxCentreApi, ApiError> {
        let q = seuil.map_or_else(String::new, |s| format!("?seuil={s}"));
        self.appel(
            Methode::Get,
            &format!("/apprentissage/alternances/{calendrier}/taux{q}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_echanges_cfa(&self) -> Result<Vec<EchangeCfa>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/echanges-cfa", None)
            .await
    }

    pub async fn apprentissage_declarer_echange(
        &self,
        cfa: &str,
        adaptateur: &str,
        frequence: &str,
        champs: &[String],
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "cfa_libelle": cfa, "adaptateur_code": adaptateur, "frequence": frequence, "champs": champs });
        self.appel(Methode::Post, "/apprentissage/echanges-cfa", Some(corps))
            .await
    }

    pub async fn apprentissage_exporter_assiduite(
        &self,
        echange: Uuid,
        mois: NaiveDate,
    ) -> Result<ExportCfa, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/echanges-cfa/{echange}/exports"),
            Some(serde_json::json!({ "mois": mois })),
        )
        .await
    }

    pub async fn apprentissage_exporter_evaluations(
        &self,
        echange: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<ExportCfa, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/echanges-cfa/{echange}/exports-evaluations"),
            Some(serde_json::json!({ "du": du, "au": au })),
        )
        .await
    }

    pub async fn apprentissage_declarer_derogation(
        &self,
        lieu: &str,
        codes: &[String],
        declaree_le: NaiveDate,
        preuve: Uuid,
        echeance: Option<NaiveDate>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "lieu": lieu, "travaux_codes": codes, "declaree_le": declaree_le, "preuve_objet_id": preuve, "echeance": echeance });
        self.appel(Methode::Post, "/apprentissage/derogations", Some(corps))
            .await
    }

    pub async fn apprentissage_enregistrer_aptitude(
        &self,
        eleve: Uuid,
        derogation: Uuid,
        avis_le: NaiveDate,
        valide_jusqu_au: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "derogation_id": derogation, "avis_le": avis_le, "valide_jusqu_au": valide_jusqu_au });
        self.appel(Methode::Post, "/apprentissage/aptitudes", Some(corps))
            .await
    }

    pub async fn apprentissage_indicateurs(
        &self,
        jour: NaiveDate,
    ) -> Result<IndicateursCalcules, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/indicateurs?jour={jour}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_indicateurs_publies(
        &self,
    ) -> Result<Vec<IndicateurPublieApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/indicateurs/publies", None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn apprentissage_publier_indicateur(
        &self,
        code: &str,
        libelle: &str,
        valeur: &str,
        unite: &str,
        millesime: &str,
        source_url: &str,
        releve_le: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "code": code, "libelle": libelle, "valeur": valeur, "unite": unite, "millesime": millesime, "source_url": source_url, "releve_le": releve_le });
        self.appel(
            Methode::Post,
            "/apprentissage/indicateurs/publies",
            Some(corps),
        )
        .await
    }

    /// `POST /apprentissage/contrats` (PBA-190) : saisie d'un contrat à la main.
    pub async fn apprentissage_creer_contrat(
        &self,
        c: &NouveauContratApi,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::to_value(c).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/apprentissage/contrats", Some(corps))
            .await
    }

    pub async fn apprentissage_contrats(&self) -> Result<Vec<ContratSuiviApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/contrats", None)
            .await
    }

    pub async fn apprentissage_planifier_visite(
        &self,
        contrat: Uuid,
        prevue_le: DateTime<Utc>,
        lieu: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "prevue_le": prevue_le, "lieu": if lieu.trim().is_empty() { None } else { Some(lieu.trim()) } });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/visites"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_saisir_livret(
        &self,
        contrat: Uuid,
        code: &str,
        libelle: &str,
        observe_le: NaiveDate,
        appreciation: &str,
        niveau: Option<i16>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "element_code": code, "element_libelle": libelle, "observe_le": observe_le, "appreciation": appreciation, "niveau": niveau });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/livret"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_creer_entretien(
        &self,
        contrat: Uuid,
        tenu_le: NaiveDate,
        compte_rendu: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "tenu_le": tenu_le, "compte_rendu": compte_rendu });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/entretiens"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_signaler(
        &self,
        contrat: Uuid,
        nature: &str,
        description: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "contrat_id": contrat, "nature": nature, "description": description });
        self.appel(Methode::Post, "/apprentissage/alertes", Some(corps))
            .await
    }

    pub async fn apprentissage_alertes(&self) -> Result<Vec<AlerteApprentissage>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/alertes", None)
            .await
    }

    pub async fn apprentissage_traiter_alerte(
        &self,
        alerte: Uuid,
        traitement: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/alertes/{alerte}/traiter"),
            Some(serde_json::json!({ "traitement": traitement })),
        )
        .await
    }

    pub async fn apprentissage_derogations(&self) -> Result<Vec<DerogationTravaux>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/derogations", None)
            .await
    }

    pub async fn apprentissage_echeances(
        &self,
        horizon: i64,
    ) -> Result<Vec<EcheanceDerogation>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/derogations/echeances?horizon={horizon}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_retirer_derogation(
        &self,
        derogation: Uuid,
        le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/derogations/{derogation}/retirer"),
            Some(serde_json::json!({ "le": le })),
        )
        .await
    }

    pub async fn apprentissage_referents(&self) -> Result<Vec<ReferentApprentissage>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/referents", None)
            .await
    }
}

/// Corps de `POST /apprentissage/contrats`.
#[derive(Clone, Debug, serde::Serialize)]
pub struct NouveauContratApi {
    pub eleve_id: Uuid,
    pub source: String,
    pub reference_source: Option<String>,
    pub employeur_entreprise_id: Uuid,
    pub siret_execution: String,
    pub diplome_code: String,
    pub rncp_code: Option<String>,
    pub opco_code: Option<String>,
    pub debut: chrono::NaiveDate,
    pub fin: chrono::NaiveDate,
    pub debut_formation: Option<chrono::NaiveDate>,
    pub numero_depot: Option<String>,
    pub etat_initial: String,
    pub duree_derogatoire: bool,
}
