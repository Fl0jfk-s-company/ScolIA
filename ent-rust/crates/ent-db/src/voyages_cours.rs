//! Socle 42, lot V3 : impact pédagogique d'une sortie (VOY-285, VOY-206) et avis au professeur dont la séance est vidée
//! (VOY-284 : à l'autorisation puis à J-7, une fois chacun). Seuls des nombres et des libellés de classe circulent.
//! **Limite** : les séances de groupes (sans classe) ne sont pas rattachées.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_types::voyages::{ImpactCoursDto, SeanceVideeDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, interdit, tx};
use ent_auth::Action;

async fn seances_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<(Uuid, SeanceVideeDto)>, EntDbError> {
    let l: Vec<(NaiveDate, NaiveTime, NaiveTime, String, String, Uuid, i64, i64)> = sqlx::query_as(
        "SELECT es.jour, es.heure_debut, es.heure_fin, es.classe, es.matiere_libelle,
                COALESCE(es.remplacant_user_id, es.prof_user_id),
                (SELECT count(DISTINCT sp.eleve_id) FROM ent_sortie_participant sp
                   JOIN ent_affectation af ON af.etablissement_id = sp.etablissement_id AND af.eleve_id = sp.eleve_id
                  WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN ('desiste','retire','liste_attente')
                    AND af.classe_id = es.classe_id AND af.date_debut <= es.jour AND (af.date_fin IS NULL OR af.date_fin >= es.jour)),
                (SELECT count(DISTINCT af.eleve_id) FROM ent_affectation af
                  WHERE af.etablissement_id = $1 AND af.classe_id = es.classe_id
                    AND af.date_debut <= es.jour AND (af.date_fin IS NULL OR af.date_fin >= es.jour))
           FROM ent_sortie s
           JOIN ent_edt_seance es ON es.etablissement_id = s.etablissement_id
                AND es.jour BETWEEN (s.debut AT TIME ZONE 'Europe/Paris')::date AND (s.fin AT TIME ZONE 'Europe/Paris')::date
          WHERE s.etablissement_id = $1 AND s.id = $2 AND es.classe_id IS NOT NULL AND es.statut NOT IN ('annulee', 'retiree')
            AND (es.jour + es.heure_debut) < (s.fin AT TIME ZONE 'Europe/Paris')
            AND (es.jour + es.heure_fin) > (s.debut AT TIME ZONE 'Europe/Paris')
          ORDER BY es.jour, es.heure_debut, es.classe",
    )
    .bind(etab).bind(sortie).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter()
        .filter(|x| x.6 > 0)
        .map(
            |(jour, heure_debut, heure_fin, classe, matiere, prof_user_id, partants, effectif)| {
                (
                    prof_user_id,
                    SeanceVideeDto {
                        jour,
                        heure_debut,
                        heure_fin,
                        classe,
                        matiere,
                        partants,
                        effectif,
                    },
                )
            },
        )
        .collect())
}

async fn conflits_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<String>, EntDbError> {
    let l: Vec<(String,)> = sqlx::query_as(
        "WITH s AS (SELECT (debut AT TIME ZONE 'Europe/Paris')::date AS du, (fin AT TIME ZONE 'Europe/Paris')::date AS au
                      FROM ent_sortie WHERE etablissement_id = $1 AND id = $2),
              classes AS (SELECT DISTINCT c.id, c.libelle FROM ent_sortie_participant sp
                            JOIN ent_affectation af ON af.etablissement_id = sp.etablissement_id AND af.eleve_id = sp.eleve_id
                            JOIN ent_classe c ON c.id = af.classe_id, s
                           WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN ('desiste','retire','liste_attente')
                             AND af.date_debut <= s.au AND (af.date_fin IS NULL OR af.date_fin >= s.du))
         SELECT 'Devoir « ' || d.titre || ' » le ' || to_char(d.date_devoir, 'DD/MM') || ' (' || d.classe || ')'
           FROM ent_devoir d, s
          WHERE d.etablissement_id = $1 AND d.date_devoir BETWEEN s.du AND s.au AND d.classe IN (SELECT libelle FROM classes)
         UNION ALL
         SELECT 'Conseil de classe de ' || cl.libelle || ' le ' || to_char(k.debut AT TIME ZONE 'Europe/Paris', 'DD/MM')
           FROM cns_conseil k JOIN classes cl ON cl.id = k.classe_id, s
          WHERE k.etablissement_id = $1 AND (k.debut AT TIME ZONE 'Europe/Paris')::date BETWEEN s.du AND s.au
            AND k.etat <> 'annule'
          ORDER BY 1",
    )
    .bind(etab).bind(sortie).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter().map(|x| x.0).collect())
}

/// VOY-282 : élèves des classes qui ont au moins un partant, affectés pendant la sortie et qui ne partent pas.
async fn non_partants_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<String>, EntDbError> {
    let l: Vec<(String,)> = sqlx::query_as(
        "WITH s AS (SELECT (debut AT TIME ZONE 'Europe/Paris')::date AS du, (fin AT TIME ZONE 'Europe/Paris')::date AS au
                      FROM ent_sortie WHERE etablissement_id = $1 AND id = $2),
              partants AS (SELECT eleve_id FROM ent_sortie_participant
                            WHERE etablissement_id = $1 AND sortie_id = $2 AND etat NOT IN ('desiste','retire','liste_attente')),
              classes AS (SELECT DISTINCT af.classe_id FROM ent_affectation af
                            JOIN partants p ON p.eleve_id = af.eleve_id, s
                           WHERE af.etablissement_id = $1 AND af.classe_id IS NOT NULL
                             AND af.date_debut <= s.au AND (af.date_fin IS NULL OR af.date_fin >= s.du))
         SELECT DISTINCT e.nom || ' ' || e.prenom || ' (' || c.libelle || ')'
           FROM ent_affectation af
           JOIN classes k ON k.classe_id = af.classe_id
           JOIN ent_classe c ON c.id = af.classe_id
           JOIN ent_eleve e ON e.etablissement_id = af.etablissement_id AND e.id = af.eleve_id, s
          WHERE af.etablissement_id = $1 AND af.date_debut <= s.au AND (af.date_fin IS NULL OR af.date_fin >= s.du)
            AND af.eleve_id NOT IN (SELECT eleve_id FROM partants)
          ORDER BY 1",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|x| x.0).collect())
}

/// À J-3, la vie scolaire reçoit une fois le nombre d'élèves à accueillir (la liste est sur la fiche de la sortie).
async fn prevenir_accueil_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    titre: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let n = non_partants_tx(&mut *conn, etab, sortie).await?.len();
    if n == 0 {
        return Ok(());
    }
    let corps = format!("{n} élève(s) ne partent pas à la sortie « {titre} » et restent à accueillir.");
    let comptes = crate::voyages_reactions::comptes_avec(&mut *conn, etab, Action::AbsencesJustifier)
        .await
        .map_err(db)?;
    for user in comptes {
        crate::notifications::notifier_personne(
            &mut *conn,
            crate::notifications::EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: user,
                kind: "voyages.non_partants",
                titre: "Sortie : élèves à accueillir",
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: sortie,
                cle_dedup: format!("voyage_accueil:{sortie}:{user}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            sortie,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

/// Avis aux professeurs d'une sortie autorisée (et de nouveau à J-7). Rejouable : une seule fois par professeur et par
/// moment.
pub(crate) async fn prevenir_professeurs_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    jours_avant: i64,
    maintenant: DateTime<Utc>,
) -> Result<usize, EntDbError> {
    let seances = seances_tx(&mut *conn, etab, sortie).await?;
    if seances.is_empty() {
        return Ok(0);
    }
    let titre: String =
        sqlx::query_scalar("SELECT titre FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(sortie)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let mut profs: std::collections::BTreeMap<Uuid, Vec<&SeanceVideeDto>> = Default::default();
    for (prof, s) in &seances {
        profs.entry(*prof).or_default().push(s);
    }
    if jours_avant <= 3 {
        prevenir_accueil_tx(&mut *conn, etab, sortie, &titre, maintenant).await?;
    }
    let moment = if jours_avant <= 7 { "j7" } else { "autorisee" };
    let mut n = 0;
    for (prof, l) in profs {
        let lignes: Vec<String> = l
            .iter()
            .take(8)
            .map(|s| {
                format!(
                    "{} {} {} : {} élève(s) sur {} absent(s)",
                    s.jour.format("%d/%m"),
                    s.heure_debut.format("%H:%M"),
                    s.classe,
                    s.partants,
                    s.effectif
                )
            })
            .collect();
        let mut corps = format!(
            "La sortie « {titre} » vide {} de vos séances. {}. Pensez au travail des élèves qui restent.",
            l.len(),
            lignes.join(" ; ")
        );
        if l.len() > 8 {
            corps.push_str(" Les autres séances sont sur la fiche de la sortie.");
        }
        crate::notifications::notifier_personne(
            &mut *conn,
            crate::notifications::EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: prof,
                kind: "voyages.cours_impacte",
                titre: "Sortie : séances concernées",
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: sortie,
                cle_dedup: format!("voyage_cours:{sortie}:{prof}:{moment}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            sortie,
            maintenant,
        )
        .await?;
        n += 1;
    }
    Ok(n)
}

impl PgEnt {
    /// VOY-285 : ce que la sortie fait aux cours, avant de l'autoriser.
    pub async fn voyage_impact_cours(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ImpactCoursDto, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur
            || acces.a(Action::VoyagesModifier)
            || acces.a(Action::VoyagesValider)
            || acces.a(Action::VoyagesAutoriser))
        {
            return Err(interdit());
        }
        let seances = seances_tx(&mut t, a.etablissement_id, id).await?;
        let conflits = conflits_tx(&mut t, a.etablissement_id, id).await?;
        let non_partants = non_partants_tx(&mut t, a.etablissement_id, id).await?;
        let professeurs = seances
            .iter()
            .map(|s| s.0)
            .collect::<std::collections::HashSet<_>>()
            .len();
        Ok(ImpactCoursDto {
            seances: seances.into_iter().map(|s| s.1).collect(),
            professeurs,
            conflits,
            non_partants,
        })
    }
}
