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
    #[serde(default)]
    pub stages: Vec<crate::ExigenceStageBts>,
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
    pub eleve_nom: String,
    pub referentiel_id: Uuid,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatProposeBts {
    pub eleve_id: Uuid,
    pub voie: String,
    pub deja_candidat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeApercuBts {
    pub epreuve_id: Uuid,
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
    pub eleve_nom: String,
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

    pub async fn bts_nouvelle_version(
        &self,
        id: Uuid,
        premiere_session: Option<i16>,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/referentiels/{id}/nouvelle-version"),
            Some(serde_json::json!({ "premiere_session": premiere_session })),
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

    #[allow(clippy::too_many_arguments)]
    pub async fn bts_declarer_habilitation(
        &self,
        unite: Uuid,
        specialite: &str,
        voie: &str,
        fondement: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
        arrete: Option<Uuid>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "unite_id": unite, "specialite_code": specialite, "voie": voie, "fondement": fondement, "du": du, "au": au, "arrete_objet_id": arrete,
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

    /// Tous les candidats de l'établissement (tous référentiels).
    pub async fn bts_candidats_tous(&self) -> Result<Vec<CandidatBts>, ApiError> {
        self.appel(Methode::Get, "/postbac/bts/candidats", None)
            .await
    }

    pub async fn bts_rattacher_classe(
        &self,
        unite: Uuid,
        annee: Uuid,
        classe: Uuid,
        annee_formation: i16,
        referentiel: Uuid,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "unite_id": unite, "annee_id": annee, "classe_id": classe, "annee_formation": annee_formation, "referentiel_id": referentiel,
        });
        self.appel(Methode::Post, "/postbac/bts/classes", Some(corps))
            .await
    }

    /// Candidats d'une classe entière : `appliquer = false` pour l'aperçu.
    pub async fn bts_candidats_classe(
        &self,
        classe_bts: Uuid,
        session: i16,
        appliquer: bool,
    ) -> Result<Vec<CandidatProposeBts>, ApiError> {
        let corps = serde_json::json!({ "classe_bts_id": classe_bts, "session": session, "appliquer": appliquer });
        self.appel(Methode::Post, "/postbac/bts/candidats/classe", Some(corps))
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

// ── Lots PBA1 et PBA5 : statut d'apprenant daté et boursiers CROUS ──

/// Une période de statut d'apprenant (`[du, au)`, jamais réécrite).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PeriodeStatutApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub source: String,
    pub source_ref: Option<Uuid>,
}

/// Proposition de reprise : `statut_propose` est vide pour « autre », que la direction doit choisir.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PropositionRepriseApi {
    pub eleve_id: Uuid,
    pub inscription_id: Uuid,
    pub statut_colonne: String,
    pub statut_propose: Option<String>,
    pub du: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeJustificatifApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub echeance: NaiveDate,
    pub issue: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AnneeCrousApi {
    pub id: Option<Uuid>,
    pub libelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeSuivieApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub echeance: NaiveDate,
    pub repondue: bool,
    #[serde(default)]
    pub reponse_texte: Option<String>,
    pub echue: bool,
    pub issue: Option<String>,
    #[serde(default)]
    pub piece: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneCrousApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: String,
    pub date_fait: NaiveDate,
    pub demande_id: Option<Uuid>,
    #[serde(default)]
    pub informe_le: Option<NaiveDate>,
    #[serde(default)]
    pub repondre_avant: Option<NaiveDate>,
    #[serde(default)]
    pub delai_ecoule: bool,
    #[serde(default)]
    pub observation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListeCrousApi {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub signee: bool,
    pub transmise: bool,
    pub lignes: Vec<LigneCrousApi>,
}

impl ApiClient {
    pub async fn postbac_statut_historique(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<PeriodeStatutApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/eleves/{eleve}/statut"),
            None,
        )
        .await
    }

    /// `changer` : ferme la période ouverte à la date du fait ; sinon ouvre la première période.
    pub async fn postbac_statut_poser(
        &self,
        eleve: Uuid,
        changer: bool,
        statut: &str,
        date_effet: NaiveDate,
        source: &str,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "statut": statut, "date_effet": date_effet, "source": source, "source_ref": null, "motif": motif });
        let chemin = if changer {
            format!("/postbac/eleves/{eleve}/statut/changer")
        } else {
            format!("/postbac/eleves/{eleve}/statut")
        };
        self.appel(Methode::Post, &chemin, Some(corps)).await
    }

    pub async fn postbac_statut_annuler(
        &self,
        eleve: Uuid,
        statut: Uuid,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/eleves/{eleve}/statut/{statut}/annuler"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn postbac_statut_reprise(&self) -> Result<Vec<PropositionRepriseApi>, ApiError> {
        self.appel(Methode::Get, "/postbac/statut/reprise", None)
            .await
    }

    pub async fn postbac_statut_reprendre(
        &self,
        inscription: Uuid,
        statut: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/postbac/statut/reprise",
            Some(serde_json::json!({ "inscription_id": inscription, "statut": statut, "motif": null })),
        )
        .await
    }

    pub async fn postbac_boursier(
        &self,
        eleve: Uuid,
        annee: Uuid,
        declarer: bool,
    ) -> Result<(), ApiError> {
        let chemin = if declarer {
            "/postbac/crous/boursiers"
        } else {
            "/postbac/crous/boursiers/retirer"
        };
        self.appel(Methode::Post, chemin, Some(serde_json::json!({ "eleve_id": eleve, "annee_id": annee, "source": "secretariat" })))
            .await
    }

    pub async fn postbac_dispense(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "du": du, "au": au, "motif_code": motif, "objet_id": null });
        self.appel(Methode::Post, "/postbac/crous/dispenses", Some(corps))
            .await
    }

    pub async fn postbac_justificatif_demander(
        &self,
        eleve: Uuid,
        annee: Uuid,
        delai: Option<i64>,
    ) -> Result<DemandeJustificatifApi, ApiError> {
        let corps =
            serde_json::json!({ "eleve_id": eleve, "annee_id": annee, "delai_jours": delai });
        self.appel(Methode::Post, "/postbac/crous/justificatifs", Some(corps))
            .await
    }

    pub async fn postbac_crous_annee(&self) -> Result<AnneeCrousApi, ApiError> {
        self.appel(Methode::Get, "/postbac/crous/annee", None).await
    }

    pub async fn postbac_justificatifs(
        &self,
        annee: Uuid,
    ) -> Result<Vec<DemandeSuivieApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/crous/justificatifs?annee_id={annee}"),
            None,
        )
        .await
    }

    /// Note qu'une réponse de l'étudiant a été reçue (ne conclut pas).
    pub async fn postbac_justificatif_reponse(&self, demande: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/justificatifs/{demande}/reponse"),
            Some(serde_json::json!({ "objet_id": null })),
        )
        .await
    }

    pub async fn postbac_justificatif_conclure(
        &self,
        demande: Uuid,
        issue: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/justificatifs/{demande}/conclure"),
            Some(serde_json::json!({ "issue": issue })),
        )
        .await
    }

    pub async fn postbac_liste_preparer(&self, annee: Uuid) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/postbac/crous/listes",
            Some(serde_json::json!({ "annee_id": annee })),
        )
        .await
    }

    pub async fn postbac_liste(&self, liste: Uuid) -> Result<ListeCrousApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/crous/listes/{liste}"),
            None,
        )
        .await
    }

    pub async fn postbac_liste_ajouter(
        &self,
        liste: Uuid,
        eleve: Uuid,
        nature: &str,
        date_fait: NaiveDate,
        demande: Option<Uuid>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "nature": nature, "date_fait": date_fait, "demande_id": demande });
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/listes/{liste}/lignes"),
            Some(corps),
        )
        .await
    }

    pub async fn postbac_liste_retirer(&self, ligne: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/lignes/{ligne}/retirer"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `signer` (direction) ou `transmettre` (constat de transmission).
    /// Joint à une demande la pièce reçue de l'étudiant (gestionnaire).
    pub async fn postbac_justificatif_piece(
        &self,
        demande: Uuid,
        fichier: crate::cahier_types::FichierDepotBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/justificatifs/{demande}/piece"),
            Some(serde_json::json!({ "nom": fichier.nom, "mime_type": fichier.mime_type, "contenu_base64": fichier.contenu_base64 })),
        )
        .await
    }

    /// L'étudiant joint sa pièce à sa propre demande.
    pub async fn postbac_mon_justificatif_piece(
        &self,
        demande: Uuid,
        fichier: crate::cahier_types::FichierDepotBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/mon-dossier-bourse/justificatifs/{demande}/piece"),
            Some(serde_json::json!({ "nom": fichier.nom, "mime_type": fichier.mime_type, "contenu_base64": fichier.contenu_base64 })),
        )
        .await
    }

    /// Dépose la preuve d'envoi puis constate la transmission de la liste avec elle.
    pub async fn postbac_liste_transmettre_avec_piece(
        &self,
        liste: Uuid,
        fichier: crate::cahier_types::FichierDepotBody,
    ) -> Result<(), ApiError> {
        let objet: Uuid = self
            .appel(
                Methode::Post,
                "/postbac/crous/pieces",
                Some(serde_json::json!({ "nom": fichier.nom, "mime_type": fichier.mime_type, "contenu_base64": fichier.contenu_base64 })),
            )
            .await?;
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/listes/{liste}/transmettre"),
            Some(serde_json::json!({ "objet_id": objet })),
        )
        .await
    }

    pub async fn postbac_liste_etape(
        &self,
        liste: Uuid,
        transmettre: bool,
    ) -> Result<(), ApiError> {
        let fin = if transmettre { "transmettre" } else { "signer" };
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/listes/{liste}/{fin}"),
            Some(serde_json::json!({ "objet_id": null })),
        )
        .await
    }
}
