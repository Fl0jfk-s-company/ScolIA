//! Socle 39 (stages), lot ST6 : **allocation de PFMP en mode suivi** (`39_STAGES.md` §15.1, STG-108, STG-290 à
//! STG-294, STG-299, STG-341, STG-358).
//!
//! * ScolIA calcule, justifie et prépare. Il ne paie pas et **ne transmet rien** à ApLyPro ni à l'ASP (R-SG25).
//! * Les jours viennent de l'**attestation signée**, seule pièce qui fait foi ; une absence n'est jamais payée.
//! * La **décision d'attribution annuelle** fige le tarif et le plafond du barème ; un rattrapage se rattache à la
//!   décision de l'année d'origine.
//! * Le **bénéficiaire** est recalculé à la date de l'état liquidatif, puis figé au contrôle.
//! * **Aucune coordonnée bancaire** n'est lue ni enregistrée : le RIB est saisi directement dans ApLyPro.
//! * Droits : `stages.allocation.gerer` (gestionnaire), `stages.allocation.valider` (chef d'établissement) ; le
//!   responsable des périodes voit les échéances et les attestations manquantes, sans montant ni bénéficiaire.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use domain_eleve::stage_allocation::*;
use ent_auth::Action;
use ent_types::stages_allocation::*;
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_natures::{titulaires_destinataires, VUE_FAMILLE};
use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::charger;
use crate::stages_suivi::ETATS_SUIVI;

type R<T> = Result<T, EntDbError>;

const EV_CALCULEE: &str = "stages.allocation_calculee";
const EV_CONTROLEE: &str = "stages.allocation_controlee";
const EV_EXPORTEE: &str = "stages.allocation_exportee";
const EV_REPORTEE: &str = "stages.allocation_reportee";
const EV_VERSEE: &str = "stages.allocation_versee";
const EV_ATTRIBUTION: &str = "stages.allocation_attribution";

const TYPES_PIECE: [&str; 8] = [
    "identite",
    "filiation",
    "rib",
    "autorisation",
    "convention",
    "avenant",
    "attestation",
    "autre",
];

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn u(n: i32) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

fn i(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn annee16(a: i32) -> R<i16> {
    i16::try_from(a)
        .ok()
        .filter(|a| (2020..=2200).contains(a))
        .ok_or_else(|| refus(RefusMetier::Invalide, "année scolaire hors limites"))
}

/// Ce que l'acteur peut faire sur l'allocation.
#[derive(Clone, Copy)]
struct DroitsAllocation {
    gerer: bool,
    valider: bool,
    /// Responsable des stages : échéances et attestations seulement.
    echeances: bool,
}

impl DroitsAllocation {
    fn montants(self) -> bool {
        self.gerer || self.valider
    }
}

struct Attribution {
    id: Uuid,
    eleve_id: Uuid,
    annee_debut: i32,
    niveau: String,
    forfait: u32,
    plafond: Option<u32>,
    cas_particulier: Option<String>,
    autorisation_le: Option<NaiveDate>,
    /// L'autorisation a été signée sur papier : la pièce est à joindre au dossier.
    autorisation_papier: bool,
    titulaire: Option<Uuid>,
    etat: String,
}

fn lire_attribution(r: &PgRow) -> Attribution {
    let plafond: Option<i32> = r.get("plafond_centimes");
    Attribution {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        annee_debut: i32::from(r.get::<i16, _>("annee_debut")),
        niveau: r.get("niveau"),
        forfait: u(r.get("forfait_centimes")),
        plafond: plafond.map(u),
        cas_particulier: r.get("cas_particulier"),
        autorisation_le: r.get("autorisation_le"),
        autorisation_papier: r.get::<Option<String>, _>("autorisation_canal").as_deref()
            == Some("papier"),
        titulaire: r.get("titulaire_personne_id"),
        etat: r.get("etat"),
    }
}

async fn attribution_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> R<Attribution> {
    let sql = format!(
        "SELECT id, eleve_id, annee_debut, niveau, annee_entree, forfait_centimes, plafond_centimes, cas_particulier,
                autorisation_le, autorisation_canal, titulaire_personne_id, etat
           FROM ent_stage_allocation_attribution WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    let r = sqlx::query(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(ecriture)?;
    r.map(|r| lire_attribution(&r)).ok_or_else(introuvable)
}

async fn fait(
    conn: &mut PgConnection,
    etab: Uuid,
    attribution: Uuid,
    stage: Option<Uuid>,
    nature: &str,
    detail: Option<&str>,
    user: Uuid,
) -> R<()> {
    sqlx::query(
        "INSERT INTO ent_stage_allocation_fait (id, etablissement_id, attribution_id, stage_id, nature, detail, acteur_user_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(attribution)
    .bind(stage)
    .bind(nature)
    .bind(detail)
    .bind(user)
    .execute(conn)
    .await
    .map_err(ecriture)?;
    Ok(())
}

async fn baremes_tx(conn: &mut PgConnection, etab: Uuid) -> R<Vec<LigneBareme>> {
    let l = sqlx::query(
        "SELECT niveau, annee_entree, 0 AS version, forfait_centimes, plafond_centimes, texte_source FROM ref_stage_bareme
         UNION ALL
         SELECT niveau, annee_entree, version, forfait_centimes, plafond_centimes, texte_source FROM ent_stage_bareme
          WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.iter()
        .map(|r| {
            let plafond: Option<i32> = r.get("plafond_centimes");
            LigneBareme {
                niveau: r.get("niveau"),
                annee_entree: i32::from(r.get::<i16, _>("annee_entree")),
                version: u(r.get("version")),
                forfait_centimes: u(r.get("forfait_centimes")),
                plafond_centimes: plafond.map(u),
                source: r.get("texte_source"),
            }
        })
        .collect())
}

/// Les titulaires de l'autorité parentale à ce jour : (personne, nom).
async fn titulaires(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> R<Vec<(Uuid, String)>> {
    let t = titulaires_destinataires(conn, etab, eleve, jour, VUE_FAMILLE).await?;
    Ok(t.into_iter()
        .filter_map(|x| x.personne_id.map(|p| (p, x.nom.unwrap_or_default())))
        .collect())
}

/// `None` : date de naissance inconnue ou incertaine.
async fn majeur(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> R<Option<bool>> {
    let (incertaine, majeur): (bool, bool) = sqlx::query_as(
        "SELECT e.date_naissance IS NULL OR COALESCE(e.date_naissance_precision, 'jour') <> 'jour'
                    OR COALESCE(e.date_naissance_statut, 'declaree') = 'contestee',
                COALESCE(ent_internat_eleve_majeur($1, $2, $3), false)
           FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(ecriture)?;
    Ok(if majeur {
        Some(true)
    } else if incertaine {
        None
    } else {
        Some(false)
    })
}

/// Mesure de protection, ou pour un mineur un lien qui désigne un tiers gardien.
async fn situation_particuliere(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
    mineur: bool,
) -> R<bool> {
    let (oui,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_capacite k
                         WHERE k.etablissement_id = $1 AND k.eleve_id = $2 AND k.levee_le IS NULL AND k.du <= $3
                           AND (k.au IS NULL OR k.au >= $3)
                           AND k.nature IN ('tutelle', 'curatelle', 'sauvegarde_justice', 'habilitation_familiale'))
             OR ($4 AND EXISTS (SELECT 1 FROM ent_eleve_lien l
                                 WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.suspendu_le IS NULL
                                   AND (l.date_debut IS NULL OR l.date_debut <= $3)
                                   AND (l.date_fin IS NULL OR l.date_fin >= $3)
                                   AND l.qualite IN ('tuteur', 'delegataire', 'service_gardien', 'tiers_digne_confiance')))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .bind(mineur)
    .fetch_one(conn)
    .await
    .map_err(ecriture)?;
    Ok(oui)
}

/// Une PFMP ouvrant droit à l'allocation.
struct Periode {
    eleve_id: Uuid,
    etat: String,
    au: NaiveDate,
}

async fn periode(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<Periode> {
    let l: Option<(Uuid, String, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT s.eleve_id, s.etat, s.au FROM ent_stage s
           JOIN ref_stage_dispositif r ON r.code = s.dispositif_code AND r.allocation
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    let (eleve_id, etat, au) = l.ok_or_else(introuvable)?;
    let au = au.ok_or_else(|| refus(RefusMetier::Conflit, "le stage n'a pas de date de fin"))?;
    Ok(Periode { eleve_id, etat, au })
}

struct Evaluation {
    attestation_id: Uuid,
    jours_attestes: u32,
    calcul: CalculAllocation,
    beneficiaire_type: &'static str,
    beneficiaire: Option<Uuid>,
    mineur_autorise: bool,
    rattrapage: bool,
    signaux: Vec<&'static str>,
}

async fn evaluer(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    p: &Periode,
    attr: &Attribution,
    jours_non_ouvrant: u32,
    jour: NaiveDate,
) -> R<Evaluation> {
    let att: Option<(Uuid, i32, Vec<NaiveDate>)> = sqlx::query_as(
        "SELECT id, jours_effectifs, jours_absents FROM ent_stage_attestation
          WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'signee'",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let (attestation_id, effectifs, absents) = att.ok_or_else(|| {
        refus(
            RefusMetier::Conflit,
            "le calcul attend l'attestation signée par l'organisme",
        )
    })?;
    let jours_attestes = u(effectifs);
    if jours_non_ouvrant > jours_attestes {
        return Err(refus(
            RefusMetier::Invalide,
            "plus de jours sans droit que de jours attestés",
        ));
    }
    let annee_stage = annee_scolaire_de(p.au);
    if annee_stage < attr.annee_debut {
        return Err(refus(
            RefusMetier::Conflit,
            "cette période précède l'année de la décision d'attribution",
        ));
    }
    let (deja,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(al.montant_centimes), 0)::bigint FROM ent_stage_allocation al
           JOIN ent_stage s ON s.etablissement_id = al.etablissement_id AND s.id = al.stage_id
           JOIN ent_stage_allocation_attribution at
             ON at.etablissement_id = al.etablissement_id AND at.id = al.attribution_id
          WHERE al.etablissement_id = $1 AND al.stage_id <> $3
            AND (at.id = $2
                 OR (at.eleve_id = $5 AND at.niveau = $6 AND at.etat <> 'retiree' AND abs(at.annee_debut - $7) = 1))
            AND (al.etat <> 'calculee' OR s.au < $4 OR (s.au = $4 AND s.id < $3))",
    )
    .bind(etab)
    .bind(attr.id)
    .bind(stage)
    .bind(p.au)
    .bind(attr.eleve_id)
    .bind(niveau_au_plafond_commun(&attr.niveau))
    .bind(attr.annee_debut)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;
    let calcul = calculer_allocation(EntreeAllocation {
        jours_attestes,
        jours_non_ouvrant,
        forfait_centimes: attr.forfait,
        plafond_centimes: attr.plafond,
        deja_retenu_centimes: u32::try_from(deja).unwrap_or(u32::MAX),
    });
    let (absence_hors, contestee): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_stage_signalement
                         WHERE etablissement_id = $1 AND stage_id = $2 AND type = 'absence' AND NOT (jour = ANY($3))),
                EXISTS (SELECT 1 FROM ent_stage_contestation
                         WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'ouverte')",
    )
    .bind(etab)
    .bind(stage)
    .bind(&absents)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;
    let majeur = majeur(conn, etab, attr.eleve_id, jour).await?;
    let mineur = majeur != Some(true);
    let particulier = attr.cas_particulier.is_some()
        || situation_particuliere(conn, etab, attr.eleve_id, jour, mineur).await?;
    let t = titulaires(conn, etab, attr.eleve_id, jour).await?;
    let choix = beneficiaire(&SituationBeneficiaire {
        majeur,
        autorisation: attr.autorisation_le.is_some(),
        titulaires: t.iter().map(|x| x.0).collect(),
        titulaire_choisi: attr.titulaire,
        cas_particulier: particulier,
    });
    let mut signaux: Vec<&'static str> = Vec::new();
    let (beneficiaire_type, personne) = match choix {
        Beneficiaire::Eleve => ("eleve", None),
        Beneficiaire::Titulaire(x) => ("titulaire", Some(x)),
        Beneficiaire::TitulaireAChoisir => {
            signaux.push("titulaire_a_choisir");
            ("a_traiter", None)
        }
        Beneficiaire::ATraiter => {
            signaux.push("beneficiaire_a_traiter");
            ("a_traiter", None)
        }
    };
    if majeur == Some(false) && attr.autorisation_le.is_none() {
        signaux.push("autorisation_absente");
    }
    if attr.plafond.is_none() {
        signaux.push("plafond_non_renseigne");
    }
    if calcul.ecrete {
        signaux.push("plafond_atteint");
    }
    if calcul.montant_centimes == 0 {
        signaux.push("aucun_montant");
    }
    if absence_hors {
        signaux.push("absence_hors_attestation");
    }
    if contestee {
        signaux.push("contestation_ouverte");
    }
    if prescrite(p.au, jour) {
        signaux.push("prescription");
    }
    Ok(Evaluation {
        attestation_id,
        jours_attestes,
        calcul,
        beneficiaire_type,
        beneficiaire: personne,
        mineur_autorise: majeur == Some(false) && beneficiaire_type == "eleve",
        rattrapage: annee_stage > attr.annee_debut,
        signaux,
    })
}

async fn pieces_de(
    conn: &mut PgConnection,
    etab: Uuid,
    attribution: Uuid,
) -> R<Vec<PieceAllocationDto>> {
    let l = sqlx::query(
        "SELECT id, type_piece, recue_le, reference FROM ent_stage_allocation_piece
          WHERE etablissement_id = $1 AND attribution_id = $2 AND retiree_le IS NULL ORDER BY cree_le",
    )
    .bind(etab)
    .bind(attribution)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.iter()
        .map(|r| PieceAllocationDto {
            id: r.get("id"),
            type_piece: r.get("type_piece"),
            recue_le: r.get("recue_le"),
            reference: r.get("reference"),
        })
        .collect())
}

/// Les pièces à réunir en plus de la convention et de l'attestation, que ScolIA détient déjà.
fn pieces_manquantes(
    pieces: &[PieceAllocationDto],
    titulaire: bool,
    autorisation_papier: bool,
) -> Vec<&'static str> {
    let mut attendues = vec!["identite", "rib"];
    if titulaire {
        attendues.push("filiation");
    }
    if autorisation_papier {
        attendues.push("autorisation");
    }
    attendues
        .into_iter()
        .filter(|t| !pieces.iter().any(|p| p.type_piece == *t))
        .collect()
}

/// Lignes du tableau : les PFMP terminées dont la fin tombe dans l'année (ou rattachées à une décision de l'année),
/// ou bien les périodes d'une seule décision.
async fn lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: i16,
    seule: Option<Uuid>,
    jour: NaiveDate,
    montants: bool,
) -> R<Vec<LigneAllocationDto>> {
    let a = i32::from(annee);
    let debut = NaiveDate::from_ymd_opt(a, 9, 1).ok_or_else(introuvable)?;
    let fin_annee = NaiveDate::from_ymd_opt(a + 1, 8, 31).ok_or_else(introuvable)?;
    let l = sqlx::query(
        "SELECT s.id AS stage_id, s.eleve_id, trim(concat_ws(' ', e.prenom, e.nom)) AS eleve, e.classe, s.du, s.au,
                t.etat AS att_etat, t.id AS att_id, al.attribution_id, al.attestation_id, al.jours_payes,
                al.montant_centimes, al.rattrapage, al.beneficiaire_type, al.signaux, al.etat AS al_etat,
                al.montant_aplypro_centimes, al.verse_le, trim(concat_ws(' ', p.prenom, p.nom)) AS titulaire,
                EXISTS (SELECT 1 FROM ent_stage_contestation c
                         WHERE c.etablissement_id = s.etablissement_id AND c.stage_id = s.id AND c.etat = 'ouverte') AS contestee
           FROM ent_stage s
           JOIN ref_stage_dispositif r ON r.code = s.dispositif_code AND r.allocation
           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
           LEFT JOIN ent_stage_attestation t ON t.etablissement_id = s.etablissement_id AND t.stage_id = s.id AND t.etat <> 'remplacee'
           LEFT JOIN ent_stage_allocation al ON al.etablissement_id = s.etablissement_id AND al.stage_id = s.id
           LEFT JOIN ent_personne p ON p.etablissement_id = al.etablissement_id AND p.id = al.beneficiaire_personne_id
          WHERE s.etablissement_id = $1 AND s.etat = ANY($2) AND s.au IS NOT NULL
            AND (s.etat IN ('termine', 'evalue', 'clos', 'interrompu') OR s.au <= $3)
            AND (($6::uuid IS NULL AND (s.au BETWEEN $4 AND $5
                    OR al.attribution_id IN (SELECT id FROM ent_stage_allocation_attribution
                                              WHERE etablissement_id = $1 AND annee_debut = $7)))
                 OR al.attribution_id = $6)
          ORDER BY s.au, eleve LIMIT 2000",
    )
    .bind(etab)
    .bind(ETATS_SUIVI.to_vec())
    .bind(jour)
    .bind(debut)
    .bind(fin_annee)
    .bind(seule)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.iter()
        .map(|r| {
            let au: Option<NaiveDate> = r.get("au");
            let etat: Option<String> = r.get("al_etat");
            let etat = etat.unwrap_or_else(|| "a_calculer".into());
            let att: Option<String> = r.get("att_etat");
            let echeance = au.map(echeance_allocation);
            let en_retard = echeance.is_some_and(|e| e < jour)
                && !matches!(etat.as_str(), "reportee_aplypro" | "versement_constate");
            let montant: Option<i32> = r.get("montant_centimes");
            let aplypro: Option<i32> = r.get("montant_aplypro_centimes");
            let jours: Option<i32> = r.get("jours_payes");
            let type_benef: Option<String> = r.get("beneficiaire_type");
            let nom: Option<String> = r.get("titulaire");
            let beneficiaire = match type_benef.as_deref() {
                Some("eleve") => Some(r.get::<String, _>("eleve")),
                Some("titulaire") => nom.filter(|n| !n.is_empty()),
                _ => None,
            };
            let mut signaux: Vec<String> = r
                .get::<Option<String>, _>("signaux")
                .unwrap_or_default()
                .split(',')
                .filter(|s| !s.is_empty() && *s != "contestation_ouverte")
                .map(str::to_string)
                .collect();
            let att_id: Option<Uuid> = r.get("att_id");
            let att_calculee: Option<Uuid> = r.get("attestation_id");
            if att_calculee.is_some() && att_calculee != att_id {
                signaux.push("attestation_modifiee".into());
            }
            if r.get::<bool, _>("contestee") {
                signaux.push("contestation_ouverte".into());
            }
            if aplypro.is_some() && aplypro != montant {
                signaux.push("ecart_aplypro".into());
            }
            LigneAllocationDto {
                stage_id: r.get("stage_id"),
                eleve_id: r.get("eleve_id"),
                eleve: r.get("eleve"),
                classe: r.get("classe"),
                du: r.get("du"),
                au,
                attestation: att.unwrap_or_else(|| "manquante".into()),
                echeance,
                en_retard,
                etat,
                attribution_id: r
                    .get::<Option<Uuid>, _>("attribution_id")
                    .filter(|_| montants),
                jours_payes: jours.map(u).filter(|_| montants),
                montant_centimes: montant.map(u).filter(|_| montants),
                rattrapage: r.get::<Option<bool>, _>("rattrapage").unwrap_or(false),
                beneficiaire_type: type_benef.filter(|_| montants),
                beneficiaire: beneficiaire.filter(|_| montants),
                signaux: if montants { signaux } else { Vec::new() },
                montant_aplypro_centimes: aplypro.map(u).filter(|_| montants),
                verse_le: r
                    .get::<Option<NaiveDate>, _>("verse_le")
                    .filter(|_| montants),
            }
        })
        .collect())
}

async fn attributions(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<i16>,
    seule: Option<Uuid>,
) -> R<Vec<AttributionDto>> {
    let l = sqlx::query(
        "SELECT a.id, a.eleve_id, trim(concat_ws(' ', e.prenom, e.nom)) AS eleve, a.annee_debut, a.niveau, a.annee_entree,
                a.forfait_centimes, a.plafond_centimes, a.cas_particulier, a.autorisation_le, a.etat,
                (SELECT COALESCE(SUM(al.montant_centimes), 0)::bigint FROM ent_stage_allocation al
                  WHERE al.etablissement_id = a.etablissement_id AND al.attribution_id = a.id) AS retenu
           FROM ent_stage_allocation_attribution a
           JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
          WHERE a.etablissement_id = $1
            AND (($3::uuid IS NULL AND a.etat <> 'retiree' AND a.annee_debut = $2) OR a.id = $3)
          ORDER BY eleve, a.id LIMIT 2000",
    )
    .bind(etab)
    .bind(annee)
    .bind(seule)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.iter()
        .map(|r| {
            let niveau: String = r.get("niveau");
            let plafond: Option<i32> = r.get("plafond_centimes");
            AttributionDto {
                id: r.get("id"),
                eleve_id: r.get("eleve_id"),
                eleve: r.get("eleve"),
                annee_debut: i32::from(r.get::<i16, _>("annee_debut")),
                niveau_libelle: libelle_niveau(&niveau)
                    .unwrap_or("Niveau inconnu")
                    .to_string(),
                niveau,
                annee_entree: i32::from(r.get::<i16, _>("annee_entree")),
                forfait_centimes: u(r.get("forfait_centimes")),
                plafond_centimes: plafond.map(u),
                cas_particulier: r.get("cas_particulier"),
                autorisation_le: r.get("autorisation_le"),
                etat: r.get("etat"),
                retenu_centimes: u32::try_from(r.get::<i64, _>("retenu")).unwrap_or(0),
            }
        })
        .collect())
}

fn euros(c: u32) -> String {
    format!("{},{:02}", c / 100, c % 100)
}

/// Un champ de tableur : jamais interprété comme une formule, guillemets doublés.
fn csv(v: &str) -> String {
    let neutre = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", neutre.replace('"', "\"\""))
}

impl PgEnt {
    async fn droits_allocation(&self, a: &Acteur<'_>) -> R<DroitsAllocation> {
        let etab = a.etablissement_id;
        Ok(DroitsAllocation {
            gerer: self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesAllocationGerer)
                .await?,
            valider: self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesAllocationValider)
                .await?,
            echeances: self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPeriodesGerer)
                .await?,
        })
    }

    async fn exiger_gestion_allocation(&self, a: &Acteur<'_>) -> R<()> {
        if self.droits_allocation(a).await?.gerer {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ───────────────────────── Barème (STG-108) ─────────────────────────

    pub async fn baremes_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> R<Vec<BaremeAllocationDto>> {
        let d = self.droits_allocation(a).await?;
        if !d.montants() && !d.echeances {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        let mut l = baremes_tx(&mut tx, a.etablissement_id).await?;
        fin(tx).await?;
        l.sort_by(|x, y| {
            (&x.niveau, x.annee_entree, x.version).cmp(&(&y.niveau, y.annee_entree, y.version))
        });
        Ok(l.into_iter()
            .map(|x| BaremeAllocationDto {
                libelle: libelle_niveau(&x.niveau)
                    .unwrap_or("Niveau inconnu")
                    .to_string(),
                niveau: x.niveau,
                annee_entree: x.annee_entree,
                version: x.version,
                forfait_centimes: x.forfait_centimes,
                plafond_centimes: x.plafond_centimes,
                source: x.source,
            })
            .collect())
    }

    /// Une nouvelle version du barème de l'établissement : les précédentes restent, les décisions déjà prises ne
    /// changent pas.
    pub async fn ajouter_bareme_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        b: NouveauBaremeBody,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        if libelle_niveau(&b.niveau).is_none() {
            return Err(refus(RefusMetier::Invalide, "niveau inconnu"));
        }
        let annee = annee16(b.annee_entree)?;
        if b.forfait_centimes > 100_000 || b.plafond_centimes.is_some_and(|p| p > 10_000_000) {
            return Err(refus(RefusMetier::Invalide, "montant hors limites"));
        }
        let source = b.source.trim();
        if source.is_empty() || source.chars().count() > 300 {
            return Err(refus(
                RefusMetier::Invalide,
                "citez le texte qui fixe ce montant (300 caractères au plus)",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_bareme
                (id, etablissement_id, niveau, annee_entree, version, forfait_centimes, plafond_centimes, texte_source, saisi_par)
             SELECT $1, $2, $3, $4, COALESCE(MAX(version), 0) + 1, $5, $6, $7, $8 FROM ent_stage_bareme
              WHERE etablissement_id = $2 AND niveau = $3 AND annee_entree = $4",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&b.niveau)
        .bind(annee)
        .bind(i(b.forfait_centimes))
        .bind(b.plafond_centimes.map(i))
        .bind(source)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await
    }

    // ───────────────────────── Tableau et dossier de preuve (STG-341, STG-358) ─────────────────────────

    pub async fn tableau_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        annee: Option<i32>,
    ) -> R<TableauAllocationDto> {
        let d = self.droits_allocation(a).await?;
        if !d.montants() && !d.echeances {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let annee = annee16(annee.unwrap_or_else(|| annee_scolaire_de(jour)))?;
        let mut l = lignes(&mut tx, etab, annee, None, jour, d.montants()).await?;
        if !d.montants() {
            // Suivi des échéances sans rôle de paiement : un élève protégé n'y figure pas.
            let ids: Vec<Uuid> = l.iter().map(|x| x.eleve_id).collect();
            let caches = self
                .eleves_caches_au_tiers_conn(&mut tx, etab, a.user_id, a.role, &ids)
                .await?;
            l.retain(|x| !caches.contains(&x.eleve_id));
        }
        let att = if d.montants() {
            attributions(&mut tx, etab, Some(annee), None).await?
        } else {
            Vec::new()
        };
        fin(tx).await?;
        Ok(TableauAllocationDto {
            annee_debut: i32::from(annee),
            lignes: l,
            attributions: att,
            peut_gerer: d.gerer,
            peut_valider: d.valider,
        })
    }

    pub async fn dossier_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
    ) -> R<DossierAllocationDto> {
        let d = self.droits_allocation(a).await?;
        if !d.montants() {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let attr = attribution_de(&mut tx, etab, attribution, false).await?;
        let dto = attributions(&mut tx, etab, None, Some(attribution))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let t = titulaires(&mut tx, etab, attr.eleve_id, jour).await?;
        let pieces = pieces_de(&mut tx, etab, attribution).await?;
        let periodes = lignes(
            &mut tx,
            etab,
            annee16(attr.annee_debut)?,
            Some(attribution),
            jour,
            true,
        )
        .await?;
        let vers_titulaire = periodes
            .iter()
            .any(|p| p.beneficiaire_type.as_deref() == Some("titulaire"));
        let manquantes = pieces_manquantes(&pieces, vers_titulaire, attr.autorisation_papier);
        let faits = sqlx::query(
            "SELECT nature, detail, (cree_le AT TIME ZONE 'Europe/Paris')::date AS le FROM ent_stage_allocation_fait
              WHERE etablissement_id = $1 AND attribution_id = $2 ORDER BY cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(attribution)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(DossierAllocationDto {
            attribution: dto,
            titulaires: t
                .into_iter()
                .map(|(personne_id, nom)| PersonneAllocationDto { personne_id, nom })
                .collect(),
            titulaire_choisi: attr.titulaire,
            pieces,
            pieces_manquantes: manquantes.into_iter().map(str::to_string).collect(),
            periodes,
            faits: faits
                .iter()
                .map(|r| FaitAllocationDto {
                    nature: r.get("nature"),
                    detail: r.get("detail"),
                    le: r.get("le"),
                })
                .collect(),
        })
    }

    // ───────────────────────── Décision d'attribution annuelle ─────────────────────────

    /// Prépare (ou corrige tant qu'elle n'est pas validée) la décision d'un élève pour une année.
    pub async fn preparer_attribution_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        b: AttributionBody,
    ) -> R<Uuid> {
        self.exiger_gestion_allocation(a).await?;
        let annee = annee16(b.annee_debut)?;
        let entree = annee16(b.annee_entree)?;
        if b.annee_entree > b.annee_debut {
            return Err(refus(
                RefusMetier::Invalide,
                "l'entrée dans le niveau ne peut pas suivre l'année de la décision",
            ));
        }
        if libelle_niveau(&b.niveau).is_none() {
            return Err(refus(RefusMetier::Invalide, "niveau inconnu"));
        }
        let cas = b.cas_particulier.as_deref().filter(|c| !c.is_empty());
        if cas.is_some_and(|c| !CAS_PARTICULIERS.iter().any(|x| x.0 == c)) {
            return Err(refus(
                RefusMetier::Invalide,
                "situation particulière inconnue",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let lignes_bareme = baremes_tx(&mut tx, etab).await?;
        let bareme =
            choisir_bareme(&lignes_bareme, &b.niveau, b.annee_entree).ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "aucun barème pour ce niveau et cette année d'entrée : saisissez-le d'abord",
                )
            })?;
        let active: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_stage_allocation_attribution
              WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_debut = $3 AND etat <> 'retiree'",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let id = match active {
            Some((_, etat)) if etat != "proposee" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "la décision de cette année est validée : retirez-la pour la refaire",
                ))
            }
            Some((id, _)) => {
                sqlx::query(
                    "UPDATE ent_stage_allocation_attribution
                        SET niveau = $3, annee_entree = $4, forfait_centimes = $5, plafond_centimes = $6,
                            bareme_source = $7, cas_particulier = $8, prepare_par = $9, version = version + 1
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&b.niveau)
                .bind(entree)
                .bind(i(bareme.forfait_centimes))
                .bind(bareme.plafond_centimes.map(i))
                .bind(&bareme.source)
                .bind(cas)
                .bind(a.user_id)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_stage_allocation_attribution
                        (id, etablissement_id, eleve_id, annee_debut, niveau, annee_entree, forfait_centimes,
                         plafond_centimes, bareme_source, cas_particulier, prepare_par)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
                )
                .bind(id)
                .bind(etab)
                .bind(b.eleve_id)
                .bind(annee)
                .bind(&b.niveau)
                .bind(entree)
                .bind(i(bareme.forfait_centimes))
                .bind(bareme.plafond_centimes.map(i))
                .bind(&bareme.source)
                .bind(cas)
                .bind(a.user_id)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
                id
            }
        };
        fait(
            &mut tx,
            etab,
            id,
            None,
            "decision_preparee",
            None,
            a.user_id,
        )
        .await?;
        fin(tx).await?;
        Ok(id)
    }

    /// Le chef d'établissement valide la décision.
    pub async fn valider_attribution_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
    ) -> R<()> {
        if !self.droits_allocation(a).await?.valider {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let attr = attribution_de(&mut tx, etab, attribution, true).await?;
        if attr.etat != "proposee" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette décision n'attend pas de validation",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_allocation_attribution
                SET etat = 'validee', valide_par = $3, valide_le = now(), version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(attribution)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "decision_validee",
            None,
            a.user_id,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_ATTRIBUTION,
            attribution,
            a.user_id,
            json!({ "attribution_id": attribution }),
        )
        .await?;
        fin(tx).await
    }

    /// Retire une décision (erreur, départ). Impossible après un report dans ApLyPro.
    pub async fn retirer_attribution_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        motif: &str,
    ) -> R<()> {
        let d = self.droits_allocation(a).await?;
        if !d.montants() {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif.trim();
        if motif.is_empty() || motif.chars().count() > 500 {
            return Err(refus(
                RefusMetier::Invalide,
                "dites pourquoi (500 caractères au plus)",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let attr = attribution_de(&mut tx, etab, attribution, true).await?;
        if attr.etat == "retiree" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette décision est déjà retirée",
            ));
        }
        if attr.etat == "validee" && !d.valider {
            return Err(EntDbError::Forbidden);
        }
        let (reportees,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_stage_allocation
              WHERE etablissement_id = $1 AND attribution_id = $2 AND etat IN ('reportee_aplypro', 'versement_constate')",
        )
        .bind(etab)
        .bind(attribution)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if reportees > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "des états sont déjà reportés dans ApLyPro : la décision ne se retire plus",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_allocation SET etat = 'calculee', controle_par = NULL, controle_le = NULL, version = version + 1
              WHERE etablissement_id = $1 AND attribution_id = $2 AND etat = 'controlee'",
        )
        .bind(etab)
        .bind(attribution)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query(
            "UPDATE ent_stage_allocation_attribution SET etat = 'retiree', motif_retrait = $3, version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(attribution)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "decision_retiree",
            Some(motif),
            a.user_id,
        )
        .await?;
        fin(tx).await
    }

    /// STG-291, sur papier : le gestionnaire constate l'autorisation signée d'un titulaire.
    pub async fn autorisation_papier_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        b: AutorisationAllocationBody,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let attr = attribution_de(&mut tx, etab, attribution, true).await?;
        if attr.etat == "retiree" {
            return Err(refus(RefusMetier::Conflit, "cette décision est retirée"));
        }
        if b.recue_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "la date de réception est à venir",
            ));
        }
        if !titulaires(&mut tx, etab, attr.eleve_id, jour)
            .await?
            .iter()
            .any(|t| t.0 == b.titulaire_personne_id)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "cette personne n'est pas titulaire de l'autorité parentale",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_allocation_attribution
                SET autorisation_le = $3, autorisation_par_personne_id = $4, autorisation_canal = 'papier', version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(attribution)
        .bind(b.recue_le)
        .bind(b.titulaire_personne_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "autorisation_papier",
            None,
            a.user_id,
        )
        .await?;
        fin(tx).await
    }

    /// Plusieurs titulaires : celui qui reçoit.
    pub async fn choisir_titulaire_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        personne: Uuid,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let attr = attribution_de(&mut tx, etab, attribution, true).await?;
        if !titulaires(&mut tx, etab, attr.eleve_id, jour)
            .await?
            .iter()
            .any(|t| t.0 == personne)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "cette personne n'est pas titulaire de l'autorité parentale",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_allocation_attribution SET titulaire_personne_id = $3, version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(attribution)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "titulaire_designe",
            None,
            a.user_id,
        )
        .await?;
        fin(tx).await
    }

    pub async fn ajouter_piece_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        b: PieceAllocationBody,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        if !TYPES_PIECE.contains(&b.type_piece.as_str()) {
            return Err(refus(RefusMetier::Invalide, "type de pièce inconnu"));
        }
        let reference = b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        if reference.is_some_and(|r| r.chars().count() > 200) {
            return Err(refus(
                RefusMetier::Invalide,
                "référence trop longue (200 caractères au plus)",
            ));
        }
        // Un numéro de compte n'a rien à faire ici : quinze chiffres ou plus sont refusés.
        if reference.is_some_and(|r| r.chars().filter(char::is_ascii_digit).count() >= 15) {
            return Err(refus(
                RefusMetier::Invalide,
                "n'écrivez aucun numéro de compte dans la référence",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if b.recue_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "la date de réception est à venir",
            ));
        }
        attribution_de(&mut tx, etab, attribution, true).await?;
        sqlx::query(
            "INSERT INTO ent_stage_allocation_piece
                (id, etablissement_id, attribution_id, type_piece, recue_le, reference, saisi_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(attribution)
        .bind(&b.type_piece)
        .bind(b.recue_le)
        .bind(reference)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "piece_recue",
            Some(&b.type_piece),
            a.user_id,
        )
        .await?;
        fin(tx).await
    }

    pub async fn retirer_piece_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
        piece: Uuid,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_allocation_piece SET retiree_le = now()
              WHERE etablissement_id = $1 AND attribution_id = $2 AND id = $3 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(attribution)
        .bind(piece)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "piece_retiree",
            None,
            a.user_id,
        )
        .await?;
        fin(tx).await
    }

    // ───────────────────────── État liquidatif (STG-290 à STG-294, STG-299) ─────────────────────────

    /// STG-290 : calcule (ou recalcule) l'état d'une PFMP sur une décision d'attribution.
    pub async fn calculer_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: CalculAllocationBody,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let p = periode(&mut tx, etab, stage).await?;
        let fini = matches!(
            p.etat.as_str(),
            "termine" | "evalue" | "clos" | "interrompu"
        ) || p.au <= jour;
        if !ETATS_SUIVI.contains(&p.etat.as_str()) || !fini {
            return Err(refus(RefusMetier::Conflit, "la période n'est pas terminée"));
        }
        let attr = attribution_de(&mut tx, etab, b.attribution_id, true).await?;
        if attr.eleve_id != p.eleve_id {
            return Err(refus(
                RefusMetier::Invalide,
                "la décision concerne un autre élève",
            ));
        }
        if attr.etat == "retiree" {
            return Err(refus(RefusMetier::Conflit, "cette décision est retirée"));
        }
        let ancien: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_stage_allocation WHERE etablissement_id = $1 AND stage_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        if ancien.is_some_and(|(e,)| e != "calculee" && e != "controlee") {
            return Err(refus(
                RefusMetier::Conflit,
                "cet état est déjà reporté dans ApLyPro",
            ));
        }
        let e = evaluer(&mut tx, etab, stage, &p, &attr, b.jours_non_ouvrant, jour).await?;
        sqlx::query(
            "INSERT INTO ent_stage_allocation
                (id, etablissement_id, stage_id, attribution_id, attestation_id, jours_attestes, jours_non_ouvrant,
                 jours_payes, forfait_centimes, montant_centimes, ecrete, rattrapage, beneficiaire_type,
                 beneficiaire_personne_id, signaux, echeance, calcule_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET
                 attribution_id = EXCLUDED.attribution_id, attestation_id = EXCLUDED.attestation_id,
                 jours_attestes = EXCLUDED.jours_attestes, jours_non_ouvrant = EXCLUDED.jours_non_ouvrant,
                 jours_payes = EXCLUDED.jours_payes, forfait_centimes = EXCLUDED.forfait_centimes,
                 montant_centimes = EXCLUDED.montant_centimes, ecrete = EXCLUDED.ecrete,
                 rattrapage = EXCLUDED.rattrapage, beneficiaire_type = EXCLUDED.beneficiaire_type,
                 beneficiaire_personne_id = EXCLUDED.beneficiaire_personne_id, signaux = EXCLUDED.signaux,
                 echeance = EXCLUDED.echeance, calcule_par = EXCLUDED.calcule_par, calcule_le = now(),
                 etat = 'calculee', controle_par = NULL, controle_le = NULL,
                 version = ent_stage_allocation.version + 1",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(attr.id)
        .bind(e.attestation_id)
        .bind(i(e.jours_attestes))
        .bind(i(b.jours_non_ouvrant))
        .bind(i(e.calcul.jours_payes))
        .bind(i(attr.forfait))
        .bind(i(e.calcul.montant_centimes))
        .bind(e.calcul.ecrete)
        .bind(e.rattrapage)
        .bind(e.beneficiaire_type)
        .bind(e.beneficiaire)
        .bind(e.signaux.join(","))
        .bind(echeance_allocation(p.au))
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attr.id,
            Some(stage),
            "calculee",
            None,
            a.user_id,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_CALCULEE,
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// STG-292 : contrôle l'état liquidatif (décision validée, attestation inchangée, pièces, bénéficiaire).
    pub async fn controler_allocation_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let p = periode(&mut tx, etab, stage).await?;
        let l: Option<(Uuid, Uuid, i32, i32, i32)> = sqlx::query_as(
            "SELECT attribution_id, attestation_id, jours_non_ouvrant, jours_payes, montant_centimes
               FROM ent_stage_allocation WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'calculee'",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (attribution, attestation, non_ouvrant, jours, montant) =
            l.ok_or_else(|| refus(RefusMetier::Conflit, "aucun calcul n'attend de contrôle"))?;
        let attr = attribution_de(&mut tx, etab, attribution, true).await?;
        if attr.etat != "validee" {
            return Err(refus(
                RefusMetier::Conflit,
                "la décision d'attribution n'est pas validée par le chef d'établissement",
            ));
        }
        let e = evaluer(&mut tx, etab, stage, &p, &attr, u(non_ouvrant), jour).await?;
        if e.attestation_id != attestation
            || i(e.calcul.jours_payes) != jours
            || i(e.calcul.montant_centimes) != montant
        {
            return Err(refus(
                RefusMetier::Conflit,
                "les données ont changé depuis le calcul : recalculez",
            ));
        }
        if e.signaux.contains(&"contestation_ouverte") {
            return Err(refus(
                RefusMetier::Conflit,
                "les jours sont contestés : répondez d'abord",
            ));
        }
        if e.beneficiaire_type == "a_traiter" {
            return Err(refus(
                RefusMetier::Conflit,
                "le bénéficiaire est à traiter à la main",
            ));
        }
        let (avant,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_stage_allocation al
               JOIN ent_stage s ON s.etablissement_id = al.etablissement_id AND s.id = al.stage_id
              WHERE al.etablissement_id = $1 AND al.attribution_id = $2 AND al.etat = 'calculee'
                AND (s.au < $3 OR (s.au = $3 AND s.id < $4))",
        )
        .bind(etab)
        .bind(attr.id)
        .bind(p.au)
        .bind(stage)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if avant > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "contrôlez d'abord les périodes précédentes de cet élève",
            ));
        }
        let pieces = pieces_de(&mut tx, etab, attr.id).await?;
        // L'autorisation papier n'est exigée que si elle fonde le versement à l'élève mineur.
        let papier = attr.autorisation_papier && e.mineur_autorise;
        if !pieces_manquantes(&pieces, e.beneficiaire_type == "titulaire", papier).is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "des pièces manquent : voyez le dossier de l'élève",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_allocation
                SET etat = 'controlee', controle_par = $3, controle_le = now(), beneficiaire_type = $4,
                    beneficiaire_personne_id = $5, signaux = $6, version = version + 1
              WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'calculee'",
        )
        .bind(etab)
        .bind(stage)
        .bind(a.user_id)
        .bind(e.beneficiaire_type)
        .bind(e.beneficiaire)
        .bind(e.signaux.join(","))
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attr.id,
            Some(stage),
            "controlee",
            None,
            a.user_id,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_CONTROLEE,
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// Le gestionnaire a saisi l'état dans ApLyPro.
    pub async fn reporter_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: ReportAllocationBody,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_stage_allocation
                SET etat = 'reportee_aplypro', reporte_par = $3, reporte_le = now(),
                    montant_aplypro_centimes = COALESCE($4, montant_aplypro_centimes), version = version + 1
              WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'controlee' RETURNING attribution_id",
        )
        .bind(etab)
        .bind(stage)
        .bind(a.user_id)
        .bind(b.montant_aplypro_centimes.map(i))
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (attribution,) =
            l.ok_or_else(|| refus(RefusMetier::Conflit, "cet état n'est pas contrôlé"))?;
        fait(
            &mut tx,
            etab,
            attribution,
            Some(stage),
            "reportee_aplypro",
            None,
            a.user_id,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_REPORTEE,
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// STG-294 : le versement est constaté.
    pub async fn constater_versement_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        verse_le: NaiveDate,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if verse_le > jour || verse_le.year() < 2020 {
            return Err(refus(RefusMetier::Invalide, "date de versement impossible"));
        }
        let l: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_stage_allocation SET etat = 'versement_constate', verse_le = $3, version = version + 1
              WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'reportee_aplypro' RETURNING attribution_id",
        )
        .bind(etab)
        .bind(stage)
        .bind(verse_le)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (attribution,) = l.ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "cet état n'est pas reporté dans ApLyPro",
            )
        })?;
        fait(
            &mut tx,
            etab,
            attribution,
            Some(stage),
            "versement_constate",
            None,
            a.user_id,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_VERSEE,
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// STG-299 : ce qu'ApLyPro affiche, comparé au calcul. L'écart est signalé, jamais corrigé seul.
    pub async fn comparer_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        montant_centimes: u32,
    ) -> R<()> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_stage_allocation SET montant_aplypro_centimes = $3, version = version + 1
              WHERE etablissement_id = $1 AND stage_id = $2 RETURNING attribution_id",
        )
        .bind(etab)
        .bind(stage)
        .bind(i(montant_centimes))
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (attribution,) = l.ok_or_else(introuvable)?;
        fait(
            &mut tx,
            etab,
            attribution,
            Some(stage),
            "comparee_aplypro",
            None,
            a.user_id,
        )
        .await?;
        fin(tx).await
    }

    /// STG-293 : les états contrôlés, prêts à être reportés à la main dans ApLyPro. Export journalisé, sans RIB.
    pub async fn exporter_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        annee: Option<i32>,
    ) -> R<Vec<u8>> {
        self.exiger_gestion_allocation(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let annee = annee16(annee.unwrap_or_else(|| annee_scolaire_de(jour)))?;
        let l = lignes(&mut tx, etab, annee, None, jour, true).await?;
        let niveaux: HashMap<Uuid, AttributionDto> = {
            let mut m = HashMap::new();
            for x in l.iter().filter(|x| x.etat == "controlee") {
                if let Some(id) = x.attribution_id {
                    if let std::collections::hash_map::Entry::Vacant(v) = m.entry(id) {
                        if let Some(d) = attributions(&mut tx, etab, None, Some(id)).await?.pop() {
                            v.insert(d);
                        }
                    }
                }
            }
            m
        };
        let naissances: Vec<(Uuid, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(l.iter().map(|x| x.eleve_id).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let naissances: HashMap<Uuid, Option<NaiveDate>> = naissances.into_iter().collect();
        let fr = |d: Option<NaiveDate>| {
            d.map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default()
        };
        let mut sortie = String::from(
            "Élève;Né(e) le;Niveau;Début;Fin;Jours payés;Forfait;Montant;Bénéficiaire;Nom du bénéficiaire;Échéance\r\n",
        );
        for x in l.iter().filter(|x| x.etat == "controlee") {
            let Some(d) = x.attribution_id.and_then(|id| niveaux.get(&id)) else {
                continue;
            };
            let champs = [
                x.eleve.clone(),
                fr(naissances.get(&x.eleve_id).copied().flatten()),
                d.niveau_libelle.clone(),
                fr(x.du),
                fr(x.au),
                x.jours_payes.unwrap_or(0).to_string(),
                euros(d.forfait_centimes),
                euros(x.montant_centimes.unwrap_or(0)),
                x.beneficiaire_type.clone().unwrap_or_default(),
                x.beneficiaire.clone().unwrap_or_default(),
                fr(x.echeance),
            ];
            sortie.push_str(&champs.iter().map(|c| csv(c)).collect::<Vec<_>>().join(";"));
            sortie.push_str("\r\n");
            fait(
                &mut tx,
                etab,
                d.id,
                Some(x.stage_id),
                "exportee",
                None,
                a.user_id,
            )
            .await?;
            evenement(
                &mut tx,
                etab,
                EV_EXPORTEE,
                x.stage_id,
                a.user_id,
                json!({ "stage_id": x.stage_id }),
            )
            .await?;
        }
        fin(tx).await?;
        // La marque d'ordre des octets fait lire les accents par les tableurs.
        let mut octets = vec![0xEF, 0xBB, 0xBF];
        octets.extend_from_slice(sortie.as_bytes());
        Ok(octets)
    }

    // ───────────────────────── Élève et responsables ─────────────────────────

    /// L'état de l'allocation des PFMP de l'élève connecté (ou des enfants du responsable).
    pub async fn mes_allocations_for_actor(&self, a: &Acteur<'_>) -> R<MesAllocationsDto> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l = sqlx::query(
            "SELECT s.id, s.du, s.au, al.etat, al.jours_payes, al.montant_centimes, al.verse_le
               FROM ent_stage s
               JOIN ref_stage_dispositif r ON r.code = s.dispositif_code AND r.allocation
               LEFT JOIN ent_stage_allocation al ON al.etablissement_id = s.etablissement_id AND al.stage_id = s.id
              WHERE s.etablissement_id = $1 AND s.etat = ANY($3) AND s.au IS NOT NULL
                AND (s.etat IN ('termine', 'evalue', 'clos', 'interrompu') OR s.au <= $4)
                AND (s.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)
                  OR s.eleve_id IN (SELECT f.eleve_id FROM ent_eleve_lien_famille f
                                      JOIN ent_personne p ON p.etablissement_id = f.etablissement_id AND p.id = f.personne_id
                                     WHERE f.etablissement_id = $1 AND p.user_id = $2))
              ORDER BY s.du DESC NULLS LAST LIMIT 50",
        )
        .bind(etab)
        .bind(a.user_id)
        .bind(ETATS_SUIVI.to_vec())
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        fin(tx).await?;
        let mut periodes = Vec::new();
        for r in &l {
            let stage: Uuid = r.get("id");
            // Droit du jour relu dossier par dossier (lien suspendu, interdiction).
            if self.mon_stage(a, stage).await.is_err() {
                continue;
            }
            let mut tx = tenant(self.pool(), etab).await?;
            let fiche = charger(&mut tx, etab, stage).await?;
            fin(tx).await?;
            let etat: Option<String> = r.get("etat");
            let etat = etat.unwrap_or_else(|| "a_calculer".into());
            // Un calcul non contrôlé peut encore changer : ni jours ni montant.
            let arrete = !matches!(etat.as_str(), "a_calculer" | "calculee");
            let jours: Option<i32> = r.get("jours_payes");
            let montant: Option<i32> = r.get("montant_centimes");
            periodes.push(MaPeriodeAllocationDto {
                stage_id: stage,
                eleve: format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom),
                organisme: fiche.organisme.unwrap_or_default(),
                du: r.get("du"),
                au: r.get("au"),
                etat,
                jours_payes: jours.map(u).filter(|_| arrete),
                montant_centimes: montant.map(u).filter(|_| arrete),
                verse_le: r.get("verse_le"),
            });
        }
        let mut autorisations = Vec::new();
        if let Some(moi) = moi {
            let mut tx = tenant(self.pool(), etab).await?;
            let l = sqlx::query(
                "SELECT a.id, a.eleve_id, a.annee_debut, a.autorisation_le, trim(concat_ws(' ', e.prenom, e.nom)) AS eleve
                   FROM ent_stage_allocation_attribution a
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                  WHERE a.etablissement_id = $1 AND a.etat <> 'retiree'
                    AND a.eleve_id IN (SELECT f.eleve_id FROM ent_eleve_lien_famille f
                                        WHERE f.etablissement_id = $1 AND f.personne_id = $2)
                  ORDER BY a.annee_debut DESC LIMIT 20",
            )
            .bind(etab)
            .bind(moi)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?;
            for r in &l {
                let eleve: Uuid = r.get("eleve_id");
                if !titulaires(&mut tx, etab, eleve, jour)
                    .await?
                    .iter()
                    .any(|t| t.0 == moi)
                    || majeur(&mut tx, etab, eleve, jour).await? != Some(false)
                {
                    continue;
                }
                let le: Option<NaiveDate> = r.get("autorisation_le");
                autorisations.push(MonAutorisationAllocationDto {
                    attribution_id: r.get("id"),
                    eleve: r.get("eleve"),
                    annee_debut: i32::from(r.get::<i16, _>("annee_debut")),
                    autorisation_le: le,
                    peut_autoriser: le.is_none(),
                });
            }
            fin(tx).await?;
        }
        Ok(MesAllocationsDto {
            periodes,
            autorisations,
        })
    }

    /// STG-291 : un titulaire autorise, pour l'année, le versement sur le compte de son enfant mineur.
    pub async fn autoriser_mon_allocation_for_actor(
        &self,
        a: &Acteur<'_>,
        attribution: Uuid,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id)
            .await?
            .ok_or_else(introuvable)?;
        let attr = attribution_de(&mut tx, etab, attribution, true).await?;
        if !titulaires(&mut tx, etab, attr.eleve_id, jour)
            .await?
            .iter()
            .any(|t| t.0 == moi)
        {
            return Err(introuvable());
        }
        if attr.etat == "retiree"
            || attr.autorisation_le.is_some()
            || majeur(&mut tx, etab, attr.eleve_id, jour).await? != Some(false)
        {
            return Err(refus(
                RefusMetier::Conflit,
                "aucune autorisation n'est attendue",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_allocation_attribution
                SET autorisation_le = $3, autorisation_par_personne_id = $4, autorisation_canal = 'ent', version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(attribution)
        .bind(jour)
        .bind(moi)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fait(
            &mut tx,
            etab,
            attribution,
            None,
            "autorisation_en_ligne",
            None,
            a.user_id,
        )
        .await?;
        fin(tx).await
    }
}
