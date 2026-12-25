//! Réimport de rentrée : un élève **déjà présent** passe dans la classe que donne le fichier.
//!
//! Aucun second mécanisme d'affectation : le changement est la commande datée de la scolarité
//! (`changer_classe_sur`, ELV-09), qui clôt l'affectation en cours la veille et laisse les
//! périodes passées intactes. L'aperçu calcule et montre chaque changement ; une classe posée
//! à la main (dossier, saisie) est **gardée** tant que la personne ne demande pas le remplacement.

use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::scolarite::ChangementClasse;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Origines d'affectation qui viennent d'un choix d'une personne.
const ORIGINES_MANUELLES: [&str; 2] = ["saisie", "sync_classe"];

/// Ce que ferait le fichier pour la classe d'un élève présent.
pub(crate) struct Evaluation {
    pub avant: Option<Uuid>,
    pub cible: Uuid,
    pub origine: Option<String>,
    pub decision: &'static str,
}

/// Affectation de classe ouverte de l'élève pour l'année : (classe, origine).
async fn classe_ouverte(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: Uuid,
) -> Result<Option<(Uuid, String)>, EntDbError> {
    // Un choix fait à la main pendant la montée se lit comme une saisie.
    Ok(sqlx::query_as(
        "SELECT classe_id, CASE WHEN choisie_a_la_main THEN 'saisie' ELSE source END
           FROM ent_affectation
          WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3
            AND classe_id IS NOT NULL AND date_fin IS NULL",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Année de la classe et date d'effet : aujourd'hui, ramené dans les bornes de l'année.
async fn annee_et_effet(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Uuid,
) -> Result<(Uuid, NaiveDate), EntDbError> {
    let (annee, debut, fin): (Uuid, NaiveDate, NaiveDate) = sqlx::query_as(
        "SELECT a.id, a.date_debut, a.date_fin FROM ent_classe c
           JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(classe)
    .fetch_one(&mut *conn)
    .await?;
    let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_jour_etablissement($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await?;
    Ok((annee, jour.clamp(debut, fin)))
}

/// `None` si l'élève est déjà dans cette classe (rejouer un fichier ne change rien).
pub(crate) async fn evaluer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    cible: Uuid,
) -> Result<Option<Evaluation>, EntDbError> {
    let (annee, effet) = annee_et_effet(conn, etab, cible).await?;
    let ouverte = classe_ouverte(conn, etab, eleve, annee).await?;
    if ouverte.as_ref().is_some_and(|(c, _)| *c == cible) {
        return Ok(None);
    }
    let sorti: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve
                         WHERE etablissement_id = $1 AND id = $2 AND date_sortie <= $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(effet)
    .fetch_one(&mut *conn)
    .await?;
    let manuelle = ouverte
        .as_ref()
        .is_some_and(|(_, o)| ORIGINES_MANUELLES.contains(&o.as_str()));
    let decision = if sorti {
        "impossible"
    } else if manuelle {
        "garder"
    } else {
        "appliquer"
    };
    Ok(Some(Evaluation {
        avant: ouverte.as_ref().map(|(c, _)| *c),
        cible,
        origine: ouverte.map(|(_, o)| o),
        decision,
    }))
}

/// Issue d'un changement accepté.
pub(crate) enum Issue {
    Changee,
    Deja,
    Refusee(&'static str),
}

impl PgEnt {
    /// Applique un changement vu à l'aperçu, dans la transaction de l'import. Rien n'est fait si
    /// la classe de l'élève a bougé depuis l'aperçu.
    pub(crate) async fn appliquer_classe_rentree_tx(
        &self,
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        eleve: Uuid,
        avant: Option<Uuid>,
        cible: Uuid,
        actor: Uuid,
    ) -> Result<Issue, EntDbError> {
        let verrou: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut **tx)
        .await?;
        if verrou.is_none() {
            return Ok(Issue::Refusee("élève introuvable : classe non modifiée"));
        }
        let (annee, effet) = annee_et_effet(tx, etab, cible).await?;
        let actuelle = classe_ouverte(tx, etab, eleve, annee)
            .await?
            .map(|(c, _)| c);
        if actuelle == Some(cible) {
            return Ok(Issue::Deja);
        }
        if actuelle != avant {
            return Ok(Issue::Refusee(
                "classe modifiée depuis l'aperçu : rien changé, relancez l'aperçu",
            ));
        }
        sqlx::query("SAVEPOINT classe_rentree")
            .execute(&mut **tx)
            .await?;
        let cmd = ChangementClasse {
            etablissement_id: etab,
            eleve_id: eleve,
            classe_id: cible,
            date_effet: effet,
            acteur: actor,
        };
        match self.changer_classe_sur(tx, cmd).await {
            Ok(()) => {
                self.marquer_affectation_de_fichier_tx(tx, etab, eleve, annee)
                    .await?;
                sqlx::query("RELEASE SAVEPOINT classe_rentree")
                    .execute(&mut **tx)
                    .await?;
                Ok(Issue::Changee)
            }
            Err(
                EntDbError::SaisieInvalide(_)
                | EntDbError::ConflitDossier(_)
                | EntDbError::Domain(_),
            ) => {
                sqlx::query("ROLLBACK TO SAVEPOINT classe_rentree")
                    .execute(&mut **tx)
                    .await?;
                Ok(Issue::Refusee(
                    "changement refusé par la scolarité (dates) : à faire dans le dossier de l'élève",
                ))
            }
            Err(e) => Err(e),
        }
    }
}
