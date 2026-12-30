//! Socle 37 orientation, lot OR10 : tableaux de pilotage et fil de parcours, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo};
use uuid::Uuid;

#[tokio::test]
async fn or10_tableaux_et_fil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();

    // ── Tableau du PP / gestionnaire : un CPE sans mission de professeur principal n'y accède pas.
    assert!(interdit(
        ent.orientation_tableau_pp_for_actor(etab, cpe, "cpe", false)
            .await
    ));
    assert!(interdit(
        ent.orientation_tableau_pp_for_actor(etab, par, "parent", false)
            .await
    ));
    let tous = ent
        .orientation_tableau_pp_for_actor(etab, adm, "administratif", false)
        .await
        .unwrap();
    let relancer = ent
        .orientation_tableau_pp_for_actor(etab, adm, "administratif", true)
        .await
        .unwrap();
    assert!(relancer.len() <= tous.len() && relancer.iter().all(|l| l.a_relancer));
    assert!(
        tous.windows(2)
            .all(|w| (w[0].nom.as_str(), w[0].prenom.as_str())
                <= (w[1].nom.as_str(), w[1].prenom.as_str())),
        "tri par nom"
    );

    // ── Tableau de la direction : direction seule.
    assert!(interdit(
        ent.orientation_tableau_direction_for_actor(etab, adm, "administratif")
            .await
    ));
    let niveaux = ent
        .orientation_tableau_direction_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(niveaux
        .iter()
        .all(|n| n.rencontres_faites <= n.rencontres_attendues
            && n.fiches_reportees <= n.fiches_validees));

    // ── Fil de parcours : un élève neuf, mineur, rattaché à la famille de Léa, avec un carnet privé et un carnet partagé avec la famille.
    let nv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, 'Fil', 'Or10', 'actif', (now() - interval '15 years')::date, now(), now())")
        .bind(nv).bind(etab).execute(pool).await.unwrap();
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: nv,
        user_id: par,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    let annee: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    for (titre, vis) in [
        ("Secret", "privee"),
        ("Pour l'équipe", "partagee_equipe"),
        ("Pour tous", "partagee_famille"),
    ] {
        sqlx::query("INSERT INTO ent_ori_carnet_entree (id, etablissement_id, eleve_id, annee_id, nature, titre, visibilite) VALUES ($1, $2, $3, $4, 'reflexion', $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(nv).bind(annee).bind(titre).bind(vis).execute(pool).await.unwrap();
    }
    sqlx::query("INSERT INTO ent_ori_reorientation (id, etablissement_id, eleve_id, annee_id, demande_par, demande_origine, motif) VALUES ($1, $2, $3, $4, $5, 'famille', 'Test')")
        .bind(Uuid::new_v4()).bind(etab).bind(nv).bind(annee).bind(par).execute(pool).await.unwrap();
    let titres = |v: &[crate::orientation_or10::EvenementFil]| {
        v.iter().map(|e| e.titre.clone()).collect::<Vec<_>>()
    };
    let famille = titres(
        &ent.orientation_fil_for_actor(etab, par, "parent", Some(nv))
            .await
            .unwrap(),
    );
    assert!(
        famille.contains(&"Pour tous".to_string())
            && !famille.contains(&"Pour l'équipe".to_string())
            && !famille.contains(&"Secret".to_string())
    );
    let equipe = titres(
        &ent.orientation_fil_for_actor(etab, adm, "administratif", Some(nv))
            .await
            .unwrap(),
    );
    assert!(
        equipe.contains(&"Pour l'équipe".to_string())
            && equipe.contains(&"Pour tous".to_string())
            && !equipe.contains(&"Secret".to_string())
    );
    assert!(equipe.contains(&"Demande de réorientation".to_string()));
    assert!(
        ent.orientation_fil_for_actor(etab, par, "parent", Some(Uuid::new_v4()))
            .await
            .is_err(),
        "élève sans lien"
    );
    assert!(ent
        .orientation_fil_for_actor(etab, par, "parent", None)
        .await
        .is_err());
}
