//! Contrôle comptabilité du 24/12 (socle 26) : **ce qu'une bourse doit encore à la famille**. L'excédent d'une bourse déduite
//! (année terminée : accordé moins déduit sur les pièces émises) et les primes accordées deviennent un **crédit du foyer**
//! (socle 25), une seule fois par source (migration 8101). Le crédit attend un second regard avant d'être imputé ou remboursé.
//! Jamais à un organisme payeur.

use ent_auth::Action;
use ent_types::paiements_recouvrement::{BourseAVerserDto, VerserBourseBody};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, bourses_remplacees_deduites, conflit, db, introuvable, invalide, params_tx,
    prochain_numero, verrou_foyer,
};
use crate::paiements_creancier::evt;
use crate::service::{EntDbError, PgEnt};

/// (source, élève, nom de l'élève, année, droit ou montant de la prime).
type Ligne = (Uuid, Uuid, String, String, i64);

/// Foyer familial à créditer : celui qui a reçu la déduction, à défaut le seul foyer des responsables de l'élève.
async fn foyer_beneficiaire(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    deduits: &[Uuid],
) -> Result<Option<Uuid>, EntDbError> {
    let candidats: Vec<Uuid> = if deduits.is_empty() {
        sqlx::query_scalar(
            "SELECT DISTINCT foyer_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND foyer_id IS NOT NULL",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
    } else {
        deduits.to_vec()
    };
    let [foyer] = candidats.as_slice() else {
        return Ok(None);
    };
    let (organisme,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = $2 AND type_debiteur = 'organisme')",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((!organisme).then_some(*foyer))
}

/// Excédents (année terminée) et primes non encore versés.
async fn a_verser(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<BourseAVerserDto>, EntDbError> {
    let params = params_tx(conn, etab).await?;
    let excedents: Vec<Ligne> = sqlx::query_as(
        "SELECT d.id, d.eleve_id, btrim(e.nom || ' ' || coalesce(e.prenom, '')), c.annee_scolaire, d.montant_annuel_centimes::BIGINT
           FROM brs_dossier d
           JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
           JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
          WHERE d.etablissement_id = $1 AND d.statut = 'accordee' AND d.mode_versement = 'deduction'
            AND NOT EXISTS (SELECT 1 FROM ent_pay_credit k WHERE k.etablissement_id = d.etablissement_id AND k.source_bourse_id = d.id)
          ORDER BY c.annee_scolaire, 3 LIMIT 2000",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (source, eleve, nom, annee, droit) in excedents {
        // L'excédent ne se connaît qu'une fois l'année de facturation terminée et sans brouillon de bourse en attente.
        if !params
            .calendrier(&annee)
            .is_some_and(|c| c.dernier_jour() < aujourd_hui())
        {
            continue;
        }
        let (brouillon,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_ligne l JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                             WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.statut = 'brouillon' AND l.source_cle LIKE $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(format!("annuel:{annee}:{eleve}:bourse:%"))
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if brouillon {
            continue;
        }
        let deduits =
            bourses_remplacees_deduites(conn, etab, &format!("annuel:{annee}"), eleve, &[]).await?;
        let montant = droit - deduits.values().sum::<i64>();
        if montant <= 0 {
            continue;
        }
        let mut foyers: Vec<Uuid> = deduits
            .iter()
            .filter(|(_, m)| **m > 0)
            .map(|(f, _)| *f)
            .collect();
        foyers.sort_unstable();
        let foyer_id = foyer_beneficiaire(conn, etab, eleve, &foyers).await?;
        out.push(BourseAVerserDto {
            nature: "excedent".into(),
            source_id: source,
            eleve_id: eleve,
            eleve: nom,
            foyer_id,
            libelle: format!("Excédent de bourse {annee}"),
            montant_centimes: montant,
        });
    }
    let primes: Vec<Ligne> = sqlx::query_as(
        "SELECT p.id, p.eleve_id, btrim(e.nom || ' ' || coalesce(e.prenom, '')), c.annee_scolaire, p.montant_centimes
           FROM brs_prime p
           JOIN brs_dossier d ON d.etablissement_id = p.etablissement_id AND d.id = p.dossier_id
           JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
           JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
          WHERE p.etablissement_id = $1 AND p.statut = 'accordee' AND d.statut = 'accordee'
            AND NOT EXISTS (SELECT 1 FROM ent_pay_credit k WHERE k.etablissement_id = p.etablissement_id AND k.source_prime_id = p.id)
          ORDER BY c.annee_scolaire, 3 LIMIT 2000",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (source, eleve, nom, annee, montant) in primes {
        let foyer_id = foyer_beneficiaire(conn, etab, eleve, &[]).await?;
        out.push(BourseAVerserDto {
            nature: "prime".into(),
            source_id: source,
            eleve_id: eleve,
            eleve: nom,
            foyer_id,
            libelle: format!("Prime de bourse {annee}"),
            montant_centimes: montant,
        });
    }
    Ok(out)
}

impl PgEnt {
    pub async fn bourses_a_verser_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<BourseAVerserDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let out = a_verser(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Verse un excédent ou une prime au foyer sous la forme d'un crédit (à valider par une seconde personne).
    pub async fn verser_bourse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &VerserBourseBody,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        // Deux versements simultanés de la même source se succèdent (l'index unique le garde aussi).
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_brs_versement:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ligne = a_verser(&mut tx, etab)
            .await?
            .into_iter()
            .find(|l| l.source_id == b.source_id && l.nature == b.nature)
            .ok_or_else(introuvable)?;
        let foyer = ligne.foyer_id.ok_or_else(|| {
            conflit(
                "aucun foyer bénéficiaire certain : saisir le crédit à la main sur le bon foyer",
            )
        })?;
        let montant = b.montant_centimes.unwrap_or(ligne.montant_centimes);
        if montant <= 0 || montant > ligne.montant_centimes {
            return Err(invalide(
                "montant invalide : au plus ce qui reste dû au titre de cette bourse",
            ));
        }
        verrou_foyer(&mut tx, etab, foyer).await?;
        let (bourse, prime) = if ligne.nature == "prime" {
            (None, Some(ligne.source_id))
        } else {
            (Some(ligne.source_id), None)
        };
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_credit").await?;
        sqlx::query(
            "INSERT INTO ent_pay_credit (id, etablissement_id, numero, foyer_id, origine, montant_centimes, motif, cree_par, source_bourse_id, source_prime_id)
             VALUES ($1, $2, $3, $4, 'excedent_bourse', $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(foyer)
        .bind(montant)
        .bind(&ligne.libelle)
        .bind(actor)
        .bind(bourse)
        .bind(prime)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            "paiements.credit_cree",
            id,
            Some(actor),
            &[("origine", "excedent_bourse".to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "credit.creer",
                "credit",
            )
            .objet(id)
            .foyer(foyer)
            .montant(montant),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }
}
