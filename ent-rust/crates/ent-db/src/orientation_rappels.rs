//! Socle 37, OR11 : rappels et échéances de l'orientation (§18). Tâche de fond `orientation.rappels`, rejouable : chaque avis porte une
//! clé, un même fait n'est jamais renvoyé. Les textes ne disent ni l'élève ni le contenu. En année tenue en doublon sans accord de la
//! direction, rien ne part aux familles ni aux élèves (R-OR32).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::orientation_avis::prevenir_famille;
use crate::orientation_or2::annee_ou_courante;
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// La date `nature` du calendrier de l'année tombe-t-elle dans `jours` jours ? (liste de décalages ; négatif : passée).
async fn echeance(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    nature: &str,
    jours: &[i32],
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_calendrier_date WHERE etablissement_id = $1 AND annee_id = $2 AND nature = $3 AND retire_le IS NULL
                           AND (le - ent_aujourdhui_etab($1)) = ANY($4))")
        .bind(etab).bind(annee).bind(nature).bind(jours).fetch_one(conn).await.map_err(db)
}

async fn avis_agents(
    conn: &mut PgConnection,
    etab: Uuid,
    comptes: &[Uuid],
    kind: &str,
    titre: &str,
    corps: &str,
    objet: Uuid,
    cle: String,
) -> Result<u64, EntDbError> {
    let avis = Avis {
        etablissement_id: etab,
        kind,
        titre,
        corps,
        eleve_id: None,
        objet_id: objet,
        cle,
    };
    Ok(notifier_comptes(conn, &avis, comptes).await? as u64)
}

/// Avis au seul compte de l'élève (Parcoursup : la famille d'un majeur n'est pas destinataire, R-OR23).
async fn avis_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
    cle: String,
) -> Result<u64, EntDbError> {
    if crate::orientation_or1::avis_familles_suspendus(conn, etab).await? {
        return Ok(0);
    }
    let comptes: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL")
        .bind(etab).bind(eleve).fetch_all(&mut *conn).await.map_err(db)?;
    avis_agents(conn, etab, &comptes, kind, titre, corps, eleve, cle).await
}

impl PgEnt {
    /// Les rappels dus d'un établissement, à l'instant présent.
    pub async fn orientation_rappels(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut n = 0u64;
        // Activités et rencontres des 36 prochaines heures.
        let activites: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT a.id, p.eleve_id FROM ent_ori_activite a JOIN ent_ori_participation p ON p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.retire_le IS NULL AND p.inscription <> 'attente'
              WHERE a.etablissement_id = $1 AND a.etat = 'publiee' AND a.debut > now() AND a.debut <= now() + interval '36 hours' LIMIT 5000")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (activite, eleve) in activites {
            prevenir_famille(
                &mut tx,
                etab,
                eleve,
                "orientation.activite_rappel",
                "Activité d'orientation bientôt",
                "Ouvrez ScolIA pour voir la date et le lieu.",
                activite,
                format!("ori:act:{activite}:{eleve}"),
            )
            .await?;
            n += 1;
        }
        let rencontres: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
            "SELECT id, eleve_id, extract(epoch FROM prevue_le)::bigint FROM ent_ori_rencontre
              WHERE etablissement_id = $1 AND etat IN ('proposee', 'confirmee') AND prevue_le > now() AND prevue_le <= now() + interval '36 hours' LIMIT 5000")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (rencontre, eleve, quand) in rencontres {
            prevenir_famille(
                &mut tx,
                etab,
                eleve,
                "orientation.rencontre_rappel",
                "Rencontre d'orientation bientôt",
                "Ouvrez ScolIA pour voir la date et confirmer si besoin.",
                rencontre,
                format!("ori:renc:{rencontre}:{quand}"),
            )
            .await?;
            n += 1;
        }
        // Les échéances du calendrier de l'année courante (aucune année : rien d'autre).
        let Ok(annee) = annee_ou_courante(&mut tx, etab, None).await else {
            tx.commit().await.map_err(db)?;
            return Ok(n);
        };
        let campagne: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_ori_aff_campagne WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(campagne) = campagne {
            for jours in [7, 1] {
                if echeance(&mut tx, etab, annee, "affelnet_famille_fin", &[jours]).await? {
                    for eleve in crate::orientation_or5_suite::familles_sans_saisie(
                        &mut tx, etab, annee, campagne,
                    )
                    .await?
                    {
                        prevenir_famille(
                            &mut tx,
                            etab,
                            eleve,
                            "affectation.rappel_saisie",
                            "Affectation : la saisie ferme bientôt",
                            "Ouvrez ScolIA pour préparer ou déclarer les vœux.",
                            campagne,
                            format!("ori:aff:fin:{campagne}:{eleve}:{jours}"),
                        )
                        .await?;
                        n += 1;
                    }
                }
            }
            if echeance(&mut tx, etab, annee, "affelnet_resultats", &[0, -1]).await? {
                let l: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT id, eleve_id FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND declare_par = 'secretariat' LIMIT 5000")
                    .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
                for (resultat, eleve) in l {
                    prevenir_famille(
                        &mut tx,
                        etab,
                        eleve,
                        "affectation.resultat_publie",
                        "Affectation : un résultat est disponible",
                        "Ouvrez ScolIA pour le consulter.",
                        resultat,
                        format!("ori:aff:res:{resultat}"),
                    )
                    .await?;
                    n += 1;
                }
            }
            if echeance(&mut tx, etab, annee, "affelnet_resultats", &[-3]).await? {
                let l: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT id, eleve_id FROM ent_ori_aff_resultat WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND issue = 'affecte' AND inscrit_le IS NULL LIMIT 5000")
                    .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
                for (resultat, eleve) in l {
                    prevenir_famille(&mut tx, etab, eleve, "affectation.inscription_attendue", "Affectation : pensez à l'inscription", "L'inscription auprès de l'établissement d'accueil est à faire. Ouvrez ScolIA.", resultat, format!("ori:aff:insc:{resultat}")).await?;
                    n += 1;
                }
            }
        }
        if echeance(&mut tx, etab, annee, "fiche_avenir_consultable", &[0, -1]).await? {
            let l: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND annee_id = $2 AND etat <> 'brouillon' LIMIT 5000")
                .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
            for eleve in l {
                n += avis_eleve(
                    &mut tx,
                    etab,
                    eleve,
                    "parcoursup.fiche_consultable",
                    "Ta fiche Avenir est consultable",
                    "Ouvre ScolIA pour la lire.",
                    format!("ori:fiche:vue:{eleve}:{annee}"),
                )
                .await?;
            }
        }
        for jours in [3, 1] {
            if echeance(&mut tx, etab, annee, "psup_confirmation_fin", &[jours]).await? {
                let l: Vec<Uuid> = sqlx::query_scalar("SELECT DISTINCT eleve_id FROM ent_ori_psup_voeu WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL LIMIT 5000")
                    .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
                for eleve in l {
                    n += avis_eleve(
                        &mut tx,
                        etab,
                        eleve,
                        "parcoursup.rappel_confirmation",
                        "Parcoursup : la confirmation des vœux ferme bientôt",
                        "Vérifie tes vœux sur la plateforme.",
                        format!("ori:psup:conf:{annee}:{eleve}:{jours}"),
                    )
                    .await?;
                }
            }
        }
        for jours in [14, 3] {
            if echeance(&mut tx, etab, annee, "fiche_avenir_limite", &[jours]).await? {
                // Les professeurs principaux dont un élève ayant déclaré un vœu n'a pas de fiche validée.
                let pp: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT DISTINCT pe.user_id FROM ent_mission m
                       JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id
                       JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id AND pe.user_id IS NOT NULL
                       JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                       JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id AND p.nature = 'classe'
                       JOIN ent_affectation a ON a.etablissement_id = m.etablissement_id AND a.classe_id = p.cible_id AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
                       JOIN ent_ori_psup_voeu v ON v.etablissement_id = a.etablissement_id AND v.eleve_id = a.eleve_id AND v.annee_id = $2 AND v.retire_le IS NULL
                      WHERE m.etablissement_id = $1 AND m.annule_le IS NULL AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1))
                        AND NOT EXISTS (SELECT 1 FROM ent_ori_fiche_avenir f WHERE f.etablissement_id = a.etablissement_id AND f.eleve_id = a.eleve_id AND f.annee_id = $2 AND f.etat <> 'brouillon')")
                    .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
                n += avis_agents(
                    &mut tx,
                    etab,
                    &pp,
                    "parcoursup.fiche_a_preparer",
                    "Fiches Avenir à préparer",
                    "La date limite approche. Ouvrez ScolIA pour voir les fiches.",
                    annee,
                    format!("ori:fiche:prep:{annee}:{jours}"),
                )
                .await?;
                let avis_ouverts: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_avis_chef WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'brouillon')")
                    .bind(etab).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
                if avis_ouverts {
                    let direction: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction' AND etat = 'ouvert'
                                                                     AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))")
                        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
                    n += avis_agents(
                        &mut tx,
                        etab,
                        &direction,
                        "parcoursup.avis_a_donner",
                        "Avis du chef d'établissement à valider",
                        "Des avis attendent votre validation. Ouvrez ScolIA.",
                        annee,
                        format!("ori:avis:{annee}:{jours}"),
                    )
                    .await?;
                }
            }
        }
        // Sans solution : un point par semaine au responsable désigné.
        let suivis: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT id, responsable_user_id, to_char(ent_aujourdhui_etab($1), 'IYYY-IW') FROM ent_ori_suivi
              WHERE etablissement_id = $1 AND etat = 'ouvert' AND responsable_user_id IS NOT NULL AND ouvert_le < now() - interval '7 days' LIMIT 1000")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (suivi, responsable, semaine) in suivis {
            n += avis_agents(
                &mut tx,
                etab,
                &[responsable],
                "orientation.sans_solution_point",
                "Un suivi d'orientation attend un point",
                "Ouvrez ScolIA pour faire le point.",
                suivi,
                format!("ori:suivi:{suivi}:{semaine}"),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn orientation_rappels_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("orientation_rappels"),
            "SELECT etablissement_id FROM ent_ori_calendrier_date WHERE retire_le IS NULL
             UNION SELECT etablissement_id FROM ent_ori_activite WHERE etat = 'publiee' AND debut > now()
             UNION SELECT etablissement_id FROM ent_ori_rencontre WHERE etat IN ('proposee', 'confirmee') AND prevue_le > now()
             UNION SELECT etablissement_id FROM ent_ori_suivi WHERE etat = 'ouvert'",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // Un établissement en erreur n'empêche pas les autres.
            match self.orientation_rappels(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, erreur = %e, "rappels d'orientation"),
            }
        }
        Ok(total)
    }
}
