//! Messagerie, lot M10a (`docs/socles/16_MESSAGERIE.md` §10.2, R-M23, MSG-228, CM-27) : indicateur de vigilance,
//! visible du seul référent désigné, sans contenu. Un **témoin** précède chaque attaque.

use super::tests_messagerie_m1::{compte_eleve, labo, ouvrir_un, role};
use super::*;
use ent_auth::Role;
use uuid::Uuid;

#[test]
fn m10_signaux_purs() {
    use crate::signaux_du_couple as s;
    assert_eq!(s(0, 2, 0, true), Vec::<&str>::new());
    assert_eq!(
        s(1, 12, 0, true),
        vec!["frequence_elevee", "fil_ouvert_par_l_adulte"]
    );
    assert_eq!(
        s(0, 12, 4, false),
        vec!["frequence_elevee", "hors_plage", "aucun_lien_avec_l_eleve"]
    );
}

#[tokio::test]
async fn m10_indicateur_visible_du_seul_referent_et_sans_contenu() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, compta, harry) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.compta.user_id,
        cast.eleve_lea_id,
    );
    let compte = compte_eleve(&ent, etab, harry).await;
    // Un fil adulte–élève mineur tenu par la comptabilité (aucun lien avec l'élève), plus de dix messages hors plage.
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Fil").await;
    for u in [compta] {
        sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'a_ecrit')")
            .bind(o.fil.id)
            .bind(u)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'eleve')")
        .bind(o.fil.id)
        .bind(compte)
        .execute(ent.pool())
        .await
        .unwrap();
    for i in 0..12 {
        sqlx::query(
            "INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at)
             VALUES ($1,$2,$3,$4,'Texte secret de vigilance',
                     date_trunc('day', now()) - ($5 || ' days')::interval + interval '23 hours')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(o.fil.id)
        .bind(compta)
        .bind((i % 20 + 1).to_string())
        .execute(ent.pool())
        .await
        .unwrap();
    }
    // Avant toute désignation : personne n'y accède, pas même la direction.
    for (u, r) in [
        (dir, Role::Direction),
        (cpe, Role::Cpe),
        (compta, Role::Compta),
    ] {
        assert!(
            ent.vigilance_for_actor(etab, u, role(r)).await.is_err(),
            "{r:?} non désigné"
        );
    }
    // Seule la direction désigne ; la CPE ne se désigne pas.
    assert!(ent
        .designer_referent_vigilance_for_actor(etab, cpe, role(Role::Cpe), cpe)
        .await
        .is_err());
    assert!(ent
        .designer_referent_vigilance_for_actor(
            etab,
            dir,
            role(Role::Direction),
            cast.parent_lea.user_id
        )
        .await
        .is_err());
    ent.designer_referent_vigilance_for_actor(etab, dir, role(Role::Direction), cpe)
        .await
        .expect("désignation");
    ent.designer_referent_vigilance_for_actor(etab, dir, role(Role::Direction), cpe)
        .await
        .expect("idempotent");
    // Le référent voit le couple ; ni l'adulte visé ni la direction.
    let v = ent
        .vigilance_for_actor(etab, cpe, role(Role::Cpe))
        .await
        .expect("référent");
    let s = v
        .iter()
        .find(|s| s.adulte_user_id == compta && s.eleve_id == harry)
        .expect("couple signalé");
    assert!(
        s.signaux.contains(&"frequence_elevee") && s.signaux.contains(&"aucun_lien_avec_l_eleve"),
        "{s:?}"
    );
    let json = serde_json::to_string(&v).unwrap();
    assert!(
        !json.contains("secret") && !json.contains("corps"),
        "aucun contenu : {json}"
    );
    assert!(ent
        .vigilance_for_actor(etab, compta, role(Role::Compta))
        .await
        .is_err());
    assert!(ent
        .vigilance_for_actor(etab, dir, role(Role::Direction))
        .await
        .is_err());
    // Retrait de la désignation : plus d'accès.
    ent.retirer_referent_vigilance_for_actor(etab, dir, role(Role::Direction), cpe)
        .await
        .unwrap();
    assert!(ent
        .vigilance_for_actor(etab, cpe, role(Role::Cpe))
        .await
        .is_err());
}
