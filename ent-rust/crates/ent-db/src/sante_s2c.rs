//! Socle 34 santé, lot S2c : consignes fonctionnelles v2, listes du jour, fiche d'urgence v2, protocoles génériques
//! validés, trousses (`34_SANTE.md` §9, §10.5, §14.7, §30.9 ; SAN-200 à 217 ; R-S3, R-S4, R-S19, R-S39 ; CS-34,
//! CS-37, CS-56). Migration 6412.
//!
//! Principes :
//! - **On partage une conséquence, jamais une cause** : une consigne est une **instruction à l'adulte** tirée d'un
//!   catalogue fermé (« Repas : servir sans arachide »), jamais un état de l'enfant ; aucun code ni libellé ne nomme
//!   une maladie, un médicament ou un organe (lint R-S4, testé) ; aucun texte libre.
//! - **Audience et période** (R-S19) : chaque consigne a des audiences fermées (restauration, professeurs, sorties,
//!   internat de nuit) et des dates ; une consigne manuelle a un motif codé et dure 3 mois au plus (S-184).
//! - **Qui lit quoi** (§9.1) : le cercle de soins lit tout, avec la source ; l'AESH lit toutes les consignes des seuls
//!   élèves qu'il accompagne ce jour (CS-37) ; les autres adultes lisent les consignes de **leur** audience, sans la
//!   source : professeurs pour leurs élèves, restauration, sorties, internat. Jamais « tout l'établissement » hors
//!   cercle. Chaque lecture nominative est tracée avant d'être servie (R-S8).
//! - **Fiche d'urgence v2** : joignables **autorisés** seulement (aucune personne interdite, aucune interdiction de
//!   communication, aucune adresse), consignes de l'audience du contexte, trousses et lieu, « conduite à tenir : dans
//!   la trousse » (N-1), numéros d'urgence, filigrane nominatif.
//! - **Protocoles** génériques : versions figées (empreinte SHA-256), validation du médecin du cercle (R4311-7),
//!   aucun nom d'élève ; le personnel ne lit que la version validée.
//! - **Trousses** : lieu, conservation, péremption (alerte J-30 à l'infirmière et à la famille), état ; inventaire de
//!   la trousse collective avec les éléments manquants codés.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ntf::catalogue::TROUSSE_A_RENOUVELER;
use crate::ntf::contrat::ValeurParam;
use crate::ntf::service::{aviser, DemandeAvis, RefusAvis};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::sante_s2::{exiger_n1, FUSEAU};
use crate::sante_s2b::Joignable;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CONSIGNE_PUBLIEE: &str = "sante.consigne_publiee";
    pub const CONSIGNE_RETIREE: &str = "sante.consigne_retiree";
    pub const CONSIGNES_EXPORTEES: &str = "sante.consignes_exportees";
    pub const TROUSSE_ENREGISTREE: &str = "sante.trousse_enregistree";
    pub const TROUSSE_MODIFIEE: &str = "sante.trousse_modifiee";
    pub const PROTOCOLE_MODIFIE: &str = "sante.protocole_modifie";
    pub const PROTOCOLE_VALIDE: &str = "sante.protocole_valide";
}

// ── Catalogue fermé ────────────────────────────────────────────────────────────────────────────────────────

/// Audiences d'une consigne (§9.2). L'AESH n'est pas une audience : il lit toutes les consignes des élèves qu'il
/// accompagne (matrice §9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudienceConsigne {
    Restauration,
    Professeurs,
    Sorties,
    InternatNuit,
}

impl AudienceConsigne {
    pub const TOUTES: [Self; 4] = [
        Self::Restauration,
        Self::Professeurs,
        Self::Sorties,
        Self::InternatNuit,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Restauration => "restauration",
            Self::Professeurs => "professeurs",
            Self::Sorties => "sorties",
            Self::InternatNuit => "internat_nuit",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|a| a.as_str() == s)
    }
}

/// Entrée du catalogue : le libellé est **le seul texte** publié ; c'est une instruction à l'adulte.
pub struct EntreeCatalogue {
    pub code: &'static str,
    pub libelle: &'static str,
    pub audiences: &'static [AudienceConsigne],
}

use AudienceConsigne::{
    InternatNuit as NUI, Professeurs as PRO, Restauration as RST, Sorties as SOR,
};

macro_rules! c {
    ($code:literal, $libelle:literal, [$($a:ident),*]) => {
        EntreeCatalogue { code: $code, libelle: $libelle, audiences: &[$($a),*] }
    };
}

/// Catalogue des consignes (S2 : §9.3 et §30.9). Toute addition passe par le référent du produit (Q-S3) et par le
/// lint « aucune maladie » (R-S4) ; la base refuse tout code absent (6412, test de concordance).
pub const CATALOGUE: &[EntreeCatalogue] = &[
    c!(
        "repas_sans_arachide",
        "Repas : servir sans arachide",
        [RST, SOR, NUI]
    ),
    c!(
        "repas_sans_fruits_a_coque",
        "Repas : servir sans fruits à coque",
        [RST, SOR, NUI]
    ),
    c!(
        "repas_sans_lait",
        "Repas : servir sans lait ni produits laitiers",
        [RST, SOR, NUI]
    ),
    c!(
        "repas_sans_oeuf",
        "Repas : servir sans œuf",
        [RST, SOR, NUI]
    ),
    c!(
        "repas_sans_gluten",
        "Repas : servir sans gluten",
        [RST, SOR, NUI]
    ),
    c!(
        "repas_sans_poisson",
        "Repas : servir sans poisson ni fruits de mer",
        [RST, SOR, NUI]
    ),
    c!(
        "repas_panier",
        "Repas : panier repas fourni par la famille, à garder au frais",
        [RST, SOR, NUI]
    ),
    c!(
        "pai_alimentaire",
        "Repas : suivre les consignes du chef de cuisine pour cet élève",
        [RST]
    ),
    c!(
        "pas_de_nourriture_partagee",
        "Ne rien lui faire goûter, aucun partage de nourriture",
        [RST, PRO, SOR, NUI]
    ),
    c!(
        "passage_prioritaire_cantine",
        "Le laisser passer en priorité à la cantine",
        [RST]
    ),
    c!(
        "repas_a_heure_fixe",
        "Lui permettre de manger à heure fixe",
        [RST, SOR, NUI]
    ),
    c!(
        "collation_autorisee_en_classe",
        "Autoriser une collation en classe",
        [PRO, SOR]
    ),
    c!(
        "trousse_urgence",
        "Trousse d'urgence : la garder à portée, l'emporter en sortie",
        [RST, PRO, SOR, NUI]
    ),
    c!("sortie_avec_trousse", "Sortie : emporter sa trousse", [SOR]),
    c!(
        "nuitee_avec_trousse",
        "Nuitée : la trousse reste auprès de l'adulte référent",
        [SOR, NUI]
    ),
    c!(
        "appeler_15_d_abord",
        "En cas de malaise : appeler le 15 d'abord, puis l'infirmerie",
        [RST, PRO, SOR, NUI]
    ),
    c!(
        "prevenir_infirmerie",
        "Prévenir l'infirmerie au moindre doute",
        [RST, PRO, SOR, NUI]
    ),
    c!(
        "prevenir_infirmerie_malaise",
        "En cas de malaise : prévenir l'infirmerie",
        [RST, PRO, SOR, NUI]
    ),
    c!(
        "ne_pas_laisser_seul_en_crise",
        "En cas de malaise : ne jamais le laisser seul",
        [RST, PRO, SOR, NUI]
    ),
    c!("ne_pas_courir", "Ne pas le faire courir", [PRO, SOR]),
    c!(
        "pas_effort_intense",
        "Pas d'effort physique intense",
        [PRO, SOR]
    ),
    c!(
        "pas_d_activite_en_hauteur",
        "Pas d'activité en hauteur",
        [PRO, SOR]
    ),
    c!("pas_de_piscine", "Pas de piscine", [PRO, SOR]),
    c!(
        "surveillance_rapprochee_piscine",
        "Piscine : surveillance rapprochée",
        [PRO, SOR]
    ),
    c!(
        "acces_eau_libre",
        "Le laisser boire librement",
        [PRO, SOR, NUI]
    ),
    c!(
        "acces_toilettes_libre",
        "Le laisser aller aux toilettes sans attendre",
        [PRO, SOR, NUI]
    ),
    c!("pauses_autorisees", "Autoriser des pauses", [PRO, SOR]),
    c!(
        "eviter_chaleur",
        "Éviter l'exposition prolongée à la chaleur",
        [PRO, SOR]
    ),
    c!(
        "exposition_soleil_limitee",
        "Limiter l'exposition au soleil",
        [PRO, SOR]
    ),
    c!(
        "eviter_latex",
        "Ne pas utiliser de gants ni de ballons en latex",
        [RST, PRO, SOR, NUI]
    ),
    c!(
        "eviter_lumieres_clignotantes",
        "Éviter les lumières clignotantes (écrans, spectacles)",
        [PRO, SOR, NUI]
    ),
    c!("place_proche_sortie", "Le placer près de la porte", [PRO]),
    c!("ascenseur", "Autoriser l'ascenseur", [PRO, SOR, NUI]),
    c!(
        "accompagnement_escaliers",
        "L'accompagner dans les escaliers",
        [PRO, SOR, NUI]
    ),
    // R-S51 (CS-67) : lue par la discipline à la saisie d'une confiscation (port `consigne_active`).
    c!(
        "telephone_suivi_medical_autorise",
        "Téléphone autorisé pour son suivi : ne pas le confisquer",
        [PRO, SOR, NUI]
    ),
    c!(
        "traitement_a_heure_fixe_en_sortie",
        "Sortie : respecter l'heure convenue avec la famille et l'infirmerie",
        [SOR]
    ),
    c!(
        "sortie_libre_lieu_refuge",
        "Le laisser rejoindre le lieu calme convenu",
        [PRO, SOR, NUI]
    ),
];

pub fn du_catalogue(code: &str) -> Option<&'static EntreeCatalogue> {
    CATALOGUE.iter().find(|e| e.code == code)
}

fn libelle(code: &str) -> &'static str {
    du_catalogue(code).map(|e| e.libelle).unwrap_or("Consigne")
}

/// Motifs codés d'une consigne manuelle (sans PAI) : jamais de texte libre.
pub const MOTIFS_MANUELLE: [&str; 4] = [
    "pai_en_preparation",
    "certificat_attendu",
    "arrivee_recente",
    "mesure_temporaire",
];
pub const NATURES_TROUSSE: [&str; 3] = ["eleve", "collective", "ppms"];
pub const ETATS_TROUSSE: [&str; 4] = ["presente", "sortie", "manquante", "retiree"];
pub const CONSERVATIONS: [&str; 2] = ["ambiante", "froid"];
/// Trousse de premiers secours (protocole national de 2000) : éléments contrôlés à l'inventaire.
pub const ELEMENTS_TROUSSE: [&str; 13] = [
    "compresses",
    "pansements",
    "bandes",
    "sparadrap",
    "gants",
    "ciseaux",
    "pince_a_echardes",
    "couverture_survie",
    "antiseptique",
    "poche_froid",
    "thermometre",
    "savon",
    "fiche_conduite",
];
pub const THEMES_PROTOCOLE: [&str; 9] = [
    "malaise",
    "plaie",
    "chute",
    "gene_respiratoire",
    "reaction_alimentaire_grave",
    "perte_de_connaissance",
    "brulure",
    "saignement_de_nez",
    "autre",
];
/// Contextes d'une fiche d'urgence : chacun lit l'audience correspondante.
pub const CONTEXTES_FICHE: [&str; 4] = ["classe", "sortie", "nuit", "accompagnement"];
/// Alerte de péremption d'une trousse : J-30.
pub const ALERTE_PEREMPTION_JOURS: i64 = 30;
/// Durée maximale d'une consigne manuelle (S-184).
pub const MANUELLE_MOIS: u32 = 3;

pub const CONSIGNE_GENERALE: &str = "En cas d'urgence vitale : appeler le 15 (ou le 112), suivre les consignes du \
                                     médecin régulateur, puis prévenir l'infirmerie et la direction.";
pub const CONSIGNE_SANS_CIBLE: &str =
    "Interdiction de remise sans personne nommée : ne remettre l'élève à \
                                       personne sans l'accord de la direction.";
pub const CONDUITE_DANS_LA_TROUSSE: &str = "Conduite à tenir : dans la trousse de l'élève.";

/// Lint R-S4 : aucun nom de maladie, de médicament ou d'organe dans un code, un libellé ou un lieu de trousse.
pub mod lint {
    /// Racines interdites (début de mot, sans accent).
    const RACINES: &[&str] = &[
        "asthm",
        "allerg",
        "anaphyl",
        "diabet",
        "insulin",
        "glyc",
        "epilep",
        "convuls",
        "cardi",
        "poumon",
        "pulmon",
        "renal",
        "hemophil",
        "drepanocyt",
        "mucovisc",
        "cancer",
        "leucem",
        "tumeur",
        "autis",
        "tdah",
        "hyperactiv",
        "dyslex",
        "depress",
        "anxi",
        "anorex",
        "boulim",
        "psych",
        "suicid",
        "scolios",
        "migrain",
        "eczema",
        "coeliaq",
        "celiaq",
        "crohn",
        "hepat",
        "grossess",
        "enceinte",
        "contracept",
        "adrenalin",
        "epinephr",
        "epipen",
        "anapen",
        "jext",
        "ventolin",
        "salbutam",
        "cortico",
        "ritalin",
        "methylphen",
        "paracetam",
        "ibupro",
        "doliprane",
        "antibio",
        "medicament",
        "pathologi",
        "maladi",
        "handicap",
        "seizure",
        "vih",
        "sida",
        "glucagon",
        "dextro",
        "injecteur",
        "seringue",
        "inhalat",
        "bronch",
        "antihistamin",
        "nebulis",
    ];
    /// Racines cherchées **partout** dans le mot (hypoglycémie, antiallergique…).
    const DEDANS: &[&str] = &[
        "glyc", "allerg", "diabet", "insulin", "asthm", "epilep", "anaphyl",
    ];
    /// Mots entiers interdits (trop courts pour une racine).
    const MOTS: &[&str] = &["rein", "reins", "coeur", "foie", "cerveau"];

    fn sans_accent(t: &str) -> String {
        t.to_lowercase()
            .chars()
            // Forme décomposée (NFD, copier-coller) : les accents combinants sont retirés avant le découpage.
            .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
            .map(|c| match c {
                'à' | 'â' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' => 'i',
                'ô' | 'ö' => 'o',
                'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                autre => autre,
            })
            .collect::<String>()
            .replace('œ', "oe")
    }

    /// Premier mot médical trouvé, s'il y en a un.
    pub fn mot_medical(texte: &str) -> Option<String> {
        let t = sans_accent(texte);
        t.split(|c: char| !c.is_alphanumeric())
            .filter(|m| !m.is_empty())
            .find(|m| {
                MOTS.contains(m)
                    || RACINES.iter().any(|r| m.starts_with(r))
                    || DEDANS.iter().any(|r| m.contains(r))
            })
            .map(str::to_string)
    }
}

/// Règles pures (testées sans base).
pub mod regles {
    use super::*;

    /// Une publication de consigne est-elle cohérente ? (catalogue, audiences permises, dates, motif, 3 mois.)
    pub fn verifier_publication(p: &PublierConsigne, jour: NaiveDate) -> Result<(), &'static str> {
        let e = du_catalogue(&p.code).ok_or("Consigne hors catalogue.")?;
        if p.audiences.is_empty() {
            return Err("Choisissez au moins une audience.");
        }
        if p.audiences.iter().any(|a| !e.audiences.contains(a)) {
            return Err("Audience non prévue pour cette consigne.");
        }
        let du = p.du.unwrap_or(jour);
        if du < jour {
            return Err("Une consigne ne se publie pas dans le passé.");
        }
        if du > jour + Duration::days(365) {
            return Err("Début trop lointain (un an au plus).");
        }
        if p.au.is_some_and(|au| au < du) {
            return Err("La fin précède le début.");
        }
        match p.source.as_str() {
            "manuelle" => {
                let motif = p
                    .motif_manuelle
                    .as_deref()
                    .ok_or("Motif obligatoire pour une consigne sans PAI.")?;
                if !MOTIFS_MANUELLE.contains(&motif) {
                    return Err("Motif hors liste.");
                }
                let au =
                    p.au.ok_or("Une consigne sans PAI a une fin (3 mois au plus).")?;
                if au > fin_manuelle_max(du) {
                    return Err("Une consigne sans PAI dure 3 mois au plus.");
                }
                if p.source_ref.is_some() {
                    return Err("Une consigne manuelle n'a pas de source.");
                }
            }
            "pai" => {
                if p.source_ref.is_none() {
                    return Err("Indiquez le PAI dont la consigne est tirée.");
                }
                if p.motif_manuelle.is_some() {
                    return Err("Le motif est réservé aux consignes sans PAI.");
                }
            }
            "certificat" => {
                return Err(
                    "Les consignes tirées d'un certificat arrivent avec les inaptitudes (lot S4).",
                )
            }
            _ => return Err("Source inconnue."),
        }
        Ok(())
    }

    pub fn fin_manuelle_max(du: NaiveDate) -> NaiveDate {
        du.checked_add_months(Months::new(MANUELLE_MOIS))
            .unwrap_or(du)
    }

    /// Échéance d'une trousse au jour donné.
    pub fn echeance(peremption: Option<NaiveDate>, jour: NaiveDate) -> &'static str {
        match peremption {
            None => "sans_date",
            Some(p) if p < jour => "perimee",
            Some(p) if p <= jour + Duration::days(ALERTE_PEREMPTION_JOURS) => "a_renouveler",
            Some(_) => "ok",
        }
    }

    /// Audience lue dans un contexte de fiche d'urgence (`None` : toutes, pour l'accompagnement de l'AESH).
    pub fn audience_du_contexte(contexte: &str) -> Option<Option<AudienceConsigne>> {
        match contexte {
            "classe" => Some(Some(AudienceConsigne::Professeurs)),
            "sortie" => Some(Some(AudienceConsigne::Sorties)),
            "nuit" => Some(Some(AudienceConsigne::InternatNuit)),
            "accompagnement" => Some(None),
            _ => None,
        }
    }

    /// Empreinte d'une version de protocole : SHA-256 du titre et du contenu (forme canonique).
    pub fn empreinte_protocole(titre: &str, contenu: &str) -> String {
        let mut h = Sha256::new();
        h.update(titre.trim().as_bytes());
        h.update(b"\n");
        h.update(contenu.trim().replace("\r\n", "\n").as_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

// ── Entrées ───────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct PublierConsigne {
    pub eleve_id: Uuid,
    pub code: String,
    pub audiences: Vec<AudienceConsigne>,
    /// `manuelle` (motif codé, 3 mois au plus) ou `pai` (référence du PAI de l'élève).
    pub source: String,
    #[serde(default)]
    pub source_ref: Option<Uuid>,
    #[serde(default)]
    pub motif_manuelle: Option<String>,
    #[serde(default)]
    pub du: Option<NaiveDate>,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerTrousse {
    pub nature: String,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub lieu: String,
    #[serde(default)]
    pub portee_par_eleve: bool,
    #[serde(default)]
    pub conservation: Option<String>,
    #[serde(default)]
    pub peremption: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModifierTrousse {
    #[serde(default)]
    pub lieu: Option<String>,
    #[serde(default)]
    pub peremption: Option<NaiveDate>,
    #[serde(default)]
    pub etat: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Inventaire {
    #[serde(default)]
    pub manquants: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireProtocole {
    /// Absent : nouveau protocole (version 1). Présent : nouvelle version de ce protocole.
    #[serde(default)]
    pub protocole_id: Option<Uuid>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub titre: Option<String>,
    pub contenu: String,
}

// ── Vues ──────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ConsigneVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub code: String,
    pub libelle: &'static str,
    pub audiences: Vec<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    /// Cercle de soins seulement.
    pub source: Option<String>,
    pub motif_manuelle: Option<String>,
    pub retire_le: Option<DateTime<Utc>>,
}

#[derive(Debug, sqlx::FromRow)]
struct ConsigneLigne {
    id: Uuid,
    eleve_id: Uuid,
    code: String,
    audiences: Vec<String>,
    du: NaiveDate,
    au: Option<NaiveDate>,
    source: String,
    motif_manuelle: Option<String>,
    retire_le: Option<DateTime<Utc>>,
}

impl ConsigneLigne {
    fn vue(self, cercle: bool) -> ConsigneVue {
        ConsigneVue {
            id: self.id,
            eleve_id: self.eleve_id,
            libelle: libelle(&self.code),
            code: self.code,
            audiences: self.audiences,
            du: self.du,
            au: self.au,
            source: cercle.then_some(self.source),
            motif_manuelle: if cercle { self.motif_manuelle } else { None },
            retire_le: self.retire_le,
        }
    }
}

/// Trousse telle qu'un adulte de l'audience la voit (SAN-217) : lieu et état ; la péremption pour le cercle.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TrousseCourte {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub lieu: String,
    pub portee_par_eleve: bool,
    pub conservation: String,
    pub etat: String,
    pub peremption: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConsignesEleve {
    pub eleve_id: Uuid,
    /// Le lecteur est du cercle de soins (historique, sources).
    pub cercle: bool,
    pub consignes: Vec<ConsigneVue>,
    pub trousses: Vec<TrousseCourte>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneDuJour {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub consignes: Vec<ConsigneVue>,
    pub trousses: Vec<TrousseCourte>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeDuJour {
    pub audience: String,
    pub jour: NaiveDate,
    pub eleves: Vec<LigneDuJour>,
    /// Élèves à fiche protégée retirés de la liste nominative (E6) : leurs consignes passent directement par
    /// l'infirmerie ; la liste dit seulement combien.
    pub masques: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportConsignes {
    pub nom_fichier: String,
    pub contenu: String,
    pub empreinte_sha256: String,
    pub lignes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct NumeroUrgence {
    pub numero: &'static str,
    pub libelle: &'static str,
}

pub const NUMEROS_URGENCE: [NumeroUrgence; 4] = [
    NumeroUrgence {
        numero: "15",
        libelle: "SAMU",
    },
    NumeroUrgence {
        numero: "112",
        libelle: "Urgences, numéro européen",
    },
    NumeroUrgence {
        numero: "18",
        libelle: "Pompiers",
    },
    NumeroUrgence {
        numero: "114",
        libelle: "Urgences par SMS (personnes sourdes ou malentendantes)",
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct FicheUrgenceV2 {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub date_naissance: Option<NaiveDate>,
    pub contexte: String,
    /// `minimale` (adultes de l'audience, AESH) ou `cercle` (cercle de soins : toutes les consignes, sources).
    pub niveau: &'static str,
    /// Joignables **autorisés** : aucune personne interdite, aucune interdiction de communication, aucune adresse.
    pub joignables: Vec<Joignable>,
    pub consignes: Vec<ConsigneVue>,
    pub trousses: Vec<TrousseCourte>,
    pub conduite_a_tenir: Option<&'static str>,
    /// Interdiction sans personne identifiée : ne remettre l'élève à personne sans la direction (règle du socle 4).
    pub consigne_direction: Option<&'static str>,
    /// S3a (R-S22, CS-22) : ordonnance du PAI échue, volet soins suspendu : « appeler le 15 ».
    pub soins_suspendus: Option<&'static str>,
    /// S3b (SAN-321) : adultes de l'établissement formés au geste du PAI de l'élève (noms seulement).
    pub adultes_formes: Vec<String>,
    pub numeros: &'static [NumeroUrgence],
    pub consigne_generale: &'static str,
    /// Filigrane nominatif d'impression (lecteur, date et heure locales).
    pub filigrane: String,
}

/// Fusion d'élèves dont l'ancienne fiche porte encore des consignes ou des trousses (alerte de l'infirmerie).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FusionAReprendre {
    pub ancien_eleve_id: Uuid,
    pub conserve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub consignes: i64,
    pub trousses: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct InventaireVue {
    pub fait_le: DateTime<Utc>,
    pub conforme: bool,
    pub manquants: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrousseVue {
    pub id: Uuid,
    pub nature: String,
    pub eleve_id: Option<Uuid>,
    /// « Trousse — Léa M. » : jamais le contenu.
    pub libelle: String,
    pub classe: Option<String>,
    pub lieu: String,
    pub portee_par_eleve: bool,
    pub conservation: String,
    pub peremption: Option<NaiveDate>,
    pub etat: String,
    /// `perimee`, `a_renouveler` (J-30), `ok`, `sans_date`.
    pub echeance: &'static str,
    pub dernier_inventaire: Option<InventaireVue>,
}

#[derive(Debug, sqlx::FromRow)]
struct TrousseLigne {
    id: Uuid,
    nature: String,
    eleve_id: Option<Uuid>,
    prenom: Option<String>,
    nom: Option<String>,
    classe: Option<String>,
    lieu: String,
    portee_par_eleve: bool,
    conservation: String,
    peremption: Option<NaiveDate>,
    etat: String,
    inv_le: Option<DateTime<Utc>>,
    inv_conforme: Option<bool>,
    inv_manquants: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct VersionProtocole {
    pub id: Uuid,
    pub version: i32,
    pub contenu: String,
    pub empreinte: String,
    pub ecrit_le: DateTime<Utc>,
    pub valide_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProtocoleVue {
    pub id: Uuid,
    pub theme: String,
    pub titre: String,
    /// Dernière version validée par le médecin : la seule lue hors du cercle (SAN-213).
    pub en_vigueur: Option<VersionProtocole>,
    /// Cercle seulement : version écrite après la version en vigueur, en attente de validation.
    pub a_valider: Option<VersionProtocole>,
}

// ── Lecture : qui lit quoi (§9.1) ──────────────────────────────────────────────────────────────────────────

#[derive(Debug, Default)]
struct Lecteur {
    cercle: bool,
    aesh: bool,
    audiences: Vec<AudienceConsigne>,
}

impl Lecteur {
    fn lit_quelque_chose(&self) -> bool {
        self.cercle || self.aesh || !self.audiences.is_empty()
    }
}

/// Soignant actif du cercle (infirmier, remplaçante ou médecin).
pub(crate) async fn soignant_du_cercle(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    fonctions: &[&str],
) -> Result<bool, EntDbError> {
    let f: Vec<String> = fonctions.iter().map(|s| s.to_string()).collect();
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_cercle_membre c
                         WHERE c.etablissement_id = $1 AND c.user_id = $2 AND c.retire_le IS NULL
                           AND c.fonction = ANY ($3)
                           AND c.du <= ent_aujourdhui_etab($1) AND (c.au IS NULL OR c.au >= ent_aujourdhui_etab($1))
                           AND EXISTS (SELECT 1 FROM ent_membership m
                                        WHERE m.etablissement_id = c.etablissement_id AND m.user_id = c.user_id))",
    )
    .bind(etab)
    .bind(user)
    .bind(&f)
    .fetch_one(conn)
    .await
    .map_err(db)
}

pub(crate) const SOIGNANTS: [&str; 3] = ["infirmier", "remplacant", "medecin"];
pub(crate) const INFIRMERIE: [&str; 2] = ["infirmier", "remplacant"];

/// Élèves accompagnés ce jour par l'AESH `user` (CS-37).
async fn eleves_aesh(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT a.eleve_id FROM ent_aesh_affectation a
           JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
          WHERE a.etablissement_id = $1 AND a.aesh_user_id = $2 AND a.date_debut <= $3
            AND (a.date_fin IS NULL OR a.date_fin >= $3)
            AND (e.date_sortie IS NULL OR e.date_sortie > $3)",
    )
    .bind(etab)
    .bind(user)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// L'élève et les fiches fusionnées dans la sienne (chaîne comprise) : la santé ne **suit** pas une fusion (SD-16,
/// rien n'est réécrit), mais elle se **lit** depuis la fiche conservée tant que l'infirmerie n'a pas republié.
pub(crate) async fn dossiers_de(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "WITH RECURSIVE d(id) AS (SELECT $2::uuid
                                  UNION SELECT x.id FROM ent_eleve x JOIN d ON x.fusionne_dans = d.id
                                         WHERE x.etablissement_id = $1)
         SELECT id FROM d",
    )
    .bind(etab)
    .bind(eleve_id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

pub(crate) async fn jour_etab(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

const COLONNES_CONSIGNE: &str = "c.id, c.eleve_id, c.code,
    ARRAY(SELECT a.audience FROM ent_san_consigne_audience a
           WHERE a.etablissement_id = c.etablissement_id AND a.consigne_id = c.id ORDER BY a.audience) AS audiences,
    c.du, c.au, c.source, c.motif_manuelle, c.retire_le";

/// Consigne en vigueur au jour `$J` (paramètre substitué) : non retirée, dans ses dates, et, tirée d'un PAI, tant que
/// ce PAI est en vigueur (contre-revue S2c, constat 5 : la fin du PAI éteint ses consignes). S3a : le registre v2
/// (`ent_san_pai`) fait foi dès qu'il connaît le PAI (la reprise garde l'identifiant) ; sinon l'ancien `ent_pai`.
pub(crate) fn en_vigueur(j: &str) -> String {
    format!(
        "c.retire_le IS NULL AND c.du <= {j} AND (c.au IS NULL OR c.au >= {j})
         AND (c.source <> 'pai' OR {})",
        pai_en_vigueur("c.etablissement_id", "c.source_ref", j)
    )
}

/// Le PAI `id` (registre v2, ou ancien PAI pas encore repris) est-il en vigueur au jour `j` ?
pub(crate) fn pai_en_vigueur(etab: &str, id: &str, j: &str) -> String {
    format!(
        "((EXISTS (SELECT 1 FROM ent_san_pai s WHERE s.etablissement_id = {etab} AND s.id = {id}
                    AND s.etat = 'en_vigueur' AND s.du <= {j} AND (s.au IS NULL OR s.au >= {j}))
           -- Transition (contre-revue S3a, constat 2) : un PAI repris que l'ancien flux éteint s'éteint aussi.
           AND NOT EXISTS (SELECT 1 FROM ent_pai p WHERE p.etablissement_id = {etab} AND p.id = {id}
                             AND NOT (p.actif AND (p.date_fin IS NULL OR p.date_fin >= {j}))))
          OR (NOT EXISTS (SELECT 1 FROM ent_san_pai s WHERE s.etablissement_id = {etab} AND s.id = {id})
              AND EXISTS (SELECT 1 FROM ent_pai p WHERE p.etablissement_id = {etab} AND p.id = {id}
                            AND p.actif AND (p.date_fin IS NULL OR p.date_fin >= {j}))))"
    )
}

const COLONNES_TROUSSE_COURTE: &str =
    "t.id, t.eleve_id, t.lieu, t.portee_par_eleve, t.conservation, t.etat, t.peremption";

async fn trousses_eleves(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    cercle: bool,
) -> Result<Vec<TrousseCourte>, EntDbError> {
    let mut l: Vec<TrousseCourte> = sqlx::query_as(&format!(
        "SELECT {COLONNES_TROUSSE_COURTE} FROM ent_san_trousse t
          WHERE t.etablissement_id = $1 AND t.eleve_id = ANY ($2) AND t.etat <> 'retiree'
          ORDER BY t.cree_le, t.id"
    ))
    .bind(etab)
    .bind(eleves)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    if !cercle {
        for t in &mut l {
            t.peremption = None;
        }
    }
    Ok(l)
}

pub(crate) async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    eleve_id: Option<Uuid>,
    acteur: Option<Uuid>,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Infirmerie,
        aggregate_id: id,
        eleve_id,
        // Aucun code, aucun libellé : l'identifiant seulement (le code d'une consigne révèle une santé).
        payload: serde_json::json!({ "id": id }),
        actor_user_id: acteur.map(|a| a.to_string()),
    })
    .await?;
    Ok(())
}

fn lieu_valide(lieu: &str) -> Result<String, EntDbError> {
    if !texte_ligne(lieu, 1, 120) {
        return Err(refus(
            RefusMetier::Invalide,
            "Lieu : une ligne, 120 caractères au plus.",
        ));
    }
    if lint::mot_medical(lieu).is_some() {
        return Err(refus(
            RefusMetier::Invalide,
            "Le lieu dit où est la trousse, jamais pourquoi : aucun mot médical (R-S4).",
        ));
    }
    Ok(lieu.trim().to_string())
}

/// Un texte de protocole cite-t-il un élève de l'établissement (prénom et nom, dans un sens ou l'autre) ?
async fn cite_un_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    texte: &str,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve e
                         WHERE e.etablissement_id = $1 AND length(btrim(e.nom)) >= 2 AND length(btrim(e.prenom)) >= 2
                           AND (strpos(lower($2), lower(btrim(e.prenom) || ' ' || btrim(e.nom))) > 0
                                OR strpos(lower($2), lower(btrim(e.nom) || ' ' || btrim(e.prenom))) > 0))",
    )
    .bind(etab)
    .bind(texte)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Ce que l'acteur lit pour cet élève (§9.1). Hors cercle, seul le personnel lit ; l'élève doit lui être visible.
    async fn s2c_lecteur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: NaiveDate,
    ) -> Result<Lecteur, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cercle = soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?;
        let aesh = match eleve_id {
            Some(e) => eleves_aesh(&mut tx, etab, acteur, jour).await?.contains(&e),
            None => !eleves_aesh(&mut tx, etab, acteur, jour).await?.is_empty(),
        };
        tx.commit().await.map_err(db)?;
        let mut l = Lecteur {
            cercle,
            aesh,
            audiences: Vec::new(),
        };
        if cercle || !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(l);
        }
        let a = |x: Action| self.a_action_etablissement(etab, acteur, role, x);
        if a(Action::RepasGerer).await? || a(Action::RepasScanner).await? {
            l.audiences.push(AudienceConsigne::Restauration);
        }
        let professeur = match eleve_id {
            Some(e) => {
                self.autoriser_eleve(etab, acteur, role, Action::ContraintesLire, e)
                    .await?
            }
            None => {
                self.a_action_quelconque(etab, acteur, role, Action::ContraintesLire)
                    .await?
            }
        };
        if professeur {
            l.audiences.push(AudienceConsigne::Professeurs);
        }
        if a(Action::SortiesGerer).await? || a(Action::SortiesControler).await? {
            l.audiences.push(AudienceConsigne::Sorties);
        }
        if a(Action::InternatLire).await? || a(Action::InternatAppel).await? {
            l.audiences.push(AudienceConsigne::InternatNuit);
        }
        Ok(l)
    }

    async fn s2c_n1(&self, etab: Uuid) -> Result<NaiveDate, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        let j = jour_etab(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(j)
    }

    async fn s2c_eleve_existe(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        eleve_id: Uuid,
    ) -> Result<(), EntDbError> {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_one(conn)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    // ── Consignes ──────────────────────────────────────────────────────────────────────────────────────────

    /// Publier une consigne (SAN-200) : soignant du cercle, catalogue fermé, audiences permises, dates ; manuelle avec
    /// motif codé et 3 mois au plus (S-184, CS-34) ; PAI : le PAI actif de l'élève. Une seule consigne en vigueur par
    /// code et par élève.
    pub async fn sante_consigne_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: PublierConsigne,
    ) -> Result<ConsigneVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        self.s2c_eleve_existe(&mut tx, etab, p.eleve_id).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        regles::verifier_publication(&p, jour).map_err(|m| refus(RefusMetier::Invalide, m))?;
        let du = p.du.unwrap_or(jour);
        let mut au = p.au;
        if p.source == "pai" {
            // S3a (contre-revue, constat 3) : les consignes d'un PAI du registre v2 se publient par sa version signée,
            // jamais à la main (sinon une mesure non signée ou contestée passerait).
            let v2: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_san_pai WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(p.source_ref)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if v2 {
                return Err(refus(RefusMetier::Conflit,
                                 "Les consignes de ce PAI se publient par sa version signée : créez une nouvelle version."));
            }
            // Ancien PAI pas encore repris.
            let pai: Option<Option<NaiveDate>> = sqlx::query_scalar(
                "SELECT date_fin FROM ent_pai WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND actif",
            )
            .bind(etab)
            .bind(p.source_ref)
            .bind(p.eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let fin_pai = pai.ok_or(refus(
                RefusMetier::Invalide,
                "Aucun PAI actif de cet élève sous cette référence.",
            ))?;
            // Une consigne tirée d'un PAI ne lui survit pas.
            if let Some(f) = fin_pai {
                if au.is_none_or(|a| a > f) {
                    au = Some(f);
                }
                if f < du {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "Le PAI se termine avant le début de la consigne.",
                    ));
                }
            }
        }
        // Une consigne échue du même code ne bloque pas la nouvelle : elle est retirée à la date de la republication.
        sqlx::query(
            "UPDATE ent_san_consigne SET retire_le = now(), retire_par = $5
              WHERE etablissement_id = $1 AND eleve_id = $2 AND code = $3 AND retire_le IS NULL AND au < $4",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .bind(&p.code)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_san_consigne (id, etablissement_id, eleve_id, code, source, source_ref, motif_manuelle, du, au,
                                           publie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(p.eleve_id)
        .bind(&p.code)
        .bind(&p.source)
        .bind(p.source_ref)
        .bind(&p.motif_manuelle)
        .bind(du)
        .bind(au)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.is_unique_violation() {
                return Err(refus(RefusMetier::Conflit,
                                 "Cette consigne est déjà publiée pour l'élève : retirez-la avant d'en publier une autre."));
            }
        }
        r.map_err(db)?;
        let mut audiences: Vec<AudienceConsigne> = p.audiences.clone();
        audiences.sort();
        audiences.dedup();
        for a in &audiences {
            sqlx::query("INSERT INTO ent_san_consigne_audience (etablissement_id, consigne_id, audience) VALUES ($1, $2, $3)")
                .bind(etab)
                .bind(id)
                .bind(a.as_str())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        evenement(
            &mut tx,
            etab,
            types::CONSIGNE_PUBLIEE,
            id,
            Some(p.eleve_id),
            Some(acteur),
        )
        .await?;
        let v: ConsigneLigne = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSIGNE} FROM ent_san_consigne c WHERE c.etablissement_id = $1 AND c.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.vue(true))
    }

    /// Retirer une consigne (SAN-201) : retrait daté, une fois ; l'historique reste au cercle.
    pub async fn sante_consigne_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ConsigneVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        let ligne: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT eleve_id, retire_le FROM ent_san_consigne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve_id, retire) = ligne.ok_or_else(introuvable)?;
        if retire.is_some() {
            return Err(refus(RefusMetier::Conflit, "Consigne déjà retirée."));
        }
        sqlx::query("UPDATE ent_san_consigne SET retire_le = now(), retire_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::CONSIGNE_RETIREE,
            id,
            Some(eleve_id),
            Some(acteur),
        )
        .await?;
        let v: ConsigneLigne = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSIGNE} FROM ent_san_consigne c WHERE c.etablissement_id = $1 AND c.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.vue(true))
    }

    /// Consignes d'un élève (SAN-202, 217) : le cercle voit l'historique et les sources ; l'AESH de l'élève voit toutes
    /// les consignes en vigueur ; les autres adultes, celles de leur audience, sans source. Lecture tracée.
    pub async fn sante_consignes_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<ConsignesEleve, EntDbError> {
        let jour = self.s2c_n1(etab).await?;
        let l = self
            .s2c_lecteur(etab, acteur, role, Some(eleve_id), jour)
            .await?;
        if !l.lit_quelque_chose() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2c_eleve_existe(&mut tx, etab, eleve_id).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve_id)
            .await?;
        let tout = l.cercle || l.aesh;
        let dossiers = dossiers_de(&mut tx, etab, eleve_id).await?;
        let audiences: Vec<&str> = l.audiences.iter().map(|a| a.as_str()).collect();
        let lignes: Vec<ConsigneLigne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSIGNE} FROM ent_san_consigne c
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY ($7)
                AND ($3 OR ({}))
                AND ($4 OR EXISTS (SELECT 1 FROM ent_san_consigne_audience a
                                    WHERE a.etablissement_id = c.etablissement_id AND a.consigne_id = c.id
                                      AND a.audience = ANY ($6)))
              ORDER BY c.retire_le IS NOT NULL, c.du DESC, c.code",
            en_vigueur("$5")
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(l.cercle)
        .bind(tout)
        .bind(jour)
        .bind(&audiences)
        .bind(&dossiers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let trousses = trousses_eleves(&mut tx, etab, &dossiers, l.cercle).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "consignes")
            .await?;
        Ok(ConsignesEleve {
            eleve_id,
            cercle: l.cercle,
            consignes: lignes.into_iter().map(|c| c.vue(l.cercle)).collect(),
            trousses,
        })
    }

    /// Liste du jour d'une audience (SAN-203 ; restauration, internat, sorties, professeurs pour leurs élèves ; `aesh`
    /// pour les élèves accompagnés ce jour). Le cercle lit toute audience. Lecture tracée.
    pub async fn sante_consignes_du_jour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        audience: &str,
    ) -> Result<ListeDuJour, EntDbError> {
        let jour = self.s2c_n1(etab).await?;
        let l = self.s2c_lecteur(etab, acteur, role, None, jour).await?;
        let (filtre, limite): (Option<AudienceConsigne>, Option<HashSet<Uuid>>) =
            if audience == "aesh" {
                if !l.aesh {
                    return Err(EntDbError::Forbidden);
                }
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let e = eleves_aesh(&mut tx, etab, acteur, jour).await?;
                tx.commit().await.map_err(db)?;
                (None, Some(e.into_iter().collect()))
            } else {
                let a = AudienceConsigne::parse(audience)
                    .ok_or(refus(RefusMetier::Invalide, "Audience inconnue."))?;
                if !l.cercle && !l.audiences.contains(&a) {
                    return Err(EntDbError::Forbidden);
                }
                let limite = if a == AudienceConsigne::Professeurs && !l.cercle {
                    self.eleves_autorises(etab, acteur, role, Action::ContraintesLire)
                        .await?
                } else {
                    None
                };
                (Some(a), limite)
            };
        let (eleves, masques) = self
            .s2c_liste(etab, acteur, role, jour, filtre, limite.as_ref(), l.cercle)
            .await?;
        self.tracer_acces_sante(etab, acteur, role, None, "consignes")
            .await?;
        Ok(ListeDuJour {
            audience: audience.to_string(),
            jour,
            eleves,
            masques,
        })
    }

    /// Liste nominative d'une audience ; les élèves à fiche protégée que l'acteur ne doit pas voir (E6) en sont
    /// retirés et seulement comptés (contre-revue S2c, constat 2).
    #[allow(clippy::too_many_arguments)]
    async fn s2c_liste(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        filtre: Option<AudienceConsigne>,
        limite: Option<&HashSet<Uuid>>,
        cercle: bool,
    ) -> Result<(Vec<LigneDuJour>, usize), EntDbError> {
        #[derive(sqlx::FromRow)]
        struct L {
            #[sqlx(flatten)]
            c: ConsigneLigne,
            nom: String,
            prenom: String,
            classe: Option<String>,
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let limite_v: Option<Vec<Uuid>> = limite.map(|s| s.iter().copied().collect());
        let lignes: Vec<L> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSIGNE}, e.nom, e.prenom, e.classe
               FROM ent_san_consigne c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND {}
                AND (e.date_sortie IS NULL OR e.date_sortie > $2)
                AND ($3::text IS NULL OR EXISTS (SELECT 1 FROM ent_san_consigne_audience a
                                                  WHERE a.etablissement_id = c.etablissement_id
                                                    AND a.consigne_id = c.id AND a.audience = $3))
                AND ($4::uuid[] IS NULL OR c.eleve_id = ANY ($4))
              ORDER BY e.nom, e.prenom, e.id, c.code",
            en_vigueur("$2")
        ))
        .bind(etab)
        .bind(jour)
        .bind(filtre.map(AudienceConsigne::as_str))
        .bind(&limite_v)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let tous: Vec<Uuid> = lignes
            .iter()
            .map(|x| x.c.eleve_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let profil = self.profil_champs_conn(&mut tx, etab, acteur, role).await?;
        let caches = self
            .proteges_caches_conn(&mut tx, etab, role, &profil, &tous)
            .await?;
        let lignes: Vec<L> = lignes
            .into_iter()
            .filter(|x| !caches.contains(&x.c.eleve_id))
            .collect();
        let ids: Vec<Uuid> = tous.into_iter().filter(|e| !caches.contains(e)).collect();
        let trousses = trousses_eleves(&mut tx, etab, &ids, cercle).await?;
        tx.commit().await.map_err(db)?;
        let mut par: BTreeMap<(String, String, Uuid), LigneDuJour> = BTreeMap::new();
        for x in lignes {
            let e = x.c.eleve_id;
            par.entry((x.nom.clone(), x.prenom.clone(), e))
                .or_insert_with(|| LigneDuJour {
                    eleve_id: e,
                    nom: x.nom,
                    prenom: x.prenom,
                    classe: x.classe,
                    consignes: Vec::new(),
                    trousses: trousses
                        .iter()
                        .filter(|t| t.eleve_id == Some(e))
                        .cloned()
                        .collect(),
                })
                .consignes
                .push(x.c.vue(cercle));
        }
        Ok((par.into_values().collect(), caches.len()))
    }

    /// Export de la liste « restauration » pour le prestataire (SAN-205, CS-56) : nom, classe, consignes, lieu de la
    /// trousse ; **sans source** ; validité du jour imprimée ; tracé et publié (`sante.consignes_exportees`).
    pub async fn sante_consignes_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ExportConsignes, EntDbError> {
        let jour = self.s2c_n1(etab).await?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !self
                .a_action_etablissement(etab, acteur, role, Action::RepasGerer)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let (eleves, masques) = self
            .s2c_liste(
                etab,
                acteur,
                role,
                jour,
                Some(AudienceConsigne::Restauration),
                None,
                false,
            )
            .await?;
        let c = crate::sante_s2::regles::champ_csv;
        let mut out = format!(
            "{}\r\nNom;Prénom;Classe;Consignes;Trousse\r\n",
            c(&format!("Liste restauration du {} : valable ce jour seulement. Document confidentiel, à détruire après usage.",
                       jour.format("%d/%m/%Y")))
        );
        for e in &eleves {
            let consignes = e
                .consignes
                .iter()
                .map(|x| x.libelle)
                .collect::<Vec<_>>()
                .join(" / ");
            let trousse = e
                .trousses
                .iter()
                .map(|t| t.lieu.as_str())
                .collect::<Vec<_>>()
                .join(" / ");
            out.push_str(&format!(
                "{};{};{};{};{}\r\n",
                c(&e.nom),
                c(&e.prenom),
                c(e.classe.as_deref().unwrap_or("")),
                c(&consignes),
                c(&trousse)
            ));
        }
        if masques > 0 {
            out.push_str(&format!("{}\r\n", c(&format!(
                "{masques} autre(s) élève(s) à fiche protégée : consignes à demander directement à l'infirmerie."))));
        }
        let empreinte: String = Sha256::digest(out.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.tracer_acces_sante(etab, acteur, role, None, "consignes_export")
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::CONSIGNES_EXPORTEES,
            Uuid::new_v4(),
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportConsignes {
            nom_fichier: format!("restauration-{}.csv", jour.format("%Y-%m-%d")),
            contenu: out,
            empreinte_sha256: empreinte,
            lignes: eleves.len(),
        })
    }

    /// Port pour la discipline (R-S51, CS-67) et les autres socles : la consigne `code` est-elle en vigueur pour
    /// l'élève ce jour ? Aucune autre donnée. N-1 inactif : faux.
    pub async fn sante_consigne_active(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        code: &str,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // N-1 inactif : aucune consigne ; toute autre erreur remonte (jamais « pas de consigne » sur une panne).
        match exiger_n1(&mut tx, etab).await {
            Ok(()) => {}
            Err(EntDbError::Refus(..)) => return Ok(false),
            Err(e) => return Err(e),
        }
        let v: bool = sqlx::query_scalar(
            &format!("SELECT EXISTS (SELECT 1 FROM ent_san_consigne c
                                      WHERE c.etablissement_id = $1 AND c.code = $3 AND {}
                                        AND c.eleve_id IN (WITH RECURSIVE d(id) AS (
                                              SELECT $2::uuid UNION SELECT x.id FROM ent_eleve x JOIN d
                                                ON x.fusionne_dans = d.id WHERE x.etablissement_id = $1)
                                            SELECT id FROM d))",
                     en_vigueur("ent_aujourdhui_etab($1)")),
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Alerte de l'infirmerie : fiches fusionnées dans une autre qui portent encore des consignes en vigueur ou des
    /// trousses. Elles restent lues depuis la fiche conservée ; l'infirmière les republie (ou les retire) sur la fiche
    /// conservée, puis retire l'ancienne. Cercle seulement ; lecture tracée.
    pub async fn sante_fusions_a_reprendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FusionAReprendre>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        let l: Vec<FusionAReprendre> = sqlx::query_as(&format!(
            "SELECT a.id AS ancien_eleve_id, k.id AS conserve_id, k.nom, k.prenom, k.classe,
                    (SELECT count(*) FROM ent_san_consigne c
                      WHERE c.etablissement_id = a.etablissement_id AND c.eleve_id = a.id
                        AND {}) AS consignes,
                    (SELECT count(*) FROM ent_san_trousse t
                      WHERE t.etablissement_id = a.etablissement_id AND t.eleve_id = a.id AND t.etat <> 'retiree') AS trousses
               FROM ent_eleve a
               JOIN ent_eleve k ON k.etablissement_id = a.etablissement_id AND k.id = a.fusionne_dans
              WHERE a.etablissement_id = $1 AND a.fusionne_dans IS NOT NULL
              ORDER BY k.nom, k.prenom, k.id",
            en_vigueur("ent_aujourdhui_etab($1)")
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let l: Vec<FusionAReprendre> = l
            .into_iter()
            .filter(|f| f.consignes + f.trousses > 0)
            .collect();
        self.tracer_acces_sante(etab, acteur, role, None, "consignes")
            .await?;
        Ok(l)
    }

    // ── Fiche d'urgence v2 ─────────────────────────────────────────────────────────────────────────────────

    /// Fiche d'urgence v2 (SAN-207) : cercle, AESH de l'élève, ou personnel ayant `sante.urgence_lire` sur l'élève.
    /// Joignables autorisés seulement ; consignes de l'audience du contexte ; trousses ; numéros ; filigrane. Tracée.
    pub async fn sante_fiche_urgence_v2_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        contexte: &str,
    ) -> Result<FicheUrgenceV2, EntDbError> {
        self.fiche_urgence_v2(etab, acteur, role, eleve_id, contexte, false)
            .await
    }

    /// Fiche d'urgence minimale d'un participant de sortie pour son encadrant (S7-min) : l'appelant a déjà prouvé que
    /// l'acteur encadre la sortie et que l'élève y participe ; le lecteur est limité à l'audience « sorties ».
    pub(crate) async fn sante_fiche_urgence_sortie(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<FicheUrgenceV2, EntDbError> {
        self.fiche_urgence_v2(etab, acteur, role, eleve_id, "sortie", true)
            .await
    }

    async fn fiche_urgence_v2(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        contexte: &str,
        encadrant_de_sortie: bool,
    ) -> Result<FicheUrgenceV2, EntDbError> {
        let jour = self.s2c_n1(etab).await?;
        let audience_ctx = regles::audience_du_contexte(contexte).ok_or(refus(
            RefusMetier::Invalide,
            "Contexte inconnu : classe, sortie, nuit ou accompagnement.",
        ))?;
        let l = if encadrant_de_sortie {
            Lecteur {
                cercle: false,
                aesh: false,
                audiences: vec![AudienceConsigne::Sorties],
            }
        } else {
            self.s2c_lecteur(etab, acteur, role, Some(eleve_id), jour)
                .await?
        };
        let encadrant = !encadrant_de_sortie
            && !l.cercle
            && !l.aesh
            && self
                .staff_eleve(etab, acteur, role, Action::SanteUrgenceLire, eleve_id)
                .await?;
        if !(l.cercle || l.aesh || encadrant || encadrant_de_sortie) {
            return Err(EntDbError::Forbidden);
        }
        // Le cercle et l'AESH de l'élève lisent toutes ses consignes ; les autres, l'audience du contexte seulement
        // (« accompagnement » ne leur ouvre rien de plus).
        // Contre-revue S2c (constat 1) : hors cercle et AESH, le contexte n'ouvre que l'audience **du lecteur** ; le
        // paramètre ne donne jamais une audience qu'il n'a pas.
        let filtre: Option<AudienceConsigne> = if l.cercle || l.aesh {
            None
        } else {
            let a = audience_ctx.ok_or(refus(
                RefusMetier::Invalide,
                "Contexte réservé à l'accompagnant de l'élève.",
            ))?;
            if !l.audiences.contains(&a) {
                return Err(EntDbError::Forbidden);
            }
            Some(a)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2c_eleve_existe(&mut tx, etab, eleve_id).await?;
        if !encadrant_de_sortie {
            self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?;
        }
        let (nom, prenom, classe, naissance): (String, String, Option<String>, Option<NaiveDate>) = sqlx::query_as(
            "SELECT nom, prenom, classe, date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let dossiers = dossiers_de(&mut tx, etab, eleve_id).await?;
        let consignes: Vec<ConsigneLigne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONSIGNE} FROM ent_san_consigne c
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY ($5) AND {}
                AND ($4::text IS NULL OR EXISTS (SELECT 1 FROM ent_san_consigne_audience a
                                                  WHERE a.etablissement_id = c.etablissement_id
                                                    AND a.consigne_id = c.id AND a.audience = $4))
              ORDER BY c.code",
            en_vigueur("$3")
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(jour)
        .bind(filtre.map(AudienceConsigne::as_str))
        .bind(&dossiers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let trousses = trousses_eleves(&mut tx, etab, &dossiers, l.cercle).await?;
        let soins_suspendus =
            crate::sante_s3::soins_suspendus_de(&mut tx, etab, &dossiers, jour).await?;
        let adultes_formes =
            crate::sante_s3::adultes_formes_de(&mut tx, etab, &dossiers, jour).await?;
        let (interdites, sans_cible) =
            crate::sante_s2b::interdictions(&mut tx, etab, eleve_id, jour).await?;
        let filigrane: String = sqlx::query_scalar(&format!(
            "SELECT 'Fiche confidentielle, ' || COALESCE((SELECT u.display_name FROM ent_user u WHERE u.id = $2), 'lecteur')
                    || ', ' || to_char(now() AT TIME ZONE {FUSEAU}, 'DD/MM/YYYY HH24:MI')"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let joignables = self
            .s2b_joignables(etab, eleve_id, jour, &interdites)
            .await?;
        let trousse_code = consignes.iter().any(|c| {
            matches!(
                c.code.as_str(),
                "trousse_urgence" | "sortie_avec_trousse" | "nuitee_avec_trousse"
            )
        });
        let conduite = (trousse_code || !trousses.is_empty()).then_some(CONDUITE_DANS_LA_TROUSSE);
        // Fail-closed : la trace précède la réponse.
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "fiche_urgence")
            .await?;
        Ok(FicheUrgenceV2 {
            eleve_id,
            nom,
            prenom,
            classe,
            date_naissance: naissance,
            contexte: contexte.to_string(),
            niveau: if l.cercle { "cercle" } else { "minimale" },
            joignables,
            consignes: consignes.into_iter().map(|c| c.vue(l.cercle)).collect(),
            trousses,
            conduite_a_tenir: conduite,
            consigne_direction: sans_cible.then_some(CONSIGNE_SANS_CIBLE),
            adultes_formes,
            soins_suspendus: soins_suspendus.then_some(if l.cercle {
                crate::sante_s3::SOINS_SUSPENDUS
            } else {
                crate::sante_s3::APPELER_LE_15
            }),
            numeros: &NUMEROS_URGENCE,
            consigne_generale: CONSIGNE_GENERALE,
            filigrane,
        })
    }

    // ── Trousses ───────────────────────────────────────────────────────────────────────────────────────────

    async fn s2c_infirmerie(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(conn, etab, acteur, &INFIRMERIE).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await
    }

    /// Enregistrer une trousse (SAN-214) : élève, collective ou PPMS ; lieu sans mot médical ; contenu jamais saisi.
    pub async fn sante_trousse_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        t: EnregistrerTrousse,
    ) -> Result<TrousseVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2c_infirmerie(&mut tx, etab, acteur, role).await?;
        if !NATURES_TROUSSE.contains(&t.nature.as_str())
            || (t.nature == "eleve") != t.eleve_id.is_some()
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature de trousse : élève (avec l'élève), collective ou PPMS.",
            ));
        }
        if t.portee_par_eleve && t.nature != "eleve" {
            return Err(refus(
                RefusMetier::Invalide,
                "Seule une trousse d'élève peut être portée par l'élève.",
            ));
        }
        let conservation = t.conservation.unwrap_or_else(|| "ambiante".into());
        if !CONSERVATIONS.contains(&conservation.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Conservation : ambiante ou froid.",
            ));
        }
        let lieu = lieu_valide(&t.lieu)?;
        let jour = jour_etab(&mut tx, etab).await?;
        if t.peremption.is_some_and(|p| p < jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "Trousse déjà périmée : à renouveler avant de l'enregistrer.",
            ));
        }
        if let Some(e) = t.eleve_id {
            self.s2c_eleve_existe(&mut tx, etab, e).await?;
        }
        // Double envoi : une même trousse (nature, élève, lieu) n'est enregistrée qu'une fois.
        let doublon: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_trousse
                             WHERE etablissement_id = $1 AND nature = $2 AND eleve_id IS NOT DISTINCT FROM $3
                               AND etat <> 'retiree' AND lower(btrim(lieu)) = lower($4))",
        )
        .bind(etab)
        .bind(&t.nature)
        .bind(t.eleve_id)
        .bind(&lieu)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if doublon {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette trousse est déjà enregistrée à ce lieu.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_trousse (id, etablissement_id, nature, eleve_id, lieu, portee_par_eleve, conservation,
                                          peremption, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(&t.nature)
        .bind(t.eleve_id)
        .bind(&lieu)
        .bind(t.portee_par_eleve)
        .bind(&conservation)
        .bind(t.peremption)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        trousse_journal(
            &mut tx,
            etab,
            id,
            "enregistree",
            Some("presente"),
            Some(&lieu),
            t.peremption,
            acteur,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::TROUSSE_ENREGISTREE,
            id,
            t.eleve_id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s2c_trousse(etab, id).await
    }

    /// Modifier une trousse (lieu, péremption renouvelée, état) : chaque changement est journalisé ; « retirée » est
    /// définitif.
    pub async fn sante_trousse_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: ModifierTrousse,
    ) -> Result<TrousseVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2c_infirmerie(&mut tx, etab, acteur, role).await?;
        let avant: Option<(String, String, Option<NaiveDate>, Option<Uuid>)> = sqlx::query_as(
            "SELECT etat, lieu, peremption, eleve_id FROM ent_san_trousse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, lieu, peremption, eleve_id) = avant.ok_or_else(introuvable)?;
        if etat == "retiree" {
            return Err(refus(
                RefusMetier::Conflit,
                "Trousse retirée : enregistrez-en une nouvelle.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let mut change = false;
        if let Some(l) = m.lieu.as_deref() {
            let l = lieu_valide(l)?;
            if l != lieu {
                sqlx::query("UPDATE ent_san_trousse SET lieu = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(&l)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                trousse_journal(&mut tx, etab, id, "lieu", None, Some(&l), None, acteur).await?;
                change = true;
            }
        }
        if let Some(p) = m.peremption {
            if p < jour {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une nouvelle date de péremption est dans le futur.",
                ));
            }
            if Some(p) != peremption {
                sqlx::query("UPDATE ent_san_trousse SET peremption = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(p)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                trousse_journal(&mut tx, etab, id, "peremption", None, None, Some(p), acteur)
                    .await?;
                change = true;
            }
        }
        if let Some(e) = m.etat.as_deref() {
            if !ETATS_TROUSSE.contains(&e) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "État : présente, sortie, manquante ou retirée.",
                ));
            }
            if e != etat {
                sqlx::query("UPDATE ent_san_trousse SET etat = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(e)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                trousse_journal(&mut tx, etab, id, "etat", Some(e), None, None, acteur).await?;
                change = true;
            }
        }
        if change {
            evenement(
                &mut tx,
                etab,
                types::TROUSSE_MODIFIEE,
                id,
                eleve_id,
                Some(acteur),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.s2c_trousse(etab, id).await
    }

    /// Inventaire d'une trousse collective ou PPMS (SAN-216) : éléments manquants codés ; conforme si rien ne manque.
    pub async fn sante_trousse_inventaire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        inv: Inventaire,
    ) -> Result<TrousseVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2c_infirmerie(&mut tx, etab, acteur, role).await?;
        let t: Option<(String, String)> = sqlx::query_as(
            "SELECT nature, etat FROM ent_san_trousse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, etat) = t.ok_or_else(introuvable)?;
        if nature == "eleve" {
            return Err(refus(
                RefusMetier::Invalide,
                "L'inventaire concerne la trousse collective ou PPMS.",
            ));
        }
        if etat == "retiree" {
            return Err(refus(RefusMetier::Conflit, "Trousse retirée."));
        }
        let mut manquants = inv.manquants.clone();
        manquants.sort();
        manquants.dedup();
        if manquants
            .iter()
            .any(|m| !ELEMENTS_TROUSSE.contains(&m.as_str()))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Élément hors liste de la trousse de premiers secours.",
            ));
        }
        let inv_id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_san_trousse_inventaire (id, etablissement_id, trousse_id, conforme, par)
                     VALUES ($1, $2, $3, $4, $5)")
            .bind(inv_id)
            .bind(etab)
            .bind(id)
            .bind(manquants.is_empty())
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for m in &manquants {
            sqlx::query("INSERT INTO ent_san_trousse_manque (etablissement_id, inventaire_id, element) VALUES ($1, $2, $3)")
                .bind(etab)
                .bind(inv_id)
                .bind(m)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        trousse_journal(&mut tx, etab, id, "inventaire", None, None, None, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.s2c_trousse(etab, id).await
    }

    /// Trousses de l'établissement pour l'infirmerie (échéances, dernier inventaire). `a_renouveler` : seulement les
    /// périmées et celles à J-30. Lecture tracée.
    pub async fn sante_trousses_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a_renouveler: bool,
    ) -> Result<Vec<TrousseVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2c_infirmerie(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l = trousses_lignes(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "trousses")
            .await?;
        Ok(l.into_iter()
            .filter(|t| t.etat != "retiree")
            .map(|t| trousse_vue(t, jour))
            .filter(|t| !a_renouveler || matches!(t.echeance, "perimee" | "a_renouveler"))
            .collect())
    }

    async fn s2c_trousse(&self, etab: Uuid, id: Uuid) -> Result<TrousseVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l = trousses_lignes(&mut tx, etab, Some(id)).await?;
        tx.commit().await.map_err(db)?;
        l.into_iter()
            .next()
            .map(|t| trousse_vue(t, jour))
            .ok_or_else(introuvable)
    }

    /// Passage quotidien (SAN-215) : avis U0 à la famille d'une trousse d'élève périmée ou à J-30, une fois par date
    /// de péremption (clé d'idempotence). N-1 inactif : rien. Rend le nombre d'avis nouveaux.
    pub async fn sante_trousses_peremptions_au(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match exiger_n1(&mut tx, etab).await {
            Ok(()) => {}
            Err(EntDbError::Refus(..)) => return Ok(0),
            Err(e) => return Err(e),
        }
        let echues: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, eleve_id, peremption FROM ent_san_trousse
              WHERE etablissement_id = $1 AND nature = 'eleve' AND etat <> 'retiree' AND peremption IS NOT NULL
                AND peremption <= $2
              ORDER BY peremption, id",
        )
        .bind(etab)
        .bind(jour + Duration::days(ALERTE_PEREMPTION_JOURS))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let maintenant: DateTime<Utc> = crate::sante_s2::maintenant(&mut tx).await?;
        let mut nouveaux = 0;
        for (id, eleve_id, peremption) in echues {
            let r = aviser(
                &mut tx,
                DemandeAvis {
                    etablissement_id: etab,
                    nature: &TROUSSE_A_RENOUVELER,
                    eleve_id: Some(eleve_id),
                    cle: format!("san:trousse:{id}:{peremption}"),
                    parametres: vec![("jour", ValeurParam::Jour(peremption))],
                    emetteur_brique: Some("sante"),
                    source_type: "sante_trousse".into(),
                    source_id: Some(id),
                    cause_event_id: None,
                    effet_le: maintenant,
                    urgence_plus: None,
                    delai_min: None,
                },
            )
            .await;
            match r {
                Ok(a) if a.cree => nouveaux += 1,
                Ok(_) => {}
                // Élève décédé, nature désactivée par l'établissement… : pas d'avis, rien à rattraper.
                Err(RefusAvis::Base(e)) => return Err(db(e)),
                Err(e) => tracing::debug!(%etab, %id, "trousse à renouveler : avis non émis ({e})"),
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(nouveaux)
    }

    // ── Protocoles ─────────────────────────────────────────────────────────────────────────────────────────

    /// Écrire un protocole générique ou une nouvelle version (SAN-211) : soignant du cercle ; aucun nom d'élève ;
    /// version figée avec empreinte ; elle attend la validation du médecin.
    pub async fn sante_protocole_ecrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: EcrireProtocole,
    ) -> Result<ProtocoleVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        let n = p.contenu.trim().chars().count();
        if !(10..=8000).contains(&n) {
            return Err(refus(
                RefusMetier::Invalide,
                "Contenu : 10 à 8 000 caractères.",
            ));
        }
        let (protocole_id, titre, version) = match p.protocole_id {
            Some(pid) => {
                let r: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
                    "SELECT titre, archive_le FROM ent_san_protocole WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(etab)
                .bind(pid)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (titre, archive) = r.ok_or_else(introuvable)?;
                if archive.is_some() {
                    return Err(refus(RefusMetier::Conflit, "Protocole archivé."));
                }
                let v: i32 = sqlx::query_scalar(
                    "SELECT COALESCE(max(version), 0) + 1 FROM ent_san_protocole_version
                      WHERE etablissement_id = $1 AND protocole_id = $2",
                )
                .bind(etab)
                .bind(pid)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                (pid, titre, v)
            }
            None => {
                let theme = p.theme.as_deref().unwrap_or("");
                if !THEMES_PROTOCOLE.contains(&theme) {
                    return Err(refus(RefusMetier::Invalide, "Thème hors liste."));
                }
                let titre = p.titre.as_deref().unwrap_or("");
                if !texte_ligne(titre, 3, 120) {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "Titre : une ligne, 3 à 120 caractères.",
                    ));
                }
                let titre = titre.trim().to_string();
                let pid = Uuid::new_v4();
                let r = sqlx::query(
                    "INSERT INTO ent_san_protocole (id, etablissement_id, theme, titre, cree_par)
                                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(pid)
                .bind(etab)
                .bind(theme)
                .bind(&titre)
                .bind(acteur)
                .execute(&mut *tx)
                .await;
                if let Err(sqlx::Error::Database(d)) = &r {
                    if d.is_unique_violation() {
                        return Err(refus(
                            RefusMetier::Conflit,
                            "Un protocole porte déjà ce titre.",
                        ));
                    }
                }
                r.map_err(db)?;
                (pid, titre, 1)
            }
        };
        if cite_un_eleve(&mut tx, etab, &format!("{titre}\n{}", p.contenu)).await? {
            return Err(refus(
                RefusMetier::Invalide,
                "Un protocole est générique : aucun nom d'élève.",
            ));
        }
        let empreinte = regles::empreinte_protocole(&titre, &p.contenu);
        let identique: bool = sqlx::query_scalar(
            "SELECT COALESCE((SELECT empreinte = $3 FROM ent_san_protocole_version
                               WHERE etablissement_id = $1 AND protocole_id = $2 ORDER BY version DESC LIMIT 1), false)",
        )
        .bind(etab)
        .bind(protocole_id)
        .bind(&empreinte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if identique {
            return Err(refus(
                RefusMetier::Conflit,
                "Version identique à la dernière : rien à enregistrer.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_san_protocole_version (id, etablissement_id, protocole_id, version, contenu, empreinte, ecrit_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(protocole_id)
        .bind(version)
        .bind(p.contenu.trim())
        .bind(&empreinte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::PROTOCOLE_MODIFIE,
            protocole_id,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s2c_protocole(etab, protocole_id, true).await
    }

    /// Valider la dernière version d'un protocole (SAN-212) : médecin du cercle (R4311-7) ; une fois.
    pub async fn sante_protocole_valider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        protocole_id: Uuid,
        version: i32,
    ) -> Result<ProtocoleVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(&mut tx, etab, acteur, &["medecin"]).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        // Contre-revue S2c (constat 8) : le protocole est verrouillé d'abord (l'écriture d'une version le verrouille
        // aussi) ; la version et le maximum sont relus **après** le verrou, chacun dans sa requête.
        let archive: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT archive_le FROM ent_san_protocole WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(protocole_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let archive = archive.ok_or_else(introuvable)?;
        let derniere: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(version), 0) FROM ent_san_protocole_version WHERE etablissement_id = $1 AND protocole_id = $2",
        )
        .bind(etab)
        .bind(protocole_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let valide: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT valide_le FROM ent_san_protocole_version
              WHERE etablissement_id = $1 AND protocole_id = $2 AND version = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(protocole_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let valide = valide.ok_or_else(introuvable)?;
        if archive.is_some() {
            return Err(refus(RefusMetier::Conflit, "Protocole archivé."));
        }
        if valide.is_some() {
            return Err(refus(RefusMetier::Conflit, "Version déjà validée."));
        }
        if version != derniere {
            return Err(refus(
                RefusMetier::Conflit,
                "Une version plus récente existe : validez la dernière.",
            ));
        }
        sqlx::query(
            "UPDATE ent_san_protocole_version SET valide_par = $4, valide_le = now()
              WHERE etablissement_id = $1 AND protocole_id = $2 AND version = $3",
        )
        .bind(etab)
        .bind(protocole_id)
        .bind(version)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::PROTOCOLE_VALIDE,
            protocole_id,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s2c_protocole(etab, protocole_id, true).await
    }

    /// Archiver un protocole (il n'est plus affiché ; ses versions restent).
    pub async fn sante_protocole_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        protocole_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?
        {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_san_protocole SET archive_le = now(), archive_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL",
        )
        .bind(etab)
        .bind(protocole_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        evenement(
            &mut tx,
            etab,
            types::PROTOCOLE_MODIFIE,
            protocole_id,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Protocoles affichables (SAN-213) : tout personnel lit la version **validée** ; le cercle voit aussi la version
    /// en attente de validation. Aucune donnée personnelle : pas de trace d'accès.
    pub async fn sante_protocoles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ProtocoleVue>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        let cercle = soignant_du_cercle(&mut tx, etab, acteur, &SOIGNANTS).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_san_protocole WHERE etablissement_id = $1 AND archive_le IS NULL ORDER BY theme, titre",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            let p = self.s2c_protocole(etab, id, cercle).await?;
            if cercle || p.en_vigueur.is_some() {
                out.push(p);
            }
        }
        Ok(out)
    }

    async fn s2c_protocole(
        &self,
        etab: Uuid,
        id: Uuid,
        cercle: bool,
    ) -> Result<ProtocoleVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (theme, titre): (String, String) = sqlx::query_as(
            "SELECT theme, titre FROM ent_san_protocole WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let versions: Vec<VersionProtocole> = sqlx::query_as(
            "SELECT id, version, contenu, empreinte, ecrit_le, valide_le FROM ent_san_protocole_version
              WHERE etablissement_id = $1 AND protocole_id = $2 ORDER BY version DESC",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let en_vigueur = versions.iter().find(|v| v.valide_le.is_some()).cloned();
        let a_valider = if cercle {
            versions.first().filter(|v| v.valide_le.is_none()).cloned()
        } else {
            None
        };
        Ok(ProtocoleVue {
            id,
            theme,
            titre,
            en_vigueur,
            a_valider,
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn trousse_journal(
    conn: &mut PgConnection,
    etab: Uuid,
    trousse_id: Uuid,
    nature: &str,
    etat: Option<&str>,
    lieu: Option<&str>,
    peremption: Option<NaiveDate>,
    par: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_san_trousse_evenement (id, etablissement_id, trousse_id, nature, etat, lieu, peremption, par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(trousse_id)
    .bind(nature)
    .bind(etat)
    .bind(lieu)
    .bind(peremption)
    .bind(par)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn trousses_lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<TrousseLigne>, EntDbError> {
    sqlx::query_as(
        "SELECT t.id, t.nature, t.eleve_id, e.prenom, e.nom, e.classe, t.lieu, t.portee_par_eleve, t.conservation,
                t.peremption, t.etat, i.fait_le AS inv_le, i.conforme AS inv_conforme,
                CASE WHEN i.id IS NULL THEN NULL ELSE
                     ARRAY(SELECT m.element FROM ent_san_trousse_manque m
                            WHERE m.etablissement_id = i.etablissement_id AND m.inventaire_id = i.id ORDER BY m.element)
                END AS inv_manquants
           FROM ent_san_trousse t
           LEFT JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id
           LEFT JOIN LATERAL (SELECT x.* FROM ent_san_trousse_inventaire x
                               WHERE x.etablissement_id = t.etablissement_id AND x.trousse_id = t.id
                               ORDER BY x.fait_le DESC, x.id DESC LIMIT 1) i ON true
          WHERE t.etablissement_id = $1 AND ($2::uuid IS NULL OR t.id = $2)
          ORDER BY t.peremption NULLS LAST, e.nom, e.prenom, t.id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn trousse_vue(t: TrousseLigne, jour: NaiveDate) -> TrousseVue {
    let libelle = match t.nature.as_str() {
        "eleve" => {
            let initiale = t
                .nom
                .as_deref()
                .and_then(|n| n.trim().chars().next())
                .map(|c| format!(" {c}."))
                .unwrap_or_default();
            format!(
                "Trousse, {}{}",
                t.prenom.as_deref().unwrap_or("élève").trim(),
                initiale
            )
        }
        "ppms" => "Trousse PPMS".to_string(),
        _ => "Trousse collective de premiers secours".to_string(),
    };
    TrousseVue {
        id: t.id,
        echeance: regles::echeance(t.peremption, jour),
        nature: t.nature,
        eleve_id: t.eleve_id,
        libelle,
        classe: t.classe,
        lieu: t.lieu,
        portee_par_eleve: t.portee_par_eleve,
        conservation: t.conservation,
        peremption: t.peremption,
        etat: t.etat,
        dernier_inventaire: t.inv_le.map(|le| InventaireVue {
            fait_le: le,
            conforme: t.inv_conforme.unwrap_or(false),
            manquants: t.inv_manquants.unwrap_or_default(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn manuelle(
        code: &str,
        aud: Vec<AudienceConsigne>,
        du: &str,
        au: Option<&str>,
    ) -> PublierConsigne {
        PublierConsigne {
            eleve_id: Uuid::nil(),
            code: code.into(),
            audiences: aud,
            source: "manuelle".into(),
            source_ref: None,
            motif_manuelle: Some("arrivee_recente".into()),
            du: Some(d(du)),
            au: au.map(d),
        }
    }

    /// R-S4 : aucun code ni libellé du catalogue ne nomme une maladie, un médicament ou un organe.
    #[test]
    fn catalogue_sans_maladie() {
        for e in CATALOGUE {
            assert!(
                lint::mot_medical(e.code).is_none(),
                "code médical : {}",
                e.code
            );
            assert!(
                lint::mot_medical(e.libelle).is_none(),
                "libellé médical : {}",
                e.libelle
            );
            assert!(!e.audiences.is_empty(), "{} sans audience", e.code);
        }
        for t in THEMES_PROTOCOLE.iter().chain(ELEMENTS_TROUSSE.iter()) {
            assert!(lint::mot_medical(t).is_none(), "{t}");
        }
        assert_eq!(
            lint::mot_medical("Frigo : insuline de Léa").as_deref(),
            Some("insuline")
        );
        assert_eq!(
            lint::mot_medical("Sac rouge, Épipen dans la poche").as_deref(),
            Some("epipen")
        );
        assert_eq!(lint::mot_medical("Cœur de la salle"), Some("coeur".into()));
        // Contre-revue (constat 4) : forme décomposée (NFD) et racine au milieu du mot.
        assert!(lint::mot_medical("Sac du diabe\u{301}te").is_some());
        assert!(lint::mot_medical("Kit hypoglycémie").is_some());
        assert!(lint::mot_medical("Armoire antiallergique").is_some());
        assert!(lint::mot_medical("Seringue au frigo").is_some());
        assert!(lint::mot_medical("Bureau du chef de cuisine").is_none());
        assert!(lint::mot_medical("Salle des professeurs, armoire 2").is_none());
    }

    /// Le catalogue Rust et la contrainte de la base (6412) disent la même chose.
    #[test]
    fn catalogue_concorde_avec_la_base() {
        let sql = include_str!("../../../migrations/6412_sante_s2c_consignes_trousses.sql");
        let mut codes = HashSet::new();
        for e in CATALOGUE {
            assert!(codes.insert(e.code), "code en double : {}", e.code);
            assert!(
                sql.contains(&format!("'{}'", e.code)),
                "code absent de 6412 : {}",
                e.code
            );
        }
        for x in MOTIFS_MANUELLE
            .iter()
            .chain(ELEMENTS_TROUSSE.iter())
            .chain(THEMES_PROTOCOLE.iter())
        {
            assert!(sql.contains(&format!("'{x}'")), "{x} absent de 6412");
        }
        for a in AudienceConsigne::TOUTES {
            assert!(sql.contains(&format!("'{}'", a.as_str())));
            assert_eq!(AudienceConsigne::parse(a.as_str()), Some(a));
        }
        let n = sql
            .split("code IN (")
            .nth(1)
            .unwrap()
            .split("))")
            .next()
            .unwrap()
            .matches('\'')
            .count()
            / 2;
        assert_eq!(
            n,
            CATALOGUE.len(),
            "la contrainte de la base a des codes hors catalogue"
        );
    }

    #[test]
    fn publication_manuelle_trois_mois() {
        let j = d("2026-11-30");
        assert!(regles::verifier_publication(
            &manuelle(
                "repas_sans_arachide",
                vec![RST],
                "2026-11-30",
                Some("2027-02-28")
            ),
            j
        )
        .is_ok());
        assert!(regles::verifier_publication(
            &manuelle(
                "repas_sans_arachide",
                vec![RST],
                "2026-11-30",
                Some("2027-03-01")
            ),
            j
        )
        .is_err());
        assert!(regles::verifier_publication(
            &manuelle("repas_sans_arachide", vec![RST], "2026-11-30", None),
            j
        )
        .is_err());
        let mut sans_motif = manuelle(
            "repas_sans_arachide",
            vec![RST],
            "2026-11-30",
            Some("2026-12-30"),
        );
        sans_motif.motif_manuelle = None;
        assert!(regles::verifier_publication(&sans_motif, j).is_err());
        let mut motif_libre = sans_motif.clone();
        motif_libre.motif_manuelle = Some("il est allergique".into());
        assert!(regles::verifier_publication(&motif_libre, j).is_err());
        // Passé, audience non prévue, hors catalogue, aucune audience.
        assert!(regles::verifier_publication(
            &manuelle(
                "repas_sans_arachide",
                vec![RST],
                "2026-11-29",
                Some("2026-12-30")
            ),
            j
        )
        .is_err());
        assert!(regles::verifier_publication(
            &manuelle(
                "place_proche_sortie",
                vec![RST],
                "2026-11-30",
                Some("2026-12-30")
            ),
            j
        )
        .is_err());
        assert!(regles::verifier_publication(
            &manuelle(
                "allergie_arachide",
                vec![RST],
                "2026-11-30",
                Some("2026-12-30")
            ),
            j
        )
        .is_err());
        assert!(regles::verifier_publication(
            &manuelle("ne_pas_courir", vec![], "2026-11-30", Some("2026-12-30")),
            j
        )
        .is_err());
        // PAI : référence obligatoire, pas de motif ; certificat : lot S4.
        let mut pai = manuelle("trousse_urgence", vec![PRO, SOR], "2026-11-30", None);
        pai.source = "pai".into();
        pai.motif_manuelle = None;
        assert!(regles::verifier_publication(&pai, j).is_err());
        pai.source_ref = Some(Uuid::new_v4());
        assert!(regles::verifier_publication(&pai, j).is_ok());
        pai.source = "certificat".into();
        assert!(regles::verifier_publication(&pai, j).is_err());
    }

    #[test]
    fn echeances_et_contextes() {
        let j = d("2026-11-30");
        assert_eq!(regles::echeance(None, j), "sans_date");
        assert_eq!(regles::echeance(Some(d("2026-11-29")), j), "perimee");
        assert_eq!(regles::echeance(Some(d("2026-11-30")), j), "a_renouveler");
        assert_eq!(regles::echeance(Some(d("2026-12-30")), j), "a_renouveler");
        assert_eq!(regles::echeance(Some(d("2026-12-31")), j), "ok");
        assert_eq!(regles::audience_du_contexte("sortie"), Some(Some(SOR)));
        assert_eq!(regles::audience_du_contexte("accompagnement"), Some(None));
        assert_eq!(regles::audience_du_contexte("tout"), None);
        assert_eq!(regles::fin_manuelle_max(d("2026-11-30")), d("2027-02-28"));
        let e1 = regles::empreinte_protocole("Malaise", "Allonger l'élève.\r\nAppeler.");
        assert_eq!(
            e1,
            regles::empreinte_protocole(" Malaise ", "Allonger l'élève.\nAppeler.\n")
        );
        assert_eq!(e1.len(), 64);
        assert_ne!(
            e1,
            regles::empreinte_protocole("Malaise", "Allonger l'élève.")
        );
    }
}
