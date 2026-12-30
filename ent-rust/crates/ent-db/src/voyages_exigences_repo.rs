//! Socle 42, lot V1 : exigences par participant, campagne d'autorisations, guichet, attestations de reprise,
//! désaccords, dérogations, « qui manque quoi » et relances (`docs/socles/42_SORTIES_VOYAGES.md` §9.3, §11.2,
//! §19.2, §19.5 ; VOY-139, VOY-149, VOY-171 à VOY-173, VOY-260, VOY-277 ; CV-04 à CV-09, CV-25, CV-26).
//!
//! * **port vers le socle 18** (codé en parallèle, aucune dépendance de code) : la campagne se **demande** par
//!   un fait sortant `voyages.campagne_ouverte` ; les décisions **reviennent** par la commande d'entrée
//!   [`PgEnt::voyages_autorisation_decision_recue`] (service, jamais exposée en HTTP) ; guichet et
//!   attestation écrivent les mêmes faits, avec leur source ;
//! * **qui signe** : un titulaire avec lien actif **et** autorité parentale (l'autre est présumé d'accord), ou
//!   l'élève majeur lui-même ; recalculé à chaque lecture : un titulaire qui perd l'autorité rend sa signature
//!   « à revoir » (CV-06) ;
//! * **faits en ajout seul** ; l'état de chaque exigence et celui du participant (`inscrit`, `pret`, `bloque`)
//!   sont **recalculés par le serveur** à chaque fait ; seuls ces trois états sont gérés, jamais `parti` ni
//!   `desiste` ;
//! * **désaccord** (CV-04) : déclaré par la gestion, il bloque jusqu'à la décision **motivée** de la direction ;
//!   il n'est jamais montré à l'organisateur ni notifié à un titulaire ;
//! * **dérogation** : direction seule, motivée, sur les exigences **non légales** (soins, image) ; jamais sur un
//!   refus, jamais sur la participation ni le désaccord ; elle ne vaut **jamais** consentement à l'image ;
//! * **« qui manque quoi »** : l'organisateur voit des **états**, jamais un motif de dérogation ni une cause
//!   de désaccord (R-SV18, §21.4) ;
//! * **relances** J-21, J-10, J-5 (une par seuil, rattrapage sans rafale) et relance groupée manuelle : les
//!   destinataires sont **calculés par le serveur** (titulaires sollicitables : une interdiction de
//!   communication exclut), jamais envoyés à un titulaire qui a refusé ; textes fixes, aucun nom d'élève.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::voyages_exigences::{
    avec_derogation, date_signature_plausible, est_derogeable, est_signable, etat_participant,
    etat_signature, requises, seuils_dus, Decision, DecisionSignataire, AUTORISATION, DESACCORD,
};
use crate::voyages_prestataires::ligne_propre;
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, journaliser_par, publier, refus, texte, tx, Acces,
    Fait, SortieLigne,
};

const ETATS_CAMPAGNE: [&str; 3] = ["ouverte", "prete", "en_cours"];
/// Message **unique** de tout refus d'opposition : il ne dit jamais si l'autre titulaire a signé.
pub const MESSAGE_OPPOSITION_IMPOSSIBLE: &str =
    "Votre opposition ne peut pas être enregistrée pour cette sortie.";
const GUICHET_MASSE_MAX: usize = 200;

// ───────────────────────── Types ─────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CampagneSaisie {
    #[serde(default)]
    pub avec_image: bool,
    #[serde(default)]
    pub avec_soins: bool,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct CampagneVue {
    pub avec_image: bool,
    pub avec_soins: bool,
    pub statut: String,
    pub ouverte_le: DateTime<Utc>,
    pub reference_externe: Option<String>,
}

/// Décision reçue du socle 18 (port d'entrée). Le service revérifie tout : sortie, participant, campagne,
/// qualité du signataire à la date de la signature.
#[derive(Debug, Clone)]
pub struct DecisionRecue {
    pub sortie_id: Uuid,
    pub participant_id: Uuid,
    pub code: String,
    pub decision: String,
    pub signataire_personne_id: Uuid,
    pub signee_le: NaiveDate,
    pub reference_externe: Option<String>,
}

/// Scan d'un coupon papier : passe par la politique de dépôt commune (type détecté sur les octets).
#[derive(Debug, Clone)]
pub struct ScanSaisie {
    pub nom: String,
    pub mime: Option<String>,
    pub contenu: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct GuichetSaisie {
    pub participant_id: Uuid,
    pub code: String,
    /// `accepte`, `refuse` ou `retire`.
    pub decision: String,
    pub signataire_personne_id: Uuid,
    /// Date portée par le coupon papier (jamais la date de saisie).
    pub signee_le: NaiveDate,
    pub scan: Option<ScanSaisie>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttestationLigne {
    pub participant_id: Uuid,
    pub signataire_personne_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttestationSaisie {
    pub lignes: Vec<AttestationLigne>,
    pub signee_le: NaiveDate,
    #[serde(default)]
    pub confirme: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CelluleVue {
    pub code: String,
    pub etat: String,
    pub bloquante: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneMatrice {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub cellules: Vec<CelluleVue>,
    /// Au moins une exigence bloquante n'est pas satisfaite.
    pub manque: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Matrice {
    pub campagne: Option<CampagneVue>,
    pub codes: Vec<String>,
    pub lignes: Vec<LigneMatrice>,
    pub manquants: i64,
    pub bloques: i64,
    pub prets: i64,
    /// Séjour repris de l'ancien ENT : seul cas où l'attestation de coupons papier en masse est offerte.
    pub reprise: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApercuRelance {
    /// Comptes à notifier (titulaires sollicitables avec un compte, ou élèves majeurs).
    pub destinataires_comptes: i64,
    /// Titulaires sans compte : à relancer par courrier (le courrier réel attend le socle 8, lot N6).
    pub destinataires_sans_compte: i64,
    pub participants_concernes: i64,
}

/// Pose le fait « désaccord » (bloquant) et recalcule : commun à la déclaration par la gestion et à
/// l'opposition d'un titulaire depuis son espace famille.
async fn poser_desaccord(
    ent: &PgEnt,
    t: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
    id: Uuid,
    participant: Uuid,
    titulaire_personne_id: Uuid,
    par_le_titulaire: bool,
) -> Result<(), EntDbError> {
    sqlx::query(
            "INSERT INTO ent_sortie_exigence (id, etablissement_id, sortie_id, participant_id, code, bloquante)
             VALUES ($1,$2,$3,$4,$5,true) ON CONFLICT (participant_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .bind(DESACCORD)
        .execute(&mut *t)
        .await
        .map_err(db)?;
    let (exigence, _) = exigence_de(t, a.etablissement_id, id, participant, DESACCORD).await?;
    sqlx::query(
            "INSERT INTO ent_sortie_exigence_fait (id, etablissement_id, exigence_id, type, signataire_personne_id, acteur_user_id)
             VALUES ($1,$2,$3,'declaration_desaccord',$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(exigence)
        .bind(titulaire_personne_id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
    // Quand l'acte vient d'un titulaire, son identité ne sort pas du fait d'exigence (lu par la direction) :
    // ni l'historique du participant ni le journal de la sortie, lus par l'organisateur, ne la portent.
    let acteur = (!par_le_titulaire).then_some(a.user_id);
    recalculer(t, a.etablissement_id, acteur, s, participant).await?;
    journaliser_par(
        t,
        a.etablissement_id,
        acteur,
        id,
        Fait::simple("desaccord_declare"),
    )
    .await?;
    // La direction est prévenue (ENT, e-mail, push) et la tâche « À faire » s'ouvre, dans la même transaction.
    ent.voyage_desaccord_apres_fait(t, a, participant, true)
        .await?;
    Ok(())
}

// ───────────────────────── Aides ─────────────────────────

#[derive(FromRow)]
struct CampagneLigne {
    avec_image: bool,
    avec_soins: bool,
    statut: String,
}

async fn campagne_de(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Option<CampagneLigne>, EntDbError> {
    sqlx::query_as("SELECT avec_image, avec_soins, statut FROM ent_sortie_campagne WHERE etablissement_id = $1 AND sortie_id = $2")
        .bind(etab)
        .bind(sortie)
        .fetch_optional(conn)
        .await
        .map_err(db)
}

pub(crate) fn garde_participants(acces: &Acces) -> Result<(), EntDbError> {
    if acces.gere(Action::VoyagesParticipants) {
        Ok(())
    } else if acces.detail() {
        Err(interdit())
    } else {
        Err(introuvable())
    }
}

async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Élève d'un participant et majorité à la date de l'établissement.
pub(crate) async fn eleve_du_participant(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    participant: Uuid,
) -> Result<(Uuid, bool), EntDbError> {
    sqlx::query_as(
        "SELECT sp.eleve_id, COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
           FROM ent_sortie_participant sp JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.id = $3",
    )
    .bind(etab)
    .bind(sortie)
    .bind(participant)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Personnes qui peuvent signer pour l'élève aujourd'hui : l'élève lui-même s'il est majeur, sinon les titulaires
/// avec lien actif et autorité parentale.
pub(crate) async fn signataires_qualifies(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    majeur: bool,
) -> Result<HashSet<Uuid>, EntDbError> {
    let v: Vec<Uuid> = if majeur {
        sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL")
            .bind(etab)
            .bind(eleve)
            .fetch_all(conn)
            .await
            .map_err(db)?
    } else {
        sqlx::query_scalar(
            "SELECT personne_id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(conn)
        .await
        .map_err(db)?
    };
    Ok(v.into_iter().collect())
}

/// Crée les exigences manquantes des participants qui partent encore (participants ajoutés après l'ouverture).
async fn synchroniser(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
    c: &CampagneLigne,
) -> Result<(), EntDbError> {
    for (code, bloquante) in requises(&s.nature, c.avec_image, c.avec_soins) {
        sqlx::query(
            "INSERT INTO ent_sortie_exigence (id, etablissement_id, sortie_id, participant_id, code, bloquante)
             SELECT gen_random_uuid(), $1, $2, sp.id, $3, $4
               FROM ent_sortie_participant sp
              WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2
                AND sp.etat NOT IN ('propose', 'liste_attente', 'desiste', 'retire', 'exclu_disciplinaire')
             ON CONFLICT (participant_id, code) DO NOTHING",
        )
        .bind(etab)
        .bind(s.id)
        .bind(code)
        .bind(bloquante)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Avant un départ : un participant ajouté après l'ouverture reçoit ses exigences et chaque état est recalculé.
/// Sans campagne, rien ne change.
pub(crate) async fn actualiser(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Option<Uuid>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    let etranger = crate::voyages_v9::synchroniser_etranger(conn, etab, s).await?;
    let Some(c) = campagne_de(conn, etab, s.id).await? else {
        if etranger {
            recalculer_tous(conn, etab, user, s).await?;
        }
        return Ok(());
    };
    synchroniser(conn, etab, s, &c).await?;
    recalculer_tous(conn, etab, user, s).await
}

#[derive(FromRow)]
struct ExigenceLigne {
    id: Uuid,
    code: String,
    bloquante: bool,
    etat: String,
}

/// Recalcule les exigences d'un participant puis son état (`inscrit`, `pret`, `bloque`). Idempotent.
pub(crate) async fn recalculer(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Option<Uuid>,
    s: &SortieLigne,
    participant: Uuid,
) -> Result<(), EntDbError> {
    let (eleve, majeur) = eleve_du_participant(conn, etab, s.id, participant).await?;
    let qualifies = signataires_qualifies(conn, etab, eleve, majeur).await?;
    let regle_tous = s.destination == "etranger" && !majeur;
    let exigences: Vec<ExigenceLigne> = sqlx::query_as(
        "SELECT id, code, bloquante, etat FROM ent_sortie_exigence WHERE etablissement_id = $1 AND participant_id = $2",
    )
    .bind(etab)
    .bind(participant)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut etats: Vec<(String, bool, String)> = Vec::new();
    for x in exigences {
        // Lot V9 (étranger) : l'état de la pièce d'identité et de l'AST est tenu par `voyages_v9` d'après les pièces vues.
        if crate::voyages_v9::est_exigence_v9(&x.code) {
            etats.push((x.code, x.bloquante, x.etat));
            continue;
        }
        let etat: String = if x.code == DESACCORD {
            // Déclaré puis levé par une décision POSTÉRIEURE de la direction ; sinon il bloque.
            let (declare, decide): (Option<DateTime<Utc>>, Option<DateTime<Utc>>) = sqlx::query_as(
                "SELECT max(cree_le) FILTER (WHERE type = 'declaration_desaccord'),
                        max(cree_le) FILTER (WHERE type = 'decision_desaccord')
                   FROM ent_sortie_exigence_fait WHERE etablissement_id = $1 AND exigence_id = $2",
            )
            .bind(etab)
            .bind(x.id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            match (declare, decide) {
                (Some(d), Some(l)) if l >= d => "levee".into(),
                (Some(_), _) => "attendue".into(),
                _ => "levee".into(),
            }
        } else {
            let dernieres: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT DISTINCT ON (signataire_personne_id) signataire_personne_id, decision
                   FROM ent_sortie_exigence_fait
                  WHERE etablissement_id = $1 AND exigence_id = $2 AND type IN ('formulaire', 'guichet', 'attestation_reprise')
                  ORDER BY signataire_personne_id, signee_le DESC NULLS LAST, cree_le DESC, id DESC",
            )
            .bind(etab)
            .bind(x.id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let decisions: Vec<DecisionSignataire> = dernieres
                .iter()
                .filter_map(|(p, d)| {
                    Decision::parse(d).map(|decision| DecisionSignataire {
                        signataire: *p,
                        qualifie: qualifies.contains(p),
                        decision,
                    })
                })
                .collect();
            let signature = etat_signature(&decisions, qualifies.len(), regle_tous);
            let derogation: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_sortie_exigence_fait WHERE etablissement_id = $1 AND exigence_id = $2 AND type = 'derogation')",
            )
            .bind(etab)
            .bind(x.id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            avec_derogation(signature, &x.code, derogation).to_string()
        };
        // Dernière acceptation encore valable : source, signataire et date (affichage de la gestion).
        let derniere: Option<(String, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT type, signataire_personne_id, signee_le FROM ent_sortie_exigence_fait
              WHERE etablissement_id = $1 AND exigence_id = $2 AND decision = 'accepte' ORDER BY signee_le DESC NULLS LAST, cree_le DESC, id DESC LIMIT 1",
        )
        .bind(etab)
        .bind(x.id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let source = match etat.as_str() {
            "derogee" => Some("derogation".to_string()),
            "levee" => Some("decision_direction".to_string()),
            "remplie" | "a_revoir" => derniere.as_ref().map(|d| d.0.clone()),
            _ => None,
        };
        sqlx::query(
            "UPDATE ent_sortie_exigence
                SET etat = $3, source = $4, signataire_personne_id = $5, signee_le = $6, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(x.id)
        .bind(&etat)
        .bind(&source)
        .bind(derniere.as_ref().map(|d| d.1))
        .bind(derniere.as_ref().map(|d| d.2))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        etats.push((x.code, x.bloquante, etat));
    }
    let actuel: String = sqlx::query_scalar(
        "SELECT etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(participant)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let vues: Vec<(&str, bool, &str)> = etats
        .iter()
        .map(|(c, b, e)| (c.as_str(), *b, e.as_str()))
        .collect();
    let mut calcule = etat_participant(&actuel, &vues);
    // Lot V9 : un participant sous OST ou IST actif sur la période d'une sortie à l'étranger est bloqué, sans dérogation.
    if calcule.is_some()
        && s.destination == "etranger"
        && crate::voyages_v9::opposition_active(conn, etab, eleve, s.id).await?
    {
        calcule = Some("bloque");
    }
    if let Some(nouveau) = calcule {
        if nouveau != actuel {
            sqlx::query("UPDATE ent_sortie_participant SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(participant)
                .bind(nouveau)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_sortie_participant_fait (id, etablissement_id, participant_id, acteur_user_id, type, etat_avant, etat_apres)
                 VALUES ($1,$2,$3,$4,'etat',$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(participant)
            .bind(user)
            .bind(&actuel)
            .bind(nouveau)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
    }
    Ok(())
}

pub(crate) async fn recalculer_tous(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Option<Uuid>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT participant_id FROM ent_sortie_exigence WHERE etablissement_id = $1 AND sortie_id = $2",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for p in ids {
        recalculer(conn, etab, user, s, p).await?;
    }
    Ok(())
}

async fn exigence_de(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    participant: Uuid,
    code: &str,
) -> Result<(Uuid, bool), EntDbError> {
    sqlx::query_as(
        "SELECT id, bloquante FROM ent_sortie_exigence
          WHERE etablissement_id = $1 AND sortie_id = $2 AND participant_id = $3 AND code = $4 FOR UPDATE",
    )
    .bind(etab)
    .bind(sortie)
    .bind(participant)
    .bind(code)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Écrit un fait de signature après avoir revérifié le signataire (qualifié **aujourd'hui**).
#[allow(clippy::too_many_arguments)] // un fait de signature porte ses douze faits : les regrouper n'apporterait rien de lisible
async fn ecrire_signature(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Option<Uuid>,
    s: &SortieLigne,
    participant: Uuid,
    code: &str,
    decision: &str,
    signataire: Uuid,
    signee_le: NaiveDate,
    type_: &str,
    reference: Option<&str>,
    scan: Option<(String, String, String, i32, String)>,
) -> Result<(), EntDbError> {
    if !est_signable(code) || Decision::parse(decision).is_none() {
        return Err(invalide());
    }
    let (eleve, majeur) = eleve_du_participant(conn, etab, s.id, participant).await?;
    let (exigence, _) = exigence_de(conn, etab, s.id, participant, code).await?;
    if !signataires_qualifies(conn, etab, eleve, majeur)
        .await?
        .contains(&signataire)
    {
        return Err(refus(
            RefusMetier::Invalide,
            "Ce signataire n'est pas titulaire de l'autorité parentale (ou n'est pas l'élève majeur) : sa signature n'est pas recevable.",
        ));
    }
    let (cle, nom, mime, taille, sha) = match scan {
        Some((c, n, m, t, h)) => (Some(c), Some(n), Some(m), Some(t), Some(h)),
        None => (None, None, None, None, None),
    };
    sqlx::query(
        "INSERT INTO ent_sortie_exigence_fait
             (id, etablissement_id, exigence_id, type, decision, signataire_personne_id, signee_le, acteur_user_id,
              scan_cle_objet, scan_nom, scan_mime, scan_taille, scan_sha256, reference_externe)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(exigence)
    .bind(type_)
    .bind(decision)
    .bind(signataire)
    .bind(signee_le)
    .bind(user)
    .bind(cle)
    .bind(nom)
    .bind(mime)
    .bind(taille)
    .bind(sha)
    .bind(reference)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    recalculer(conn, etab, user, s, participant).await
}

/// La dernière décision **en ligne** de ce signataire est un refus (ou un retrait) : seule une pièce peut l'écarter.
async fn refus_en_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    participant: Uuid,
    code: &str,
    signataire: Uuid,
) -> Result<bool, EntDbError> {
    let decision: Option<String> = sqlx::query_scalar(
        "SELECT f.decision FROM ent_sortie_exigence x
           JOIN ent_sortie_exigence_fait f ON f.etablissement_id = x.etablissement_id AND f.exigence_id = x.id
          WHERE x.etablissement_id = $1 AND x.participant_id = $2 AND x.code = $3
            AND f.signataire_personne_id = $4 AND f.type = 'formulaire'
          ORDER BY f.cree_le DESC, f.id DESC LIMIT 1",
    )
    .bind(etab)
    .bind(participant)
    .bind(code)
    .bind(signataire)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(matches!(decision.as_deref(), Some("refuse" | "retire")))
}

/// Prévient le titulaire dont le refus en ligne vient d'être suivi d'un coupon papier d'accord. Texte sans nom
/// d'élève ; un titulaire sous interdiction (non sollicitable) n'est pas prévenu (D-342).
async fn prevenir_coupon_apres_refus(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
    participant: Uuid,
    signataire: Uuid,
) -> Result<(), EntDbError> {
    let (eleve, majeur) = eleve_du_participant(conn, etab, s.id, participant).await?;
    let comptes: Vec<Uuid> = sqlx::query_scalar(if majeur {
        "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND $3::uuid IS NOT NULL"
    } else {
        "SELECT user_id FROM ent_eleve_lien_activites_sollicitable
          WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id = $3 AND user_id IS NOT NULL"
    })
    .bind(etab)
    .bind(eleve)
    .bind(signataire)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let corps = format!(
        "Un coupon papier d'accord à votre nom a été enregistré pour la sortie « {} », après votre refus en ligne. \
         Si vous n'êtes pas d'accord, contactez l'établissement.",
        s.titre
    );
    let avis = Avis {
        etablissement_id: etab,
        kind: "voyages.autorisation_papier",
        titre: "Coupon papier enregistré après votre refus",
        corps: &corps,
        eleve_id: None,
        objet_id: participant,
        cle: format!("voyages:papier:{}", Uuid::new_v4()),
    };
    notifier_comptes(conn, &avis, &comptes).await?;
    Ok(())
}

// ───────────────────────── Campagne ─────────────────────────

impl PgEnt {
    /// VOY-171 : ouvre la campagne d'autorisations (participation, image, soins). Un seul formulaire, des
    /// consentements distincts ; la demande part au socle 18 par un fait, les décisions reviennent par le port.
    pub async fn voyage_campagne_ouvrir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: CampagneSaisie,
    ) -> Result<Matrice, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        if !ETATS_CAMPAGNE.contains(&s.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "La campagne s'ouvre une fois la sortie autorisée.",
            ));
        }
        if requises(&s.nature, saisie.avec_image, saisie.avec_soins).is_empty() {
            return Err(refus(
                RefusMetier::Invalide,
                "Une sortie obligatoire est gratuite et ne demande aucune autorisation : rien à recueillir.",
            ));
        }
        if campagne_de(&mut t, a.etablissement_id, id).await?.is_some() {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_sortie_campagne (id, etablissement_id, sortie_id, avec_image, avec_soins, ouverte_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.avec_image)
        .bind(saisie.avec_soins)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let c = campagne_de(&mut t, a.etablissement_id, id)
            .await?
            .ok_or_else(introuvable)?;
        synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
        recalculer_tous(&mut t, a.etablissement_id, Some(a.user_id), &s).await?;
        journaliser(&mut t, a, id, Fait::simple("campagne_ouverte")).await?;
        let ev = publier(
            &mut t,
            a,
            "voyages.campagne_ouverte",
            id,
            json!({ "image": saisie.avec_image, "soins": saisie.avec_soins, "participation": s.nature == "facultative" }),
        )
        .await?;
        let m = matrice_de(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(m)
    }

    /// Ferme la campagne (les faits restent ; plus aucun guichet ni décision entrante).
    pub async fn voyage_campagne_clore(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        let n = sqlx::query(
            "UPDATE ent_sortie_campagne SET statut = 'close', close_le = now()
              WHERE etablissement_id = $1 AND sortie_id = $2 AND statut = 'ouverte'",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(&mut t, a, id, Fait::simple("campagne_close")).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// **Port d'entrée du socle 18** : une décision signée en ligne (S1). Service seulement : l'appelant est
    /// l'autre socle, dans son propre contrôle ; tout est revérifié ici (campagne ouverte, participant de la
    /// sortie, signataire qualifié, date plausible). Retourne l'état de l'exigence après recalcul.
    pub async fn voyages_autorisation_decision_recue(
        &self,
        etab: Uuid,
        d: DecisionRecue,
    ) -> Result<String, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: SortieLigne = sqlx::query_as(
            "SELECT * FROM ent_sortie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(d.sortie_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let c = campagne_de(&mut t, etab, s.id)
            .await?
            .ok_or_else(introuvable)?;
        if c.statut != "ouverte" {
            return Err(refus(RefusMetier::Conflit, "La campagne est close."));
        }
        // Une sortie annulée, refusée, close ou déjà partie ne se signe plus en ligne (le guichet reste le recours du secrétariat).
        // Seulement la participation : le droit à l'image et les soins se retirent aussi pendant le séjour (CV-26).
        if d.code == AUTORISATION
            && (!matches!(s.etat.as_str(), "ouverte" | "prete") || s.debut <= Utc::now())
        {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette sortie n'est plus ouverte aux signatures.",
            ));
        }
        let jour = aujourdhui(&mut t, etab).await?;
        if !date_signature_plausible(d.signee_le, jour) {
            return Err(invalide());
        }
        synchroniser(&mut t, etab, &s, &c).await?;
        ecrire_signature(
            &mut t,
            etab,
            None,
            &s,
            d.participant_id,
            &d.code,
            &d.decision,
            d.signataire_personne_id,
            d.signee_le,
            "formulaire",
            d.reference_externe.as_deref(),
            None,
        )
        .await?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_sortie_exigence WHERE etablissement_id = $1 AND participant_id = $2 AND code = $3",
        )
        .bind(etab)
        .bind(d.participant_id)
        .bind(&d.code)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(etat)
    }

    // ───────────────── Guichet, attestations ─────────────────

    /// VOY-173 : enregistre une signature **papier** au guichet : le signataire est un titulaire qualifié (ou
    /// l'élève majeur), la date est celle du coupon, le scan est facultatif (politique de dépôt commune).
    pub async fn voyage_autorisation_guichet(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        g: GuichetSaisie,
    ) -> Result<Matrice, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        let c = campagne_de(&mut t, a.etablissement_id, id)
            .await?
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "Aucune campagne d'autorisations n'est ouverte pour cette sortie.",
                )
            })?;
        if c.statut != "ouverte" {
            return Err(refus(RefusMetier::Conflit, "La campagne est close."));
        }
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        if !date_signature_plausible(g.signee_le, jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "La date de la signature papier est invalide (future ou trop ancienne).",
            ));
        }
        let apres_refus = g.decision == "accepte"
            && refus_en_ligne(
                &mut t,
                a.etablissement_id,
                g.participant_id,
                &g.code,
                g.signataire_personne_id,
            )
            .await?;
        if apres_refus && g.scan.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Ce responsable a refusé en ligne : joignez le scan du coupon signé pour enregistrer son accord.",
            ));
        }
        let scan = match &g.scan {
            None => None,
            Some(sc) => {
                let v = self
                    .politique_fichiers()
                    .valider(
                        UsageFichier::Document,
                        &sc.nom,
                        sc.mime.as_deref(),
                        &sc.contenu,
                    )
                    .map_err(|_| {
                        refus(
                            RefusMetier::Invalide,
                            "Scan refusé (type, taille ou contenu).",
                        )
                    })?;
                let pid = Uuid::new_v4();
                let cle = ObjectStore::key_for(
                    a.etablissement_id,
                    "autorisation_papier",
                    pid,
                    v.extension,
                );
                let info = self.objet_put(&cle, &sc.contenu).await?;
                crate::objets::enregistrer_objet(&mut *t, a.etablissement_id, &info, Some(v.mime))
                    .await?;
                Some((
                    cle,
                    ligne_propre(&v.nom, 200),
                    v.mime.to_string(),
                    sc.contenu.len() as i32,
                    info.sha256,
                ))
            }
        };
        synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
        ecrire_signature(
            &mut t,
            a.etablissement_id,
            Some(a.user_id),
            &s,
            g.participant_id,
            &g.code,
            &g.decision,
            g.signataire_personne_id,
            g.signee_le,
            "guichet",
            None,
            scan,
        )
        .await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some(&g.code),
                ..Fait::simple("autorisation_guichet")
            },
        )
        .await?;
        if apres_refus {
            prevenir_coupon_apres_refus(
                &mut t,
                a.etablissement_id,
                &s,
                g.participant_id,
                g.signataire_personne_id,
            )
            .await?;
        }
        let m = matrice_de(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(m)
    }

    /// VOY-260 (R-SV39) : attestation **en masse**, avec confirmation, des autorisations papier d'un séjour
    /// repris de Next.js (qui n'a jamais recueilli d'autorisation). Source `attestation_reprise` ; réservée aux
    /// séjours issus de la reprise ; tout ou rien ; jamais présumée.
    pub async fn voyage_attestations_masse(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        att: AttestationSaisie,
    ) -> Result<Matrice, EntDbError> {
        if !att.confirme {
            return Err(refus(
                RefusMetier::Invalide,
                "Confirmez l'attestation après relecture de la liste.",
            ));
        }
        if att.lignes.is_empty() || att.lignes.len() > GUICHET_MASSE_MAX {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        let reprise: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sortie_reprise_sejour WHERE etablissement_id = $1 AND sortie_id = $2)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !reprise {
            return Err(refus(
                RefusMetier::Conflit,
                "L'attestation en masse ne vaut que pour un séjour repris de l'ancien ENT.",
            ));
        }
        let c = campagne_de(&mut t, a.etablissement_id, id)
            .await?
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "Ouvrez d'abord la campagne d'autorisations de cette sortie.",
                )
            })?;
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        if !date_signature_plausible(att.signee_le, jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "La date de la signature papier est invalide.",
            ));
        }
        synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
        for l in &att.lignes {
            // L'attestation n'a pas de pièce : elle n'écarte jamais un refus donné en ligne.
            if refus_en_ligne(
                &mut t,
                a.etablissement_id,
                l.participant_id,
                AUTORISATION,
                l.signataire_personne_id,
            )
            .await?
            {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Un responsable de la liste a refusé en ligne : saisissez son accord au guichet, avec le scan du coupon.",
                ));
            }
            ecrire_signature(
                &mut t,
                a.etablissement_id,
                Some(a.user_id),
                &s,
                l.participant_id,
                AUTORISATION,
                "accepte",
                l.signataire_personne_id,
                att.signee_le,
                "attestation_reprise",
                None,
                None,
            )
            .await?;
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some("attestation_reprise"),
                apres: Some(att.lignes.len().to_string()),
                ..Fait::simple("autorisations_attestees")
            },
        )
        .await?;
        let m = matrice_de(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(m)
    }

    // ───────────────── Désaccord et dérogation (direction) ─────────────────

    /// CV-04 : un désaccord est déclaré (porté à la connaissance de l'établissement) : le participant est
    /// **bloqué** jusqu'à la décision motivée de la direction. Aucun titulaire n'est informé ; l'organisateur
    /// ne voit pas la cause.
    pub async fn voyage_desaccord_declarer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        titulaire_personne_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        let c = campagne_de(&mut t, a.etablissement_id, id)
            .await?
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "Ouvrez d'abord la campagne d'autorisations de cette sortie.",
                )
            })?;
        synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
        let (eleve, majeur) =
            eleve_du_participant(&mut t, a.etablissement_id, id, participant).await?;
        if !signataires_qualifies(&mut t, a.etablissement_id, eleve, majeur)
            .await?
            .contains(&titulaire_personne_id)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Le désaccord doit venir d'un titulaire de l'autorité parentale.",
            ));
        }
        poser_desaccord(
            self,
            &mut t,
            a,
            &s,
            id,
            participant,
            titulaire_personne_id,
            false,
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Un titulaire **s'oppose** depuis son espace famille, tant qu'il n'a pas lui-même signé : que l'autre titulaire
    /// ait accepté, refusé ou rien répondu, la réponse est la même. Le participant est bloqué jusqu'à la décision de la
    /// direction ; **aucun titulaire n'est informé** de la position de l'autre.
    pub async fn voyage_engagement_opposer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let personne = crate::voyages_repo::personne_de(&mut t, a)
            .await?
            .ok_or_else(introuvable)?;
        // Mon invitation pour cet enfant : sinon « introuvable » (jamais l'enfant d'un autre).
        let v = crate::voyages_engagement::engagement_de(&mut t, a, id, participant).await?;
        // D-342 : rubrique « activités » rouverte sous interdiction, il lit la sortie ; il ne signe ni ne s'oppose.
        let agit: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sortie_participant sp
                              JOIN ent_eleve_lien_activites k ON k.etablissement_id = sp.etablissement_id AND k.eleve_id = sp.eleve_id
                             WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.id = $3
                               AND k.personne_id = $4 AND k.autorite_parentale AND NOT k.restreint)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .bind(personne)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !agit {
            return Err(refus(RefusMetier::Conflit, MESSAGE_OPPOSITION_IMPOSSIBLE));
        }
        if v.decision.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Vous avez déjà répondu pour cette sortie.",
            ));
        }
        if !v.signable {
            return Err(refus(
                RefusMetier::Conflit,
                "Les signatures ne sont pas ouvertes pour cette sortie.",
            ));
        }
        let s: SortieLigne = sqlx::query_as(
            "SELECT * FROM ent_sortie WHERE id = $1 AND etablissement_id = $2 FOR UPDATE",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let c = campagne_de(&mut t, a.etablissement_id, id)
            .await?
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "Les signatures ne sont pas ouvertes pour cette sortie.",
                )
            })?;
        synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
        let (eleve, majeur) =
            eleve_du_participant(&mut t, a.etablissement_id, id, participant).await?;
        if !signataires_qualifies(&mut t, a.etablissement_id, eleve, majeur)
            .await?
            .contains(&personne)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Seul un titulaire de l'autorité parentale peut s'opposer.",
            ));
        }
        // Il n'y a d'opposition que là où une autorisation est demandée.
        exigence_de(&mut t, a.etablissement_id, id, participant, AUTORISATION).await?;
        // Mon opposition précédente : en attente, rien à refaire ; déjà tranchée, elle ne se rejoue pas. La réponse ne
        // dépend jamais de ce que l'autre titulaire a fait.
        let (declaree, tranchee): (Option<DateTime<Utc>>, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT max(f.cree_le) FILTER (WHERE f.type = 'declaration_desaccord' AND f.signataire_personne_id = $4),
                    max(f.cree_le) FILTER (WHERE f.type = 'decision_desaccord')
               FROM ent_sortie_exigence x
               JOIN ent_sortie_exigence_fait f ON f.etablissement_id = x.etablissement_id AND f.exigence_id = x.id
              WHERE x.etablissement_id = $1 AND x.participant_id = $2 AND x.code = $3",
        )
        .bind(a.etablissement_id)
        .bind(participant)
        .bind(DESACCORD)
        .bind(personne)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if let Some(mienne) = declaree {
            if tranchee.is_some_and(|d| d >= mienne) {
                return Err(refus(RefusMetier::Conflit, MESSAGE_OPPOSITION_IMPOSSIBLE));
            }
            return Ok(());
        }
        poser_desaccord(self, &mut t, a, &s, id, participant, personne, true).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// CV-04 : décision **motivée** de la direction (« accord présumé levé ») : seule la direction
    /// (`voyages.autoriser`). Elle ne vaut pas autorisation : l'autorisation du titulaire reste exigée.
    pub async fn voyage_desaccord_decider(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = texte(motif, 1000)?;
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesAutoriser) {
            return if acces.detail() {
                Err(interdit())
            } else {
                Err(introuvable())
            };
        }
        let (exigence, _) =
            exigence_de(&mut t, a.etablissement_id, id, participant, DESACCORD).await?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_sortie_exigence WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(exigence)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if etat != "attendue" {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_sortie_exigence_fait (id, etablissement_id, exigence_id, type, acteur_user_id, motif)
             VALUES ($1,$2,$3,'decision_desaccord',$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(exigence)
        .bind(a.user_id)
        .bind(&motif)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        recalculer(&mut t, a.etablissement_id, Some(a.user_id), &s, participant).await?;
        journaliser(&mut t, a, id, Fait::simple("desaccord_decide")).await?;
        self.voyage_desaccord_apres_fait(&mut t, a, participant, false)
            .await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// VOY-139 : dérogation **motivée** à une exigence **non légale** (soins, image) : direction seule. Jamais
    /// sur un refus, ni sur la participation d'une sortie facultative, ni sur un désaccord. Elle n'est **pas**
    /// un consentement : les publications restent filtrées par le droit à l'image du socle 2.
    pub async fn voyage_exigence_deroger(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        code: &str,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = texte(motif, 1000)?;
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesAutoriser) {
            return if acces.detail() {
                Err(interdit())
            } else {
                Err(introuvable())
            };
        }
        if !est_derogeable(code) {
            return Err(refus(
                RefusMetier::Interdit,
                "Cette exigence est légale : la direction ne peut ni la lever ni y déroger.",
            ));
        }
        let (exigence, _) = exigence_de(&mut t, a.etablissement_id, id, participant, code).await?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_sortie_exigence WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(exigence)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if etat == "refusee" {
            return Err(refus(
                RefusMetier::Interdit,
                "Le refus d'un titulaire ne se déroge jamais.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_exigence_fait (id, etablissement_id, exigence_id, type, acteur_user_id, motif)
             VALUES ($1,$2,$3,'derogation',$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(exigence)
        .bind(a.user_id)
        .bind(&motif)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        recalculer(&mut t, a.etablissement_id, Some(a.user_id), &s, participant).await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some(code),
                ..Fait::simple("exigence_derogee")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────────── « Qui manque quoi » et relances ─────────────────

    /// VOY-149 : la matrice « qui manque quoi » (participants en lignes, exigences en colonnes). L'organisateur
    /// voit des **états** ; la colonne « désaccord » est réservée à la direction ; aucun motif n'est montré.
    pub async fn voyage_exigences_matrice(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Matrice, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        let etranger =
            crate::voyages_v9::synchroniser_etranger(&mut t, a.etablissement_id, &s).await?;
        if let Some(c) = campagne_de(&mut t, a.etablissement_id, id).await? {
            synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
            recalculer_tous(&mut t, a.etablissement_id, Some(a.user_id), &s).await?;
        } else if etranger {
            recalculer_tous(&mut t, a.etablissement_id, Some(a.user_id), &s).await?;
        }
        let m = matrice_de(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(m)
    }

    /// Aperçu de la relance groupée : combien de comptes recevraient l'avis (calcul serveur).
    pub async fn voyage_relance_apercu(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ApercuRelance, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        garde_participants(&acces)?;
        let (comptes, sans, concernes) = destinataires(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(ApercuRelance {
            destinataires_comptes: comptes.len() as i64,
            destinataires_sans_compte: sans.len() as i64,
            participants_concernes: concernes,
        })
    }

    /// VOY-149 : relance groupée des manquants, après aperçu et confirmation (N3). Au plus une relance manuelle
    /// par 12 heures et par sortie. Les destinataires sont calculés ici, jamais fournis.
    pub async fn voyage_relancer_manquants(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        confirme: bool,
    ) -> Result<ApercuRelance, EntDbError> {
        if !confirme {
            return Err(refus(
                RefusMetier::Invalide,
                "Confirmez la relance après avoir lu l'aperçu.",
            ));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_participants(&acces)?;
        let c = campagne_de(&mut t, a.etablissement_id, id)
            .await?
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "Aucune campagne d'autorisations n'est ouverte pour cette sortie.",
                )
            })?;
        if c.statut != "ouverte" {
            return Err(refus(RefusMetier::Conflit, "La campagne est close."));
        }
        let recente: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sortie_relance
                             WHERE etablissement_id = $1 AND sortie_id = $2 AND seuil = 'manuelle' AND cree_le > now() - interval '12 hours')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if recente {
            return Err(refus(
                RefusMetier::Conflit,
                "Une relance a déjà été envoyée il y a moins de douze heures.",
            ));
        }
        synchroniser(&mut t, a.etablissement_id, &s, &c).await?;
        recalculer_tous(&mut t, a.etablissement_id, Some(a.user_id), &s).await?;
        let r = relancer(
            &mut t,
            a.etablissement_id,
            &s,
            "manuelle",
            false,
            Some(a.user_id),
        )
        .await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some("relance"),
                apres: Some(r.destinataires_comptes.to_string()),
                ..Fait::simple("relance_autorisations")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    /// VOY-172 : relances automatiques J-21, J-10, J-5 pour toutes les sorties de l'établissement dont la
    /// campagne est ouverte. Une relance par seuil et par sortie (idempotent), rattrapage sans rafale. À appeler
    /// une fois par jour (aucun ordonnanceur branché ; la direction peut la déclencher). Retourne le nombre de
    /// comptes notifiés.
    pub async fn voyages_relances_traiter(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sorties: Vec<(SortieLigne, i64)> = {
            let ids: Vec<(Uuid, i64)> = sqlx::query_as(
                "SELECT s.id, ((s.debut AT TIME ZONE 'Europe/Paris')::date - ent_aujourdhui_etab($1))::bigint
                   FROM ent_sortie s JOIN ent_sortie_campagne c ON c.etablissement_id = s.etablissement_id AND c.sortie_id = s.id
                  WHERE s.etablissement_id = $1 AND c.statut = 'ouverte' AND s.etat IN ('ouverte', 'prete')
                  ORDER BY s.debut, s.id FOR UPDATE OF s",
            )
            .bind(etab)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let mut v = Vec::new();
            for (sid, jours) in ids {
                let s: SortieLigne = sqlx::query_as(
                    "SELECT * FROM ent_sortie WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(sid)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
                v.push((s, jours));
            }
            v
        };
        let mut notifies = 0usize;
        for (s, jours) in sorties {
            let deja: Vec<String> = sqlx::query_scalar(
                "SELECT seuil FROM ent_sortie_relance WHERE etablissement_id = $1 AND sortie_id = $2 AND seuil <> 'manuelle'",
            )
            .bind(etab)
            .bind(s.id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let deja: Vec<&str> = deja.iter().map(String::as_str).collect();
            let dus = seuils_dus(jours, &deja);
            if dus.is_empty() {
                continue;
            }
            let c = campagne_de(&mut t, etab, s.id)
                .await?
                .ok_or_else(introuvable)?;
            synchroniser(&mut t, etab, &s, &c).await?;
            recalculer_tous(&mut t, etab, None, &s).await?;
            for (seuil, omise) in dus {
                let r = relancer(&mut t, etab, &s, seuil, omise, None).await?;
                if !omise {
                    notifies += r.destinataires_comptes as usize;
                }
            }
        }
        t.commit().await.map_err(db)?;
        Ok(notifies)
    }
}

// ───────────────────────── Matrice, destinataires, relance ─────────────────────────

async fn matrice_de(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
    acces: &Acces,
) -> Result<Matrice, EntDbError> {
    let direction = acces.a(Action::VoyagesAutoriser);
    let campagne: Option<CampagneVue> = sqlx::query_as(
        "SELECT avec_image, avec_soins, statut, ouverte_le, reference_externe FROM ent_sortie_campagne
          WHERE etablissement_id = $1 AND sortie_id = $2",
    )
    .bind(a.etablissement_id)
    .bind(s.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let participants = crate::voyages_repo::liste_participants(
        conn,
        a,
        s,
        &["inscrit", "pret", "bloque", "parti"],
    )
    .await?;
    let exigences: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT participant_id, code, etat, bloquante FROM ent_sortie_exigence WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY code",
    )
    .bind(a.etablissement_id)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut par_participant: HashMap<Uuid, Vec<CelluleVue>> = HashMap::new();
    for (p, code, etat, bloquante) in exigences {
        // Le désaccord n'est jamais montré à l'organisateur (§21.4) : il voit seulement « bloqué ».
        if code == DESACCORD && !direction {
            continue;
        }
        par_participant.entry(p).or_default().push(CelluleVue {
            code,
            etat,
            bloquante,
        });
    }
    let mut codes: Vec<String> = par_participant
        .values()
        .flatten()
        .map(|c| c.code.clone())
        .collect();
    codes.sort();
    codes.dedup();
    let (mut manquants, mut bloques, mut prets) = (0, 0, 0);
    let mut lignes = Vec::new();
    for p in participants {
        let cellules = par_participant.remove(&p.id).unwrap_or_default();
        let manque = cellules
            .iter()
            .any(|c| c.bloquante && !crate::voyages_exigences::est_satisfaite(&c.etat))
            || p.etat == "bloque";
        match p.etat.as_str() {
            "bloque" => bloques += 1,
            "pret" => prets += 1,
            _ => {}
        }
        if manque {
            manquants += 1;
        }
        lignes.push(LigneMatrice {
            participant_id: p.id,
            nom: p.nom,
            prenom: p.prenom,
            classe: p.classe,
            etat: p.etat,
            cellules,
            manque,
        });
    }
    let reprise: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_sortie_reprise_sejour WHERE etablissement_id = $1 AND sortie_id = $2)",
    )
    .bind(a.etablissement_id)
    .bind(s.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Matrice {
        campagne,
        codes,
        lignes,
        manquants,
        bloques,
        prets,
        reprise,
    })
}

/// Destinataires d'une relance : `(comptes, personnes sans compte, participants concernés)`.
async fn destinataires(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<(Vec<Uuid>, Vec<Uuid>, i64), EntDbError> {
    // Participants dont l'autorisation de participation manque ou est à revoir (jamais un refus : le titulaire a
    // répondu), mineurs ou majeurs.
    let concernes: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
        "SELECT sp.id, sp.eleve_id, COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
           FROM ent_sortie_exigence x
           JOIN ent_sortie_participant sp ON sp.etablissement_id = x.etablissement_id AND sp.id = x.participant_id
           JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
          WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND x.code = $3 AND x.etat IN ('attendue', 'a_revoir')
            AND sp.etat IN ('inscrit', 'pret', 'bloque')",
    )
    .bind(etab)
    .bind(sortie)
    .bind(AUTORISATION)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut comptes: HashSet<Uuid> = HashSet::new();
    let mut sans: HashSet<Uuid> = HashSet::new();
    for (_, eleve, majeur) in &concernes {
        if *majeur {
            // Un élève majeur reçoit lui-même l'avis ; ses parents ne sont pas relancés à sa place (CV-07).
            let u: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            if let Some(u) = u {
                comptes.insert(u);
            }
            continue;
        }
        let titulaires: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT personne_id, user_id FROM ent_eleve_lien_activites_sollicitable
              WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (personne, user) in titulaires {
            match user {
                Some(u) => {
                    comptes.insert(u);
                }
                None => {
                    sans.insert(personne);
                }
            }
        }
    }
    let mut comptes: Vec<Uuid> = comptes.into_iter().collect();
    comptes.sort();
    let mut sans: Vec<Uuid> = sans.into_iter().collect();
    sans.sort();
    Ok((comptes, sans, concernes.len() as i64))
}

/// Enregistre la relance (ajout seul) puis notifie les comptes (sauf si `omise`).
async fn relancer(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
    seuil: &str,
    omise: bool,
    acteur: Option<Uuid>,
) -> Result<ApercuRelance, EntDbError> {
    let (comptes, sans, concernes) = destinataires(conn, etab, s.id).await?;
    let (nc, ns) = if omise {
        (0, 0)
    } else {
        (comptes.len() as i32, sans.len() as i32)
    };
    let relance = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_sortie_relance (id, etablissement_id, sortie_id, seuil, omise, destinataires_comptes, destinataires_sans_compte, acteur_user_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(relance)
    .bind(etab)
    .bind(s.id)
    .bind(seuil)
    .bind(omise)
    .bind(nc)
    .bind(ns)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if !omise {
        // Texte FIXE : ni nom d'élève, ni motif ; la plage calme et les canaux suivent les préférences de la
        // personne (socle 8).
        let titre = "Autorisation à signer";
        let corps = format!("L'autorisation de participation à « {} » n'a pas encore été signée. Ouvrez-la dans votre espace pour la signer.", s.titre);
        for u in &comptes {
            notifier_personne(
                conn,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: *u,
                    kind: "voyages_autorisation_relance",
                    titre,
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: relance,
                    cle_dedup: format!("relance:{relance}:{u}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                relance,
                Utc::now(),
            )
            .await?;
        }
    }
    Ok(ApercuRelance {
        destinataires_comptes: i64::from(nc),
        destinataires_sans_compte: i64::from(ns),
        participants_concernes: concernes,
    })
}
