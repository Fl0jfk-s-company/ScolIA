//! Messagerie : cartes d'action et réponse d'absence. Un **témoin** précède chaque attaque.

use super::tests_messagerie_m1::{labo, ouvrir_un, role};
use super::*;
use ent_auth::Role;
use uuid::Uuid;

#[tokio::test]
async fn carte_d_action_posee_par_l_auteur_et_lue_par_la_famille_seule_du_fil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Absence à justifier").await;
    let fil = o.fil.id;
    let message = ent
        .list_messages_for_actor(etab, cpe, role(Role::Cpe), fil)
        .await
        .unwrap()
        .1[0]
        .message
        .id;

    // La famille ne pose pas de carte ; une nature inconnue est refusée.
    assert!(ent
        .ajouter_carte_action_for_actor(etab, lily, role(Role::Parent), message, "facture")
        .await
        .is_err());
    assert!(ent
        .ajouter_carte_action_for_actor(etab, cpe, role(Role::Cpe), message, "supprimer_compte")
        .await
        .is_err());
    // Un autre personnel, qui n'est pas l'auteur, ne pose pas de carte sur ce message.
    assert!(ent
        .ajouter_carte_action_for_actor(
            etab,
            cast.direction.user_id,
            role(Role::Direction),
            message,
            "facture"
        )
        .await
        .is_err());

    for _ in 0..2 {
        ent.ajouter_carte_action_for_actor(etab, cpe, role(Role::Cpe), message, "justifier_absence")
            .await
            .expect("carte");
    }
    let c = ent
        .contexte_du_fil_for_actor(etab, lily, role(Role::Parent), fil)
        .await
        .expect("témoin : la mère lit le fil");
    assert_eq!(c.cartes.len(), 1, "une seule carte malgré deux poses");
    assert_eq!(c.cartes[0].nature, "justifier_absence");
    assert!(c.absents.is_empty());
    // Le parent d'un autre élève ne lit rien.
    assert!(ent
        .contexte_du_fil_for_actor(etab, cast.parent_tom.user_id, role(Role::Parent), fil)
        .await
        .is_err());
}

#[tokio::test]
async fn reponse_d_absence_sans_motif_et_seulement_pour_une_absence_confirmee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let fil = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Question")
        .await
        .fil
        .id;
    let personne: Uuid =
        sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(cpe)
            .fetch_one(ent.pool())
            .await
            .expect("personne du CPE");
    let agent: Uuid = match sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(personne)
    .fetch_optional(ent.pool())
    .await
    .unwrap()
    {
        Some(a) => a,
        None => sqlx::query_scalar(
            "INSERT INTO ent_agent (id, etablissement_id, personne_id) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(personne)
        .fetch_one(ent.pool())
        .await
        .expect("agent"),
    };
    let absence = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, etat, debut, fin, saisie_par_user_id, saisie_canal)
         VALUES ($1, $2, $3, 'signalee', now() - interval '1 day', now() + interval '3 days', $4, 'accueil')",
    )
    .bind(absence)
    .bind(etab)
    .bind(agent)
    .bind(cast.direction.user_id)
    .execute(ent.pool())
    .await
    .expect("absence signalée");
    let lire = || ent.contexte_du_fil_for_actor(etab, lily, role(Role::Parent), fil);
    assert!(
        lire().await.unwrap().absents.is_empty(),
        "un signalement non confirmé n'a aucun effet (R-AP46)"
    );
    sqlx::query("UPDATE ent_absp_absence SET etat = 'declaree' WHERE id = $1")
        .bind(absence)
        .execute(ent.pool())
        .await
        .expect("déclarée");
    let c = lire().await.unwrap();
    assert_eq!(c.absents.len(), 1, "{:?}", c.absents);
    assert!(!c.absents[0].nom.is_empty());
    // Suppléance : direction seule, pendant l'absence ; le suppléant entre puis sort.
    let suppleant = cast.profs.first().expect("un professeur").user_id;
    let prof_lit = || ent.list_messages_for_actor(etab, suppleant, role(Role::Prof), fil);
    assert!(prof_lit().await.is_err(), "témoin : le professeur n'est pas du fil");
    assert!(ent
        .confier_au_suppleant_for_actor(etab, role(Role::Cpe), cpe, suppleant)
        .await
        .is_err());
    assert!(
        ent.confier_au_suppleant_for_actor(etab, role(Role::Direction), cast.administratif.user_id, suppleant)
            .await
            .is_err(),
        "pas de partage sans absence"
    );
    let n = ent
        .confier_au_suppleant_for_actor(etab, role(Role::Direction), cpe, suppleant)
        .await
        .expect("partage");
    assert!(n >= 1);
    assert_eq!(
        ent.confier_au_suppleant_for_actor(etab, role(Role::Direction), cpe, suppleant)
            .await
            .unwrap(),
        0,
        "rejouable"
    );
    assert!(prof_lit().await.is_ok(), "le suppléant lit la conversation");
    assert!(ent
        .terminer_suppleance_for_actor(etab, role(Role::Direction), cpe, suppleant)
        .await
        .unwrap()
        >= 1);
    assert!(prof_lit().await.is_err(), "après la suppléance il ne la lit plus");
    // L'agent absent ne se voit pas annoncer sa propre absence.
    assert!(ent
        .contexte_du_fil_for_actor(etab, cpe, role(Role::Cpe), fil)
        .await
        .unwrap()
        .absents
        .is_empty());
}
