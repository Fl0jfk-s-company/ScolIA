//! Types JSON des routes `/accueil/visites*` du socle 14, lot AC0 « registre des visiteurs ».
//!
//! Aucune règle ici : le serveur décide (droits, bornes, anonymisation). Aucune donnée d'élève ; la pièce d'identité
//! n'est jamais conservée (R-AC2 : « vue » oui / non).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Arrivée d'un visiteur. L'heure d'arrivée est celle du serveur.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VisiteSaisieDto {
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub organisme: Option<String>,
    /// `rendez_vous`, `parent`, `candidat_famille`, `livraison`, `prestataire`, `intervenant`, `inspection`,
    /// `officiel`, `autre`.
    pub motif: String,
    /// Personne du personnel visitée (membre de l'établissement) ; au moins elle ou `service_visite`.
    #[serde(default)]
    pub visite_user_id: Option<Uuid>,
    #[serde(default)]
    pub service_visite: Option<String>,
    #[serde(default)]
    pub badge_numero: Option<String>,
    #[serde(default)]
    pub piece_verifiee: bool,
    #[serde(default)]
    pub nb_accompagnants: i16,
}

/// Départ : l'heure par défaut est celle du serveur ; une régularisation peut donner une heure entre l'arrivée et
/// maintenant.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VisiteDepartDto {
    #[serde(default)]
    pub depart_a: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisiteDto {
    pub id: Uuid,
    /// Absents une fois la visite anonymisée (6 mois).
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub organisme: Option<String>,
    pub motif: String,
    #[serde(default)]
    pub visite_user_id: Option<Uuid>,
    #[serde(default)]
    pub service_visite: Option<String>,
    #[serde(default)]
    pub badge_numero: Option<String>,
    pub piece_verifiee: bool,
    pub nb_accompagnants: i16,
    pub arrivee_le: DateTime<Utc>,
    #[serde(default)]
    pub depart_le: Option<DateTime<Utc>>,
    pub anonymisee: bool,
    /// Consigne de la direction si le nom saisi correspond à un accès refusé (à vérifier, jamais un refus automatique).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acces_refuse: Option<String>,
}

/// Visiteurs actuellement dans l'établissement. Une visite ouverte depuis plus de 18 h n'est plus comptée « sur site » :
/// elle figure dans `depart_non_enregistre` (à régulariser par l'accueil).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisiteursPresentsDto {
    pub produite_le: DateTime<Utc>,
    /// Visiteurs plus accompagnants.
    pub personnes: i32,
    pub visites: Vec<VisiteDto>,
    pub depart_non_enregistre: Vec<VisiteDto>,
}

// ───────────────────────── AC2 : remise d'un élève à une personne ─────────────────────────

/// Une personne qui peut (ou ne doit pas) prendre l'élève. Jamais d'adresse ni de téléphone ici.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonneRemiseDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Relation avec l'élève (libellé du lien ou du contact) ; absente pour une personne interdite.
    #[serde(default)]
    pub relation: Option<String>,
}

/// Qui peut prendre l'élève aujourd'hui. Les interdictions sont rendues **sans motif ni fondement**.
/// `interdiction_sans_cible` : une interdiction sans personne identifiée est en vigueur, on ne peut pas vérifier qui est
/// à la porte : aucune remise (consigne : appeler la direction).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonnesAutoriseesDto {
    pub eleve_id: Uuid,
    pub jour: chrono::NaiveDate,
    pub autorisees: Vec<PersonneRemiseDto>,
    pub interdites: Vec<PersonneRemiseDto>,
    pub interdiction_sans_cible: bool,
}

/// Remise d'un élève à une personne identifiée. `motif` : `fin_de_journee`, `sortie_anticipee`, `rendez_vous`,
/// `maladie_famille`, `autre`. La pièce d'identité doit avoir été vue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseSaisieDto {
    pub eleve_id: Uuid,
    pub personne_id: Uuid,
    pub motif: String,
    pub piece_verifiee: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub personne_id: Uuid,
    /// `remis` ou `refuse`.
    pub issue: String,
    /// `autorisee`, `interdite`, `sans_cible`, `non_autorisee`.
    pub verdict: String,
    #[serde(default)]
    pub relation: Option<String>,
    pub motif: String,
    pub a: DateTime<Utc>,
    /// Noms, servis par le registre seulement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eleve_nom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personne_nom: Option<String>,
}

// ───────────────────────── AC4 : mise en sûreté ─────────────────────────

/// Déclenchement d'une alerte (`incendie`, `intrusion`, `confinement`, `evacuation`, `autre`), réelle ou exercice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlerteSaisieDto {
    pub kind: String,
    #[serde(default)]
    pub exercice: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlerteDto {
    pub id: Uuid,
    pub kind: String,
    pub exercice: bool,
    pub declenchee_le: DateTime<Utc>,
    pub levee_le: Option<DateTime<Utc>>,
}

/// Un témoin signale un danger (tout personnel) : nature et lieu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DangerSaisieDto {
    pub kind: String,
    pub lieu: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DangerDto {
    pub id: Uuid,
    pub kind: String,
    pub lieu: String,
    pub auteur: String,
    pub signale_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionSaisieDto {
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionDto {
    pub id: Uuid,
    pub texte: String,
    pub auteur: String,
    pub saisie_le: DateTime<Utc>,
}

/// Réglage d'alerte de l'établissement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteReglageDto {
    pub prevenir_personnels: bool,
}

/// Pointage d'un élève pendant l'alerte : `en_securite` ou `manquant`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointageSaisieDto {
    pub eleve_id: Uuid,
    pub statut: String,
}

/// Qui est dans l'établissement pendant l'alerte : compteurs et identifiants seulement (aucun nom d'élève ici).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresentsAlerteDto {
    pub produite_le: DateTime<Utc>,
    pub alerte: AlerteDto,
    /// Élèves comptés présents ou en retard à l'appel du jour, ou présents au CDI (CDI-200).
    pub eleves_en_classe: i32,
    /// Internes présents ou à chercher (port de l'internat).
    pub internes: i32,
    /// Visiteurs et accompagnants sur site (AC0).
    pub visiteurs: i32,
    pub en_securite: i32,
    /// Élèves comptés présents et pas encore pointés « en sécurité », ou pointés « manquant ».
    pub a_chercher: Vec<Uuid>,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    fn alerte(levee: bool) -> AlerteDto {
        AlerteDto {
            id: Uuid::from_u128(1),
            kind: "confinement".into(),
            exercice: true,
            declenchee_le: Utc.with_ymd_and_hms(2027, 3, 8, 9, 0, 0).unwrap(),
            levee_le: levee.then(|| Utc.with_ymd_and_hms(2027, 3, 8, 9, 20, 0).unwrap()),
        }
    }

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/mise_en_surete/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        verifier(
            "alerte_ouverte",
            "GET /accueil/alerte",
            200,
            serde_json::to_value(alerte(false)).unwrap(),
        );
        verifier(
            "declencher",
            "POST /accueil/alerte",
            201,
            serde_json::to_value(alerte(false)).unwrap(),
        );
        verifier(
            "lever",
            "POST /accueil/alerte/{id}/lever",
            200,
            serde_json::to_value(alerte(true)).unwrap(),
        );
        verifier(
            "confirmer",
            "POST /accueil/alerte/{id}/confirmer",
            204,
            serde_json::Value::Null,
        );
        let presents = PresentsAlerteDto {
            produite_le: Utc.with_ymd_and_hms(2027, 3, 8, 9, 5, 0).unwrap(),
            alerte: alerte(false),
            eleves_en_classe: 212,
            internes: 18,
            visiteurs: 3,
            en_securite: 150,
            a_chercher: vec![Uuid::from_u128(11), Uuid::from_u128(12)],
        };
        verifier(
            "presents",
            "GET /accueil/alerte/presents",
            200,
            serde_json::to_value(presents).unwrap(),
        );
    }

    /// Les corps envoyés par les applis se lisent avec les types du serveur.
    #[test]
    fn corps_des_applis_lus_par_le_serveur() {
        let a: AlerteSaisieDto =
            serde_json::from_str(r#"{"kind":"incendie","exercice":true}"#).unwrap();
        assert!(a.exercice);
        let a: AlerteSaisieDto = serde_json::from_str(r#"{"kind":"intrusion"}"#).unwrap();
        assert!(!a.exercice);
        let p: PointageSaisieDto = serde_json::from_str(&format!(
            r#"{{"eleve_id":"{}","statut":"manquant"}}"#,
            Uuid::from_u128(11)
        ))
        .unwrap();
        assert_eq!(p.statut, "manquant");
    }

    #[test]
    fn fixtures_mobiles_remise_identiques_aux_types() {
        use chrono::NaiveDate;
        let p = |n: u128, nom: &str, rel: Option<&str>| PersonneRemiseDto {
            personne_id: Uuid::from_u128(n),
            nom: nom.into(),
            prenom: "Jean".into(),
            relation: rel.map(|r| r.into()),
        };
        let autorisees = PersonnesAutoriseesDto {
            eleve_id: Uuid::from_u128(7),
            jour: NaiveDate::from_ymd_opt(2027, 3, 8).unwrap(),
            autorisees: vec![
                p(21, "Granger", Some("Père")),
                p(22, "Weasley", Some("Tiers autorisé")),
            ],
            interdites: vec![p(23, "Rogue", None)],
            interdiction_sans_cible: false,
        };
        verifier_dossier(
            "remise_eleve",
            "personnes_autorisees",
            "GET /accueil/eleves/{id}/personnes-autorisees",
            200,
            serde_json::to_value(autorisees).unwrap(),
        );
        let remise = RemiseDto {
            id: Uuid::from_u128(30),
            eleve_id: Uuid::from_u128(7),
            personne_id: Uuid::from_u128(21),
            issue: "remis".into(),
            verdict: "autorisee".into(),
            relation: Some("Père".into()),
            motif: "sortie_anticipee".into(),
            a: Utc.with_ymd_and_hms(2027, 3, 8, 14, 30, 0).unwrap(),
            eleve_nom: None,
            personne_nom: None,
        };
        verifier_dossier(
            "remise_eleve",
            "remettre",
            "POST /accueil/remises",
            201,
            serde_json::to_value(remise).unwrap(),
        );
        let b: RemiseSaisieDto = serde_json::from_str(&format!(
            r#"{{"eleve_id":"{}","personne_id":"{}","motif":"rendez_vous","piece_verifiee":true}}"#,
            Uuid::from_u128(7),
            Uuid::from_u128(21)
        ))
        .unwrap();
        assert!(b.piece_verifiee);
    }

    fn verifier_dossier(
        dossier: &str,
        nom: &str,
        route: &str,
        statut: u16,
        corps: serde_json::Value,
    ) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/{dossier}/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }
}

// ───────────────────────── Lot AC6 : main courante ─────────────────────────

/// Saisie d'un fait (ou de sa correction : mêmes champs, `survenu_a` absent = inchangé).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McSaisieDto {
    /// `incident`, `incivilite`, `intrusion`, `objet`, `technique`, `securite`, `famille`, `secours`,
    /// `mouvement_eleve`, `autre`.
    pub categorie: String,
    /// Heure du fait ; absente = maintenant.
    #[serde(default)]
    pub survenu_a: Option<DateTime<Utc>>,
    /// Texte court et factuel, sans donnée de santé.
    pub texte: String,
    /// Rôles des personnes concernées : `eleve`, `parent`, `personnel`, `visiteur`, `prestataire`, `secours`,
    /// `police`, `inconnu`.
    #[serde(default)]
    pub personnes: Vec<String>,
    /// `direction` ou `cpe` : à suivre.
    #[serde(default)]
    pub transmis_a: Option<String>,
}

/// Suite donnée par la direction ou la vie scolaire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McSuiteSaisieDto {
    pub texte: String,
}

/// Une version antérieure d'un fait, ou une suite.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McTraceDto {
    #[serde(default)]
    pub categorie: Option<String>,
    pub survenu_le: DateTime<Utc>,
    /// Absent après la fin de conservation.
    #[serde(default)]
    pub texte: Option<String>,
    pub saisi_le: DateTime<Utc>,
}

/// Un fait dans son état courant (dernière correction appliquée).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McEntreeDto {
    pub id: Uuid,
    pub categorie: String,
    pub survenu_le: DateTime<Utc>,
    #[serde(default)]
    pub texte: Option<String>,
    pub personnes: Vec<String>,
    #[serde(default)]
    pub transmis_a: Option<String>,
    /// Première saisie.
    pub saisi_le: DateTime<Utc>,
    /// Le lecteur peut corriger (auteur, ou droit de suivi).
    pub corrigeable: bool,
    /// Versions remplacées, de la plus ancienne à la plus récente.
    pub versions: Vec<McTraceDto>,
    pub suites: Vec<McTraceDto>,
    /// Dernière qualification posée par la direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualification: Option<McQualificationDto>,
}

/// Qualifications possibles d'un fait : des propositions, jamais des créations.
pub const QUALIFICATIONS_MC: [(&str, &str); 4] = [
    ("trace", "Simple trace"),
    ("incident", "Proposer un incident (vie scolaire)"),
    (
        "information_preoccupante",
        "Proposer une information préoccupante",
    ),
    (
        "faits_etablissement",
        "À déclarer dans « Faits établissement »",
    ),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McQualificationDto {
    pub qualification: String,
    /// 1 à 3, seulement pour « Faits établissement ».
    #[serde(default)]
    pub gravite: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McRecapitulatifDto {
    pub texte: String,
}

/// La main courante du jour, avec les catégories proposées par l'établissement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McJourDto {
    pub produite_le: DateTime<Utc>,
    pub categories: Vec<String>,
    pub entrees: Vec<McEntreeDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McReglageDto {
    pub conservation_mois: i16,
    pub retro_heures: i16,
    #[serde(default)]
    pub categories_masquees: Vec<String>,
}

/// Élément du référentiel PPMS (AS9). `rubrique` : voir `RUBRIQUES_PPMS` ; `nature` : l'alerte concernée, si utile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpmsSaisieDto {
    pub rubrique: String,
    #[serde(default)]
    pub nature: Option<String>,
    pub titre: String,
    pub contenu: String,
    #[serde(default)]
    pub ordre: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpmsElementDto {
    pub id: Uuid,
    pub rubrique: String,
    pub nature: Option<String>,
    pub titre: String,
    pub contenu: String,
    pub ordre: i32,
}

/// Code et libellé des rubriques, dans l'ordre d'affichage.
pub const RUBRIQUES_PPMS: [(&str, &str); 9] = [
    ("fiche_reflexe", "Fiches réflexes"),
    ("rassemblement", "Points de rassemblement"),
    ("zone", "Zones de mise à l'abri"),
    ("plan", "Plans"),
    ("cellule", "Cellule de crise"),
    ("annuaire", "Annuaire de crise"),
    ("mallette", "Mallettes"),
    ("evacuation", "Aide à l'évacuation"),
    ("communication", "Communication"),
];

/// Niveaux de la posture de vigilance saisis par la direction.
pub const POSTURES: [(&str, &str); 3] = [
    ("vigilance", "Vigilance"),
    (
        "securite_renforcee",
        "Sécurité renforcée, risque d'attentat",
    ),
    ("urgence_attentat", "Urgence attentat"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccesRefuseSaisieDto {
    pub nom: String,
    pub prenom: String,
    /// Consigne montrée à l'accueil.
    pub consigne: String,
    /// Motif, vu de la seule direction.
    pub motif: String,
    #[serde(default)]
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccesRefuseDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub consigne: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
    #[serde(default)]
    pub fin: Option<NaiveDate>,
    pub pose_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LeveeAccesDto {
    pub motif: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccesTemporaireSaisieDto {
    pub organisme: String,
    pub referent: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    /// Un intervenant par ligne : « Nom Prénom ».
    pub intervenants: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccesTemporaireDto {
    pub id: Uuid,
    pub organisme: String,
    pub referent: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub intervenants: String,
    /// Vrai si le jour de l'établissement est dans la période.
    pub en_cours: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PostureDto {
    pub niveau: String,
    pub consignes: String,
    #[serde(default)]
    pub posee_le: Option<DateTime<Utc>>,
}

/// Une ligne du bilan de l'accueil et de la sûreté (ACS-315) : des nombres seulement, aucun nom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PilotageLigneDto {
    pub libelle: String,
    pub nombre: i64,
}

/// Un numéro reconnu dans le dossier (ACS-331) : jamais le numéro lui-même, jamais les autres coordonnées.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppelantDto {
    pub nom: String,
    pub prenom: String,
    /// « Mère de Léa Martin », selon le lien.
    pub liens: Vec<String>,
    /// Date de la dernière vérification du numéro, s'il a été prouvé.
    #[serde(default)]
    pub verifie_le: Option<DateTime<Utc>>,
}

/// Personne connue de l'établissement (personnel ou responsable), proposée pour rattacher un visiteur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonneConnueDto {
    pub user_id: Uuid,
    pub nom: String,
    pub qualite: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RattachementDto {
    pub user_id: Uuid,
}

/// Visiteur qui porte le nom d'une personne refusée, pas encore vérifié.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RapprochementDto {
    pub id: Uuid,
    pub visiteur: String,
    pub consigne: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecisionRapprochementDto {
    pub meme_personne: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LivraisonDto {
    pub id: Uuid,
    pub transporteur: String,
    pub description: String,
    pub destinataire: String,
    pub recue_le: DateTime<Utc>,
    #[serde(default)]
    pub retiree_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub retrait_nom: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LivraisonSaisieDto {
    pub transporteur: String,
    pub description: String,
    #[serde(default)]
    pub destinataire_user_id: Option<Uuid>,
    #[serde(default)]
    pub service: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RetraitLivraisonDto {
    #[serde(default)]
    pub nom: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesignerEleveDto {
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PpmsFichierDto {
    pub id: Uuid,
    pub element_id: Uuid,
    pub nom: String,
    pub mime: String,
    pub taille: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PpmsFichierSaisieDto {
    pub nom: String,
    pub mime_type: String,
    pub contenu_base64: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PpmsVersionDto {
    pub id: Uuid,
    pub numero: i32,
    pub note: String,
    pub publiee_le: DateTime<Utc>,
    pub lue: bool,
    /// (personnels ayant lu, personnels de l'établissement), pour les gestionnaires.
    #[serde(default)]
    pub suivi: Option<(i64, i64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PpmsPublicationDto {
    #[serde(default)]
    pub note: String,
}
