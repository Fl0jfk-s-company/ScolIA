//! Socle 48 (comptabilité), lot CG13a : **clôture définitive d'un exercice** et **à-nouveaux** (`§12`, CCG-83, migration 2976).
//!
//! Pré-clôture (`comptabilite.lire`) : contrôles verts ou rouges sans rien écrire (périodes closes, aucun brouillard, balance
//! équilibrée, exercice suivant ouvert et contigu, à-nouveaux pas encore générés) et résultat provisoire. Clôture (`comptabilite.parametrer`,
//! geste ★) : mêmes contrôles refusants, puis **une écriture d'à-nouveaux** validée, datée du premier jour de la première période ouverte de l'exercice suivant,
//! dans le journal des à-nouveaux : le solde de chaque compte de bilan (classes 1 à 5, par tiers pour les comptes collectifs)
//! et le résultat (120 en excédent, 129 en déficit). L'exercice passe alors à `clos` : il est immuable (déclencheur de 2961),
//! aucune écriture ne s'y date plus (période close, R-CG8). Tout se fait dans une transaction : rien ne se clôt à moitié.
//!
//! Hors de ce lot : écritures d'inventaire proposées (charges à payer, produits constatés d'avance, provisions de congés payés,
//! dotations CG10), arrêté intermédiaire, livre d'inventaire, affectation du résultat (CG13b).

use crate::comptabilite::{compte_par_numero, entite_id, geste, valider_une};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Plafond de lignes d'une écriture d'à-nouveaux (le rang d'une ligne tient sur 16 bits).
const MAX_LIGNES: usize = 30_000;

fn controle(code: &str, libelle: &str, ok: bool, detail: Option<String>) -> ControleClotureDto {
    ControleClotureDto {
        code: code.into(),
        libelle: libelle.into(),
        ok,
        detail,
    }
}

struct Etat {
    controles: Vec<ControleClotureDto>,
    resultat: i64,
    prochain: Option<(Uuid, NaiveDate)>,
    du: NaiveDate,
}

async fn evaluer(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    exercice: Uuid,
) -> Result<Etat, EntDbError> {
    let ex: Option<(NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT du, au, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(exercice)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (du, au, etat) = ex.ok_or_else(|| refus("exercice inconnu"))?;
    let mut controles = Vec::new();
    controles.push(controle(
        "ouvert",
        "Exercice non encore clos",
        etat != "clos",
        (etat == "clos").then(|| "exercice déjà clos".to_string()),
    ));
    let non_closes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND etat <> 'close'",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "periodes_closes",
        "Toutes les périodes sont closes",
        non_closes == 0,
        (non_closes > 0).then(|| format!("{non_closes} période(s) ouverte(s)")),
    ));
    let brouillards: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'brouillard'",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "aucun_brouillard",
        "Aucune écriture en brouillard",
        brouillards == 0,
        (brouillards > 0).then(|| format!("{brouillards} écriture(s) en brouillard")),
    ));
    let (debit, credit, resultat): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT, \
                COALESCE(sum(CASE WHEN c.classe IN (6, 7) THEN l.credit_centimes - l.debit_centimes ELSE 0 END), 0)::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee'",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "balance_equilibree",
        "Débits et crédits égaux",
        debit == credit,
        (debit != credit).then(|| format!("écart de {} centimes", debit - credit)),
    ));
    let prochain: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND du = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(au + chrono::Days::new(1))
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "exercice_suivant",
        "Exercice suivant ouvert et contigu",
        prochain.as_ref().is_some_and(|(_, e)| e == "ouvert"),
        match &prochain {
            None => Some(
                "aucun exercice ne commence le lendemain de la fin de celui-ci : l'ouvrir d'abord"
                    .to_string(),
            ),
            Some((_, e)) if e != "ouvert" => {
                Some("l'exercice suivant n'est pas ouvert".to_string())
            }
            _ => None,
        },
    ));
    let deja: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type = 'cg_a_nouveaux' AND origine_id = $2)",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "a_nouveaux_absents",
        "À-nouveaux pas encore générés",
        !deja,
        deja.then(|| "déjà générés".to_string()),
    ));
    // Les à-nouveaux se datent du premier jour de la première période ouverte de l'exercice suivant (une période close ne se rouvre pas).
    let date_an: Option<NaiveDate> = match &prochain {
        Some((id, _)) => sqlx::query_scalar(
            "SELECT min(debut) FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?,
        None => None,
    };
    if prochain.is_some() {
        controles.push(controle(
            "periode_suivante_ouverte",
            "Une période de l'exercice suivant est ouverte",
            date_an.is_some(),
            date_an
                .is_none()
                .then(|| "toutes les périodes de l'exercice suivant sont closes".to_string()),
        ));
    }
    Ok(Etat {
        controles,
        resultat,
        prochain: prochain.zip(date_an).map(|((id, _), date)| (id, date)),
        du,
    })
}

impl PgEnt {
    /// Pré-clôture (`comptabilite.lire`) : contrôles et résultat provisoire, sans rien écrire.
    pub async fn cg_preparer_cloture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<PreclotureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let e = evaluer(&mut tx, etab, entite, exercice).await?;
        tx.commit().await.map_err(db)?;
        let pret = e.controles.iter().all(|c| c.ok);
        Ok(PreclotureDto {
            exercice_id: exercice,
            controles: e.controles,
            resultat_centimes: e.resultat,
            pret,
        })
    }

    /// Clôture définitive (`comptabilite.parametrer`) : à-nouveaux de l'exercice suivant puis passage à `clos`, en une transaction.
    pub async fn cg_cloturer_exercice_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ClotureExerciceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Verrou : deux clôtures simultanées se succèdent, la seconde voit l'exercice clos.
        let verrou: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        verrou.ok_or_else(|| refus("exercice inconnu"))?;
        let e = evaluer(&mut tx, etab, entite, exercice).await?;
        if let Some(rouge) = e.controles.iter().find(|c| !c.ok) {
            return Err(conflit(match rouge.code.as_str() {
                "ouvert" => "exercice déjà clos",
                "periodes_closes" => "clôture refusée : toutes les périodes doivent être closes",
                "aucun_brouillard" => "clôture refusée : des écritures sont encore en brouillard",
                "balance_equilibree" => "clôture refusée : débits et crédits diffèrent",
                "exercice_suivant" => "clôture refusée : l'exercice suivant doit être ouvert et contigu",
                "periode_suivante_ouverte" => "clôture refusée : aucune période ouverte dans l'exercice suivant pour les à-nouveaux",
                _ => "clôture refusée : à-nouveaux déjà générés",
            }));
        }
        let (prochain, date_an) = e
            .prochain
            .ok_or_else(|| conflit("exercice suivant introuvable"))?;
        let soldes: Vec<(Uuid, Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT l.compte_id, l.tiers_id, (sum(l.debit_centimes) - sum(l.credit_centimes))::BIGINT AS solde \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND c.classe BETWEEN 1 AND 5 \
              GROUP BY l.compte_id, l.tiers_id \
             HAVING sum(l.debit_centimes) <> sum(l.credit_centimes) \
              ORDER BY l.compte_id, l.tiers_id NULLS FIRST",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut ecriture_id = None;
        let mut nb_lignes = 0_i64;
        if !soldes.is_empty() || e.resultat != 0 {
            let mut lignes: Vec<(Uuid, Option<Uuid>, i64, i64)> = soldes
                .into_iter()
                .map(|(c, t, s)| if s > 0 { (c, t, s, 0) } else { (c, t, 0, -s) })
                .collect();
            if e.resultat != 0 {
                let (numero, debit, credit) = if e.resultat > 0 {
                    ("120000", 0, e.resultat)
                } else {
                    ("129000", -e.resultat, 0)
                };
                let (compte, actif, _) = compte_par_numero(&mut tx, etab, entite, numero).await?;
                if !actif {
                    return Err(refus(
                        "compte de résultat inactif : l'activer avant la clôture",
                    ));
                }
                lignes.push((compte, None, debit, credit));
            }
            if lignes.len() > MAX_LIGNES {
                return Err(refus(
                    "trop de soldes à reporter pour une écriture d'à-nouveaux",
                ));
            }
            let journal: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2 AND type = 'a_nouveaux' ORDER BY code LIMIT 1",
            )
            .bind(etab)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let journal = journal.ok_or_else(|| refus("journal des à-nouveaux absent"))?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cg_ecriture (id, etablissement_id, entite_id, exercice_id, journal_id, date_ecriture, libelle, \
                        saisie_manuelle, origine_type, origine_id, origine_version, cree_par_user_id, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, false, 'cg_a_nouveaux', $8, 1, $9, $10)",
            )
            .bind(id)
            .bind(etab)
            .bind(entite)
            .bind(prochain)
            .bind(journal)
            .bind(date_an)
            .bind(format!("À-nouveaux de l'exercice du {}", e.du.format("%d/%m/%Y")))
            .bind(exercice)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for (i, (compte, tiers, debit, credit)) in lignes.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ent_cg_ecriture_ligne (id, etablissement_id, ecriture_id, ordre, compte_id, tiers_id, \
                            debit_centimes, credit_centimes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
                .bind(compte)
                .bind(tiers)
                .bind(debit)
                .bind(credit)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            valider_une(&mut tx, etab, actor, id, maintenant).await?;
            geste(
                &mut tx,
                etab,
                actor,
                "a_nouveaux_generes",
                Some(id),
                None,
                maintenant,
            )
            .await?;
            nb_lignes = lignes.len() as i64;
            ecriture_id = Some(id);
        }
        sqlx::query(
            "UPDATE ent_cg_exercice SET etat = 'clos', clos_le = $3, clos_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "exercice_cloture",
            Some(exercice),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ClotureExerciceDto {
            exercice_id: exercice,
            prochain_exercice_id: prochain,
            ecriture_a_nouveaux_id: ecriture_id,
            nb_lignes,
            resultat_centimes: e.resultat,
        })
    }
}
