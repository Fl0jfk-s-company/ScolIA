//! Paiements, lot P1d : règlements au guichet, imputation désignée, reçus et quittances **stockés**, chèques en série,
//! annulation par contre-passation (`25_PAIEMENTS.md` §8, §15 ; PAY-153, PAY-163, PAY-165, PAY-219 ; R-P3, R-P11, R-P18 ;
//! migration 5503).
//!
//! | Commande / lecture                    | Effet                                                                              |
//! |---------------------------------------|------------------------------------------------------------------------------------|
//! | `encaisser_for_actor` (PAY-153)       | règlement sous verrou du compte, imputation (désignée, puis plus anciennes), reçu et quittances |
//! | `encaisser_serie_for_actor`           | chèques en série : total contrôlé contre le bordereau, les lignes refusées vont en exceptions |
//! | `annuler_reglement_for_actor` (PAY-163) | contre-passation motivée ; erreur de saisie avant la remise, chèque impayé après    |
//! | `reglements_for_actor`                | liste des règlements (d'un foyer ou récents) avec leur reçu, leur état                |
//! | `recu_for_actor`, `recus_reglement_for_actor` | un reçu ou une quittance tel que stocké, sa conformité (PAY-165)           |
//! | `mes_recus` (famille)                 | les reçus des seuls comptes dont la personne est payeuse                              |
//!
//! Garanties : **tout dans une transaction** sous le verrou du foyer (deux guichets simultanés ne dépassent jamais le dû) ; un
//! reçu et une quittance sont **immuables** (déclencheur de 5503), numérotés, scellés par une empreinte SHA-256 de leur
//! contenu ; une quittance se corrige par une **pièce d'annulation**, jamais par modification ; un règlement remis en banque
//! ne s'annule plus : c'est un chèque impayé (R-transaction du guichet). Aucun montant dans les événements.
//!
//! Limite assumée : la file d'exceptions d'une saisie en série est rendue à l'appelant, elle n'est pas conservée côté serveur.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::finances::{ImputationDto, ReglementBody, ReglementDto};
use ent_types::paiements_reglement::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::BTreeSet;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, facture_row, foyer_existe, introuvable, invalide, notifier_payeurs,
    opt_texte, prochain_numero, publier_finance, verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Clé d'idempotence facultative : 8 à 100 caractères visibles.
pub(crate) fn cle_valide(c: &Option<String>) -> Result<Option<String>, EntDbError> {
    match c.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(k) if (8..=100).contains(&k.chars().count()) && k.chars().all(|c| !c.is_control()) => {
            Ok(Some(k.to_string()))
        }
        Some(_) => Err(invalide("clé d'idempotence : 8 à 100 caractères")),
    }
}

/// Nombre de chèques d'une saisie en série.
pub const SERIE_MAX: usize = 200;

/// Contenu scellé d'un reçu : tout ce qui fait foi, rien d'autre.
struct Contenu<'a> {
    nature: &'a str,
    numero: &'a str,
    foyer_id: Uuid,
    reglement_id: Uuid,
    facture_id: Option<Uuid>,
    montant_centimes: i64,
    moyen: &'a str,
    date_effet: NaiveDate,
    payeur_libelle: Option<&'a str>,
    reference: Option<&'a str>,
    recu_annule_id: Option<Uuid>,
    lignes: &'a [LigneRecuDto],
}

/// Empreinte SHA-256 (hexadécimale) du contenu canonique d'un reçu : même contenu, même empreinte (PAY-165).
fn empreinte(c: &Contenu<'_>) -> String {
    let mut s = format!(
        "scolia-recu-v1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        c.nature,
        c.numero,
        c.foyer_id,
        c.reglement_id,
        c.facture_id.map(|u| u.to_string()).unwrap_or_default(),
        c.montant_centimes,
        c.moyen,
        c.date_effet,
        c.payeur_libelle.unwrap_or(""),
        c.reference.unwrap_or(""),
        c.recu_annule_id.map(|u| u.to_string()).unwrap_or_default(),
    );
    for l in c.lignes {
        s.push_str(&format!(
            "|{}:{}:{}:{}:{}",
            l.rang, l.facture_id, l.facture_numero, l.montant_centimes, l.reste_apres_centimes
        ));
    }
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(sqlx::FromRow)]
struct LigneRecu {
    id: Uuid,
    numero: String,
    nature: String,
    foyer_id: Uuid,
    reglement_id: Uuid,
    facture_id: Option<Uuid>,
    montant_centimes: i64,
    moyen: String,
    date_effet: NaiveDate,
    payeur_libelle: Option<String>,
    reference: Option<String>,
    recu_annule_id: Option<Uuid>,
    empreinte: String,
    emis_le: DateTime<Utc>,
}

const SELECT_RECU: &str = "SELECT id, numero, nature, foyer_id, reglement_id, facture_id, montant_centimes, moyen, date_effet,
        payeur_libelle, reference, recu_annule_id, empreinte, emis_le FROM ent_fin_recu";

async fn recu_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneRecu,
) -> Result<RecuDto, EntDbError> {
    let lignes: Vec<(i16, Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT rang, facture_id, facture_numero, montant_centimes, reste_apres_centimes FROM ent_fin_recu_ligne
          WHERE etablissement_id = $1 AND recu_id = $2 ORDER BY rang",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let lignes: Vec<LigneRecuDto> = lignes
        .into_iter()
        .map(|x| LigneRecuDto {
            rang: x.0,
            facture_id: x.1,
            facture_numero: x.2,
            montant_centimes: x.3,
            reste_apres_centimes: x.4,
        })
        .collect();
    let recalculee = empreinte(&Contenu {
        nature: &l.nature,
        numero: &l.numero,
        foyer_id: l.foyer_id,
        reglement_id: l.reglement_id,
        facture_id: l.facture_id,
        montant_centimes: l.montant_centimes,
        moyen: &l.moyen,
        date_effet: l.date_effet,
        payeur_libelle: l.payeur_libelle.as_deref(),
        reference: l.reference.as_deref(),
        recu_annule_id: l.recu_annule_id,
        lignes: &lignes,
    });
    Ok(RecuDto {
        id: l.id,
        numero: l.numero,
        nature: l.nature,
        foyer_id: l.foyer_id,
        reglement_id: l.reglement_id,
        facture_id: l.facture_id,
        montant_centimes: l.montant_centimes,
        moyen: l.moyen,
        date_effet: l.date_effet,
        payeur_libelle: l.payeur_libelle,
        reference: l.reference,
        recu_annule_id: l.recu_annule_id,
        conforme: recalculee == l.empreinte,
        empreinte: l.empreinte,
        emis_le: l.emis_le,
        lignes,
    })
}

async fn recu_par_id(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<RecuDto, EntDbError> {
    let l: LigneRecu = sqlx::query_as(&format!(
        "{SELECT_RECU} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    recu_dto(conn, etab, l).await
}

const CLE_DEJA_PRISE: &str = "cette clé d'envoi a déjà servi pour un autre règlement : vérifier la liste des règlements avant de recommencer";

/// Le règlement que cette clé d'envoi a déjà enregistré, si le contenu est le même ; contenu différent ou règlement annulé : refus.
async fn reglement_deja_envoye(
    conn: &mut PgConnection,
    etab: Uuid,
    cle: &str,
    b: &EncaisserBody,
    reference: Option<&str>,
    payeur: Option<&str>,
) -> Result<Option<EncaissementDto>, EntDbError> {
    type Ligne = (
        Uuid,
        Uuid,
        i64,
        String,
        Option<String>,
        NaiveDate,
        i64,
        bool,
    );
    let r: Option<Ligne> = sqlx::query_as(
        "SELECT r.id, r.foyer_id, r.montant_centimes, r.moyen, r.reference, r.recu_le, r.non_impute_centimes,
                EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)
           FROM ent_fin_reglement r WHERE r.etablissement_id = $1 AND r.cle_idempotence = $2",
    )
    .bind(etab)
    .bind(cle)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((
        id,
        foyer_id,
        montant_centimes,
        moyen,
        ref_existante,
        recu_le,
        non_impute_centimes,
        annule,
    )) = r
    else {
        return Ok(None);
    };
    let imputations: Vec<ImputationDto> = sqlx::query_as::<_, (Uuid, String, i64, Option<String>)>(
        "SELECT e.facture_id, f.numero, e.montant_centimes,
                (SELECT x.code FROM ent_fin_lettrage x WHERE x.etablissement_id = e.etablissement_id AND x.piece = 'encaissement'
                    AND x.piece_id = e.id AND x.facture_id = e.facture_id)
           FROM ent_fac_encaissement e JOIN ent_fac_facture f ON f.id = e.facture_id
          WHERE e.etablissement_id = $1 AND e.reglement_id = $2 AND e.contre_passe_id IS NULL ORDER BY e.created_at, e.id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|x| ImputationDto { facture_id: x.0, facture_numero: x.1, montant_centimes: x.2, lettrage: x.3 })
    .collect();
    let designees = b.imputations.as_deref().unwrap_or_default();
    let designees_tenues = designees.iter().all(|d| {
        imputations
            .iter()
            .any(|i| i.facture_id == d.facture_id && i.montant_centimes >= d.montant_centimes)
    });
    if foyer_id != b.foyer_id
        || montant_centimes != b.montant_centimes
        || moyen != b.moyen
        || ref_existante.as_deref() != reference
        || b.recu_le.is_some_and(|j| j != recu_le)
        || !designees_tenues
    {
        return Err(conflit(CLE_DEJA_PRISE));
    }
    if annule {
        return Err(conflit(
            "ce règlement a été enregistré puis annulé : recommencer la saisie",
        ));
    }
    let lignes: Vec<LigneRecu> = sqlx::query_as(&format!(
        "{SELECT_RECU} WHERE etablissement_id = $1 AND reglement_id = $2 AND nature IN ('recu', 'quittance') ORDER BY emis_le, numero"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut recu = None;
    let mut quittances = Vec::new();
    for l in lignes {
        let d = recu_dto(&mut *conn, etab, l).await?;
        if d.nature == "recu" {
            recu = Some(d);
        } else {
            quittances.push(d);
        }
    }
    let recu = recu.ok_or_else(introuvable)?;
    if recu.payeur_libelle.as_deref() != payeur {
        return Err(conflit(CLE_DEJA_PRISE));
    }
    Ok(Some(EncaissementDto {
        reglement_id: id,
        foyer_id,
        montant_centimes,
        moyen,
        recu_le,
        non_impute_centimes,
        imputations,
        recu,
        quittances,
    }))
}

struct NouveauRecu<'a> {
    nature: &'a str,
    foyer_id: Uuid,
    reglement_id: Uuid,
    facture_id: Option<Uuid>,
    montant_centimes: i64,
    moyen: &'a str,
    date_effet: NaiveDate,
    payeur_libelle: Option<&'a str>,
    reference: Option<&'a str>,
    recu_annule_id: Option<Uuid>,
    lignes: Vec<LigneRecuDto>,
}

/// Écrit un reçu, une quittance ou une pièce d'annulation : numéro, lignes et empreinte, d'un seul tenant.
async fn emettre(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    n: NouveauRecu<'_>,
) -> Result<RecuDto, EntDbError> {
    let (cle, prefixe) = match n.nature {
        "recu" => ("recu", 'R'),
        "quittance" => ("quittance", 'Q'),
        _ => ("annulation_recu", 'A'),
    };
    let numero = format!("{prefixe}{:06}", prochain_numero(conn, etab, cle).await?);
    let sceau = empreinte(&Contenu {
        nature: n.nature,
        numero: &numero,
        foyer_id: n.foyer_id,
        reglement_id: n.reglement_id,
        facture_id: n.facture_id,
        montant_centimes: n.montant_centimes,
        moyen: n.moyen,
        date_effet: n.date_effet,
        payeur_libelle: n.payeur_libelle,
        reference: n.reference,
        recu_annule_id: n.recu_annule_id,
        lignes: &n.lignes,
    });
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fin_recu (id, etablissement_id, foyer_id, reglement_id, facture_id, nature, numero, montant_centimes, moyen,
                date_effet, payeur_libelle, reference, recu_annule_id, empreinte, emis_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
    )
    .bind(id)
    .bind(etab)
    .bind(n.foyer_id)
    .bind(n.reglement_id)
    .bind(n.facture_id)
    .bind(n.nature)
    .bind(&numero)
    .bind(n.montant_centimes)
    .bind(n.moyen)
    .bind(n.date_effet)
    .bind(n.payeur_libelle)
    .bind(n.reference)
    .bind(n.recu_annule_id)
    .bind(&sceau)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for l in &n.lignes {
        sqlx::query(
            "INSERT INTO ent_fin_recu_ligne (id, etablissement_id, recu_id, rang, facture_id, facture_numero, montant_centimes,
                    reste_apres_centimes) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(l.rang)
        .bind(l.facture_id)
        .bind(&l.facture_numero)
        .bind(l.montant_centimes)
        .bind(l.reste_apres_centimes)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    recu_par_id(conn, etab, id).await
}

/// Répartition d'un règlement : d'abord les pièces désignées, puis les plus anciennes (PAY-153, PAY-219). Pure : ne touche pas
/// la base. `factures` est trié de la plus ancienne à la plus récente ; chaque entrée est `(id, reste dû)`.
pub fn repartir(
    montant: i64,
    factures: &[(Uuid, i64)],
    designees: &[ImputationDemandee],
) -> Result<Vec<(Uuid, i64)>, &'static str> {
    let mut vues = BTreeSet::new();
    let mut parts: Vec<(Uuid, i64)> = Vec::new();
    let mut total = 0_i64;
    for d in designees {
        if d.montant_centimes <= 0 {
            return Err("une part désignée est strictement positive");
        }
        if !vues.insert(d.facture_id) {
            return Err("une pièce n'est désignée qu'une fois");
        }
        let Some(&(_, reste)) = factures.iter().find(|f| f.0 == d.facture_id) else {
            return Err("pièce désignée inconnue de ce compte, ou déjà soldée");
        };
        if d.montant_centimes > reste {
            return Err("une part désignée dépasse le reste dû de la pièce");
        }
        total += d.montant_centimes;
        parts.push((d.facture_id, d.montant_centimes));
    }
    if total > montant {
        return Err("les parts désignées dépassent le montant du règlement");
    }
    let mut restant = montant - total;
    for &(id, reste) in factures {
        if restant == 0 {
            break;
        }
        let deja = parts.iter().find(|p| p.0 == id).map_or(0, |p| p.1);
        let part = (reste - deja).min(restant);
        if part <= 0 {
            continue;
        }
        match parts.iter_mut().find(|p| p.0 == id) {
            Some(p) => p.1 += part,
            None => parts.push((id, part)),
        }
        restant -= part;
    }
    Ok(parts)
}

fn moyen_valide(m: &str) -> bool {
    ["especes", "cheque", "virement", "cb", "autre"].contains(&m)
}

type LigneReglement = (
    Uuid,
    Uuid,
    Option<String>,
    i64,
    String,
    Option<String>,
    NaiveDate,
    i64,
    Option<Uuid>,
    Option<String>,
    bool,
    Option<String>,
);

const SELECT_REGLEMENT: &str = "SELECT r.id, r.foyer_id, fo.libelle, r.montant_centimes, r.moyen, r.reference, r.recu_le, r.non_impute_centimes,
                        rc.id, rc.numero,
                        (EXISTS (SELECT 1 FROM ent_fin_remise_ligne l WHERE l.etablissement_id = r.etablissement_id AND l.reglement_id = r.id)
                         OR EXISTS (SELECT 1 FROM ent_fin_caisse_mouvement m WHERE m.etablissement_id = r.etablissement_id
                                       AND m.reglement_id = r.id AND m.nature = 'encaissement')),
                        a.nature
                   FROM ent_fin_reglement r
                   LEFT JOIN ent_foyer fo ON fo.id = r.foyer_id AND fo.etablissement_id = r.etablissement_id
                   LEFT JOIN ent_fin_recu rc ON rc.etablissement_id = r.etablissement_id AND rc.reglement_id = r.id AND rc.nature = 'recu'
                   LEFT JOIN ent_fin_reglement_annulation a ON a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id";

fn reglement_liste_dto(r: LigneReglement) -> ReglementListeDto {
    ReglementListeDto {
        id: r.0,
        foyer_id: r.1,
        foyer: r
            .2
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Foyer {}", &r.1.simple().to_string()[..8])),
        montant_centimes: r.3,
        moyen: r.4,
        reference: r.5,
        recu_le: r.6,
        non_impute_centimes: r.7,
        recu_id: r.8,
        recu_numero: r.9,
        remis: r.10,
        annule: r.11,
    }
}

/// R-P29 / R-F35 (PAY-239) : aucun personnel ne traite son propre compte ni celui d'un proche déclaré — un compte qu'il paie
/// (quel que soit celui de ses comptes), ou le compte d'un enfant dont il est responsable. La direction ou un collègue s'en charge.
pub(crate) async fn exiger_compte_d_un_tiers(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
) -> Result<(), EntDbError> {
    let comptes = crate::individu::comptes_de(conn, etab, actor).await?;
    let (mut a_soi,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_payeur_compte p
                         WHERE p.etablissement_id = $1 AND p.foyer_id = $3
                           AND (p.user_id = ANY($2) OR p.eleve_id IN (SELECT l.eleve_id FROM ent_eleve_lien l
                                 WHERE l.etablissement_id = $1 AND l.user_id = ANY($2) AND l.suspendu_le IS NULL)))",
    )
    .bind(etab)
    .bind(&comptes)
    .bind(foyer)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    for u in &comptes {
        a_soi = a_soi
            || crate::facturation_comptes::foyers_eleve_majeur_payeur(conn, etab, *u)
                .await?
                .contains(&foyer);
    }
    if a_soi {
        return Err(conflit(COMPTE_PROPRE));
    }
    Ok(())
}

/// Même interdiction, pour un geste posé sur un élève (réduction) : son enfant, ou un élève dont il paie le compte.
pub(crate) async fn exiger_eleve_d_un_tiers(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let comptes = crate::individu::comptes_de(conn, etab, actor).await?;
    let (a_soi,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.eleve_id = $3
                           AND l.user_id = ANY($2) AND l.suspendu_le IS NULL)
             OR EXISTS (SELECT 1 FROM ent_fin_payeur_compte p WHERE p.etablissement_id = $1 AND p.eleve_id = $3 AND p.user_id = ANY($2))",
    )
    .bind(etab)
    .bind(&comptes)
    .bind(eleve)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if a_soi {
        return Err(conflit(COMPTE_PROPRE));
    }
    Ok(())
}

pub(crate) const COMPTE_PROPRE: &str =
    "c'est votre compte ou celui d'un proche : la direction ou un collègue doit s'en charger";

impl PgEnt {
    async fn paiements_exiger(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, actor, role, a).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Lire les paiements : `paiements.lire` (comptabilité, direction) pour tout l'établissement ; au guichet, seulement le compte que
    /// la même personne vient d'ouvrir par la vue guichet (preuve d'identité, quota, journal), pendant deux heures.
    pub(crate) async fn exiger_lecture_paiements(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::PaiementsLire)
            .await?
        {
            return Ok(());
        }
        let Some(foyer) = foyer else {
            return Err(EntDbError::Forbidden);
        };
        if !self
            .a_action_etablissement(etab, actor, role, Action::PaiementsEncaisser)
            .await?
            && !self
                .a_action_etablissement(etab, actor, role, Action::PaiementsAttestation)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = self.fin_tx(etab).await?;
        let (ouvert,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_journal j JOIN ent_fin_compte c ON c.etablissement_id = j.etablissement_id AND c.id = j.compte_id
                             WHERE j.etablissement_id = $1 AND j.acteur_user_id = $2 AND j.action = 'guichet.consulter'
                               AND j.le > now() - interval '2 hours' AND c.foyer_id = $3)",
        )
        .bind(etab)
        .bind(actor)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if ouvert {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PAY-153 : enregistre un règlement dans **une transaction** sous le verrou du foyer, l'impute, émet son reçu et la quittance de
    /// chaque pièce qu'il solde. Chemin unique : l'ancienne route `/finances/reglements` passe aussi par ici.
    pub async fn encaisser_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EncaisserBody,
    ) -> Result<EncaissementDto, EntDbError> {
        self.paiements_exiger(etab, actor, role, Action::PaiementsEncaisser)
            .await?;
        self.encaisser_apres_droit(etab, actor, role, b).await
    }

    pub(crate) async fn encaisser_apres_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EncaisserBody,
    ) -> Result<EncaissementDto, EntDbError> {
        Ok(self.encaisser_ou_relire(etab, actor, role, b).await?.0)
    }

    /// Enregistre le règlement, ou rend celui que la même clé d'envoi a déjà enregistré (`true`).
    async fn encaisser_ou_relire(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EncaisserBody,
    ) -> Result<(EncaissementDto, bool), EntDbError> {
        if !moyen_valide(&b.moyen) {
            return Err(invalide("moyen : especes, cheque, virement, cb, autre"));
        }
        if !(1..=100_000_000).contains(&b.montant_centimes) {
            return Err(invalide("montant entre 0,01 € et 1 000 000 €"));
        }
        let recu_le = b.recu_le.unwrap_or_else(aujourd_hui);
        if recu_le > aujourd_hui() {
            return Err(invalide("date de réception dans le futur"));
        }
        let reference = opt_texte(&b.reference, 80)?;
        let payeur = opt_texte(&b.payeur_libelle, 120)?;
        let designees = b.imputations.clone().unwrap_or_default();
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, b.foyer_id).await?;
        exiger_compte_d_un_tiers(&mut tx, etab, actor, b.foyer_id).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let cle = cle_valide(&b.cle_idempotence)?;
        if let Some(c) = &cle {
            if let Some(deja) =
                reglement_deja_envoye(&mut tx, etab, c, b, reference.as_deref(), payeur.as_deref())
                    .await?
            {
                tx.commit().await.map_err(db)?;
                return Ok((deja, true));
            }
        }
        // R-P18 (D. 112-3) : espèces ≤ 1 000 € par foyer et par jour, cumul compris (fractionnement artificiel interdit). Sous le
        // verrou du foyer : deux guichets simultanés ne dépassent pas. Un règlement annulé ne compte plus.
        if b.moyen == "especes" {
            let deja = crate::paiements_caisse::especes_du_jour(&mut tx, etab, b.foyer_id, recu_le)
                .await?;
            if !crate::paiements_caisse::especes_dans_le_plafond(deja, b.montant_centimes) {
                return Err(invalide(crate::paiements_caisse::HORS_PLAFOND_ESPECES));
            }
            // Et le total saisi aujourd'hui, quelle que soit la date de réception déclarée (date passée libre).
            let saisi =
                crate::paiements_caisse::especes_saisies_aujourd_hui(&mut tx, etab, b.foyer_id)
                    .await?;
            if !crate::paiements_caisse::especes_dans_le_plafond(saisi, b.montant_centimes) {
                return Err(invalide(crate::paiements_caisse::HORS_PLAFOND_ESPECES));
            }
        }
        let factures: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise'
               AND f.type_piece = 'facture' ORDER BY f.emise_at, f.created_at"
        ))
        .bind(etab)
        .bind(b.foyer_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let restes: Vec<(Uuid, i64)> = factures
            .iter()
            .map(|f| (f.id, f.reste()))
            .filter(|x| x.1 > 0)
            .collect();
        let parts = repartir(b.montant_centimes, &restes, &designees).map_err(invalide)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_reglement (id, etablissement_id, foyer_id, montant_centimes, moyen, reference, recu_le,
                    non_impute_centimes, created_by, cle_idempotence) VALUES ($1, $2, $3, $4, $5, $6, $7, 0, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(b.montant_centimes)
        .bind(&b.moyen)
        .bind(&reference)
        .bind(recu_le)
        .bind(actor)
        .bind(&cle)
        .execute(&mut *tx)
        .await
        .map_err(|e| if crate::finances::est_doublon(&e) { conflit(CLE_DEJA_PRISE) } else { db(e) })?;
        let mut imputations = Vec::new();
        let mut lignes = Vec::new();
        let mut soldees: Vec<(Uuid, String, i64)> = Vec::new();
        let mut impute = 0_i64;
        for (fid, part) in parts {
            let f = factures
                .iter()
                .find(|f| f.id == fid)
                .ok_or_else(introuvable)?;
            let (_, code) = crate::finances_sepa::encaisser_tx(
                &mut tx,
                etab,
                fid,
                part,
                &b.moyen,
                reference.as_deref(),
                recu_le,
                Some(id),
                Some(actor),
            )
            .await?;
            impute += part;
            let reste_apres = f.reste() - part;
            if reste_apres == 0 {
                soldees.push((fid, f.numero.clone(), part));
            }
            imputations.push(ImputationDto {
                facture_id: fid,
                facture_numero: f.numero.clone(),
                montant_centimes: part,
                lettrage: code,
            });
            lignes.push(LigneRecuDto {
                rang: i16::try_from(lignes.len() + 1)
                    .map_err(|_| invalide("trop de pièces imputées"))?,
                facture_id: fid,
                facture_numero: f.numero.clone(),
                montant_centimes: part,
                reste_apres_centimes: reste_apres,
            });
        }
        let non_impute = b.montant_centimes - impute;
        sqlx::query("UPDATE ent_fin_reglement SET non_impute_centimes = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(non_impute)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let recu = emettre(
            &mut tx,
            etab,
            actor,
            NouveauRecu {
                nature: "recu",
                foyer_id: b.foyer_id,
                reglement_id: id,
                facture_id: None,
                montant_centimes: b.montant_centimes,
                moyen: &b.moyen,
                date_effet: recu_le,
                payeur_libelle: payeur.as_deref(),
                reference: reference.as_deref(),
                recu_annule_id: None,
                lignes: lignes.clone(),
            },
        )
        .await?;
        let mut quittances = Vec::new();
        for (fid, numero, part) in soldees {
            quittances.push(
                emettre(
                    &mut tx,
                    etab,
                    actor,
                    NouveauRecu {
                        nature: "quittance",
                        foyer_id: b.foyer_id,
                        reglement_id: id,
                        facture_id: Some(fid),
                        montant_centimes: part,
                        moyen: &b.moyen,
                        date_effet: recu_le,
                        payeur_libelle: payeur.as_deref(),
                        reference: reference.as_deref(),
                        recu_annule_id: None,
                        lignes: vec![LigneRecuDto {
                            rang: 1,
                            facture_id: fid,
                            facture_numero: numero,
                            montant_centimes: part,
                            reste_apres_centimes: 0,
                        }],
                    },
                )
                .await?,
            );
        }
        let evt_reglement = publier_finance(
            &mut tx,
            etab,
            types::FAC_REGLEMENT,
            AggregateKind::Facture,
            b.foyer_id,
            None,
            json!({ "reglement_id": id, "foyer_id": b.foyer_id, "montant_centimes": b.montant_centimes,
                    "moyen": b.moyen, "impute_centimes": impute }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        // Reçu : le payeur est prévenu que son règlement est enregistré (ENT, e-mail et push neutres, sans montant).
        notifier_payeurs(
            &mut tx,
            etab,
            b.foyer_id,
            evt_reglement.id,
            "fin.recu",
            "Paiement reçu",
            "Votre paiement a bien été enregistré. Il figure dans vos factures.",
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "reglement.enregistrer",
                "reglement",
            )
            .objet(id)
            .foyer(b.foyer_id)
            .montant(b.montant_centimes)
            .detail(&format!("règlement {} ; reçu {}", b.moyen, recu.numero)),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let dto = EncaissementDto {
            reglement_id: id,
            foyer_id: b.foyer_id,
            montant_centimes: b.montant_centimes,
            moyen: b.moyen.clone(),
            recu_le,
            non_impute_centimes: non_impute,
            imputations,
            recu,
            quittances,
        };
        Ok((dto, false))
    }

    /// Ancienne route `/finances/reglements` (droit `facturation.gerer`) : même chemin, imputation sur les plus anciennes.
    pub async fn enregistrer_reglement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglementBody,
    ) -> Result<ReglementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        self.fin_exiger(etab, actor, role, Action::PaiementsEncaisser)
            .await?;
        let e = self
            .encaisser_apres_droit(
                etab,
                actor,
                role,
                &EncaisserBody {
                    foyer_id: b.foyer_id,
                    moyen: b.moyen.clone(),
                    montant_centimes: b.montant_centimes,
                    recu_le: b.recu_le,
                    reference: b.reference.clone(),
                    payeur_libelle: None,
                    imputations: None,
                    cle_idempotence: None,
                },
            )
            .await?;
        Ok(ReglementDto {
            id: e.reglement_id,
            foyer_id: e.foyer_id,
            montant_centimes: e.montant_centimes,
            moyen: e.moyen,
            reference: e.recu.reference,
            recu_le: e.recu_le,
            non_impute_centimes: e.non_impute_centimes,
            imputations: e.imputations,
        })
    }

    /// Chèques en série (septembre) : le total saisi doit être celui du bordereau, sinon rien n'est écrit. Chaque chèque est ensuite
    /// enregistré seul ; ceux qui sont refusés (foyer inconnu, montant) vont dans les exceptions sans arrêter les autres. Avec une clé
    /// d'envoi, un nouvel essai rend les chèques déjà enregistrés (`deja`) au lieu de les doubler.
    pub async fn encaisser_serie_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SerieBody,
    ) -> Result<SerieDto, EntDbError> {
        self.paiements_exiger(etab, actor, role, Action::PaiementsEncaisser)
            .await?;
        if b.lignes.is_empty() || b.lignes.len() > SERIE_MAX {
            return Err(invalide("une saisie en série compte de 1 à 200 chèques"));
        }
        if b.lignes.iter().any(|l| l.montant_centimes <= 0) {
            return Err(invalide("chaque chèque a un montant strictement positif"));
        }
        let total: i64 = b.lignes.iter().map(|l| l.montant_centimes).sum();
        if total != b.total_bordereau_centimes {
            return Err(invalide("le total des chèques saisis n'est pas celui du bordereau : rien n'a été enregistré"));
        }
        let cle = cle_valide(&b.cle_idempotence)?;
        if cle.as_ref().is_some_and(|c| c.chars().count() > 90) {
            return Err(invalide(
                "clé d'idempotence d'une série : 8 à 90 caractères",
            ));
        }
        let mut enregistres = Vec::new();
        let mut exceptions = Vec::new();
        let mut somme = 0_i64;
        for (i, l) in b.lignes.iter().enumerate() {
            let rang = i32::try_from(i + 1).unwrap_or(i32::MAX);
            let r = self
                .encaisser_ou_relire(
                    etab,
                    actor,
                    role,
                    &EncaisserBody {
                        foyer_id: l.foyer_id,
                        moyen: "cheque".into(),
                        montant_centimes: l.montant_centimes,
                        recu_le: b.recu_le,
                        reference: l.reference.clone(),
                        payeur_libelle: l.payeur_libelle.clone(),
                        imputations: None,
                        cle_idempotence: cle.as_ref().map(|c| format!("{c}-{rang}")),
                    },
                )
                .await;
            match r {
                Ok((e, deja)) => {
                    somme += e.montant_centimes;
                    enregistres.push(SerieEnregistreeDto {
                        rang,
                        reglement_id: e.reglement_id,
                        recu_numero: e.recu.numero,
                        montant_centimes: e.montant_centimes,
                        non_impute_centimes: e.non_impute_centimes,
                        deja,
                    });
                }
                Err(EntDbError::SaisieInvalide(m) | EntDbError::ConflitDossier(m)) => exceptions
                    .push(SerieExceptionDto {
                        rang,
                        foyer_id: l.foyer_id,
                        montant_centimes: l.montant_centimes,
                        motif: m.to_string(),
                    }),
                Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => {
                    exceptions.push(SerieExceptionDto {
                        rang,
                        foyer_id: l.foyer_id,
                        montant_centimes: l.montant_centimes,
                        motif: "compte payeur introuvable".into(),
                    })
                }
                Err(e) => return Err(e),
            }
        }
        Ok(SerieDto {
            total_bordereau_centimes: b.total_bordereau_centimes,
            total_enregistre_centimes: somme,
            enregistres,
            exceptions,
        })
    }

    /// PAY-163 : annule un règlement par contre-passation de ses encaissements (nouvelles lignes négatives, jamais de suppression),
    /// rouvre les pièces qu'il avait soldées, et émet la pièce d'annulation du reçu et de chaque quittance.
    pub async fn annuler_reglement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reglement: Uuid,
        b: &AnnulerReglementBody,
    ) -> Result<AnnulationDto, EntDbError> {
        self.paiements_exiger(etab, actor, role, Action::PaiementsAnnuler)
            .await?;
        if !["erreur_saisie", "cheque_impaye"].contains(&b.nature.as_str()) {
            return Err(invalide("nature : erreur_saisie ou cheque_impaye"));
        }
        let motif = b.motif.trim().to_string();
        if !(5..=500).contains(&motif.chars().count()) {
            return Err(invalide("motif de 5 à 500 caractères requis"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(Uuid, String, i64, NaiveDate, Option<String>, Option<Uuid>, bool)> = sqlx::query_as(
            "SELECT foyer_id, moyen, montant_centimes, recu_le, reference, created_by,
                    (created_at AT TIME ZONE 'Europe/Paris')::DATE < (now() AT TIME ZONE 'Europe/Paris')::DATE FROM ent_fin_reglement
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(reglement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (foyer, moyen, montant, recu_le, reference, encaisse_par, jour_passe) =
            r.ok_or_else(introuvable)?;
        exiger_compte_d_un_tiers(&mut tx, etab, actor, foyer).await?;
        verrou_foyer(&mut tx, etab, foyer).await?;
        let (annule,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation WHERE etablissement_id = $1 AND reglement_id = $2)",
        )
        .bind(etab)
        .bind(reglement)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if annule {
            return Err(conflit("ce règlement est déjà annulé"));
        }
        let (en_remise,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_remise_ligne WHERE etablissement_id = $1 AND reglement_id = $2)
                 OR EXISTS (SELECT 1 FROM ent_fin_caisse_mouvement m WHERE m.etablissement_id = $1 AND m.reglement_id = $2
                    AND m.nature = 'encaissement'
                    AND NOT EXISTS (SELECT 1 FROM ent_fin_caisse_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id))",
        )
        .bind(etab)
        .bind(reglement)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        match (b.nature.as_str(), en_remise) {
            ("erreur_saisie", true) => {
                return Err(conflit(
                    "ce règlement est remis en banque ou entré en caisse : enregistrer un chèque impayé, ou contre-passer d'abord le mouvement de caisse",
                ))
            }
            ("cheque_impaye", false) => return Err(conflit("ce chèque n'a pas été remis en banque : annuler pour erreur de saisie")),
            ("cheque_impaye", true) if moyen != "cheque" => return Err(invalide("seul un chèque peut être impayé")),
            _ => {}
        }
        // Espèces : celui qui a encaissé corrige sa faute de frappe le jour même ; ensuite, une autre personne annule.
        if moyen == "especes"
            && jour_passe
            && crate::individu::meme_individu_opt(&mut tx, etab, encaisse_par, actor).await?
        {
            return Err(conflit(
                "des espèces encaissées un autre jour ne s'annulent pas par la personne qui les a reçues : une autre personne habilitée le fait",
            ));
        }
        // Le reçu à annuler : celui du règlement (reconstitué si le règlement date d'avant P1d).
        let existant: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_recu WHERE etablissement_id = $1 AND reglement_id = $2 AND nature = 'recu'",
        )
        .bind(etab)
        .bind(reglement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let encaissements: Vec<(Uuid, Uuid, i64, String)> = sqlx::query_as(
            "SELECT e.id, e.facture_id, e.montant_centimes, f.numero FROM ent_fac_encaissement e
               JOIN ent_fac_facture f ON f.id = e.facture_id
              WHERE e.etablissement_id = $1 AND e.reglement_id = $2 AND e.contre_passe_id IS NULL ORDER BY e.created_at, e.id",
        )
        .bind(etab)
        .bind(reglement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let recu_id = match existant {
            Some((id,)) => id,
            None => {
                let mut lignes = Vec::new();
                for (i, e) in encaissements.iter().enumerate() {
                    let f = facture_row(&mut tx, etab, e.1).await?;
                    lignes.push(LigneRecuDto {
                        rang: i16::try_from(i + 1)
                            .map_err(|_| invalide("trop de pièces imputées"))?,
                        facture_id: e.1,
                        facture_numero: e.3.clone(),
                        montant_centimes: e.2,
                        reste_apres_centimes: f.reste(),
                    });
                }
                emettre(
                    &mut tx,
                    etab,
                    actor,
                    NouveauRecu {
                        nature: "recu",
                        foyer_id: foyer,
                        reglement_id: reglement,
                        facture_id: None,
                        montant_centimes: montant,
                        moyen: &moyen,
                        date_effet: recu_le,
                        payeur_libelle: None,
                        reference: reference.as_deref(),
                        recu_annule_id: None,
                        lignes,
                    },
                )
                .await?
                .id
            }
        };
        // Contre-passation : une ligne négative par encaissement, aujourd'hui (Paris).
        let jour = aujourd_hui();
        let mut factures = BTreeSet::new();
        for (enc, facture, m, _) in &encaissements {
            sqlx::query(
                "INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, reference, encaisse_at,
                        created_by_user_id, reglement_id, contre_passe_id)
                 VALUES ($1, $2, $3, $4, $5, NULL, ($6::DATE)::TIMESTAMPTZ + interval '12 hours', $7, $8, $9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(facture)
            .bind(-m)
            .bind(&moyen)
            .bind(jour)
            .bind(actor)
            .bind(reglement)
            .bind(enc)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            factures.insert(*facture);
        }
        // Crédits nés de ce règlement ou d'un prélèvement qu'il rendait superflu : intacts, ils retombent d'eux-mêmes
        // (`ent_pay_credit_reste`) ; déjà sortis, refus (erreur de saisie) ou créance sur le foyer (chèque impayé).
        let repris = crate::paiements_recouvrement::reprendre_credits_tx(
            &mut tx,
            etab,
            actor,
            role,
            reglement,
            foyer,
            &mut factures,
            b.nature == "cheque_impaye",
        )
        .await?;
        let mut rouvertes = Vec::new();
        for f in factures {
            let row = facture_row(&mut tx, etab, f).await?;
            if row.statut == "soldee" && row.reste() > 0 {
                sqlx::query(
                    "UPDATE ent_fac_facture SET statut = 'emise', soldee_at = NULL WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(f)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                // Le lettrage posé à tort se défait, comme pour une R-transaction (l'export le relirait).
                sqlx::query("UPDATE ent_fin_lettrage SET code = NULL WHERE etablissement_id = $1 AND facture_id = $2 AND code IS NOT NULL")
                    .bind(etab)
                    .bind(f)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                rouvertes.push(f);
            }
        }
        // Pièces d'annulation : pour chaque quittance, puis pour le reçu (c'est celle-ci que l'annulation désigne).
        let quittances: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_recu WHERE etablissement_id = $1 AND reglement_id = $2 AND nature = 'quittance' ORDER BY emis_le, id",
        )
        .bind(etab)
        .bind(reglement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (qid,) in quittances {
            let q = recu_par_id(&mut tx, etab, qid).await?;
            emettre(
                &mut tx,
                etab,
                actor,
                NouveauRecu {
                    nature: "annulation",
                    foyer_id: foyer,
                    reglement_id: reglement,
                    facture_id: None,
                    montant_centimes: q.montant_centimes,
                    moyen: &moyen,
                    date_effet: jour,
                    payeur_libelle: None,
                    reference: None,
                    recu_annule_id: Some(qid),
                    lignes: q.lignes.clone(),
                },
            )
            .await?;
        }
        let original = recu_par_id(&mut tx, etab, recu_id).await?;
        let piece = emettre(
            &mut tx,
            etab,
            actor,
            NouveauRecu {
                nature: "annulation",
                foyer_id: foyer,
                reglement_id: reglement,
                facture_id: None,
                montant_centimes: montant,
                moyen: &moyen,
                date_effet: jour,
                payeur_libelle: None,
                reference: None,
                recu_annule_id: Some(recu_id),
                lignes: original.lignes.clone(),
            },
        )
        .await?;
        let (annule_le,): (DateTime<Utc>,) = sqlx::query_as(
            "INSERT INTO ent_fin_reglement_annulation (id, etablissement_id, reglement_id, nature, motif, recu_id, annule_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING annule_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(reglement)
        .bind(&b.nature)
        .bind(&motif)
        .bind(piece.id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // La ligne de relevé adossée à ce règlement redevient à rapprocher.
        let liens: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_fin_rapprochement SET annule_le = now(), annule_par = $3, annule_motif = $4
              WHERE etablissement_id = $1 AND objet_type = 'reglement' AND objet_id = $2 AND annule_le IS NULL RETURNING id, ligne_id",
        )
        .bind(etab)
        .bind(reglement)
        .bind(actor)
        .bind(format!("règlement annulé : {motif}").chars().take(300).collect::<String>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (lien, ligne) in liens {
            publier_finance(
                &mut tx,
                etab,
                crate::paiements_banque::EVT_RAPPROCHEMENT_ANNULE,
                AggregateKind::Bank,
                lien,
                None,
                json!({ "rapprochement_id": lien, "ligne_id": ligne, "objet_type": "reglement" }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        let evenement = publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_REGLEMENT_ANNULE,
            AggregateKind::Bank,
            reglement,
            None,
            json!({ "reglement_id": reglement, "foyer_id": foyer, "nature": b.nature }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        // Le payeur est toujours prévenu : c'est lui qui sait s'il a payé.
        notifier_payeurs(
            &mut tx,
            etab,
            foyer,
            evenement.id,
            "fin.recu",
            "Paiement annulé",
            "Un paiement enregistré à votre nom a été annulé et son reçu n'est plus valable. Le détail figure dans vos factures. Si vous ne comprenez pas cette annulation, contactez la comptabilité.",
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "reglement.annuler",
                "reglement",
            )
            .objet(reglement)
            .foyer(foyer)
            .montant(montant)
            .motif(&motif)
            .detail(&if repris > 0 {
                format!(
                    "annulation {} ; pièce {} ; crédit déjà sorti redevenu dû : {}",
                    b.nature,
                    piece.numero,
                    crate::finances::euros(repris)
                )
            } else {
                format!("annulation {} ; pièce {}", b.nature, piece.numero)
            }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AnnulationDto {
            reglement_id: reglement,
            nature: b.nature.clone(),
            motif,
            factures_rouvertes: rouvertes,
            recu: piece,
            annule_le,
        })
    }

    /// Règlements d'un foyer ou les plus récents de l'établissement, avec leur reçu et leur état.
    pub async fn reglements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<Vec<ReglementListeDto>, EntDbError> {
        self.exiger_lecture_paiements(etab, actor, role, foyer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<LigneReglement> = sqlx::query_as(&format!(
            "{SELECT_REGLEMENT} WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.foyer_id = $2)
              ORDER BY r.recu_le DESC, r.created_at DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(reglement_liste_dto).collect())
    }

    /// Règlements en `cheque` pas encore remis en banque, ou en `especes` pas encore entrés en caisse, les plus anciens d'abord.
    /// La liste générale s'arrête aux 200 derniers règlements, tous moyens confondus : un chèque oublié en sortirait.
    pub async fn reglements_a_remettre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        moyen: &str,
    ) -> Result<Vec<ReglementListeDto>, EntDbError> {
        self.exiger_lecture_paiements(etab, actor, role, None)
            .await?;
        if !["cheque", "especes"].contains(&moyen) {
            return Err(invalide("À remettre : cheque ou especes."));
        }
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<LigneReglement> = sqlx::query_as(&format!(
            "{SELECT_REGLEMENT} WHERE r.etablissement_id = $1 AND r.moyen = $2 AND a.reglement_id IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_fin_remise_ligne l WHERE l.etablissement_id = r.etablissement_id AND l.reglement_id = r.id)
                AND NOT EXISTS (SELECT 1 FROM ent_fin_caisse_mouvement m WHERE m.etablissement_id = r.etablissement_id
                                   AND m.reglement_id = r.id AND m.nature = 'encaissement')
              ORDER BY r.recu_le, r.created_at, r.id LIMIT 500"
        ))
        .bind(etab)
        .bind(moyen)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(reglement_liste_dto).collect())
    }

    /// Un reçu, une quittance ou une pièce d'annulation, tel que stocké, avec sa conformité (PAY-165).
    pub async fn recu_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<RecuDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let r = recu_par_id(&mut tx, etab, id).await;
        tx.commit().await.map_err(db)?;
        // Le droit d'abord : un reçu inconnu ne se distingue pas d'un reçu interdit.
        self.exiger_lecture_paiements(etab, actor, role, r.as_ref().ok().map(|r| r.foyer_id))
            .await?;
        let r = r?;
        Ok(r)
    }

    /// Reçu, quittances et pièces d'annulation d'un règlement.
    pub async fn recus_reglement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reglement: Uuid,
    ) -> Result<Vec<RecuDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<LigneRecu> =
            sqlx::query_as(&format!("{SELECT_RECU} WHERE etablissement_id = $1 AND reglement_id = $2 ORDER BY emis_le, numero"))
                .bind(etab)
                .bind(reglement)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        self.exiger_lecture_paiements(etab, actor, role, rows.first().map(|r| r.foyer_id))
            .await?;
        let mut v = Vec::new();
        for l in rows {
            v.push(recu_dto(&mut tx, etab, l).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Espace famille : les reçus et quittances des **seuls** comptes dont la personne est payeuse (jamais ceux d'un autre payeur
    /// du même élève).
    pub async fn mes_recus(&self, etab: Uuid, user: Uuid) -> Result<Vec<RecuDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let mut foyers: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
            // Comptes que la personne règle (`ent_fin_payeur_compte`) et ceux dont le payeur lui ouvre la lecture
            // (`ent_eleve_lien_finances`, droits des parents §4) : les quittances se partagent, pas les actions.
            "SELECT foyer_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND user_id = $2
             UNION
             SELECT foyer_id FROM ent_eleve_lien_finances WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|f| f.0)
        .collect();
        foyers.extend(
            crate::facturation_comptes::foyers_eleve_majeur_payeur(&mut tx, etab, user).await?,
        );
        foyers.sort();
        foyers.dedup();
        let rows: Vec<LigneRecu> = sqlx::query_as(&format!(
            "{SELECT_RECU} WHERE etablissement_id = $1 AND foyer_id = ANY($2) ORDER BY emis_le DESC, numero DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(&foyers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for l in rows {
            v.push(recu_dto(&mut tx, etab, l).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn par_defaut_les_plus_anciennes_d_abord() {
        let r = repartir(15_000, &[(u(1), 10_000), (u(2), 8_000)], &[]).unwrap();
        assert_eq!(r, vec![(u(1), 10_000), (u(2), 5_000)]);
    }

    #[test]
    fn la_designation_passe_avant_les_plus_anciennes() {
        let d = [ImputationDemandee {
            facture_id: u(2),
            montant_centimes: 8_000,
        }];
        let r = repartir(12_000, &[(u(1), 10_000), (u(2), 8_000)], &d).unwrap();
        assert_eq!(r, vec![(u(2), 8_000), (u(1), 4_000)]);
    }

    #[test]
    fn un_trop_percu_n_est_impute_nulle_part() {
        let r = repartir(20_000, &[(u(1), 5_000)], &[]).unwrap();
        assert_eq!(r, vec![(u(1), 5_000)]);
    }

    #[test]
    fn les_designations_incoherentes_sont_refusees() {
        let f = [(u(1), 5_000)];
        let p = |id, m| ImputationDemandee {
            facture_id: u(id),
            montant_centimes: m,
        };
        assert!(
            repartir(9_000, &f, &[p(1, 6_000)]).is_err(),
            "au-delà du reste dû"
        );
        assert!(repartir(9_000, &f, &[p(2, 100)]).is_err(), "pièce inconnue");
        assert!(
            repartir(9_000, &f, &[p(1, 100), p(1, 100)]).is_err(),
            "pièce en double"
        );
        assert!(
            repartir(100, &f, &[p(1, 200)]).is_err(),
            "plus que le règlement"
        );
        assert!(repartir(100, &f, &[p(1, 0)]).is_err(), "part nulle");
    }

    #[test]
    fn l_empreinte_depend_du_contenu_et_d_aucune_horloge() {
        let l = [LigneRecuDto {
            rang: 1,
            facture_id: u(1),
            facture_numero: "F-1".into(),
            montant_centimes: 100,
            reste_apres_centimes: 0,
        }];
        let c = |montant| Contenu {
            nature: "recu",
            numero: "R000001",
            foyer_id: u(9),
            reglement_id: u(8),
            facture_id: None,
            montant_centimes: montant,
            moyen: "cheque",
            date_effet: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            payeur_libelle: None,
            reference: Some("123"),
            recu_annule_id: None,
            lignes: &l,
        };
        assert_eq!(empreinte(&c(100)), empreinte(&c(100)));
        assert_ne!(empreinte(&c(100)), empreinte(&c(101)));
        assert_eq!(empreinte(&c(100)).len(), 64);
    }
}
