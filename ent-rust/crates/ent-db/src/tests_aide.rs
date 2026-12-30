//! Socle 28, lot MS10 : aide, suivi personnel, taux par profil. Base locale (feature `labo`).

use super::*;
use ent_types::aide::MarquerAide;
use uuid::Uuid;

fn marque(code: &str, fait: bool) -> MarquerAide {
    MarquerAide {
        code: code.into(),
        fait,
    }
}

async fn membres(ent: &PgEnt, etab: Uuid, role: &str, n: usize) -> Vec<Uuid> {
    let mut v = Vec::new();
    for _ in 0..n {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name) VALUES ($1, $2, '!', 'Essai Aide')")
            .bind(id)
            .bind(format!("{}@exemple.invalid", id.simple()))
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(etab)
        .bind(role)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        v.push(id);
    }
    v
}

#[tokio::test]
async fn aide_selon_le_profil_suivi_personnel_et_recherche() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (prof, parent) = (cast.prof.user_id, cast.parent_lea.user_id);
    let v = ent.aide(etab, prof, "prof").await.unwrap();
    assert_eq!(v.profil, "professeur");
    assert!(
        v.parcours.iter().all(|f| !f.lue) && v.taux.is_empty(),
        "le taux est pour la direction"
    );
    assert!(
        !v.fiches.iter().any(|f| f.code == "payer"),
        "fiche des familles"
    );

    // Lire deux fois n'écrit qu'une ligne ; décocher l'enlève ; un code inconnu est refusé.
    ent.aide_marquer(etab, prof, &marque("appel", true))
        .await
        .unwrap();
    ent.aide_marquer(etab, prof, &marque("appel", true))
        .await
        .unwrap();
    assert!(ent
        .aide_marquer(etab, prof, &marque("n-existe-pas", true))
        .await
        .is_err());
    let lue = |v: &ent_types::aide::AideVue| {
        v.fiches
            .iter()
            .find(|f| f.code == "appel")
            .is_some_and(|f| f.lue)
    };
    assert!(lue(&ent.aide(etab, prof, "prof").await.unwrap()));
    // Le suivi d'une personne ne déteint ni sur une collègue, ni sur la même personne dans un autre établissement.
    assert!(!lue(&ent
        .aide(etab, cast.profs[1].user_id, "prof")
        .await
        .unwrap()));
    assert!(!lue(&ent.aide(Uuid::new_v4(), prof, "prof").await.unwrap()));
    ent.aide_marquer(etab, prof, &marque("appel", false))
        .await
        .unwrap();
    assert!(!lue(&ent.aide(etab, prof, "prof").await.unwrap()));

    let r = ent
        .aide_chercher(etab, parent, "parent", "comment justifier une absence", "")
        .await
        .unwrap();
    assert_eq!(r.first().map(|f| f.code.as_str()), Some("justifier"));
    let r = ent
        .aide_chercher(etab, prof, "prof", " ", "/web/appel")
        .await
        .unwrap();
    assert_eq!(r.first().map(|f| f.code.as_str()), Some("appel"));
}

#[tokio::test]
async fn taux_par_profil_jamais_sous_cinq_personnes() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'École aide')")
        .bind(etab)
        .bind(format!("aide-{}", &etab.simple().to_string()[..10]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let dir = cast.direction.user_id;
    sqlx::query(
        "INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, 'direction')",
    )
    .bind(dir)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let profs = membres(&ent, etab, "prof", 5).await;
    membres(&ent, etab, "parent", 4).await;
    let moitie = ent_types::aide::parcours("professeur").len().div_ceil(2);
    for f in ent_types::aide::parcours("professeur")
        .into_iter()
        .take(moitie)
    {
        ent.aide_marquer(etab, profs[0], &marque(f.code, true))
            .await
            .unwrap();
    }
    ent.aide_marquer(etab, profs[1], &marque("appel", true))
        .await
        .unwrap();
    let v = ent.aide(etab, dir, "direction").await.unwrap();
    assert_eq!(
        v.taux.len(),
        1,
        "quatre familles et une direction ne donnent pas de taux : {:?}",
        v.taux
    );
    assert_eq!((v.taux[0].personnes, v.taux[0].pour_cent), (5, 20));
}
