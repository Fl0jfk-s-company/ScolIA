//! Messagerie, lot M9a (`docs/socles/16_MESSAGERIE.md` §11.2, MSG-182) : redistribution des fils d'un personnel qui part.

use super::tests_messagerie_m1::{lit, ouvrir_un, role};
use ent_auth::Role;

#[tokio::test]
async fn m9_depart_redistribue_les_fils_et_reste_neutre() {
    let Some((ent, cast)) = super::tests_messagerie_m1::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, adm, lily, harry) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.eleve_lea_id,
    );
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Suivi de l'année").await;
    // Un fil interne du partant : il sera clos.
    let interne: uuid::Uuid = {
        let id = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO ent_msg_fil (id, etablissement_id, eleve_id, sujet, created_by_user_id, created_at, last_message_at, archive, priorite, audience) VALUES ($1,$2,$3,'Interne',$4,now(),now(),false,'normale','responsables')")
            .bind(id).bind(etab).bind(harry).bind(cpe).execute(ent.pool()).await.unwrap();
        sqlx::query(
            "UPDATE ent_msg_fil SET nature = 'interne', origine = 'personnel' WHERE id = $1",
        )
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
        sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'auteur', 'auteur')")
            .bind(id)
            .bind(cpe)
            .execute(ent.pool())
            .await
            .unwrap();
        id
    };
    // Témoin : la proposition liste les deux fils, sans rien écrire ; seule la direction la voit.
    assert!(ent
        .proposer_redistribution_depart_for_actor(etab, cpe, role(Role::Cpe), cpe)
        .await
        .is_err());
    let p = ent
        .proposer_redistribution_depart_for_actor(etab, dir, role(Role::Direction), cpe)
        .await
        .unwrap();
    assert!(p
        .iter()
        .any(|f| f.fil_id == o.fil.id && f.action == "redistribuer"));
    assert!(p.iter().any(|f| f.fil_id == interne && f.action == "clore"));
    // Attaques : la CPE, un parent comme successeur, soi-même.
    assert!(ent
        .redistribuer_fils_depart_for_actor(etab, cpe, role(Role::Cpe), cpe, adm)
        .await
        .is_err());
    assert!(ent
        .redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, lily)
        .await
        .is_err());
    assert!(ent
        .redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, cpe)
        .await
        .is_err());
    // Personne n'a quitté l'établissement : ni sans départ, ni avec un départ encore à venir.
    assert!(
        ent.redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, adm)
            .await
            .is_err(),
        "sans départ"
    );
    // La distribution de test a déjà fait de la CPE un agent engagé.
    let (agent, engagement): (uuid::Uuid, uuid::Uuid) = sqlx::query_as(
        "SELECT a.id, e.id FROM ent_agent a
           JOIN ent_agent_engagement e ON e.etablissement_id = a.etablissement_id AND e.agent_id = a.id
          WHERE a.etablissement_id = $1 AND a.personne_id = ent_msg_personne_du_compte($1, $2) LIMIT 1",
    )
    .bind(etab)
    .bind(cpe)
    .fetch_one(ent.pool())
    .await
    .expect("agent engagé de la CPE");
    let depart = "INSERT INTO ent_agent_depart (id, etablissement_id, agent_id, engagement_id, date_depart, motif_fin, planifie_par)
                  VALUES ($1,$2,$3,$4, ent_jour_etablissement($2) + $5::int, 'mutation', $6)";
    let futur = uuid::Uuid::new_v4();
    sqlx::query(depart)
        .bind(futur)
        .bind(etab)
        .bind(agent)
        .bind(engagement)
        .bind(10)
        .bind(dir)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(
        ent.redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, adm)
            .await
            .is_err(),
        "départ à venir"
    );
    sqlx::query("UPDATE ent_agent_depart SET statut = 'annule', annule_le = now(), annule_par = $2 WHERE id = $1")
        .bind(futur).bind(dir).execute(ent.pool()).await.unwrap();
    sqlx::query(depart)
        .bind(uuid::Uuid::new_v4())
        .bind(etab)
        .bind(agent)
        .bind(engagement)
        .bind(0)
        .bind(dir)
        .execute(ent.pool())
        .await
        .unwrap();
    // Réembauche depuis le départ : la personne est de retour, ses conversations restent les siennes.
    let retour = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, nature, employeur_type)
                 SELECT $1, etablissement_id, agent_id, ent_jour_etablissement(etablissement_id), nature, 'association'
                   FROM ent_agent_engagement WHERE id = $2")
        .bind(retour).bind(engagement).execute(ent.pool()).await.expect("réembauche");
    assert!(ent
        .redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, adm)
        .await
        .is_err());
    sqlx::query("DELETE FROM ent_agent_engagement WHERE id = $1")
        .bind(retour)
        .execute(ent.pool())
        .await
        .expect("retrait");
    let b = ent
        .redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, adm)
        .await
        .expect("redistribution");
    assert!(b.redistribues >= 1 && b.clos >= 1, "{b:?}");
    // Le successeur lit le fil et peut y répondre ; le partant n'y participe plus.
    assert!(lit(&ent, etab, adm, Role::Administratif, o.fil.id).await);
    let (actifs, sortis): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE p.au IS NULL), count(*) FILTER (WHERE p.motif_sortie = 'depart')
           FROM ent_msg_participant p JOIN ent_personne pe ON pe.id = p.personne_id
          WHERE p.fil_id = $1 AND pe.user_id = $2",
    ).bind(o.fil.id).bind(cpe).fetch_one(ent.pool()).await.unwrap();
    assert_eq!((actifs, sortis), (0, 1));
    // La famille lit un message neutre : prénoms et initiales, aucun motif.
    let (_, msgs) = ent
        .list_messages_for_actor(etab, lily, role(Role::Parent), o.fil.id)
        .await
        .unwrap();
    let neutre = msgs
        .iter()
        .find(|m| m.message.corps.contains("reprend la conversation"))
        .expect("message neutre");
    assert!(neutre.message.corps.contains("a quitté l'établissement"));
    // Le fil interne est clos ; le fil famille reste ouvert ; une seconde exécution ne retraite rien.
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1")
        .bind(interne)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat, "clos");
    let b2 = ent
        .redistribuer_fils_depart_for_actor(etab, dir, role(Role::Direction), cpe, adm)
        .await
        .unwrap();
    assert_eq!(
        (b2.redistribues, b2.clos),
        (0, 0),
        "reprenable, sans doublon"
    );
}
