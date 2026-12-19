//! Post-bac (socle 51, lots PBA2 et PBA4) : `/postbac/*` d'`ent-api`. Le serveur juge les droits (`postbac.unites`, `postbac.cpge`,
//! `cpge.colles`) et toutes les règles ; ce client ne fait que transporter. Les créneaux de colle sont des instants UTC.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Choix {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReferencesPostbac {
    pub annee_courante_id: Option<Uuid>,
    pub annee_courante_libelle: Option<String>,
    pub groupes: Vec<Choix>,
    pub matieres: Vec<Choix>,
    pub agents: Vec<Choix>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CfaPartenaire {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siret: String,
    pub uai: Option<String>,
    pub contact_nom: Option<String>,
    pub contact_courriel: Option<String>,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct UnitePostbac {
    pub id: Uuid,
    pub nature: String,
    pub code: String,
    pub libelle: String,
    pub formation_code: Option<String>,
    pub modele: Option<String>,
    pub cfa_partenaire_id: Option<Uuid>,
    pub convention_objet_id: Option<Uuid>,
    pub numero_declaration_activite: Option<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SousPublic {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub groupe_id: Uuid,
    pub nature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EffectifStatut {
    pub statut: String,
    pub effectif: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConventionCpge {
    pub id: Uuid,
    pub universite_libelle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EtudiantNonInscrit {
    pub eleve_id: Uuid,
    pub declaree: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreTrinome {
    pub eleve_id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Trinome {
    pub id: Uuid,
    pub numero: i16,
    pub membres: Vec<MembreTrinome>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Colloscope {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub annee_id: Uuid,
    pub version: i32,
    pub etat: String,
    pub origine: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Colle {
    pub id: Uuid,
    pub trinome_id: Uuid,
    pub matiere_id: Uuid,
    pub colleur_agent_id: Uuid,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_id: Option<Uuid>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NoteColle {
    pub eleve_id: Uuid,
    pub version: i32,
    pub absent: bool,
    pub note: Option<f64>,
    pub appreciation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HeuresColleur {
    pub colleur_agent_id: Uuid,
    pub minutes: i64,
    pub colles: i64,
}

/// Une offre de colle récurrente pour la proposition par rotation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OffreRotation {
    pub matiere_id: Uuid,
    pub colleur_agent_id: Uuid,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReferentielBts {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub specialite_code: String,
    pub libelle: String,
    pub arrete_reference: String,
    pub premiere_session: i16,
    pub version: i32,
    pub etat: String,
    pub total_credits_obligatoires: i32,
    pub nb_epreuves: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EpreuveBts {
    pub id: Uuid,
    pub code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    pub facultative: bool,
    pub forme_voies_ccf: String,
    pub nature: String,
    pub discipline: String,
    pub annee_formation: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DetailReferentielBts {
    pub referentiel: ReferentielBts,
    pub epreuves: Vec<EpreuveBts>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PublicationBts {
    pub referentiel_id: Uuid,
    pub avertissement_moins_de_la_moitie_en_ccf: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ClasseBts {
    pub id: Uuid,
    pub classe_libelle: String,
    pub annee_formation: i16,
    pub referentiel_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HabilitationBts {
    pub id: Uuid,
    pub specialite_code: String,
    pub voie: String,
    pub fondement: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub retire_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatBts {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub referentiel_id: Uuid,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeApercuBts {
    pub epreuve_code: String,
    pub actuel: Option<String>,
    pub propose: String,
    pub change: bool,
    pub verrouille: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BeneficeBts {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub specialite_code: String,
    pub epreuve_code: String,
    pub note_centiemes: i32,
    pub session_obtention: i16,
    pub valable_jusqu_session: i16,
    pub renonce_le: Option<DateTime<Utc>>,
}

impl ApiClient {
    pub async fn postbac_references(&self) -> Result<ReferencesPostbac, ApiError> {
        self.appel(Methode::Get, "/postbac/references", None).await
    }

    pub async fn postbac_cfa(&self) -> Result<Vec<CfaPartenaire>, ApiError> {
        self.appel(Methode::Get, "/postbac/cfa", None).await
    }

    pub async fn postbac_declarer_cfa(
        &self,
        raison_sociale: &str,
        siret: &str,
        uai: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "raison_sociale": raison_sociale, "siret": siret, "uai": non_vide(uai) });
        self.appel(Methode::Post, "/postbac/cfa", Some(corps)).await
    }

    pub async fn postbac_unites(&self) -> Result<Vec<UnitePostbac>, ApiError> {
        self.appel(Methode::Get, "/postbac/unites", None).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn postbac_creer_unite(
        &self,
        nature: &str,
        code: &str,
        libelle: &str,
        formation_code: &str,
        cfa: Option<Uuid>,
        numero_declaration_activite: &str,
        du: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "nature": nature, "code": code, "libelle": libelle, "formation_code": non_vide(formation_code),
            "cfa_partenaire_id": cfa, "numero_declaration_activite": non_vide(numero_declaration_activite), "du": du,
        });
        self.appel(Methode::Post, "/postbac/unites", Some(corps))
            .await
    }

    pub async fn postbac_fermer_unite(&self, unite: Uuid, au: NaiveDate) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/unites/{unite}/fermer"),
            Some(serde_json::json!({ "au": au })),
        )
        .await
    }

    pub async fn postbac_sous_publics(&self, unite: Uuid) -> Result<Vec<SousPublic>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/unites/{unite}/sous-publics"),
            None,
        )
        .await
    }

    pub async fn postbac_rattacher_groupe(
        &self,
        unite: Uuid,
        groupe: Uuid,
        nature: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "groupe_id": groupe, "nature": nature });
        self.appel(
            Methode::Post,
            &format!("/postbac/unites/{unite}/sous-publics"),
            Some(corps),
        )
        .await
    }

    pub async fn postbac_retirer_groupe(&self, sous_public: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/postbac/sous-publics/{sous_public}"),
            None,
        )
        .await
    }

    pub async fn postbac_periodisation(
        &self,
        unite: Uuid,
        annee: Uuid,
    ) -> Result<Option<String>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/unites/{unite}/periodisation?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn postbac_choisir_periodisation(
        &self,
        unite: Uuid,
        annee: Uuid,
        mode: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "annee_id": annee, "mode": mode });
        self.appel(
            Methode::Post,
            &format!("/postbac/unites/{unite}/periodisation"),
            Some(corps),
        )
        .await
    }

    pub async fn postbac_effectifs(&self, unite: Uuid) -> Result<Vec<EffectifStatut>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/unites/{unite}/effectifs"),
            None,
        )
        .await
    }

    pub async fn postbac_etudiants(&self, unite: Uuid) -> Result<Vec<Choix>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/unites/{unite}/etudiants"),
            None,
        )
        .await
    }

    pub async fn cpge_conventions(&self, unite: Uuid) -> Result<Vec<ConventionCpge>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/conventions?unite_id={unite}"),
            None,
        )
        .await
    }

    pub async fn cpge_enregistrer_convention(
        &self,
        unite: Uuid,
        universite: &str,
        uai: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "unite_id": unite, "universite_libelle": universite, "universite_uai": non_vide(uai), "du": du, "au": au });
        self.appel(Methode::Post, "/postbac/cpge/conventions", Some(corps))
            .await
    }

    pub async fn cpge_declarer_inscription(
        &self,
        eleve: Uuid,
        annee: Uuid,
        convention: Uuid,
        inscrit_le: Option<NaiveDate>,
        numero_etudiant: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "eleve_id": eleve, "annee_id": annee, "convention_id": convention, "inscrit_le": inscrit_le,
            "numero_etudiant": non_vide(numero_etudiant),
        });
        self.appel(Methode::Post, "/postbac/cpge/inscriptions", Some(corps))
            .await
    }

    pub async fn cpge_non_inscrits(
        &self,
        unite: Uuid,
        annee: Uuid,
    ) -> Result<Vec<EtudiantNonInscrit>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/non-inscrits?unite_id={unite}&annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn cpge_trinomes(&self, unite: Uuid, annee: Uuid) -> Result<Vec<Trinome>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/trinomes?unite_id={unite}&annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn cpge_creer_trinome(
        &self,
        unite: Uuid,
        annee: Uuid,
        numero: i16,
        membres: &[Uuid],
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "unite_id": unite, "annee_id": annee, "numero": numero, "membres": membres });
        self.appel(Methode::Post, "/postbac/cpge/trinomes", Some(corps))
            .await
    }

    pub async fn cpge_colloscopes(
        &self,
        unite: Uuid,
        annee: Uuid,
    ) -> Result<Vec<Colloscope>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/colloscopes?unite_id={unite}&annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn cpge_proposer_rotation(
        &self,
        unite: Uuid,
        annee: Uuid,
        trinomes: &[Uuid],
        offres: &[OffreRotation],
        semaines: u32,
    ) -> Result<Uuid, ApiError> {
        let offres: Vec<_> = offres
            .iter()
            .map(|o| {
                serde_json::json!({
                    "matiere_id": o.matiere_id, "colleur_agent_id": o.colleur_agent_id,
                    "creneau_debut": o.creneau_debut, "duree_minutes": o.duree_minutes,
                })
            })
            .collect();
        let corps = serde_json::json!({ "unite_id": unite, "annee_id": annee, "trinome_ids": trinomes, "offres": offres, "semaines": semaines });
        self.appel(
            Methode::Post,
            "/postbac/cpge/colloscopes/rotation",
            Some(corps),
        )
        .await
    }

    pub async fn cpge_publier_colloscope(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/cpge/colloscopes/{id}/publier"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn cpge_colles(&self, jour: NaiveDate) -> Result<Vec<Colle>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/colles?jour={jour}"),
            None,
        )
        .await
    }

    pub async fn cpge_notes_colle(&self, colle: Uuid) -> Result<Vec<NoteColle>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/colles/{colle}/notes"),
            None,
        )
        .await
    }

    pub async fn cpge_membres_colle(&self, colle: Uuid) -> Result<Vec<Choix>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/colles/{colle}/membres"),
            None,
        )
        .await
    }

    pub async fn cpge_noter_colle(
        &self,
        colle: Uuid,
        eleve: Uuid,
        note: Option<f64>,
        absent: bool,
        appreciation: &str,
    ) -> Result<i32, ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "note": note, "absent": absent, "appreciation": non_vide(appreciation) });
        self.appel(
            Methode::Post,
            &format!("/postbac/cpge/colles/{colle}/notes"),
            Some(corps),
        )
        .await
    }

    pub async fn cpge_reporter_colle(
        &self,
        colle: Uuid,
        motif: &str,
    ) -> Result<Option<Uuid>, ApiError> {
        let corps = serde_json::json!({ "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/postbac/cpge/colles/{colle}/report"),
            Some(corps),
        )
        .await
    }

    pub async fn cpge_heures(&self, mois: NaiveDate) -> Result<Vec<HeuresColleur>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/heures?mois={mois}"),
            None,
        )
        .await
    }

    pub async fn cpge_credits(&self, eleve: Uuid, annee: Uuid) -> Result<Option<i16>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/credits?eleve_id={eleve}&annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn cpge_attribuer_credits(
        &self,
        eleve: Uuid,
        annee: Uuid,
        credits: i16,
        instance: &str,
    ) -> Result<i32, ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "annee_id": annee, "credits": credits, "instance": instance });
        self.appel(Methode::Post, "/postbac/cpge/credits", Some(corps))
            .await
    }
    pub async fn bts_referentiels(&self, unite: Uuid) -> Result<Vec<ReferentielBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/referentiels?unite_id={unite}"),
            None,
        )
        .await
    }

    pub async fn bts_referentiel(&self, id: Uuid) -> Result<DetailReferentielBts, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/referentiels/{id}"),
            None,
        )
        .await
    }

    pub async fn bts_creer_referentiel(
        &self,
        unite: Uuid,
        specialite: &str,
        libelle: &str,
        arrete: &str,
        premiere_session: i16,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "unite_id": unite, "specialite_code": specialite, "libelle": libelle,
            "arrete_reference": arrete, "premiere_session": premiere_session,
        });
        self.appel(Methode::Post, "/postbac/bts/referentiels", Some(corps))
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn bts_ajouter_epreuve(
        &self,
        referentiel: Uuid,
        code: &str,
        unite_code: &str,
        libelle: &str,
        coefficient_centiemes: i32,
        credits: i16,
        facultative: bool,
        forme_voies_ccf: &str,
        nature: &str,
        discipline: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "code": code, "unite_code": unite_code, "libelle": libelle, "coefficient_centiemes": coefficient_centiemes,
            "credits": credits, "facultative": facultative, "forme_voies_ccf": forme_voies_ccf,
            "nature": nature, "discipline": discipline,
        });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/referentiels/{referentiel}/epreuves"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_supprimer_epreuve(&self, epreuve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/postbac/bts/epreuves/{epreuve}"),
            None,
        )
        .await
    }

    pub async fn bts_publier_referentiel(&self, id: Uuid) -> Result<PublicationBts, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/referentiels/{id}/publier"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn bts_nouvelle_version(&self, id: Uuid) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/referentiels/{id}/nouvelle-version"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn bts_classes(&self, unite: Uuid) -> Result<Vec<ClasseBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/classes?unite_id={unite}"),
            None,
        )
        .await
    }

    pub async fn bts_habilitations(&self, unite: Uuid) -> Result<Vec<HabilitationBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/habilitations?unite_id={unite}"),
            None,
        )
        .await
    }

    pub async fn bts_declarer_habilitation(
        &self,
        unite: Uuid,
        specialite: &str,
        voie: &str,
        fondement: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "unite_id": unite, "specialite_code": specialite, "voie": voie, "fondement": fondement, "du": du, "au": au,
        });
        self.appel(Methode::Post, "/postbac/bts/habilitations", Some(corps))
            .await
    }

    pub async fn bts_retirer_habilitation(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/habilitations/{id}/retirer"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn bts_candidats(&self, referentiel: Uuid) -> Result<Vec<CandidatBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/candidats?referentiel_id={referentiel}"),
            None,
        )
        .await
    }

    pub async fn bts_apercu_modes(&self, candidat: Uuid) -> Result<Vec<ModeApercuBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/candidats/{candidat}/modes/apercu"),
            None,
        )
        .await
    }

    pub async fn bts_appliquer_modes(&self, candidat: Uuid) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/candidats/{candidat}/modes/appliquer"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn bts_benefices(&self) -> Result<Vec<BeneficeBts>, ApiError> {
        self.appel(Methode::Get, "/postbac/bts/benefices", None)
            .await
    }

    pub async fn bts_renoncer_benefice(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/benefices/{id}/renoncer"),
            Some(serde_json::json!({ "definitif": true })),
        )
        .await
    }
}

// ───────────────────────────── PBA3-b : crédits, attestation, stages, pondération, « Mon BTS » ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreditBts {
    pub epreuve_id: Uuid,
    pub code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    pub facultative: bool,
    pub acquis: Option<bool>,
    pub fondement: Option<String>,
    pub version: Option<i32>,
    pub motif: Option<String>,
    pub propose: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreditsEleveBts {
    pub eleve_id: Uuid,
    pub referentiel_id: Uuid,
    pub lignes: Vec<CreditBts>,
    pub total_acquis: i32,
    pub total_possible: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttestationBts {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub referentiel_id: Uuid,
    pub total_credits: i16,
    pub conseil_consulte_le: NaiveDate,
    pub delivree_le: DateTime<Utc>,
    pub remplace_id: Option<Uuid>,
    pub remplacee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StageControleBts {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub voie: String,
    pub statut: Option<String>,
    pub jours_planifies: i32,
    pub jours_min: i32,
    pub semaines_min: i32,
    pub plus_longue_periode_jours: i32,
    pub alertes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PonderationLigneBts {
    pub agent_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub heures_dixiemes: i64,
    pub ponderees_dixiemes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PonderationBts {
    pub annee_id: Uuid,
    pub coefficient_centiemes: i64,
    pub source: String,
    pub lignes: Vec<PonderationLigneBts>,
    pub total_dixiemes: i64,
    pub total_ponderees_dixiemes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TuileBts {
    pub code: String,
    pub libelle: String,
    pub nombre: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeMonBts {
    pub epreuve_code: String,
    pub mode: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CcfMonBts {
    pub epreuve_code: String,
    pub libelle: String,
    pub prevue_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatureMonBts {
    pub specialite_code: String,
    pub libelle: String,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub modes: Vec<ModeMonBts>,
    pub ccf_a_venir: Vec<CcfMonBts>,
    pub credits: Vec<CreditBts>,
    pub total_credits: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BeneficeMonBts {
    pub epreuve_code: String,
    pub valable_jusqu_session: i16,
    pub renonce: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StageMonBts {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonBts {
    pub eleve_id: Uuid,
    pub candidatures: Vec<CandidatureMonBts>,
    pub benefices: Vec<BeneficeMonBts>,
    pub attestations: Vec<AttestationBts>,
    pub stages: Vec<StageMonBts>,
}

/// Adresse du PDF d'une attestation (ouverture dans le navigateur : le serveur juge le droit de lecture).
pub fn lien_attestation_bts(id: Uuid) -> String {
    format!(
        "{}/postbac/bts/attestations/{id}/pdf",
        crate::PREFIXE_RELAIS
    )
}

/// Adresse du PDF du relevé de notes post-bac d'un étudiant pour une période de notes (le serveur juge le droit de lecture).
pub fn lien_releve_notes_postbac(eleve: Uuid, periode: Uuid) -> String {
    format!(
        "{}/postbac/eleves/{eleve}/releve-notes/{periode}/pdf",
        crate::PREFIXE_RELAIS
    )
}

impl ApiClient {
    pub async fn bts_credits(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
    ) -> Result<CreditsEleveBts, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/eleves/{eleve}/credits?referentiel_id={referentiel}"),
            None,
        )
        .await
    }

    /// Un retrait de crédits (motif obligatoire) ou l'attribution d'un crédit proposé par un bénéfice valide.
    pub async fn bts_decider_credit(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
        epreuve: Uuid,
        acquis: bool,
        motif: &str,
    ) -> Result<usize, ApiError> {
        let fondement = if acquis { "benefice" } else { "retrait" };
        let corps = serde_json::json!({
            "referentiel_id": referentiel,
            "decisions": [{ "epreuve_id": epreuve, "acquis": acquis, "fondement": fondement, "motif": non_vide(motif) }],
        });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/eleves/{eleve}/credits"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_attestations(&self, eleve: Uuid) -> Result<Vec<AttestationBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/eleves/{eleve}/attestations"),
            None,
        )
        .await
    }

    pub async fn bts_delivrer_attestation(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
        conseil: NaiveDate,
    ) -> Result<AttestationBts, ApiError> {
        let corps =
            serde_json::json!({ "referentiel_id": referentiel, "conseil_consulte_le": conseil });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/eleves/{eleve}/attestations"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_stages_controle(
        &self,
        classe_bts: Uuid,
    ) -> Result<Vec<StageControleBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/stages/controle?classe_bts_id={classe_bts}"),
            None,
        )
        .await
    }

    pub async fn bts_ponderation(&self, annee: Uuid) -> Result<PonderationBts, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/ponderation?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn bts_tableau(&self) -> Result<Vec<TuileBts>, ApiError> {
        self.appel(Methode::Get, "/postbac/bts/tableau", None).await
    }

    pub async fn bts_moi(&self) -> Result<MonBts, ApiError> {
        self.appel(Methode::Get, "/postbac/bts/moi", None).await
    }
}

fn non_vide(s: &str) -> Option<&str> {
    let t = s.trim();
    (!t.is_empty()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaine_vide_devient_absente() {
        assert_eq!(non_vide("  "), None);
        assert_eq!(non_vide(" a "), Some("a"));
    }
}
