//! Socle 34 S12 / socle 35 : reprise de l'ancien suivi d'accompagnement (aperçu, confirmation, rejeu, rien d'effacé),
//! éprouvée contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignorée.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::inclusion_in4a::{AffecterAccompagnant, TerminerAccompagnement};
use crate::inclusion_reprise::{AppliquerReprise, ChoixAesh};
use uuid::Uuid;

#[tokio::test]
async fn reprise_apercu_confirmation_rejeu_sans_rien_effacer() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof, cpe) = (cast.direction.user_id, cast.prof.user_id, cast.cpe.user_id);
    let tom = cast.eleve_tom_id;
    let pool = ent.pool_verif();
    let (personne, agent, dispositif, aesh, reunion) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE g.etablissement_id = $1 AND p.user_id = $2")
        .bind(etab).bind(cpe).fetch_optional(pool).await.unwrap();
    let agent = match existant {
        Some(a) => a,
        None => {
            sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, 'Accompagnante', $3)")
                .bind(personne).bind(etab).bind(cpe).execute(pool).await.unwrap();
            sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
                .bind(agent).bind(etab).bind(personne).execute(pool).await.unwrap();
            agent
        }
    };
    sqlx::query("INSERT INTO ent_eleve_dispositif (id, etablissement_id, eleve_id, kind, date_debut, date_revision)
                 VALUES ($1, $2, $3, 'pps', ent_aujourdhui_etab($2) - 100, ent_aujourdhui_etab($2) + 20)")
        .bind(dispositif).bind(etab).bind(tom).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_aesh_affectation (id, etablissement_id, eleve_id, aesh_nom, heures_hebdo, date_debut, affecte_par_user_id)
                 VALUES ($1, $2, $3, 'Mme Ancienne', 6, ent_aujourdhui_etab($2) - 100, $4)")
        .bind(aesh).bind(etab).bind(tom).bind(dir).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_equipe_reunion (id, etablissement_id, eleve_id, dispositif_id, kind, date_reunion, statut, compte_rendu, cree_par_user_id)
                 VALUES ($1, $2, $3, $4, 'equipe_suivi', ent_aujourdhui_etab($2) - 30, 'tenue', 'Point fait avec la famille.', $5)")
        .bind(reunion).bind(etab).bind(tom).bind(dispositif).bind(dir).execute(pool).await.unwrap();

    assert!(interdit(
        ent.inclusion_reprise_apercu_for_actor(etab, prof, "prof")
            .await
    ));
    let a = ent
        .inclusion_reprise_apercu_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(a.dispositifs.iter().any(|d| d.id == dispositif));
    assert!(a.aesh.iter().any(|x| x.id == aesh));
    assert!(a.reunions.iter().any(|x| x.id == reunion));

    let choix = || {
        vec![ChoixAesh {
            affectation_id: aesh,
            agent_id: agent,
            type_accompagnement: "individuelle".into(),
            minutes_notifiees: 360,
        }]
    };
    let demande = |empreinte: String| AppliquerReprise {
        empreinte,
        dossiers: true,
        reunions: true,
        aesh: choix(),
    };
    assert!(refus(
        ent.inclusion_reprise_appliquer_for_actor(
            etab,
            dir,
            "direction",
            demande("périmée".into())
        )
        .await
    ));
    let fait = ent
        .inclusion_reprise_appliquer_for_actor(etab, dir, "direction", demande(a.empreinte.clone()))
        .await
        .unwrap();
    assert!(fait.dossiers >= 1 && fait.aesh == 1 && fait.reunions >= 1);

    // Rejeu : plus rien à reprendre pour ces lignes, et l'ancienne empreinte est refusée.
    assert!(refus(
        ent.inclusion_reprise_appliquer_for_actor(etab, dir, "direction", demande(a.empreinte))
            .await
    ));
    let apres = ent
        .inclusion_reprise_apercu_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        apres.dispositifs.iter().all(|x| x.id != dispositif)
            && apres.reunions.iter().all(|x| x.id != reunion)
    );
    assert!(apres.aesh.iter().all(|x| x.id != aesh));

    // Les anciennes lignes sont intactes ; les nouvelles existent.
    for (table, id) in [
        ("ent_eleve_dispositif", dispositif),
        ("ent_aesh_affectation", aesh),
        ("ent_equipe_reunion", reunion),
    ] {
        let n: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE id = $1"))
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(n, 1, "{table}");
    }
    let dossiers = ent
        .inclusion_dossiers_for_actor(etab, dir, "direction", Some(tom), false)
        .await
        .unwrap();
    assert!(dossiers
        .iter()
        .any(|d| d.piste == "mdph" && d.echeance.is_some()));
    let reunions = ent
        .inclusion_reunions_for_actor(etab, dir, "direction", tom)
        .await
        .unwrap();
    let reprise = reunions
        .iter()
        .find(|r| r.nature == "ess" && r.statut == "tenue")
        .expect("réunion reprise");
    let cr = ent
        .inclusion_reunion_comptes_rendus_for_actor(etab, dir, "direction", reprise.id)
        .await
        .unwrap();
    assert_eq!(cr[0].texte, "Point fait avec la famille.");
    assert!(ent
        .inclusion_candidats_for_actor(etab, dir, "direction", Some(tom))
        .await
        .unwrap()
        .agents
        .iter()
        .any(|x| x.id == agent));

    // L'agent désigné à la reprise est vu par les modules qui lisent encore l'ancienne table.
    let actives = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_aesh_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND aesh_user_id = $3
                AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))")
            .bind(etab).bind(tom).bind(cpe).fetch_one(pool).await.unwrap()
    };
    assert!(actives().await >= 1);

    // Retrait d'un accompagnement qui ne commence que dans dix jours : aucun accès ne doit rester, ni alors ni avant.
    let fin = || TerminerAccompagnement {
        motif: "autre".into(),
    };
    for a in ent
        .inclusion_accompagnements_for_actor(etab, dir, "direction", Some(tom), false)
        .await
        .unwrap()
    {
        ent.inclusion_accompagnement_terminer_for_actor(etab, dir, "direction", a.id, fin())
            .await
            .unwrap();
    }
    assert_eq!(actives().await, 0);
    let futur = AffecterAccompagnant {
        eleve_id: tom,
        agent_id: agent,
        type_accompagnement: "individuelle".into(),
        minutes_notifiees: 360,
        du: Some(ent.aujourdhui_etablissement(etab).await.unwrap() + chrono::Duration::days(10)),
        temporaire: false,
    };
    let v = ent
        .inclusion_accompagnement_affecter_for_actor(etab, dir, "direction", futur)
        .await
        .unwrap();
    assert!(actives().await >= 1);
    ent.inclusion_accompagnement_terminer_for_actor(etab, dir, "direction", v.id, fin())
        .await
        .unwrap();
    assert_eq!(actives().await, 0);
}
