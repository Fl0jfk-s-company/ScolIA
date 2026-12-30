//! Paiements, lot P13, seconde partie : **recours contre un co-signataire solidaire** (PAY-212, 24 R-F29, CF-73) et **décès
//! d'un co-signataire** (CF-98). Migration 8588.
//!
//! | Commande                     | Droit                    | Effet                                                                 |
//! |------------------------------|--------------------------|-----------------------------------------------------------------------|
//! | `recours_for_actor`          | lecture de facturation   | propositions calculées, recours, signataires des clauses solidaires   |
//! | `proposer_recours_for_actor` | `facturation.gerer`      | une proposition, sur une part impayée après mise en demeure           |
//! | `decider_recours_for_actor`  | `facturation.voter` (★)  | la direction accepte ou refuse, jamais la personne qui a proposé      |
//! | `aviser_recours_for_actor`   | `facturation.exporter`   | constat de la remise de l'avis par une personne (rien n'est envoyé)   |
//! | `annuler_recours_for_actor`  | `facturation.gerer`      | abandon motivé                                                        |
//! | `constater_deces_cosignataire_for_actor` | `facturation.gerer` | plus aucun recours ni avis vers lui ; recours vivants annulés |
//!
//! Garanties : réglage `paiements.recours_cosignataire` désactivé par défaut ; clause `solidaire` lue au contrat (jamais
//! présumée) ; co-signataire hors du foyer payeur ; part impayée = échéances échues avant la mise en demeure, non couvertes,
//! ni gelées, ni passées en perte, ni en cours de prélèvement, au prorata des lignes de l'élève ; gel en cas de
//! surendettement, de deuil ou de plan d'apurement ; l'avis ne contient que le montant et la période.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paiements_recours::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    annee_valide, aujourd_hui, conflit, db, echeances_couvertes, introuvable, invalide,
    prochain_numero, verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::paiements_creancier::{evt, motif_valide, nom_foyer};
use crate::paiements_surendettement::refuser_si_surendettement;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;

pub const REGLAGE: &str = "paiements.recours_cosignataire";
const EVT_RECOURS: &str = "paiements.recours";

/// Le texte de l'avis : montant et période de la part impayée, **rien d'autre** (R-F29).
pub(crate) fn texte_avis(montant: i64, du: NaiveDate, au: NaiveDate) -> String {
    format!(
        "Montant de la part impayée : {}. Période concernée : du {} au {}.",
        crate::finances::euros(montant),
        du.format("%d/%m/%Y"),
        au.format("%d/%m/%Y")
    )
}

/// Part d'un montant revenant à l'élève, au prorata de ses lignes (arrondi au centime inférieur).
pub(crate) fn part_eleve(du: i64, lignes_eleve: i64, lignes_total: i64) -> i64 {
    if du <= 0 || lignes_eleve <= 0 || lignes_total <= 0 {
        return 0;
    }
    (i128::from(du) * i128::from(lignes_eleve.min(lignes_total)) / i128::from(lignes_total)) as i64
}

struct Part {
    montant: i64,
    du: NaiveDate,
    au: NaiveDate,
}

/// La part impayée de l'élève dans les factures du foyer pour l'année, sur ce que la mise en demeure couvrait.
async fn part_impayee(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    eleve: Uuid,
    annee: &str,
    mise_en_demeure: NaiveDate,
) -> Result<Option<Part>, EntDbError> {
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.annee_scolaire = $3
            AND f.statut = 'emise' AND f.type_piece = 'facture' ORDER BY f.id"
    ))
    .bind(etab)
    .bind(foyer)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let jour = aujourd_hui();
    let (mut montant, mut du, mut au): (i64, Option<NaiveDate>, Option<NaiveDate>) =
        (0, None, None);
    for f in factures.iter().filter(|f| f.reste() > 0) {
        let (eleve_lignes, total_lignes): (i64, i64) = sqlx::query_as(
            "SELECT coalesce(sum(quantite::BIGINT * montant_unitaire_centimes) FILTER (WHERE eleve_id = $3), 0)::BIGINT,
                    coalesce(sum(quantite::BIGINT * montant_unitaire_centimes), 0)::BIGINT
               FROM ent_fac_ligne WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(etab)
        .bind(f.id)
        .bind(eleve)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if eleve_lignes <= 0 {
            continue;
        }
        let es = echeances_couvertes(&mut *conn, etab, f).await?;
        let mut impaye = 0i64;
        let mut dates = Vec::new();
        if es.is_empty() {
            // Sans échéancier : exigible à l'émission ; jamais si la pièce est passée en perte.
            let (perdue,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_pay_creance_perte WHERE etablissement_id = $1 AND facture_id = $2)",
            )
            .bind(etab)
            .bind(f.id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if let Some(e) = f.emise_at.map(domain_eleve::horloge::date_paris) {
                if !perdue && e <= mise_en_demeure && e < jour {
                    impaye = f.reste();
                    dates.push(e);
                }
            }
        } else {
            for (e, couvert) in es {
                if e.date_echeance <= mise_en_demeure
                    && e.date_echeance < jour
                    && couvert < e.montant_centimes
                    && !e.gelee
                    && !e.perdue
                    && !matches!(e.prelevement.as_deref(), Some("prevu") | Some("exporte"))
                {
                    impaye += e.montant_centimes - couvert;
                    dates.push(e.date_echeance);
                }
            }
        }
        let part = part_eleve(impaye, eleve_lignes, total_lignes);
        if part > 0 {
            montant += part;
            for d in dates {
                du = Some(du.map_or(d, |x| x.min(d)));
                au = Some(au.map_or(d, |x| x.max(d)));
            }
        }
    }
    Ok(match (du, au) {
        (Some(du), Some(au)) if montant > 0 => Some(Part { montant, du, au }),
        _ => None,
    })
}

/// La dernière mise en demeure **envoyée** au foyer (jamais un dossier abandonné ou régularisé).
async fn mise_en_demeure(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<Option<(Uuid, DateTime<Utc>)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, prepare_le FROM ent_pay_dossier
          WHERE etablissement_id = $1 AND foyer_id = $2 AND nature = 'mise_en_demeure' AND envoye_le IS NOT NULL
            AND (statut = 'envoye' OR (statut = 'clos' AND issue = 'judiciaire'))
          ORDER BY envoye_le DESC, id LIMIT 1",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// La personne est-elle du foyer payeur (membre, payeur ou lien de ce foyer) ?
async fn du_foyer_payeur(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    personne: Uuid,
) -> Result<bool, EntDbError> {
    let (oui,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_foyer_membre WHERE etablissement_id = $1 AND foyer_id = $2 AND personne_id = $3
                           AND (au IS NULL OR au >= ent_aujourdhui_etab($1)))
             OR EXISTS (SELECT 1 FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND foyer_id = $2 AND personne_id = $3)
             OR EXISTS (SELECT 1 FROM ent_eleve_lien WHERE etablissement_id = $1 AND foyer_id = $2 AND personne_id = $3
                           AND suspendu_le IS NULL AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))",
    )
    .bind(etab)
    .bind(foyer)
    .bind(personne)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(oui)
}

async fn est_decede(
    conn: &mut PgConnection,
    etab: Uuid,
    personne: Uuid,
) -> Result<bool, EntDbError> {
    let (oui,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_pay_cosignataire_deces WHERE etablissement_id = $1 AND personne_id = $2)",
    )
    .bind(etab)
    .bind(personne)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(oui)
}

/// Gel : surendettement, deuil ou plan d'apurement du foyer défaillant ; surendettement ou deuil d'un foyer du co-signataire.
async fn refuser_si_gele(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    personne: Uuid,
    depuis: DateTime<Utc>,
) -> Result<(), EntDbError> {
    refuser_si_surendettement(conn, etab, foyer, Some(depuis)).await?;
    let (bloque,): (bool,) = sqlx::query_as(
        "WITH foyers AS (
             SELECT foyer_id FROM ent_foyer_membre WHERE etablissement_id = $1 AND personne_id = $3
                AND (au IS NULL OR au >= ent_aujourdhui_etab($1))
             UNION SELECT foyer_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND personne_id = $3
         )
         SELECT EXISTS (SELECT 1 FROM ent_pay_situation WHERE etablissement_id = $1 AND fin IS NULL AND code = 'deuil'
                           AND (foyer_id = $2 OR foyer_id IN (SELECT foyer_id FROM foyers)))
             OR EXISTS (SELECT 1 FROM ent_pay_surendettement WHERE etablissement_id = $1
                           AND statut IN ('ouvert', 'plan', 'mesures') AND foyer_id IN (SELECT foyer_id FROM foyers))
             OR EXISTS (SELECT 1 FROM ent_pay_plan WHERE etablissement_id = $1 AND foyer_id = $2
                           AND statut IN ('actif', 'revocation_proposee'))",
    )
    .bind(etab)
    .bind(foyer)
    .bind(personne)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if bloque {
        return Err(conflit(
            "recours gelé : deuil, surendettement ou plan d'apurement en cours",
        ));
    }
    Ok(())
}

/// Toutes les conditions d'un recours, vérifiées dans la transaction (à la proposition, à la décision et à l'avis).
async fn conditions(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    eleve: Uuid,
    annee: &str,
    personne: Uuid,
) -> Result<(Uuid, Part), EntDbError> {
    if !structure::booleen(conn, etab, REGLAGE).await? {
        return Err(conflit(
            "le recours contre un co-signataire n'est pas activé dans cet établissement",
        ));
    }
    let (signe,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_engagement g
                          JOIN ent_fin_engagement_signataire s ON s.etablissement_id = g.etablissement_id AND s.engagement_id = g.id
                         WHERE g.etablissement_id = $1 AND g.eleve_id = $2 AND g.annee_scolaire = $3 AND g.clause = 'solidaire'
                           AND s.personne_id = $4)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .bind(personne)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !signe {
        return Err(conflit(
            "cette personne n'a pas signé de clause solidaire pour cet élève et cette année",
        ));
    }
    if est_decede(conn, etab, personne).await? {
        return Err(conflit(
            "le décès de cette personne est constaté : aucun recours ni relance vers elle",
        ));
    }
    if du_foyer_payeur(conn, etab, foyer, personne).await? {
        return Err(conflit(
            "cette personne est du foyer payeur : la relance suit la répartition",
        ));
    }
    let Some((dossier, prepare_le)) = mise_en_demeure(conn, etab, foyer).await? else {
        return Err(conflit("aucune mise en demeure n'a été envoyée à ce foyer"));
    };
    refuser_si_gele(conn, etab, foyer, personne, prepare_le).await?;
    let Some(part) = part_impayee(
        conn,
        etab,
        foyer,
        eleve,
        annee,
        domain_eleve::horloge::date_paris(prepare_le),
    )
    .await?
    else {
        return Err(conflit(
            "aucune part impayée couverte par la mise en demeure",
        ));
    };
    Ok((dossier, part))
}

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    numero: i64,
    foyer_id: Uuid,
    foyer: Option<String>,
    eleve_id: Uuid,
    eleve: String,
    annee_scolaire: String,
    personne_id: Uuid,
    cosignataire: String,
    montant_centimes: i64,
    periode_du: NaiveDate,
    periode_au: NaiveDate,
    statut: String,
    propose_par: Uuid,
    propose_le: DateTime<Utc>,
    decide_le: Option<DateTime<Utc>>,
    motif_decision: Option<String>,
    avise_le: Option<DateTime<Utc>>,
    avis_reference: Option<String>,
    annule_motif: Option<String>,
}

const SELECT: &str = "SELECT r.id, r.numero, r.foyer_id, fo.libelle AS foyer, r.eleve_id,
        coalesce(concat_ws(' ', e.prenom, e.nom), '') AS eleve, r.annee_scolaire, r.personne_id,
        coalesce(concat_ws(' ', p.prenom, p.nom), '') AS cosignataire, r.montant_centimes, r.periode_du, r.periode_au, r.statut,
        r.propose_par, r.propose_le, r.decide_le, r.motif_decision, r.avise_le, r.avis_reference, r.annule_motif
   FROM ent_pay_recours r
   LEFT JOIN ent_foyer fo ON fo.id = r.foyer_id AND fo.etablissement_id = r.etablissement_id
   LEFT JOIN ent_eleve e ON e.id = r.eleve_id AND e.etablissement_id = r.etablissement_id
   LEFT JOIN ent_personne p ON p.id = r.personne_id AND p.etablissement_id = r.etablissement_id";

fn dto(l: Ligne) -> RecoursDto {
    let avis = matches!(l.statut.as_str(), "decide" | "avise")
        .then(|| texte_avis(l.montant_centimes, l.periode_du, l.periode_au));
    RecoursDto {
        id: l.id,
        numero: l.numero,
        foyer_id: l.foyer_id,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        eleve: l.eleve,
        annee_scolaire: l.annee_scolaire,
        cosignataire: l.cosignataire,
        montant_centimes: l.montant_centimes,
        periode_du: l.periode_du,
        periode_au: l.periode_au,
        statut: l.statut,
        propose_le: l.propose_le,
        decide_le: l.decide_le,
        motif_decision: l.motif_decision,
        avise_le: l.avise_le,
        avis_reference: l.avis_reference,
        annule_motif: l.annule_motif,
        avis,
    }
}

async fn une(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Ligne, EntDbError> {
    let fin = if verrou { " FOR UPDATE OF r" } else { "" };
    sqlx::query_as(&format!(
        "{SELECT} WHERE r.etablissement_id = $1 AND r.id = $2{fin}"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Les propositions possibles : contrats solidaires, foyers mis en demeure qui doivent encore la part de l'élève.
async fn candidats(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<RecoursCandidatDto>, EntDbError> {
    let pistes: Vec<(Uuid, Option<String>, Uuid, String, String, Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT d.foyer_id, fo.libelle, g.eleve_id, coalesce(concat_ws(' ', e.prenom, e.nom), ''), g.annee_scolaire,
                s.personne_id, coalesce(concat_ws(' ', p.prenom, p.nom), '')
           FROM ent_pay_dossier d
           JOIN ent_fac_facture f ON f.etablissement_id = d.etablissement_id AND f.foyer_id = d.foyer_id
                AND f.statut = 'emise' AND f.type_piece = 'facture'
           JOIN ent_fac_ligne l ON l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
           JOIN ent_fin_engagement g ON g.etablissement_id = d.etablissement_id AND g.eleve_id = l.eleve_id
                AND g.annee_scolaire = f.annee_scolaire AND g.clause = 'solidaire'
           JOIN ent_fin_engagement_signataire s ON s.etablissement_id = g.etablissement_id AND s.engagement_id = g.id
           JOIN ent_eleve e ON e.etablissement_id = g.etablissement_id AND e.id = g.eleve_id
           JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
           LEFT JOIN ent_foyer fo ON fo.etablissement_id = d.etablissement_id AND fo.id = d.foyer_id
          WHERE d.etablissement_id = $1 AND d.nature = 'mise_en_demeure' AND d.envoye_le IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM ent_pay_recours r WHERE r.etablissement_id = $1 AND r.foyer_id = d.foyer_id
                  AND r.eleve_id = g.eleve_id AND r.annee_scolaire = g.annee_scolaire AND r.personne_id = s.personne_id
                  AND r.statut IN ('propose', 'decide', 'avise'))
          ORDER BY 1, 3, 5, 6 LIMIT 300",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (foyer_id, foyer, eleve_id, eleve, annee, personne_id, cosignataire) in pistes {
        match conditions(conn, etab, foyer_id, eleve_id, &annee, personne_id).await {
            Ok((_, part)) => out.push(RecoursCandidatDto {
                foyer_id,
                foyer: nom_foyer(&foyer, foyer_id),
                eleve_id,
                eleve,
                annee_scolaire: annee,
                personne_id,
                cosignataire,
                montant_centimes: part.montant,
                periode_du: part.du,
                periode_au: part.au,
            }),
            Err(EntDbError::ConflitDossier(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

impl PgEnt {
    pub async fn recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RecoursEtatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let actif = structure::booleen(&mut tx, etab, REGLAGE).await?;
        let candidats = if actif {
            candidats(&mut tx, etab).await?
        } else {
            Vec::new()
        };
        let lignes: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT} WHERE r.etablissement_id = $1 ORDER BY r.numero DESC LIMIT 300"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let cos: Vec<(Uuid, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT DISTINCT p.id, coalesce(concat_ws(' ', p.prenom, p.nom), '') AS nom, d.date_deces
               FROM ent_fin_engagement g
               JOIN ent_fin_engagement_signataire s ON s.etablissement_id = g.etablissement_id AND s.engagement_id = g.id
               JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
               LEFT JOIN ent_pay_cosignataire_deces d ON d.etablissement_id = s.etablissement_id AND d.personne_id = s.personne_id
              WHERE g.etablissement_id = $1 AND g.clause = 'solidaire' ORDER BY 2, 1 LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RecoursEtatDto {
            actif,
            candidats,
            recours: lignes.into_iter().map(dto).collect(),
            cosignataires: cos
                .into_iter()
                .map(|(personne_id, nom, deces_le)| CosignataireDto {
                    personne_id,
                    nom,
                    deces_le,
                })
                .collect(),
        })
    }

    pub async fn proposer_recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProposerRecoursBody,
    ) -> Result<RecoursDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let annee = annee_valide(&b.annee_scolaire)?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let (dossier, part) =
            conditions(&mut tx, etab, b.foyer_id, b.eleve_id, &annee, b.personne_id).await?;
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pay_recours WHERE etablissement_id = $1 AND foyer_id = $2 AND eleve_id = $3
                              AND annee_scolaire = $4 AND personne_id = $5 AND statut IN ('propose', 'decide', 'avise'))",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(b.eleve_id)
        .bind(&annee)
        .bind(b.personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit(
                "un recours est déjà en cours contre cette personne pour ce contrat",
            ));
        }
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_recours").await?;
        sqlx::query(
            "INSERT INTO ent_pay_recours (id, etablissement_id, numero, foyer_id, eleve_id, annee_scolaire, personne_id, dossier_id,
                    montant_centimes, periode_du, periode_au, propose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(b.foyer_id)
        .bind(b.eleve_id)
        .bind(&annee)
        .bind(b.personne_id)
        .bind(dossier)
        .bind(part.montant)
        .bind(part.du)
        .bind(part.au)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_RECOURS}_propose"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "recours.proposer",
                "recours",
            )
            .objet(id)
            .foyer(b.foyer_id)
            .montant(part.montant),
        )
        .await?;
        let l = une(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    /// Décision de la direction (★), par une autre personne que celle qui a proposé. Accepter revérifie tout.
    pub async fn decider_recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DeciderRecoursBody,
    ) -> Result<RecoursDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationVoter)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let l = une(&mut tx, etab, id, true).await?;
        if l.statut != "propose" {
            return Err(conflit("ce recours est déjà décidé"));
        }
        if crate::individu::meme_individu(&mut tx, etab, l.propose_par, actor).await? {
            return Err(conflit(
                "la décision vient d'une autre personne que celle qui a proposé",
            ));
        }
        if b.accepter {
            verrou_foyer(&mut tx, etab, l.foyer_id).await?;
            let (_, part) = conditions(
                &mut tx,
                etab,
                l.foyer_id,
                l.eleve_id,
                &l.annee_scolaire,
                l.personne_id,
            )
            .await?;
            if part.montant < l.montant_centimes {
                return Err(conflit(
                    "la part impayée a diminué : annulez cette proposition et refaites-la",
                ));
            }
        }
        let statut = if b.accepter { "decide" } else { "refuse" };
        sqlx::query("UPDATE ent_pay_recours SET statut = $3, decide_par = $4, decide_le = now(), motif_decision = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(statut)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_RECOURS}_{statut}"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "recours.decider",
                "recours",
            )
            .objet(id)
            .foyer(l.foyer_id)
            .detail(statut),
        )
        .await?;
        let l = une(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    /// Constat de la remise de l'avis par une personne : le logiciel n'envoie rien.
    pub async fn aviser_recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AviserRecoursBody,
    ) -> Result<RecoursDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mode = b.mode.trim();
        if !["lrar", "simple", "remise_en_main"].contains(&mode) {
            return Err(invalide("mode : lrar, simple ou remise_en_main"));
        }
        let reference = motif_valide(&b.reference)?;
        if reference.chars().count() > 120 {
            return Err(invalide("référence trop longue"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let l = une(&mut tx, etab, id, true).await?;
        if l.statut != "decide" {
            return Err(conflit("seul un recours décidé donne lieu à un avis"));
        }
        verrou_foyer(&mut tx, etab, l.foyer_id).await?;
        let (_, part) = conditions(
            &mut tx,
            etab,
            l.foyer_id,
            l.eleve_id,
            &l.annee_scolaire,
            l.personne_id,
        )
        .await?;
        if part.montant < l.montant_centimes {
            return Err(conflit(
                "la part impayée a diminué : annulez ce recours et refaites-le",
            ));
        }
        sqlx::query("UPDATE ent_pay_recours SET statut = 'avise', avis_mode = $3, avis_reference = $4, avise_par = $5, avise_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(mode)
            .bind(&reference)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_RECOURS}_avise"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "recours.aviser",
                "recours",
            )
            .objet(id)
            .foyer(l.foyer_id),
        )
        .await?;
        let l = une(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    pub async fn annuler_recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AnnulerRecoursBody,
    ) -> Result<RecoursDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let l = une(&mut tx, etab, id, true).await?;
        if matches!(l.statut.as_str(), "refuse" | "annule") {
            return Err(conflit("ce recours est déjà clos"));
        }
        sqlx::query("UPDATE ent_pay_recours SET statut = 'annule', annule_par = $3, annule_le = now(), annule_motif = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "recours.annuler",
                "recours",
            )
            .objet(id)
            .foyer(l.foyer_id),
        )
        .await?;
        let l = une(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    /// Décès constaté d'un co-signataire (CF-98) : plus aucun recours ni relance vers lui ; la créance de succession se
    /// traite à la main. Irréversible ici.
    pub async fn constater_deces_cosignataire_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DecesCosignataireBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.date_deces > aujourd_hui() {
            return Err(invalide("la date du décès n'est pas dans le futur"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (signataire,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_engagement_signataire WHERE etablissement_id = $1 AND personne_id = $2)",
        )
        .bind(etab)
        .bind(b.personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !signataire {
            return Err(introuvable());
        }
        let pose = sqlx::query(
            "INSERT INTO ent_pay_cosignataire_deces (etablissement_id, personne_id, date_deces, constate_par)
             VALUES ($1, $2, $3, $4) ON CONFLICT (etablissement_id, personne_id) DO NOTHING",
        )
        .bind(etab)
        .bind(b.personne_id)
        .bind(b.date_deces)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if pose == 0 {
            return Err(conflit("ce décès est déjà constaté"));
        }
        sqlx::query(
            "UPDATE ent_pay_recours SET statut = 'annule', annule_par = $3, annule_le = now(), annule_motif = 'Décès du co-signataire'
              WHERE etablissement_id = $1 AND personne_id = $2 AND statut IN ('propose', 'decide', 'avise')",
        )
        .bind(etab)
        .bind(b.personne_id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "recours.deces_cosignataire",
                "personne",
            )
            .objet(b.personne_id),
        )
        .await?;
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_au_prorata_des_lignes() {
        assert_eq!(part_eleve(10_000, 30_000, 30_000), 10_000);
        assert_eq!(part_eleve(10_000, 10_000, 30_000), 3_333);
        assert_eq!(part_eleve(10_000, 0, 30_000), 0);
        assert_eq!(part_eleve(10_000, 40_000, 30_000), 10_000);
        assert_eq!(part_eleve(10_000, 5_000, -1), 0);
    }

    #[test]
    fn l_avis_ne_dit_que_le_montant_et_la_periode() {
        let d = |m, j| NaiveDate::from_ymd_opt(2026, m, j).unwrap();
        assert_eq!(
            texte_avis(15_050, d(3, 1), d(4, 1)),
            "Montant de la part impayée : 150,50 €. Période concernée : du 01/03/2026 au 01/04/2026."
        );
    }
}
