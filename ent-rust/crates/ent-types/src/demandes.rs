//! Socle N1, lot N1-4 : types d'**échange** de l'API des demandes (`/demandes…`).
//!
//! Aucune adresse, aucun montant : les HSE se comptent en **quarts d'heure** (D-061) ; le demandeur ne reçoit jamais
//! la file, le traitant ni une note interne (R-DM18). Les identifiants et les versions viennent du serveur.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une démarche proposée par le guichet (« Écrire à l'établissement »).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureGuichet {
    pub code: String,
    pub libelle: String,
    pub mots_cles: Vec<String>,
    pub eleve_requis: bool,
    /// « le secrétariat des élèves » : ce que le demandeur lit sur son accusé.
    pub role_traitant: Option<String>,
    pub message_accueil: Option<String>,
    pub delai_traitement_jours: u16,
    /// Démarche à formulaire dédié (HSE, copies) : le guichet y renvoie au lieu du formulaire générique.
    pub formulaire: Option<String>,
    /// La nature exige des informations typées (zone, urgence…) : un dépôt sans elles est refusé ; le mobile la renvoie au web.
    #[serde(default)]
    pub champs_obligatoires: bool,
    /// Informations à saisir avec la demande (formulaire construit par l'écran).
    #[serde(default)]
    pub champs: Vec<ChampGuichet>,
}

/// Une information demandée par une démarche.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChampGuichet {
    pub code: String,
    /// `texte`, `entier`, `date`, `heure`, `oui_non` ou `liste`.
    pub genre: String,
    pub obligatoire: bool,
    /// Valeurs d'une liste fermée.
    #[serde(default)]
    pub options: Vec<String>,
}

/// Une démarche qui se fait chez une autre brique (lien profond interne, jamais une demande).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccourciGuichet {
    pub code: String,
    pub libelle: String,
    pub lien: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guichet {
    pub natures: Vec<NatureGuichet>,
    pub raccourcis: Vec<RaccourciGuichet>,
    /// « Je veux signaler une situation grave » : jamais une demande, une orientation.
    pub signalement_grave: String,
    pub numeros_urgence: Vec<String>,
}

/// Valeur typée d'un champ (même forme JSON que le noyau).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "valeur", rename_all = "snake_case")]
pub enum ValeurDepot {
    Texte(String),
    Entier(i64),
    Decimal(String),
    Date(NaiveDate),
    Heure(NaiveTime),
    Bool(bool),
    Code(String),
    Ref(Uuid),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChampDepot {
    pub champ: String,
    #[serde(default)]
    pub rang: u16,
    pub valeur: ValeurDepot,
}

/// Corps d'un dépôt : **aucun champ d'identité** (le demandeur est la personne de la session).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepotDemandeDto {
    pub nature_code: String,
    pub objet: String,
    #[serde(default)]
    pub texte: Option<String>,
    #[serde(default)]
    pub valeurs: Vec<ChampDepot>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatDemandeDto {
    pub id: Uuid,
    pub numero: String,
    pub statut: String,
    pub version: i32,
}

/// Ce que voit le **demandeur** (projection séparée, jamais la file ni le traitant).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaDemande {
    pub id: Uuid,
    pub numero: String,
    pub nature_code: String,
    pub statut: String,
    pub issue: Option<String>,
    pub objet: Option<String>,
    pub depose_le: Option<DateTime<Utc>>,
    pub clos_le: Option<DateTime<Utc>>,
    pub version: i32,
}

/// Ce que voit le **personnel** dans « Ma file » : l'exploitation, jamais la coordonnée du demandeur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeFile {
    pub id: Uuid,
    pub numero: String,
    pub nature_code: String,
    pub statut: String,
    pub confidentialite: String,
    pub urgence: String,
    pub objet: Option<String>,
    pub depose_le: Option<DateTime<Utc>>,
    /// `true` : prise en charge (par quelqu'un).
    pub prise: bool,
    pub version: i32,
}

/// Geste simple sur une demande (la version évite d'écraser un geste concurrent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GesteDto {
    pub version: i32,
}

// ───────────────────────── HSE ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceDto {
    pub jour: NaiveDate,
    #[serde(default)]
    pub debut: Option<NaiveTime>,
    pub duree_quarts: i32,
    pub fait: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepotHseDto {
    pub motif: String,
    pub objet: String,
    #[serde(default)]
    pub precisions: Option<String>,
    pub volume_quarts: i32,
    pub periode_du: NaiveDate,
    pub periode_au: NaiveDate,
    #[serde(default)]
    pub lieu: Option<String>,
    /// Classes concernées (facultatif, 20 au plus).
    #[serde(default)]
    pub classes: Vec<Uuid>,
    #[serde(default)]
    pub seances: Vec<SeanceDto>,
    /// Déposer pour le compte d'un collègue (accueil, secrétariat, comptabilité, direction) : il confirmera.
    #[serde(default)]
    pub pour_le_compte_de: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneHseDto {
    pub demande_id: Uuid,
    pub numero: String,
    pub statut: String,
    pub motif: String,
    pub volume_demande_quarts: i32,
    pub volume_accorde_quarts: Option<i32>,
    pub fait_quarts: i64,
    pub transmis_quarts: i64,
    pub decision: Option<String>,
    pub periode_au: NaiveDate,
    /// Déposée au nom du bénéficiaire et pas encore confirmée par lui.
    #[serde(default)]
    pub attend_confirmation: bool,
    /// C'est à la personne qui lit de confirmer.
    #[serde(default)]
    pub a_confirmer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionHseDto {
    /// `accordee`, `accordee_partiellement` ou `refusee`.
    pub decision: String,
    #[serde(default)]
    pub volume_quarts: Option<i32>,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub confirmer_depassement: bool,
    #[serde(default)]
    pub motif_depassement: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatDecisionHseDto {
    pub decision: String,
    pub volume_accorde_quarts: i32,
    pub seances_transmises: u32,
    pub depassement_enveloppe: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnveloppeHseDto {
    pub saisie: bool,
    pub total_quarts: i64,
    pub engage_quarts: i64,
    pub fait_quarts: i64,
    pub restant_quarts: i64,
}

// ───────────────────────── Reprographie ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneCopiesDto {
    pub demande_id: Uuid,
    pub numero: String,
    pub site_id: Uuid,
    pub etat: String,
    pub format: String,
    pub couleur: bool,
    pub recto_verso: bool,
    pub agrafage: bool,
    pub copies_total: i32,
    pub exemplaires_total: i32,
    pub pour_le: NaiveDate,
    pub avertissement_delai: bool,
    pub demandeur_nom: Option<String>,
    pub retrait_lieu: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationCopiesDto {
    pub accepter: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreteDto {
    #[serde(default)]
    pub lieu_retrait: Option<Uuid>,
}

// ───────────────────────── Reprographie : demander des copies (socle 44, RM5) ─────────────────────────

/// `POST /demandes/copies/fichiers` : le fichier à imprimer (PDF, ou photo JPEG/PNG convertie en PDF).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierCopiesEnvoiDto {
    pub nom: String,
    pub contenu_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierCopiesDto {
    pub id: Uuid,
    pub nom: String,
    pub pages: i32,
    pub taille: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FinitionsCopiesDto {
    #[serde(default)]
    pub perforation: bool,
    #[serde(default)]
    pub plastification: bool,
    #[serde(default)]
    pub reliure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CibleCopiesDto {
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    pub exemplaires: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OeuvreCopiesDto {
    /// `livre` ou `revue`.
    pub genre: String,
    pub titre: String,
    pub pages_copiees: i32,
    pub pages_oeuvre: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepotCopiesDto {
    pub site_id: Uuid,
    pub objet: String,
    pub fichiers: Vec<Uuid>,
    /// `a4` ou `a3`.
    pub format: String,
    #[serde(default)]
    pub couleur: bool,
    #[serde(default)]
    pub recto_verso: bool,
    #[serde(default)]
    pub agrafage: bool,
    #[serde(default)]
    pub finitions: FinitionsCopiesDto,
    #[serde(default)]
    pub consigne: Option<String>,
    #[serde(default)]
    pub cibles: Vec<CibleCopiesDto>,
    /// Utilisé seulement sans cible.
    #[serde(default)]
    pub exemplaires: Option<i32>,
    pub pour_le: NaiveDate,
    #[serde(default)]
    pub retrait_lieu_id: Option<Uuid>,
    #[serde(default)]
    pub oeuvres: Vec<OeuvreCopiesDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepotCopiesResultatDto {
    pub id: Uuid,
    pub numero: String,
    /// `a_valider` ou `a_imprimer`.
    pub etat: String,
    pub copies_total: i32,
    pub validation_requise: bool,
    pub avertissement_delai: bool,
    pub avertissement_cfc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteCopiesDto {
    pub site_id: Uuid,
    pub libelle: String,
    pub seuil_copies: i32,
    pub delai_jours: i16,
    pub couleur_a_valider: bool,
    pub perforation: bool,
    pub plastification: bool,
    pub reliure: bool,
    pub a3: bool,
    pub rappel_retrait_jours: i16,
    pub conservation_jours: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LieuCopiesDto {
    pub id: Uuid,
    pub site_id: Uuid,
    pub libelle: String,
}

/// Une classe ou un groupe et son effectif du jour (un nombre, jamais de noms).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CibleChoixCopiesDto {
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub libelle: String,
    pub effectif: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionsCopiesDto {
    pub sites: Vec<SiteCopiesDto>,
    pub lieux: Vec<LieuCopiesDto>,
    pub cibles: Vec<CibleChoixCopiesDto>,
    pub peut_valider: bool,
    pub peut_parametrer: bool,
    /// Sites dont je tiens la file.
    pub mes_sites: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentCopiesDto {
    pub id: Uuid,
    pub nom: String,
    pub pages: i32,
    pub efface: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailCopiesDto {
    pub demande_id: Uuid,
    pub numero: String,
    pub objet: Option<String>,
    pub etat: String,
    pub site_id: Uuid,
    pub format: String,
    pub couleur: bool,
    pub recto_verso: bool,
    pub agrafage: bool,
    pub finitions: FinitionsCopiesDto,
    pub consigne: Option<String>,
    pub pages_total: i32,
    pub exemplaires_total: i32,
    pub copies_total: i32,
    pub pour_le: NaiveDate,
    pub validation_requise: bool,
    pub validation_note: Option<String>,
    pub avertissement_delai: bool,
    pub avertissement_cfc: bool,
    pub retrait_lieu: Option<String>,
    pub demandeur_nom: Option<String>,
    pub documents: Vec<DocumentCopiesDto>,
    pub cibles: Vec<CibleChoixCopiesDto>,
    /// Gestes proposés au lecteur : `retiree`, `annuler`, `probleme`, `impression`, `prete`, `transferer`,
    /// `valider`, `dupliquer`, `ouvrir`.
    pub gestes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienCopiesDto {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemeCopiesDto {
    /// `pdf_illisible`, `quantite_douteuse` ou `format_impossible`.
    pub probleme: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransfertCopiesDto {
    pub site_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageSiteCopiesDto {
    pub seuil_copies: i32,
    pub delai_jours: i16,
    pub couleur_a_valider: bool,
    pub perforation: bool,
    pub plastification: bool,
    pub reliure: bool,
    pub a3: bool,
    pub rappel_retrait_jours: i16,
    pub conservation_jours: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauLieuCopiesDto {
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceptionnaireCopiesDto {
    pub agent_id: Uuid,
    pub designer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCopiesDto {
    pub agent_id: Uuid,
    pub nom: String,
    /// Sites dont la personne tient la file.
    pub sites: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteurCopiesDto {
    pub site_id: Uuid,
    pub demandeur_nom: String,
    pub couleur: bool,
    pub demandes: i64,
    pub copies: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteursCopiesDto {
    pub lignes: Vec<CompteurCopiesDto>,
    pub csv: String,
}

/// Erreur d'API des demandes : une phrase fixe, sans identifiant ni donnée (NJ-93).
pub const MESSAGE_INTROUVABLE: &str = "Demande introuvable.";

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(module: &str, nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/{module}/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {module}/{nom}");
    }

    fn ma_demande(statut: &str) -> MaDemande {
        MaDemande {
            id: Uuid::from_u128(1),
            numero: "DEM-2027-0042".into(),
            nature_code: "secretariat.attestation".into(),
            statut: statut.into(),
            issue: None,
            objet: Some("Attestation de scolarité".into()),
            depose_le: Some(Utc.with_ymd_and_hms(2027, 3, 8, 9, 30, 0).unwrap()),
            clos_le: None,
            version: 2,
        }
    }

    fn hse() -> LigneHseDto {
        LigneHseDto {
            demande_id: Uuid::from_u128(5),
            numero: "DEM-2027-0050".into(),
            statut: "en_validation".into(),
            motif: "Remplacement de collègue".into(),
            volume_demande_quarts: 8,
            volume_accorde_quarts: None,
            fait_quarts: 0,
            transmis_quarts: 0,
            decision: None,
            periode_au: NaiveDate::from_ymd_opt(2027, 3, 31).unwrap(),
            attend_confirmation: false,
            a_confirmer: false,
        }
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let g = Guichet {
            natures: vec![
                NatureGuichet {
                    code: "secretariat.attestation".into(),
                    libelle: "Attestation de scolarité".into(),
                    mots_cles: vec!["certificat".into()],
                    eleve_requis: false,
                    role_traitant: Some("secretariat".into()),
                    message_accueil: Some("Délivrée sous deux jours.".into()),
                    delai_traitement_jours: 2,
                    formulaire: None,
                    champs_obligatoires: false,
                    champs: vec![],
                },
                NatureGuichet {
                    code: "rh.hse".into(),
                    libelle: "Heures supplémentaires".into(),
                    mots_cles: vec![],
                    eleve_requis: false,
                    role_traitant: None,
                    message_accueil: None,
                    delai_traitement_jours: 5,
                    formulaire: Some("/web/demandes/hse".into()),
                    champs_obligatoires: true,
                    champs: vec![],
                },
            ],
            raccourcis: vec![RaccourciGuichet {
                code: "absence".into(),
                libelle: "Signaler une absence".into(),
                lien: "/web/absences".into(),
            }],
            signalement_grave: "Pour un danger immédiat, appelez les secours.".into(),
            numeros_urgence: vec!["15".into(), "17".into(), "18".into()],
        };
        verifier(
            "demandes",
            "guichet",
            "GET /demandes/guichet",
            200,
            serde_json::to_value(g).unwrap(),
        );
        verifier(
            "demandes",
            "mes_demandes",
            "GET /demandes/mes",
            200,
            serde_json::to_value(vec![ma_demande("deposee"), ma_demande("close")]).unwrap(),
        );
        verifier(
            "demandes",
            "detail",
            "GET /demandes/{id}",
            200,
            serde_json::to_value(ma_demande("prise")).unwrap(),
        );
        verifier(
            "demandes",
            "file",
            "GET /demandes/file",
            200,
            serde_json::to_value(vec![DemandeFile {
                id: Uuid::from_u128(1),
                numero: "DEM-2027-0042".into(),
                nature_code: "secretariat.attestation".into(),
                statut: "deposee".into(),
                confidentialite: "C0".into(),
                urgence: "normale".into(),
                objet: Some("Attestation de scolarité".into()),
                depose_le: Some(Utc.with_ymd_and_hms(2027, 3, 8, 9, 30, 0).unwrap()),
                prise: false,
                version: 1,
            }])
            .unwrap(),
        );
        let etat = EtatDemandeDto {
            id: Uuid::from_u128(1),
            numero: "DEM-2027-0042".into(),
            statut: "deposee".into(),
            version: 1,
        };
        verifier(
            "demandes",
            "deposer",
            "POST /demandes",
            201,
            serde_json::to_value(&etat).unwrap(),
        );
        verifier(
            "demandes",
            "annuler",
            "POST /demandes/{id}/annuler",
            200,
            serde_json::to_value(EtatDemandeDto {
                statut: "annulee".into(),
                version: 2,
                ..etat.clone()
            })
            .unwrap(),
        );

        verifier(
            "demandes_a_valider",
            "hse",
            "GET /demandes/hse/a-decider",
            200,
            serde_json::to_value(vec![hse()]).unwrap(),
        );
        verifier(
            "demandes_a_valider",
            "enveloppe",
            "GET /demandes/hse/enveloppe",
            200,
            serde_json::to_value(EnveloppeHseDto {
                saisie: true,
                total_quarts: 400,
                engage_quarts: 120,
                fait_quarts: 60,
                restant_quarts: 280,
            })
            .unwrap(),
        );
        verifier(
            "demandes_a_valider",
            "decider_hse",
            "POST /demandes/hse/{id}/decider",
            200,
            serde_json::to_value(ResultatDecisionHseDto {
                decision: "accordee".into(),
                volume_accorde_quarts: 8,
                seances_transmises: 2,
                depassement_enveloppe: false,
            })
            .unwrap(),
        );
        let copies = LigneCopiesDto {
            demande_id: Uuid::from_u128(7),
            numero: "DEM-2027-0060".into(),
            site_id: Uuid::from_u128(8),
            etat: "a_valider".into(),
            format: "A4".into(),
            couleur: true,
            recto_verso: true,
            agrafage: false,
            copies_total: 120,
            exemplaires_total: 30,
            pour_le: NaiveDate::from_ymd_opt(2027, 3, 12).unwrap(),
            avertissement_delai: true,
            demandeur_nom: Some("Martin Claire".into()),
            retrait_lieu: None,
        };
        verifier(
            "demandes_a_valider",
            "copies",
            "GET /demandes/copies/a-valider",
            200,
            serde_json::to_value(vec![copies]).unwrap(),
        );
        verifier(
            "demandes_a_valider",
            "valider_copies",
            "POST /demandes/copies/{id}/valider",
            200,
            serde_json::to_value(EtatDemandeDto {
                id: Uuid::from_u128(7),
                numero: "DEM-2027-0060".into(),
                statut: "prise".into(),
                version: 3,
            })
            .unwrap(),
        );
    }
}

// ───────────────────────── Détail, réponses, réglages, registre ─────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FichierDto {
    pub id: Uuid,
    pub mime: String,
    pub taille: i64,
    pub le: DateTime<Utc>,
    pub interne: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageDto {
    pub id: Uuid,
    pub le: DateTime<Utc>,
    pub auteur: String,
    pub du_service: bool,
    /// Note réservée au service.
    pub interne: bool,
    pub texte: Option<String>,
    #[serde(default)]
    pub fichiers: Vec<FichierDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub etape: String,
    pub le: DateTime<Utc>,
}

/// Une information saisie, déjà lisible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoDto {
    pub champ: String,
    pub valeur: String,
}

/// La page d'une demande, selon ce que la personne a le droit d'y voir et d'y faire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DossierDto {
    pub id: Uuid,
    pub numero: String,
    pub nature_code: String,
    pub nature: String,
    pub statut: String,
    pub issue: Option<String>,
    pub version: i32,
    pub objet: Option<String>,
    pub texte: Option<String>,
    pub depose_le: Option<DateTime<Utc>>,
    pub clos_le: Option<DateTime<Utc>>,
    /// Nom du demandeur (service seulement).
    pub demandeur: Option<String>,
    pub infos: Vec<InfoDto>,
    pub messages: Vec<MessageDto>,
    /// Fichiers joints sans message.
    pub fichiers: Vec<FichierDto>,
    pub etapes: Vec<EtapeDto>,
    /// La personne traite cette demande (membre du service).
    pub cote_service: bool,
    pub peut_prendre: bool,
    pub peut_relacher: bool,
    pub peut_cloturer: bool,
    pub peut_annuler: bool,
    pub peut_repondre: bool,
    /// Fiche santé et sécurité : mesures portées au registre.
    #[serde(default)]
    pub mesures_registre: Option<String>,
    #[serde(default)]
    pub peut_noter_mesures: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesuresDto {
    pub texte: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageRegistreDto {
    pub nom_visible: bool,
    pub conservation_mois: u32,
    /// À l'écriture : la personne a confirmé l'effacement des fiches devenues trop anciennes.
    #[serde(default)]
    pub effacement_confirme: bool,
}

/// Effet d'une durée de conservation envisagée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffetConservationDto {
    pub fiches: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierEnvoiDto {
    pub nom: String,
    pub mime: String,
    pub contenu_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauMessageDto {
    #[serde(default)]
    pub texte: String,
    #[serde(default)]
    pub interne: bool,
    #[serde(default)]
    pub fichiers: Vec<FichierEnvoiDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClotureDto {
    pub version: i32,
    /// `traitee`, `accordee`, `refusee`, `sans_objet`, `doublon`.
    pub issue: String,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub fichiers: Vec<FichierEnvoiDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienDto {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneRegistreDto {
    pub id: Uuid,
    pub numero: String,
    pub statut: String,
    pub agent: String,
    pub depose_le: Option<DateTime<Utc>>,
    pub date_constat: Option<NaiveDate>,
    pub lieu: Option<String>,
    pub observations: Option<String>,
    pub suggestions: Option<String>,
    pub mesures: Option<String>,
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureReglageDto {
    pub code: String,
    pub libelle: String,
    pub publics_possibles: Vec<String>,
    pub actif: bool,
    pub publics: Vec<String>,
    pub file_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleDto {
    pub id: Uuid,
    /// Qui cette règle fait membre, en clair.
    pub libelle: String,
    pub responsable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub membres: Vec<String>,
    pub regles: Vec<RegleDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChoixDto {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesDemandesDto {
    pub natures: Vec<NatureReglageDto>,
    pub services: Vec<ServiceDto>,
    pub agents: Vec<AgentChoixDto>,
    pub registre: ReglageRegistreDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageNatureDto {
    pub actif: bool,
    pub publics: Vec<String>,
    pub file_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjoutMembreDto {
    pub agent_id: Uuid,
    #[serde(default)]
    pub responsable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreationServiceDto {
    pub libelle: String,
}
