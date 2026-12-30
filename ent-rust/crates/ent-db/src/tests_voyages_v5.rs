//! Socle 42, lot V5a (migration 736) : événements de terrain, alerte « non remis », réunion des parents.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v2a::{suivi, Suivi};
use crate::voyages_terrain::{ReunionSaisie, TerrainSaisie};
use chrono::{Duration, Utc};
use ent_auth::Role;

async fn en_cours(x: &Suivi) {
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'parti' WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'inscrit'")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_sortie SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
}

fn saisie(type_: &str, texte: &str) -> TerrainSaisie {
    TerrainSaisie {
        type_: type_.into(),
        texte: texte.into(),
        nouvelle_heure_retour: None,
        proposer_avis: false,
    }
}

/// Les événements de terrain exigent une sortie en cours et un acteur de la sortie ; le retard porte une nouvelle heure postérieure
/// à la fin ; un incident grave ne propose aucun avis ; ajout seul ; la trace ne contient pas le texte libre.
#[tokio::test]
async fn evenements_de_terrain() {
    let Some(x) = suivi().await else { return };
    let prof = x.c.a(x.c.prof, Role::Prof);
    // Pas encore partie : refus.
    assert!(x
        .c
        .ent
        .voyage_terrain_declarer(&prof, x.s.id, saisie("point_situation", "Bien arrivés"))
        .await
        .is_err());
    en_cours(&x).await;
    let parent = x.c.a(x.c.parent, Role::Parent);
    assert!(x
        .c
        .ent
        .voyage_terrain_declarer(&parent, x.s.id, saisie("point_situation", "Bien arrivés"))
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_terrain_lister(&parent, x.s.id)
        .await
        .is_err());
    // Saisies invalides.
    assert!(x
        .c
        .ent
        .voyage_terrain_declarer(&prof, x.s.id, saisie("inconnu", "x"))
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_terrain_declarer(&prof, x.s.id, saisie("point_situation", "   "))
        .await
        .is_err());
    assert!(
        x.c.ent
            .voyage_terrain_declarer(&prof, x.s.id, saisie("retard_retour", "Bouchon"))
            .await
            .is_err(),
        "retard sans heure"
    );
    let mut avec_heure = saisie("point_situation", "x");
    avec_heure.nouvelle_heure_retour = Some(x.s.fin + Duration::hours(1));
    assert!(
        x.c.ent
            .voyage_terrain_declarer(&prof, x.s.id, avec_heure)
            .await
            .is_err(),
        "heure hors retard"
    );
    let mut trop_tot = saisie("retard_retour", "Bouchon");
    trop_tot.nouvelle_heure_retour = Some(x.s.fin - Duration::minutes(5));
    assert!(
        x.c.ent
            .voyage_terrain_declarer(&prof, x.s.id, trop_tot)
            .await
            .is_err(),
        "pas un retard"
    );
    let mut grave = saisie("incident_grave", "Accident");
    grave.proposer_avis = true;
    assert!(
        x.c.ent
            .voyage_terrain_declarer(&prof, x.s.id, grave)
            .await
            .is_err(),
        "aucun avis sur un incident grave"
    );
    // Valides.
    let mut point = saisie("point_situation", "Visite du musée terminée, tout va bien");
    point.proposer_avis = true;
    let p =
        x.c.ent
            .voyage_terrain_declarer(&prof, x.s.id, point)
            .await
            .unwrap();
    assert!(p.avis_propose);
    let mut retard = saisie("retard_retour", "Bouchon sur l'autoroute");
    retard.nouvelle_heure_retour = Some(x.s.fin + Duration::hours(2));
    x.c.ent
        .voyage_terrain_declarer(&prof, x.s.id, retard)
        .await
        .unwrap();
    let g =
        x.c.ent
            .voyage_terrain_declarer(
                &x.c.a(x.c.dir, Role::Direction),
                x.s.id,
                saisie("incident_grave", "Chute d'un élève"),
            )
            .await
            .unwrap();
    assert!(!g.avis_propose);
    let l = x.c.ent.voyage_terrain_lister(&prof, x.s.id).await.unwrap();
    assert_eq!(l.len(), 3);
    // Ajout seul ; le texte libre n'est pas au journal.
    let r = sqlx::query("DELETE FROM ent_sortie_terrain WHERE etablissement_id = $1")
        .bind(x.c.etab)
        .execute(x.c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    let fuites: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND (avant ILIKE '%musée%' OR apres ILIKE '%musée%' OR apres ILIKE '%Chute%')",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(fuites, 0);
}

/// L'alerte « non remis » : seulement en cours, une fois l'heure de retour (la plus tardive des retards) + 30 minutes dépassée,
/// avec des participants pas encore remis.
#[tokio::test]
async fn alerte_non_remis() {
    let Some(x) = suivi().await else { return };
    let prof = x.c.a(x.c.prof, Role::Prof);
    en_cours(&x).await;
    let a0 = x.c.ent.voyage_alerte_remise(&prof, x.s.id).await.unwrap();
    assert!(!a0.en_alerte, "le retour est dans le futur");
    assert!(a0.restants > 0);
    // Le retour prévu est passé depuis plus de 30 minutes.
    sqlx::query(
        "UPDATE ent_sortie SET debut = $3, fin = $4 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .bind(Utc::now() - Duration::hours(10))
    .bind(Utc::now() - Duration::hours(1))
    .execute(x.c.ent.pool_verif())
    .await
    .unwrap();
    let a1 = x.c.ent.voyage_alerte_remise(&prof, x.s.id).await.unwrap();
    assert!(a1.en_alerte && a1.restants == a0.restants);
    // Un retard déclaré repousse l'alerte.
    let mut retard = saisie("retard_retour", "Panne du car");
    retard.nouvelle_heure_retour = Some(Utc::now() + Duration::hours(2));
    x.c.ent
        .voyage_terrain_declarer(&prof, x.s.id, retard)
        .await
        .unwrap();
    let a2 = x.c.ent.voyage_alerte_remise(&prof, x.s.id).await.unwrap();
    assert!(!a2.en_alerte && a2.retour_prevu > a1.retour_prevu);
    assert!(x
        .c
        .ent
        .voyage_alerte_remise(&x.c.a(x.c.parent, Role::Parent), x.s.id)
        .await
        .is_err());
}

/// La réunion des parents : planifiée avant le départ par le porteur ou la direction, déplaçable (version), refusée après le départ.
#[tokio::test]
async fn reunion_des_parents() {
    let Some(x) = suivi().await else { return };
    let prof = x.c.a(x.c.prof, Role::Prof);
    assert!(x
        .c
        .ent
        .voyage_reunion(&prof, x.s.id)
        .await
        .unwrap()
        .is_none());
    let le = x.s.debut - Duration::days(10);
    let saisie_reunion = |lieu: &str, le| ReunionSaisie {
        planifiee_le: le,
        lieu: lieu.into(),
    };
    assert!(x
        .c
        .ent
        .voyage_reunion_planifier(
            &x.c.a(x.c.parent, Role::Parent),
            x.s.id,
            saisie_reunion("Salle 12", le)
        )
        .await
        .is_err());
    assert!(
        x.c.ent
            .voyage_reunion_planifier(&prof, x.s.id, saisie_reunion("  ", le))
            .await
            .is_err(),
        "lieu vide"
    );
    assert!(
        x.c.ent
            .voyage_reunion_planifier(
                &prof,
                x.s.id,
                saisie_reunion("Salle 12", x.s.debut + Duration::hours(1))
            )
            .await
            .is_err(),
        "après le départ"
    );
    let r1 =
        x.c.ent
            .voyage_reunion_planifier(&prof, x.s.id, saisie_reunion("Salle 12", le))
            .await
            .unwrap();
    assert_eq!(r1.version, 1);
    let r2 =
        x.c.ent
            .voyage_reunion_planifier(
                &x.c.a(x.c.dir, Role::Direction),
                x.s.id,
                saisie_reunion("Amphi", le + Duration::days(1)),
            )
            .await
            .unwrap();
    assert_eq!((r2.version, r2.lieu.as_str()), (2, "Amphi"));
    assert_eq!(
        x.c.ent
            .voyage_reunion(&prof, x.s.id)
            .await
            .unwrap()
            .unwrap()
            .lieu,
        "Amphi"
    );
    en_cours(&x).await;
    assert!(
        x.c.ent
            .voyage_reunion_planifier(&prof, x.s.id, saisie_reunion("Salle 3", le))
            .await
            .is_err(),
        "sortie en cours"
    );
}

/// VOY-186 / VOY-188 : seule la direction envoie l'avis, aux titulaires des élèves partis, une fois.
#[tokio::test]
async fn avis_aux_familles_decide_par_la_direction() {
    let Some(x) = suivi().await else { return };
    let prof = x.c.a(x.c.prof, Role::Prof);
    let dir = x.c.a(x.c.dir, Role::Direction);
    let parent = crate::tests_voyages_v0a::compte(&x.c.ent, x.c.etab, "parent").await;
    let pers = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, user_id, source) VALUES ($1,$2,'Avis','Parent',$3,'compte')")
        .bind(pers).bind(x.c.etab).bind(parent).execute(x.c.ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien, autorite_parentale, peut_autoriser_sorties) VALUES ($1,$2,$3,$4,$5,'mere',true,true)")
        .bind(uuid::Uuid::new_v4()).bind(x.c.etab).bind(x.c.eleves[0]).bind(parent).bind(pers).execute(x.c.ent.pool_verif()).await.unwrap();
    en_cours(&x).await;
    let mut retard = saisie("retard_retour", "Bouchon");
    retard.nouvelle_heure_retour = Some(x.s.fin + Duration::hours(2));
    let t =
        x.c.ent
            .voyage_terrain_declarer(&prof, x.s.id, retard)
            .await
            .unwrap();
    assert!(
        x.c.ent
            .voyage_terrain_avis_familles(&prof, x.s.id, t.id)
            .await
            .is_err(),
        "le professeur ne diffuse pas"
    );
    let nb =
        x.c.ent
            .voyage_terrain_avis_familles(&dir, x.s.id, t.id)
            .await
            .unwrap();
    assert!(nb >= 1);
    assert!(
        x.c.ent
            .voyage_terrain_avis_familles(&dir, x.s.id, t.id)
            .await
            .is_err(),
        "une fois"
    );
    let l = x.c.ent.voyage_terrain_lister(&prof, x.s.id).await.unwrap();
    assert!(l[0].avis_familles_le.is_some());
}
