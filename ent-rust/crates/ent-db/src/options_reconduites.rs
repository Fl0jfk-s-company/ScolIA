//! Options reconduites à la réinscription (EQ071) : les enseignements choisis de l'année en cours
//! sont proposés pour l'année suivante s'ils y existent encore au niveau visé. Ils restent « choisis » :
//! le secrétariat ou la direction les valide. Un choix déjà fait pour l'année visée n'est jamais touché.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::EntDbError;
use crate::structure_offre::offre::{verifier_choix, ContexteChoix, Demande};

/// Modalités qui relèvent d'un choix de la famille (le tronc commun ne se reconduit pas).
const CHOIX: &[&str] = &[
    "langue_1",
    "langue_2",
    "langue_3",
    "option_obligatoire",
    "option_facultative",
];

pub(crate) async fn reconduire_enseignements_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee_cible: Uuid,
    niveau_cible: Option<Uuid>,
    actor: Option<Uuid>,
) -> Result<i64, EntDbError> {
    let deja: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_enseignement
                         WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee_cible)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if deja {
        return Ok(0);
    }
    let source: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT an.id, (SELECT c.niveau_id FROM ent_affectation a
                          JOIN ent_classe c ON c.id = a.classe_id AND c.etablissement_id = a.etablissement_id
                         WHERE a.etablissement_id = an.etablissement_id AND a.eleve_id = $2 AND a.annee_id = an.id
                         ORDER BY a.date_debut DESC LIMIT 1)
           FROM ent_annee_scolaire an WHERE an.etablissement_id = $1 AND an.courante",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((annee_source, niveau_source)) = source.filter(|s| s.0 != annee_cible) else {
        return Ok(0);
    };
    // Les spécialités ne suivent qu'en cas de redoublement : d'une classe à l'autre, la famille en
    // abandonne une, et ce choix ne se devine pas.
    let redouble = niveau_cible.is_some() && niveau_cible == niveau_source;
    let offres: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT cible.id FROM ent_eleve_enseignement e
           JOIN ent_offre_enseignement o ON o.id = e.offre_id AND o.etablissement_id = e.etablissement_id
           JOIN ent_offre_enseignement cible ON cible.etablissement_id = o.etablissement_id
                AND cible.annee_id = $4 AND cible.code = o.code AND cible.ferme_le IS NULL
          WHERE e.etablissement_id = $1 AND e.eleve_id = $2 AND e.annee_id = $3 AND e.etat = 'accepte'
            AND (o.modalite = ANY($5) OR ($6 AND o.modalite = 'specialite'))
            AND (NOT EXISTS (SELECT 1 FROM ent_offre_cible x
                              WHERE x.etablissement_id = $1 AND x.offre_id = cible.id)
                 OR EXISTS (SELECT 1 FROM ent_offre_cible x
                             WHERE x.etablissement_id = $1 AND x.offre_id = cible.id AND x.niveau_id = $7))
          ORDER BY o.ordre, o.code",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee_source)
    .bind(annee_cible)
    .bind(CHOIX)
    .bind(redouble)
    .bind(niveau_cible)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let mut ensemble: Vec<Uuid> = Vec::new();
    for (offre,) in offres {
        let mut essai = ensemble.clone();
        essai.push(offre);
        let violations = verifier_choix(
            &mut *conn,
            etab,
            &Demande {
                annee_id: annee_cible,
                contexte: ContexteChoix {
                    niveau_id: niveau_cible,
                    mef_id: None,
                },
                eleve_id: Some(eleve),
                ensemble: &essai,
                nouveaux: &[offre],
                jour,
                complet: false,
                forcer_capacite: false,
            },
        )
        .await?;
        // Règle ou capacité bloquante : ce choix reste à faire à la main.
        if violations.iter().any(|v| v.bloquant) {
            continue;
        }
        sqlx::query(
            "INSERT INTO ent_eleve_enseignement (id, etablissement_id, annee_id, eleve_id, offre_id, etat,
                    choisi_le, source, choisi_par, modifie_par)
             VALUES ($1,$2,$3,$4,$5,'choisi',$6,'inscription',$7,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee_cible)
        .bind(eleve)
        .bind(offre)
        .bind(jour)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        ensemble.push(offre);
    }
    Ok(ensemble.len() as i64)
}
