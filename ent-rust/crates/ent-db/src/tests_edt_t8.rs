//! Socle 10, lots T8b et T16 : génération et réparation (base de labo).

use ent_auth::Role;
use uuid::Uuid;

use crate::edt_versions::{NouveauPlacement, PositionPlacement};
use crate::tests_edt_t1_t2::{acteur, decor, labo};

async fn donner_cours(
    ent: &crate::service::PgEnt,
    etab: Uuid,
    prof: Uuid,
    cours: Uuid,
    heures: f64,
) {
    sqlx::query("UPDATE ent_cours SET heures_hebdo = $2::float8::numeric WHERE id = $1")
        .bind(cours)
        .bind(heures)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, cours_id)
         SELECT $1, $2, c.annee_id, $3, c.libelle, c.id FROM ent_cours c WHERE c.id = $4",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(prof)
    .bind(cours)
    .execute(ent.pool())
    .await
    .unwrap();
}

async fn placements(ent: &crate::service::PgEnt, version: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_edt_placement WHERE version_id = $1")
        .bind(version)
        .fetch_one(ent.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn la_generation_propose_un_brouillon_sans_toucher_au_depart() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let dir = acteur(&cast, cast.direction.user_id, Role::Direction);
    donner_cours(&ent, e, cast.prof.user_id, d.cours, 3.0).await;
    donner_cours(&ent, e, cast.prof.user_id, d.cours2, 2.0).await;
    let v = ent
        .edt_version_creer(&dir, d.annee_id, "Rentrée", None, None)
        .await
        .unwrap();

    // Un professeur ne lance pas de calcul.
    let prof = acteur(&cast, cast.prof.user_id, Role::Prof);
    assert!(ent
        .edt_generation_demander(&prof, v.id, "completer", None)
        .await
        .is_err());
    assert!(ent
        .edt_generation_demander(&dir, v.id, "n'importe", None)
        .await
        .is_err());

    let g = ent
        .edt_generation_demander(&dir, v.id, "completer", Some(3))
        .await
        .unwrap();
    assert_eq!(g.etat, "en_calcul");
    // Un seul calcul à la fois.
    assert!(ent
        .edt_generation_demander(&dir, v.id, "completer", None)
        .await
        .is_err());
    ent.edt_generation_executer(e, dir.role, g.id)
        .await
        .unwrap();

    let g = ent.edt_generation(&dir, g.id).await.unwrap();
    assert_eq!(
        (g.etat.as_str(), g.motif_echec.as_deref()),
        ("terminee", None)
    );
    assert_eq!(g.non_placees, 0);
    let proposition = g.version_id.unwrap();
    assert!(g.placees >= 5, "{}", g.placees);
    assert_eq!(
        placements(&ent, v.id).await,
        0,
        "le brouillon de départ n'est pas modifié"
    );
    assert_eq!(placements(&ent, proposition).await, i64::from(g.placees));
    let (etat, origine): (String, String) =
        sqlx::query_as("SELECT etat, origine FROM ent_edt_version WHERE id = $1")
            .bind(proposition)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(
        (etat.as_str(), origine.as_str()),
        ("brouillon", "generation")
    );
    assert!(ent
        .edt_version_conflits(&dir, proposition)
        .await
        .unwrap()
        .is_empty());

    // Réparer une proposition saine ne déplace rien.
    let r = ent
        .edt_generation_demander(&dir, proposition, "reparer", None)
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, r.id)
        .await
        .unwrap();
    let r = ent.edt_generation(&dir, r.id).await.unwrap();
    assert_eq!(
        (r.etat.as_str(), r.deplacees, r.non_placees),
        ("terminee", 0, 0)
    );
    assert_eq!(
        ent.edt_generations(&dir, d.annee_id).await.unwrap().len(),
        2
    );
}

#[tokio::test]
async fn l_impossible_est_dit_et_les_verrous_restent() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let dir = acteur(&cast, cast.direction.user_id, Role::Direction);
    // Bien plus d'heures que la semaine n'en contient.
    donner_cours(&ent, e, cast.prof.user_id, d.cours, 38.0).await;
    donner_cours(&ent, e, cast.prof.user_id, d.cours2, 20.0).await;
    let v = ent
        .edt_version_creer(&dir, d.annee_id, "Trop", None, None)
        .await
        .unwrap();
    let g = ent
        .edt_generation_demander(&dir, v.id, "recalculer", None)
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, g.id)
        .await
        .unwrap();
    let g = ent.edt_generation(&dir, g.id).await.unwrap();
    assert!(g.non_placees > 0);
    assert_eq!(g.manques.len(), g.non_placees as usize);
    assert!(g
        .manques
        .iter()
        .all(|m| m.intervenant_pris > 0 || m.classe_prise > 0));

    // Un verrou posé sur la proposition ne bouge pas quand on recalcule.
    let proposition = g.version_id.unwrap();
    let (verrou, jour, code): (Uuid, i16, String) = sqlx::query_as(
        "UPDATE ent_edt_placement SET verrouille = true
          WHERE id = (SELECT id FROM ent_edt_placement WHERE version_id = $1 ORDER BY id LIMIT 1)
         RETURNING cours_id, jour_semaine, creneau_debut_code",
    )
    .bind(proposition)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let h = ent
        .edt_generation_demander(&dir, proposition, "recalculer", Some(9))
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, h.id)
        .await
        .unwrap();
    let h = ent.edt_generation(&dir, h.id).await.unwrap();
    let garde: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_edt_placement WHERE version_id = $1 AND verrouille AND cours_id = $2
            AND jour_semaine = $3 AND creneau_debut_code = $4",
    )
    .bind(h.version_id.unwrap())
    .bind(verrou)
    .bind(jour)
    .bind(code)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(garde, 1);
}

/// Une temporaire ne place que son périmètre, autour des cours de la base qui continuent.
#[tokio::test]
async fn une_version_temporaire_ne_recalcule_pas_toute_l_annee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let dir = acteur(&cast, cast.direction.user_id, Role::Direction);
    donner_cours(&ent, e, cast.prof.user_id, d.cours, 3.0).await;
    donner_cours(&ent, e, cast.prof.user_id, d.cours2, 12.0).await;
    let v = ent
        .edt_version_creer(&dir, d.annee_id, "Rentrée", None, None)
        .await
        .unwrap();
    let g = ent
        .edt_generation_demander(&dir, v.id, "completer", None)
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, g.id)
        .await
        .unwrap();
    let base = ent
        .edt_generation(&dir, g.id)
        .await
        .unwrap()
        .version_id
        .unwrap();

    let t = ent
        .edt_version_creer(&dir, d.annee_id, "Semaine des oraux", Some(base), None)
        .await
        .unwrap();
    // Sans périmètre, il n'y a rien à placer.
    let vide = ent
        .edt_generation_demander(&dir, t.id, "completer", None)
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, vide.id)
        .await
        .unwrap();
    assert_eq!(
        ent.edt_generation(&dir, vide.id)
            .await
            .unwrap()
            .motif_echec
            .as_deref(),
        Some("rien_a_placer")
    );

    sqlx::query("INSERT INTO ent_edt_version_perimetre (version_id, etablissement_id, cours_id) VALUES ($1, $2, $3)")
        .bind(t.id)
        .bind(e)
        .bind(d.cours)
        .execute(ent.pool())
        .await
        .unwrap();
    let g = ent
        .edt_generation_demander(&dir, t.id, "completer", Some(5))
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, g.id)
        .await
        .unwrap();
    let g = ent.edt_generation(&dir, g.id).await.unwrap();
    assert_eq!(
        (g.etat.as_str(), g.placees, g.non_placees),
        ("terminee", 3, 0)
    );
    let (autres, heurts): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE p.cours_id <> $2),
                count(*) FILTER (WHERE EXISTS (SELECT 1 FROM ent_edt_placement b WHERE b.version_id = $3 AND b.cours_id = $4
                                                  AND b.jour_semaine = p.jour_semaine AND b.creneau_debut_code = p.creneau_debut_code))
           FROM ent_edt_placement p WHERE p.version_id = $1",
    )
    .bind(g.version_id.unwrap())
    .bind(d.cours)
    .bind(base)
    .bind(d.cours2)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!((autres, heurts), (0, 0));
}

/// Deux classes dans la même salle à la même heure : la réparation change la proposition, pas seulement le bilan.
#[tokio::test]
async fn reparer_un_conflit_de_salle_change_la_proposition() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let dir = acteur(&cast, cast.direction.user_id, Role::Direction);
    let autre = Uuid::new_v4();
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, 'T8', 'Classe T8')")
        .bind(classe)
        .bind(e)
        .bind(d.annee_id)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, classe_id, ouvert_le) VALUES ($1,$2,$3,'Anglais T8',$4,$5)",
    )
    .bind(autre)
    .bind(e)
    .bind(d.annee_id)
    .bind(classe)
    .bind(d.annee_debut)
    .execute(ent.pool())
    .await
    .unwrap();
    let v = ent
        .edt_version_creer(&dir, d.annee_id, "Salle prise", None, None)
        .await
        .unwrap();
    for cours_id in [d.cours, autre] {
        let position = PositionPlacement {
            jour_semaine: 2,
            creneau_debut_code: "M1".into(),
            duree_creneaux: 1,
            semaine_type: "toutes".into(),
            lieux: vec![d.salle],
        };
        ent.edt_placement_creer(
            &dir,
            NouveauPlacement {
                version_id: v.id,
                cours_id,
                position,
            },
        )
        .await
        .unwrap();
    }
    assert!(!ent
        .edt_version_conflits(&dir, v.id)
        .await
        .unwrap()
        .is_empty());
    let g = ent
        .edt_generation_demander(&dir, v.id, "reparer", None)
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, g.id)
        .await
        .unwrap();
    let g = ent.edt_generation(&dir, g.id).await.unwrap();
    assert_eq!((g.etat.as_str(), g.non_placees), ("terminee", 0));
    assert!(ent
        .edt_version_conflits(&dir, g.version_id.unwrap())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn les_limites_de_journee_se_reglent_et_les_contraintes_l_emportent() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let d = decor(&ent, &cast).await;
    let e = cast.etablissement_id;
    let dir = acteur(&cast, cast.direction.user_id, Role::Direction);
    let prof = acteur(&cast, cast.prof.user_id, Role::Prof);
    donner_cours(&ent, e, cast.prof.user_id, d.cours, 6.0).await;

    let mut r = ent.edt_calcul_reglage(&dir).await.unwrap();
    assert_eq!(
        (r.pause_eleves, r.amplitude_eleves, r.obligatoire),
        (60, 540, false)
    );
    assert!(ent.edt_calcul_reglage(&prof).await.is_err());
    r.amplitude_eleves = 30;
    assert!(ent.edt_calcul_reglage_ecrire(&dir, r).await.is_err());
    // Une heure de cours au plus par jour, obligatoire : cinq jours ne prennent pas six séances.
    r.amplitude_eleves = 60;
    r.obligatoire = true;
    ent.edt_calcul_reglage_ecrire(&dir, r).await.unwrap();
    assert_eq!(ent.edt_calcul_reglage(&dir).await.unwrap(), r);

    let v = ent
        .edt_version_creer(&dir, d.annee_id, "Limites", None, None)
        .await
        .unwrap();
    let g = ent
        .edt_generation_demander(&dir, v.id, "completer", None)
        .await
        .unwrap();
    ent.edt_generation_executer(e, dir.role, g.id)
        .await
        .unwrap();
    let g = ent.edt_generation(&dir, g.id).await.unwrap();
    assert_eq!(g.etat, "terminee");
    assert!(g.non_placees >= 1, "{g:?}");
    assert!(g.manques.iter().all(|m| m.journee_hors_limite > 0));
    assert_eq!(g.journees_longues, 0);
}
