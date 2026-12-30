//! Socle 23, BUL-260 « demande d'explication sur un bulletin » : droits, cloisonnement, garde SQL et trace, contre la base
//! locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénario ignoré (échec explicite en CI).

use super::*;
use crate::tests_evaluations::{devoir, labo, monde, r, statut, GrilleHistorique};
use ent_types::evaluations::*;
use uuid::Uuid;

fn saisie(cible: &str, message: &str) -> DemandeExplicationSaisieDto {
    DemandeExplicationSaisieDto {
        cible: cible.into(),
        matiere: Some("Mathématiques".into()),
        message: message.into(),
    }
}

#[tokio::test]
async fn demande_d_explication_droits_refus_et_trace() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let (a, b) = (m.eleves[0], m.eleves[1]);
    let (lea, tom) = (cast.parent_lea.user_id, cast.parent_tom.user_id);

    // Un bulletin publié pour chaque élève de la classe.
    let d = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(14.0)), r(b, "note", Some(11.0))],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d.id)
        .await
        .unwrap();
    statut(&ent, &cast, &m, "fermee").await;
    let gen = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let rapport = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    let bul_a = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == a)
        .unwrap()
        .id;
    let bul_b = rapport
        .bulletins
        .iter()
        .find(|x| x.eleve_id == b)
        .unwrap()
        .id;

    // Non publié : la famille ne peut pas demander.
    assert!(ent
        .demander_explication_bulletin_a(
            etab,
            lea,
            "parent",
            bul_a,
            &saisie("mention", "Pourquoi ?")
        )
        .await
        .is_err());
    ent.publier_bulletins_for_actor(
        etab,
        dir,
        "direction",
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();

    // Demandes coupées par l'établissement : la liste le dit (bouton masqué) et la demande est refusée.
    let coupe = |oui: bool| {
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_booleen, version, socle_proprietaire)
             VALUES ($1, 'evaluations.demandes_explication', 'booleen', $2, 1, 15)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_booleen = $2",
        )
        .bind(etab)
        .bind(!oui)
        .execute(ent.pool_verif())
    };
    coupe(true).await.unwrap();
    let liste = ent
        .bulletins_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap();
    assert!(!liste.is_empty() && liste.iter().all(|x| !x.explication_possible));
    assert!(ent
        .demander_explication_bulletin_a(
            etab,
            lea,
            "parent",
            bul_a,
            &saisie("mention", "Pourquoi ?")
        )
        .await
        .is_err());
    coupe(false).await.unwrap();
    let liste = ent
        .bulletins_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap();
    assert!(liste.iter().all(|x| x.explication_possible));

    // Le personnel n'écrit pas ici ; objet inconnu et message vide refusés.
    assert!(matches!(
        ent.demander_explication_bulletin_a(
            etab,
            prof,
            "prof",
            bul_a,
            &saisie("mention", "Question")
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .demander_explication_bulletin_a(etab, lea, "parent", bul_a, &saisie("inconnu", "Question"))
        .await
        .is_err());
    assert!(ent
        .demander_explication_bulletin_a(etab, lea, "parent", bul_a, &saisie("mention", "   "))
        .await
        .is_err());

    // Le parent qui lit les notes demande ; la demande est tracée avec le demandeur et l'élève.
    let dem = ent
        .demander_explication_bulletin_a(
            etab,
            lea,
            "parent",
            bul_a,
            &saisie("appreciation", "Pourquoi cette appréciation ?"),
        )
        .await
        .unwrap();
    assert_eq!(
        (dem.etat.as_str(), dem.eleve_id, dem.bulletin_id),
        ("ouverte", a, bul_a)
    );
    let (demandeur, nature): (Uuid, String) =
        sqlx::query_as("SELECT demandeur_user_id, nature FROM ent_bul_demande WHERE id = $1")
            .bind(dem.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!((demandeur, nature.as_str()), (lea, "explication"));

    // Refus : parent privé de l'accès aux notes, bulletin d'un autre enfant, compte sans lien.
    assert!(ent
        .demander_explication_bulletin_a(etab, tom, "parent", bul_a, &saisie("mention", "Question"))
        .await
        .is_err());
    assert!(ent
        .demander_explication_bulletin_a(etab, lea, "parent", bul_b, &saisie("mention", "Question"))
        .await
        .is_err());
    assert!(ent
        .demander_explication_bulletin_a(
            etab,
            Uuid::new_v4(),
            "parent",
            bul_a,
            &saisie("mention", "Question")
        )
        .await
        .is_err());

    // Lecture : la famille ne voit que ses demandes ; l'autre parent et l'autre enfant n'en voient aucune.
    assert_eq!(
        ent.demandes_bulletin_a(etab, lea, "parent", bul_a)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .demandes_bulletin_a(etab, tom, "parent", bul_a)
        .await
        .map(|l| l.is_empty())
        .unwrap_or(true));
    assert!(ent
        .demandes_bulletin_a(etab, lea, "parent", bul_b)
        .await
        .map(|l| l.is_empty())
        .unwrap_or(true));

    // Plafond : cinq demandes ouvertes au plus par demandeur et par bulletin.
    for i in 0..4 {
        ent.demander_explication_bulletin_a(
            etab,
            lea,
            "parent",
            bul_a,
            &saisie("autre", &format!("Autre question {i}")),
        )
        .await
        .unwrap();
    }
    assert!(ent
        .demander_explication_bulletin_a(
            etab,
            lea,
            "parent",
            bul_a,
            &saisie("autre", "Une de trop")
        )
        .await
        .is_err());

    // Personnel : la demande est à traiter ; la famille ne répond pas ; une seule réponse, tracée.
    assert!(ent
        .demandes_a_traiter_a(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|x| x.demande.id == dem.id));
    assert!(matches!(
        ent.demandes_a_traiter_a(etab, lea, "parent").await,
        Err(EntDbError::Forbidden)
    ));
    let rep = ReponseDemandeDto {
        reponse: "Voici l'explication.".into(),
    };
    assert!(matches!(
        ent.repondre_demande_bulletin_a(etab, lea, "parent", dem.id, &rep)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let faite = ent
        .repondre_demande_bulletin_a(etab, dir, "direction", dem.id, &rep)
        .await
        .unwrap();
    assert_eq!(
        (faite.etat.as_str(), faite.reponse.as_deref()),
        ("repondue", Some("Voici l'explication."))
    );
    let (par,): (Option<Uuid>,) =
        sqlx::query_as("SELECT repondu_par FROM ent_bul_demande WHERE id = $1")
            .bind(dem.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(par, Some(dir));
    assert!(ent
        .repondre_demande_bulletin_a(etab, dir, "direction", dem.id, &rep)
        .await
        .is_err());
    assert_eq!(
        ent.demandes_bulletin_a(etab, lea, "parent", bul_a)
            .await
            .unwrap()
            .iter()
            .find(|x| x.id == dem.id)
            .unwrap()
            .etat,
        "repondue"
    );

    // Garde SQL : ni suppression, ni modification du message.
    assert!(sqlx::query("DELETE FROM ent_bul_demande WHERE id = $1")
        .bind(dem.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_bul_demande SET message = 'autre' WHERE id = $1")
            .bind(dem.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}
