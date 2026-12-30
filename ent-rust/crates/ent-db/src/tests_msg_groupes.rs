//! Fils de classe et de délégués (`msg_groupes.rs`), contre la base locale de test. Un témoin précède chaque refus.

use super::tests_messagerie_m1::{labo, nouvel_utilisateur};
use super::*;
use crate::msg_groupes::{ActeurGroupe, OuvrirFilGroupe};
use chrono::{Duration, Utc};
use ent_auth::Role;
use uuid::Uuid;

fn moi(etab: Uuid, user: Uuid, role: Role) -> ActeurGroupe<'static> {
    ActeurGroupe {
        etablissement_id: etab,
        user_id: user,
        role: role.as_str(),
    }
}

fn ouvrir(classe_id: Uuid, nature: &str, message: &str) -> OuvrirFilGroupe {
    OuvrirFilGroupe {
        classe_id,
        nature: nature.into(),
        titre: None,
        message: message.into(),
    }
}

/// Un compte élève affecté à la classe (créé au besoin).
async fn eleve_de(ent: &PgEnt, etab: Uuid, classe: Uuid, nom: &str) -> (Uuid, Uuid) {
    let user = nouvel_utilisateur(ent, etab, "eleve", nom).await;
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,$3,'Test','actif', now(), now())")
        .bind(eleve)
        .bind(etab)
        .bind(nom)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         SELECT $1, $2, c.annee_id, $3, c.id, y.date_debut FROM ent_classe c JOIN ent_annee_scolaire y ON y.id = c.annee_id
          WHERE c.id = $4",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(classe)
    .execute(ent.pool())
    .await
    .unwrap();
    (user, eleve)
}

async fn classe(ent: &PgEnt, etab: Uuid, code: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT c.id FROM ent_classe c JOIN ent_annee_scolaire y ON y.id = c.annee_id
          WHERE c.etablissement_id = $1 AND c.code = $2 AND y.date_debut <= ent_aujourdhui() AND y.date_fin >= ent_aujourdhui()",
    )
    .bind(etab)
    .bind(code)
    .fetch_one(ent.pool())
    .await
    .unwrap()
}

async fn regler(ent: &PgEnt, etab: Uuid, valeur: &str) {
    sqlx::query(
        "INSERT INTO ent_msg_reglage (etablissement_id, eleves_vers_eleves) VALUES ($1,$2)
         ON CONFLICT (etablissement_id) DO UPDATE SET eleves_vers_eleves = EXCLUDED.eleves_vers_eleves",
    )
    .bind(etab)
    .bind(valeur)
    .execute(ent.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn fil_de_classe_eleves_de_la_classe_seulement_et_reglage_relu() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let quatre_b = classe(&ent, etab, "4B").await;
    let cinq_a = classe(&ent, etab, "5A").await;
    let (a, _) = eleve_de(&ent, etab, quatre_b, "Aline").await;
    let (hors, _) = eleve_de(&ent, etab, cinq_a, "Basile").await;
    // Rogue (profs[0]) est professeur principal de 4B dans le jeu de labo.
    let pp = moi(etab, cast.profs[0].user_id, Role::Prof);
    let autre_prof = moi(etab, cast.profs[1].user_id, Role::Prof);
    let parent = moi(etab, cast.parent_lea.user_id, Role::Parent);
    let aline = moi(etab, a, Role::Eleve);
    let basile = moi(etab, hors, Role::Eleve);

    regler(&ent, etab, "non").await;
    assert!(ent
        .groupe_classes_ouvrables_for_actor(pp)
        .await
        .unwrap()
        .iter()
        .any(|c| c.classe_id == quatre_b));
    assert!(!ent
        .groupe_classes_ouvrables_for_actor(autre_prof)
        .await
        .unwrap()
        .iter()
        .any(|c| c.classe_id == quatre_b));
    assert!(ent
        .groupe_ouvrir_for_actor(autre_prof, ouvrir(quatre_b, "classe", "Bonjour"))
        .await
        .is_err());
    assert!(ent
        .groupe_ouvrir_for_actor(aline, ouvrir(quatre_b, "classe", "Bonjour"))
        .await
        .is_err());
    let fil = ent
        .groupe_ouvrir_for_actor(pp, ouvrir(quatre_b, "classe", "Sortie de jeudi"))
        .await
        .unwrap();
    assert!(
        ent.groupe_ouvrir_for_actor(pp, ouvrir(quatre_b, "classe", "Encore"))
            .await
            .is_err(),
        "un seul fil ouvert"
    );

    // L'élève de la classe lit ; l'élève d'une autre classe, un parent, un autre professeur : rien.
    let vus = ent.groupe_fils_for_actor(aline).await.unwrap();
    assert_eq!(vus.len(), 1);
    assert_eq!(vus[0].non_lus, 1);
    assert!(ent.groupe_fils_for_actor(basile).await.unwrap().is_empty());
    assert!(ent
        .groupe_messages_for_actor(basile, fil, None)
        .await
        .is_err());
    assert!(ent.groupe_fils_for_actor(parent).await.is_err());
    assert!(ent
        .groupe_messages_for_actor(autre_prof, fil, None)
        .await
        .is_err());

    // Réglage fermé : les élèves lisent sans répondre ; ouvert : ils répondent, sans rien redéployer.
    assert!(ent
        .groupe_ecrire_for_actor(aline, fil, None, "Oui")
        .await
        .is_err());
    assert!(
        !ent.groupe_detail_for_actor(aline, fil)
            .await
            .unwrap()
            .peut_ecrire
    );
    regler(&ent, etab, "delegues").await;
    assert!(
        ent.groupe_ecrire_for_actor(aline, fil, None, "Oui")
            .await
            .is_err(),
        "délégués seulement"
    );
    regler(&ent, etab, "classe").await;
    let id = Uuid::new_v4();
    ent.groupe_ecrire_for_actor(aline, fil, Some(id), "Oui")
        .await
        .unwrap();
    ent.groupe_ecrire_for_actor(aline, fil, Some(id), "Oui")
        .await
        .unwrap();
    assert_eq!(
        ent.groupe_messages_for_actor(pp, fil, None)
            .await
            .unwrap()
            .len(),
        2,
        "rejeu sans doublon"
    );

    // Lecture seule posée par l'animateur.
    ent.groupe_reponses_for_actor(pp, fil, false).await.unwrap();
    assert!(ent
        .groupe_ecrire_for_actor(aline, fil, None, "Encore")
        .await
        .is_err());
    assert!(ent
        .groupe_reponses_for_actor(aline, fil, true)
        .await
        .is_err());
    ent.groupe_reponses_for_actor(pp, fil, true).await.unwrap();

    // Sortie volontaire, puis retour.
    ent.groupe_quitter_for_actor(aline, fil, true)
        .await
        .unwrap();
    assert!(ent
        .groupe_messages_for_actor(aline, fil, None)
        .await
        .is_err());
    assert!(ent.groupe_fils_for_actor(aline).await.unwrap()[0].quitte);
    ent.groupe_quitter_for_actor(aline, fil, false)
        .await
        .unwrap();
    assert_eq!(
        ent.groupe_messages_for_actor(aline, fil, None)
            .await
            .unwrap()
            .len(),
        2
    );

    // Changement de classe : le fil se ferme à l'élève sans rien synchroniser.
    sqlx::query("UPDATE ent_affectation SET date_fin = ent_aujourdhui() - 1 WHERE etablissement_id = $1 AND eleve_id = (SELECT eleve_id FROM ent_eleve_compte WHERE user_id = $2)")
        .bind(etab)
        .bind(a)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(ent
        .groupe_messages_for_actor(aline, fil, None)
        .await
        .is_err());

    // Clôture : lisible, plus d'écriture, un nouveau fil possible.
    ent.groupe_clore_for_actor(pp, fil).await.unwrap();
    assert!(ent
        .groupe_ecrire_for_actor(pp, fil, None, "Fin")
        .await
        .is_err());
    assert!(!ent
        .groupe_messages_for_actor(pp, fil, None)
        .await
        .unwrap()
        .is_empty());
    ent.groupe_ouvrir_for_actor(pp, ouvrir(quatre_b, "classe", "Nouveau fil"))
        .await
        .unwrap();
}

#[tokio::test]
async fn fil_des_delegues_moderation_et_signalement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let quatre_b = classe(&ent, etab, "4B").await;
    let (d, d_eleve) = eleve_de(&ent, etab, quatre_b, "Delegue").await;
    let (s, _) = eleve_de(&ent, etab, quatre_b, "Simple").await;
    let pp = moi(etab, cast.profs[0].user_id, Role::Prof);
    let delegue = moi(etab, d, Role::Eleve);
    let simple = moi(etab, s, Role::Eleve);
    regler(&ent, etab, "delegues").await;

    // Mandat de délégué posé comme le fait la proclamation d'une élection.
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id, source) VALUES ($1,$2,'Delegue',$3,'saisie')")
        .bind(personne)
        .bind(etab)
        .bind(d_eleve)
        .execute(ent.pool())
        .await
        .unwrap();
    let instance = Uuid::new_v4();
    let siege = Uuid::new_v4();
    mandat_delegue(&ent, etab, quatre_b, personne, instance, siege).await;

    let fil = ent
        .groupe_ouvrir_for_actor(pp, ouvrir(quatre_b, "delegues", "Préparons le conseil"))
        .await
        .unwrap();
    assert_eq!(ent.groupe_fils_for_actor(delegue).await.unwrap().len(), 1);
    assert!(ent.groupe_fils_for_actor(simple).await.unwrap().is_empty());
    assert!(ent
        .groupe_ecrire_for_actor(simple, fil, None, "moi aussi")
        .await
        .is_err());

    let m = ent
        .groupe_ecrire_for_actor(delegue, fil, None, "Message déplacé")
        .await
        .unwrap();
    assert!(
        ent.groupe_signaler_for_actor(delegue, m, "insulte")
            .await
            .is_err(),
        "pas son propre message"
    );
    ent.groupe_signaler_for_actor(pp, m, "autre").await.unwrap();
    let vus = ent.groupe_messages_for_actor(pp, fil, None).await.unwrap();
    assert_eq!(vus.last().unwrap().signalements, vec!["autre".to_string()]);
    assert!(ent
        .groupe_messages_for_actor(delegue, fil, None)
        .await
        .unwrap()
        .last()
        .unwrap()
        .signalements
        .is_empty());
    assert_eq!(
        ent.groupe_fils_for_actor(pp).await.unwrap()[0].signalements,
        1
    );
    ent.groupe_retirer_for_actor(pp, m).await.unwrap();
    let vus = ent
        .groupe_messages_for_actor(delegue, fil, None)
        .await
        .unwrap();
    assert!(vus.last().unwrap().retire && vus.last().unwrap().corps.is_empty());
    assert_eq!(
        ent.groupe_fils_for_actor(pp).await.unwrap()[0].signalements,
        0
    );

    // Le texte d'un message ne se réécrit pas, même en SQL.
    assert!(
        sqlx::query("UPDATE ent_msg_groupe_message SET corps = 'x' WHERE id = $1")
            .bind(m)
            .execute(ent.pool())
            .await
            .is_err()
    );

    // Conservation : rien avant l'échéance, tout après.
    ent.groupe_clore_for_actor(pp, fil).await.unwrap();
    assert_eq!(ent.groupe_purger(etab, Utc::now()).await.unwrap(), 0);
    assert!(
        ent.groupe_purger(etab, Utc::now() + Duration::days(500))
            .await
            .unwrap()
            >= 2
    );
    assert!(ent.groupe_fils_for_actor(delegue).await.unwrap().is_empty());
}

/// Harcèlement : le texte signalé survit au retrait par son auteur, et un signalement trouve toujours un adulte autre
/// que la personne visée.
#[tokio::test]
async fn un_signalement_garde_la_preuve_et_trouve_un_adulte() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let quatre_b = classe(&ent, etab, "4B").await;
    let (a, _) = eleve_de(&ent, etab, quatre_b, "Auteur").await;
    let (v, _) = eleve_de(&ent, etab, quatre_b, "Victime").await;
    let pp = moi(etab, cast.profs[0].user_id, Role::Prof);
    let autre_prof = moi(etab, cast.profs[1].user_id, Role::Prof);
    let dir = moi(etab, cast.direction.user_id, Role::Direction);
    let (auteur, victime) = (moi(etab, a, Role::Eleve), moi(etab, v, Role::Eleve));
    regler(&ent, etab, "classe").await;
    let fil = ent
        .groupe_ouvrir_for_actor(pp, ouvrir(quatre_b, "classe", "Bonjour"))
        .await
        .unwrap();
    // L'avis de signalement parvenu à une personne (événement déduit du message et du destinataire).
    let avise = |m: Uuid, u: Uuid| {
        let ent = &ent;
        async move {
            use sha2::{Digest, Sha256};
            let h = Sha256::digest(format!("msg_groupe_signal:{m}:{u}").as_bytes());
            sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM ent_notification WHERE source_event_id = $1 AND destinataire_user_id = $2)")
                .bind(Uuid::from_slice(&h[..16]).unwrap())
                .bind(u)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap()
        }
    };

    // Signalé puis retiré par son auteur : les élèves ne le lisent plus, l'adulte si, et le signalement reste à traiter.
    let m = ent
        .groupe_ecrire_for_actor(auteur, fil, None, "Personne ne t'aime")
        .await
        .unwrap();
    let anodin = ent
        .groupe_ecrire_for_actor(auteur, fil, None, "Oups")
        .await
        .unwrap();
    ent.groupe_signaler_for_actor(victime, m, "moquerie")
        .await
        .unwrap();
    assert!(avise(m, pp.user_id).await);
    assert!(!avise(m, dir.user_id).await, "un adulte du fil suffit");
    ent.groupe_retirer_for_actor(auteur, m).await.unwrap();
    ent.groupe_retirer_for_actor(auteur, anodin).await.unwrap();
    let lu = |a| {
        let ent = &ent;
        async move {
            let l = ent.groupe_messages_for_actor(a, fil, None).await.unwrap();
            let c = |id: Uuid| {
                l.iter()
                    .find(|x| x.id == id)
                    .map(|x| (x.retire, x.corps.clone(), x.signalements.len()))
                    .unwrap()
            };
            (c(m), c(anodin))
        }
    };
    assert_eq!(
        lu(pp).await,
        (
            (true, "Personne ne t'aime".into(), 1),
            (true, String::new(), 0)
        )
    );
    assert_eq!(
        lu(victime).await,
        ((true, String::new(), 0), (true, String::new(), 0))
    );

    // La direction voit le fil tant qu'un signalement attend, le lit et le modère ; un autre professeur, jamais.
    assert_eq!(ent.groupe_fils_for_actor(dir).await.unwrap().len(), 1);
    assert!(
        ent.groupe_detail_for_actor(dir, fil)
            .await
            .unwrap()
            .peut_moderer
    );
    assert!(ent.groupe_detail_for_actor(autre_prof, fil).await.is_err());
    ent.groupe_classer_signalements_for_actor(pp, m)
        .await
        .unwrap();
    assert!(ent.groupe_fils_for_actor(dir).await.unwrap().is_empty());
    assert_eq!(
        lu(pp).await.0,
        (true, "Personne ne t'aime".into(), 0),
        "la preuve reste"
    );

    // Message d'un adulte : il n'est pas juge de son propre signalement, la direction est avisée.
    let p = ent
        .groupe_ecrire_for_actor(pp, fil, None, "Remarque déplacée")
        .await
        .unwrap();
    ent.groupe_signaler_for_actor(victime, p, "autre")
        .await
        .unwrap();
    assert!(avise(p, dir.user_id).await && !avise(p, pp.user_id).await);
    assert!(ent
        .groupe_classer_signalements_for_actor(pp, p)
        .await
        .is_err());
    ent.groupe_retirer_for_actor(pp, p).await.unwrap();
    assert_eq!(
        ent.groupe_fils_for_actor(dir).await.unwrap()[0].signalements,
        1,
        "le retrait par l'auteur ne classe rien"
    );
    ent.groupe_classer_signalements_for_actor(dir, p)
        .await
        .unwrap();

    // Plus aucun adulte du fil n'a accès : la direction prend le relais.
    let m2 = ent
        .groupe_ecrire_for_actor(auteur, fil, None, "Encore")
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_membership SET etat = 'suspendu' WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(pp.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.groupe_signaler_for_actor(victime, m2, "insulte")
        .await
        .unwrap();
    assert!(avise(m2, dir.user_id).await && !avise(m2, pp.user_id).await);
}

async fn mandat_delegue(
    ent: &PgEnt,
    etab: Uuid,
    classe: Uuid,
    personne: Uuid,
    instance: Uuid,
    siege: Uuid,
) {
    sqlx::query(
        "INSERT INTO ent_instance (id, etablissement_id, libelle, annee_id, du, cree_par)
         SELECT $1, $2, 'Assemblée des délégués (essai)', annee_id, ent_aujourdhui() - 30, $2 FROM ent_classe WHERE id = $3",
    )
    .bind(instance)
    .bind(etab)
    .bind(classe)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_instance_siege (id, etablissement_id, instance_id, classe_id, qualite, rang, voix, libelle)
         VALUES ($1,$2,$3,$4,'titulaire',1,'consultative','Délégué')",
    )
    .bind(siege)
    .bind(etab)
    .bind(instance)
    .bind(classe)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, du, saisi_par)
         VALUES ($1,$2,$3,$4,$5,'designation', ent_aujourdhui() - 10, $2)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(instance)
    .bind(siege)
    .bind(personne)
    .execute(ent.pool())
    .await
    .unwrap();
}
