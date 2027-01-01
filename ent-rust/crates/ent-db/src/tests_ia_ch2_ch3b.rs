//! Socle 30, lots CH2 et CH3b : journal de l'IA (2601, 2604) et confirmation d'un brouillon. Contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Journal en ajout seul, sans contenu, C3 refusé, purge par la seule procédure | `journal_ajout_seul_sans_contenu_et_purge` |
//! | Lecture du journal : `ia.journal.lire` seulement ; marque d'origine du journal métier | `lecture_du_journal_et_origine` |
//! | Préparer, confirmer, journaliser de bout en bout, rejeu sans second effet | `de_bout_en_bout_sans_modele_et_rejeu` |
//! | Re-vérification : l'état a changé, rien n'est exécuté | `reverification_refuse_si_l_etat_a_change` |
//! | Brouillon d'autrui, expiré, abandonné, coupe-circuit, droits | `refus_autrui_expiration_abandon_coupe_circuit` |

use super::*;
use crate::ia_commandes::IssueConfirmation;
use crate::ia_journal::{
    ia_journal_ecrire, CapaciteJournal, DecisionJournal, EntreeJournal, FiltreJournal,
};
use crate::ia_repo::IaReglageModif;
use crate::tests_paie_rh1::donner;
use domain_eleve::brouillon::{Etat, Parametre, Valeur};
use ent_ia::{Profil, Sensibilite};
use sqlx::Row;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

/// Une annonce du personnel adressée à `destinataire` (insertion directe : le parcours de publication a ses propres tests).
async fn annonce_pour(
    ent: &PgEnt,
    etab: Uuid,
    auteur: Uuid,
    destinataire: Uuid,
    titre: &str,
) -> Uuid {
    let pool = ent.pool_verif();
    let id = Uuid::new_v4();
    let (annee,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    let (trame,): (String,) = sqlx::query_as(
        "SELECT code FROM ent_pub_trame WHERE nature = 'annonce' ORDER BY code LIMIT 1",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_pub_publication (id, etablissement_id, nature, trame_code, auteur_user_id, statut, public_vise, annee_scolaire_id, publiee_le)
         VALUES ($1,$2,'annonce',$5,$3,'publiee','personnels',$4, now())",
    )
    .bind(id)
    .bind(etab)
    .bind(auteur)
    .bind(annee)
    .bind(&trame)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_pub_version (id, etablissement_id, publication_id, numero, titre, corps, empreinte, cree_par_user_id)
         VALUES ($1,$2,$3,1,$4,'Corps de l''annonce',$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(id)
    .bind(titre)
    .bind("0".repeat(64))
    .bind(auteur)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_pub_destinataire (id, etablissement_id, publication_id, user_id) VALUES ($1,$2,$3,$4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(destinataire)
        .execute(pool)
        .await
        .unwrap();
    id
}

fn param_annonce(id: Uuid) -> Vec<Parametre> {
    vec![Parametre {
        nom: "publication_id".into(),
        valeur: Valeur::Uuid(id),
    }]
}

async fn ouvrir_ia(ent: &PgEnt, etab: Uuid, admin: Uuid) {
    donner(
        ent,
        etab,
        admin,
        &["ia.parametrer", "ia.utiliser", "ia.journal.lire"],
    )
    .await;
    ent.ia_parametrer(
        etab,
        admin,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

async fn nb_lectures(ent: &PgEnt, etab: Uuid, pubid: Uuid, user: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_pub_lecture WHERE etablissement_id = $1 AND publication_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(pubid)
        .bind(user)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn journal_ajout_seul_sans_contenu_et_purge() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, prof) = (cast.etablissement_id, cast.prof.user_id);
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let cible = Uuid::new_v4();
    let mut e = EntreeJournal::simple(
        prof,
        Profil::Personnel,
        "assistant.etat",
        DecisionJournal::Autorise,
    );
    e.capacites.push(CapaciteJournal {
        capacite_id: "effectif.lire",
        decision: DecisionJournal::Autorise,
        nb_resultats: 12,
        cible: Some(("classe", cible)),
    });
    e.donnees.push((Sensibilite::C1, 12));
    e.alertes
        .push(crate::ia_journal::AlerteIa::InjectionSuspectee);
    let id = ia_journal_ecrire(&mut tx, etab, &e).await.unwrap();
    tx.commit().await.unwrap();

    // C3 et C4 : refusés avant la base (le type) et par la base (CHECK).
    let mut c3 = e.clone();
    c3.donnees = vec![(Sensibilite::C3, 1)];
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(ia_journal_ecrire(&mut tx, etab, &c3).await.is_err());
    drop(tx);
    let r = sqlx::query("INSERT INTO ent_ia_journal_donnee (etablissement_id, journal_id, classe_sensibilite, nb_elements) VALUES ($1,$2,'C3',1)")
        .bind(etab)
        .bind(id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "la base refuse C3");

    // Ajout seul : UPDATE et DELETE refusés (42501), y compris sur les lignes filles ; la cible ne s'efface pas à la main.
    for sql in [
        "UPDATE ent_ia_journal SET decision = 'coupe' WHERE id = $1",
        "DELETE FROM ent_ia_journal WHERE id = $1",
        "UPDATE ent_ia_journal_donnee SET nb_elements = 0 WHERE journal_id = $1",
        "DELETE FROM ent_ia_journal_alerte WHERE journal_id = $1",
        "UPDATE ent_ia_journal_capacite SET cible_id = NULL WHERE journal_id = $1",
        "UPDATE ent_ia_journal_capacite SET nb_resultats = 0 WHERE journal_id = $1",
        "DELETE FROM ent_ia_journal_capacite WHERE journal_id = $1",
    ] {
        let r = sqlx::query(sql).bind(id).execute(ent.pool_verif()).await;
        let Err(sqlx::Error::Database(d)) = r else {
            panic!("{sql} aurait dû être refusé")
        };
        assert_eq!(d.code().as_deref(), Some("42501"), "{sql}");
    }

    // Purge : la procédure dépersonnalise la cible et rien d'autre.
    let n = ent
        .ia_journal_purger_cibles(etab, chrono::Utc::now() + chrono::Duration::days(1))
        .await
        .unwrap();
    assert!(n >= 1);
    let l = sqlx::query("SELECT cible_id, cible_type, nb_resultats, capacite_id FROM ent_ia_journal_capacite WHERE journal_id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(l.get::<Option<Uuid>, _>("cible_id").is_none());
    assert_eq!(
        l.get::<Option<String>, _>("cible_type").as_deref(),
        Some("classe")
    );
    assert_eq!(l.get::<i32, _>("nb_resultats"), 12);
    assert_eq!(l.get::<String, _>("capacite_id"), "effectif.lire");
    // Hors procédure, l'indicateur de purge ne se pose pas à la main (il est local à la transaction de la procédure).
    let r =
        sqlx::query("UPDATE ent_ia_journal_capacite SET nb_resultats = 1 WHERE journal_id = $1")
            .bind(id)
            .execute(ent.pool_verif())
            .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn lecture_du_journal_et_origine() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    ouvrir_ia(&ent, etab, admin).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    ia_journal_ecrire(
        &mut tx,
        etab,
        &EntreeJournal::simple(
            prof,
            Profil::Personnel,
            "assistant.journal",
            DecisionJournal::RefuseDroit,
        ),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let filtre = FiltreJournal {
        user_id: Some(prof),
        ..Default::default()
    };
    let l = ent
        .ia_journal_lister(etab, admin, "admin", &filtre, 50, 0)
        .await
        .unwrap();
    assert!(l
        .iter()
        .any(|j| j.tache_code == "assistant.journal" && j.decision == "refuse_droit"));
    // Sans `ia.journal.lire` : refus.
    assert!(matches!(
        ent.ia_journal_lister(etab, prof, "enseignant", &filtre, 50, 0)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Origine du journal métier : seul le format `assistant:<uuid>` (ou palette, regle, controle) passe.
    let ecrire = |origine: Option<String>| {
        let ent = &ent;
        async move {
            sqlx::query(
                "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at, origine)
                 VALUES ($1,$2,NULL,'ia','ia.test','test','{}'::jsonb,false,$3, now(), $4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(admin)
            .bind(origine)
            .execute(ent.pool_verif())
            .await
        }
    };
    assert!(ecrire(Some(format!("assistant:{}", Uuid::new_v4())))
        .await
        .is_ok());
    assert!(ecrire(None).await.is_ok());
    assert!(ecrire(Some("assistant:pas-un-uuid".into())).await.is_err());
    assert!(ecrire(Some(format!("autre:{}", Uuid::new_v4())))
        .await
        .is_err());
}

#[tokio::test]
async fn de_bout_en_bout_sans_modele_et_rejeu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    ouvrir_ia(&ent, etab, admin).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    let annonce = annonce_pour(&ent, etab, dir, prof, "Réunion de rentrée").await;

    let id = ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None,
        )
        .await
        .unwrap();
    // Préparer n'écrit aucun fait.
    assert_eq!(nb_lectures(&ent, etab, annonce, prof).await, 0);
    let vue = ent
        .brouillon_lire_pour_acteur(etab, prof, id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(vue.etat, Etat::Propose);
    assert_eq!(vue.niveau, "N1");
    assert_eq!(
        vue.apercu_texte,
        "Marquer l'annonce « Réunion de rentrée » comme lue."
    );

    let issue = ent
        .ia_brouillon_confirmer(etab, prof, "enseignant", id, false)
        .await
        .unwrap();
    assert!(
        matches!(issue, IssueConfirmation::Execute { rejeu: false, .. }),
        "{issue:?}"
    );
    assert_eq!(nb_lectures(&ent, etab, annonce, prof).await, 1);
    assert_eq!(
        ent.brouillon_lire_pour_acteur(etab, prof, id)
            .await
            .unwrap()
            .unwrap()
            .etat,
        Etat::Execute
    );

    // Journal métier : acteur = la personne réelle, origine = le brouillon ; journal de l'IA : une ligne, sans contenu.
    let (acteur, origine): (Uuid, Option<String>) =
        sqlx::query_as("SELECT actor_user_id, origine FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'ia.commande_executee' AND origine = $2")
            .bind(etab)
            .bind(format!("assistant:{id}"))
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!((acteur, origine), (prof, Some(format!("assistant:{id}"))));
    let (nb,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_ia_journal WHERE etablissement_id = $1 AND brouillon_id = $2 AND tache_code = 'brouillon.confirmer'")
        .bind(etab)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(nb, 1);
    // Événements : création, confirmation, exécution, dans l'ordre.
    let ev: Vec<String> = sqlx::query_scalar("SELECT etat_apres FROM ent_brouillon_evenement WHERE etablissement_id = $1 AND brouillon_id = $2 ORDER BY instant, etat_apres DESC")
        .bind(etab)
        .bind(id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(ev.len(), 3);
    assert!(
        ev.contains(&"propose".to_owned())
            && ev.contains(&"confirme".to_owned())
            && ev.contains(&"execute".to_owned())
    );

    // Rejeu : même résultat, aucun second effet (ni fait, ni journal).
    let rejeu = ent
        .ia_brouillon_confirmer(etab, prof, "enseignant", id, false)
        .await
        .unwrap();
    assert!(matches!(
        rejeu,
        IssueConfirmation::Execute { rejeu: true, .. }
    ));
    let (nb,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND origine = $2",
    )
    .bind(etab)
    .bind(format!("assistant:{id}"))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(nb, 1);

    // Une annonce déjà lue ne se prépare pas : rien à faire.
    assert!(ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None
        )
        .await
        .is_err());
    // Commande inconnue de l'assistant : refus.
    assert!(ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "eleve.supprimer",
            param_annonce(annonce),
            None
        )
        .await
        .is_err());
}

#[tokio::test]
async fn reverification_refuse_si_l_etat_a_change() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    ouvrir_ia(&ent, etab, admin).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    let annonce = annonce_pour(&ent, etab, dir, prof, "Sortie annulée").await;
    let id = ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None,
        )
        .await
        .unwrap();

    // Entre l'aperçu et la confirmation, la personne a lu l'annonce par l'écran normal : l'état simulé n'est plus celui qui a été montré.
    ent.pub_marquer_lue_for_actor(etab, prof, "enseignant", annonce)
        .await
        .unwrap();
    let issue = ent
        .ia_brouillon_confirmer(etab, prof, "enseignant", id, false)
        .await
        .unwrap();
    assert!(
        matches!(issue, IssueConfirmation::ReverificationRefusee { .. }),
        "{issue:?}"
    );
    assert_eq!(
        ent.brouillon_lire_pour_acteur(etab, prof, id)
            .await
            .unwrap()
            .unwrap()
            .etat,
        Etat::RefuseReverification
    );
    // Aucun journal d'exécution, aucun fait de plus.
    let (nb,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND origine = $2",
    )
    .bind(etab)
    .bind(format!("assistant:{id}"))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(nb, 0);
    // Un brouillon refusé à la re-vérification ne se confirme plus.
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "enseignant", id, false)
        .await
        .is_err());
}

#[tokio::test]
async fn refus_autrui_expiration_abandon_coupe_circuit() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    ouvrir_ia(&ent, etab, admin).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    donner(&ent, etab, cast.cpe.user_id, &["ia.utiliser"]).await;
    let annonce = annonce_pour(&ent, etab, dir, prof, "Conseil de classe").await;

    // Annonce non adressée à la personne : même réponse qu'une annonce inconnue.
    assert!(ent
        .ia_brouillon_preparer(
            etab,
            cast.cpe.user_id,
            "cpe",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None
        )
        .await
        .is_err());
    // Une famille n'a pas l'assistant dans ce lot (CH12), même avec le droit : refus.
    donner(&ent, etab, cast.parent_lea.user_id, &["ia.utiliser"]).await;
    assert!(matches!(
        ent.ia_brouillon_preparer(
            etab,
            cast.parent_lea.user_id,
            "parent",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    let id = ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None,
        )
        .await
        .unwrap();
    // Brouillon d'autrui : introuvable (jamais « interdit »).
    let r = ent
        .ia_brouillon_confirmer(etab, cast.cpe.user_id, "cpe", id, false)
        .await;
    assert!(
        matches!(
            r,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "{r:?}"
    );
    assert!(ent
        .ia_brouillon_abandonner(etab, cast.cpe.user_id, id)
        .await
        .is_err());

    // Coupe-circuit : la confirmation d'un brouillon déjà préparé est coupée aussi, sans rien effacer.
    ent.ia_desactiver(etab, admin, "admin").await.unwrap();
    assert!(matches!(
        ent.ia_brouillon_confirmer(etab, prof, "enseignant", id, false)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(nb_lectures(&ent, etab, annonce, prof).await, 0);
    ent.ia_parametrer(
        etab,
        admin,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // Expiration : un brouillon échu ne se confirme pas, il passe `expire`.
    let id2 = ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None,
        )
        .await
        .unwrap();
    // L'échéance ne se modifie pas par l'application : le balayage d'expiration reçoit un « maintenant » avancé d'une heure.
    let echus = ent
        .brouillon_expirer_echus(etab, chrono::Utc::now() + chrono::Duration::hours(1))
        .await
        .unwrap();
    assert!(echus >= 1);
    assert_eq!(
        ent.brouillon_lire_pour_acteur(etab, prof, id2)
            .await
            .unwrap()
            .unwrap()
            .etat,
        Etat::Expire
    );
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "enseignant", id2, false)
        .await
        .is_err());

    // Abandon : sans effet métier, définitif.
    let id3 = ent
        .ia_brouillon_preparer(
            etab,
            prof,
            "enseignant",
            "annonce.marquer_lue",
            param_annonce(annonce),
            None,
        )
        .await
        .unwrap();
    ent.ia_brouillon_abandonner(etab, prof, id3).await.unwrap();
    assert_eq!(
        ent.brouillon_lire_pour_acteur(etab, prof, id3)
            .await
            .unwrap()
            .unwrap()
            .etat,
        Etat::Abandonne
    );
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "enseignant", id3, false)
        .await
        .is_err());
    assert_eq!(nb_lectures(&ent, etab, annonce, prof).await, 0);
}

#[tokio::test]
async fn taches_sans_modele_decision_journal_et_refus_neutre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    donner(
        &ent,
        etab,
        admin,
        &["ia.parametrer", "ia.utiliser", "ia.journal.lire"],
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    // Coupée : refus neutre, et une ligne « coupe » au journal.
    ent.ia_desactiver(etab, admin, "admin").await.unwrap();
    assert!(matches!(
        ent.ia_tache_executer(etab, prof, "enseignant", "assistant.etat")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_ia_journal WHERE etablissement_id = $1 AND user_id = $2 AND decision = 'coupe'")
        .bind(etab)
        .bind(prof)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 1);
    // Active : le déterministe répond, sans modèle, avec une ligne de journal et sa capacité.
    ent.ia_parametrer(
        etab,
        admin,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let r = ent
        .ia_tache_executer(etab, prof, "enseignant", "assistant.etat")
        .await
        .unwrap();
    assert!(
        r.texte.starts_with("L'assistant est actif") && !r.avec_modele && !r.partielle,
        "{r:?}"
    );
    let (nc,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_ia_journal_capacite c JOIN ent_ia_journal j ON j.id = c.journal_id
          WHERE j.etablissement_id = $1 AND j.user_id = $2 AND c.capacite_id = 'assistant.etat.lire'",
    )
    .bind(etab)
    .bind(prof)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(nc >= 1);
    // Résumé du journal : réservé à `ia.journal.lire` ; refus neutre sinon.
    assert!(matches!(
        ent.ia_tache_executer(etab, prof, "enseignant", "assistant.journal")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .ia_tache_executer(etab, admin, "admin", "assistant.journal")
        .await
        .unwrap();
    assert!(r.texte.contains("demande(s)"), "{r:?}");
    // Tâche inconnue : même refus neutre.
    assert!(matches!(
        ent.ia_tache_executer(etab, prof, "enseignant", "tache.inventee")
            .await,
        Err(EntDbError::Forbidden)
    ));
}

/// CH6a : « classes.lister » répond sans modèle, avec des effectifs et aucun nom d'élève.
#[tokio::test]
async fn la_liste_des_classes_ne_montre_aucun_nom() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin) = (cast.etablissement_id, cast.admin.user_id);
    donner(&ent, etab, admin, &["ia.parametrer", "ia.utiliser"]).await;
    ouvrir_ia(&ent, etab, admin).await;
    let noms: Vec<(String,)> =
        sqlx::query_as("SELECT nom FROM ent_eleve WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
    let r = ent
        .ia_tache_executer(etab, admin, "admin", "classes.lister")
        .await
        .unwrap();
    assert!(!r.avec_modele);
    assert!(r.texte.starts_with("Classes de votre périmètre"), "{r:?}");
    assert!(
        noms.iter().all(|(n,)| !r.texte.contains(n.as_str())),
        "{r:?}"
    );
}

/// CH6a : effectifs des présents, un professeur ne voit que ses classes ; une fonction à venir n'est ni montrée ni ouvrable.
#[tokio::test]
async fn la_liste_des_classes_compte_les_presents_et_suit_le_perimetre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.prof.user_id,
    );
    donner(&ent, etab, admin, &["ia.parametrer", "ia.utiliser"]).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    ouvrir_ia(&ent, etab, admin).await;
    let ligne = |classe: &str, n: i64| format!("{classe} : {n} élève(s)");
    let (ailleurs, n): (String, i64) = {
        let miennes: Vec<String> = ent
            .classes_dans_perimetre(etab, prof, "prof")
            .await
            .unwrap()
            .expect("un professeur a un périmètre")
            .into_iter()
            .collect();
        sqlx::query_as(
            "SELECT classe, count(*) FROM ent_eleve WHERE etablissement_id = $1 AND classe IS NOT NULL AND NOT classe = ANY($2)
                AND COALESCE(statut, 'scolarise') NOT IN ('sorti', 'archive') AND fusionne_dans IS NULL
              GROUP BY classe ORDER BY classe LIMIT 1",
        )
        .bind(etab)
        .bind(&miennes)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    let tout = ent
        .ia_tache_executer(etab, admin, "admin", "classes.lister")
        .await
        .unwrap();
    assert!(tout.texte.contains(&ligne(&ailleurs, n)), "{tout:?}");
    // Le professeur n'a l'annuaire que pour ses classes : il les liste, et elles seules.
    let siennes = ent
        .ia_tache_executer(etab, prof, "prof", "classes.lister")
        .await
        .unwrap();
    assert!(!siennes.texte.contains(&ligne(&ailleurs, n)), "{siennes:?}");
    assert!(siennes.texte.starts_with("Classes de votre périmètre"), "{siennes:?}");
    let etat = ent
        .ia_taches_etat(etab, admin, "admin", Profil::Personnel)
        .await
        .unwrap();
    assert!(etat.iter().any(|(c, _, ouverte)| *c == "classes.lister" && *ouverte));
    assert!(etat.iter().all(|(c, _, _)| !ent_ia::TACHES_A_VENIR.contains(c)));
    assert!(ent
        .ia_tache_ouvrir(etab, admin, "admin", "paiements.preparer_relance", Profil::Personnel, true, None)
        .await
        .is_err());
}

/// P12 : les trois lectures de paiement sont ouvertes à qui a le droit, sans IBAN ; les brouillons restent à venir.
#[tokio::test]
async fn p12_les_lectures_de_paiement_repondent_dans_les_droits() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let compta = c.compta.user_id;
    let (admin, parent) = (c.admin.user_id, c.parent_lea.user_id);
    // Tâches « avec modèle » : fermées tant que l'établissement ne les ouvre pas, et la formation est demandée avant.
    for user in [compta, parent] {
        sqlx::query("INSERT INTO ent_ia_formation (etablissement_id, user_id, version_support) VALUES ($1, $2, 1000) ON CONFLICT DO NOTHING")
            .bind(etab)
            .bind(user)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    ent.ia_parametrer(etab, admin, "admin", &IaReglageModif { actif: Some(true), ..Default::default() }).await.unwrap();
    assert!(ent.ia_tache_executer(etab, compta, ent_auth::Role::Compta.as_str(), "paiements.resume_file").await.is_err(), "fermée par défaut");
    for (code, profil) in [
        ("paiements.resume_file", Profil::Personnel),
        ("paiements.suggerer_identification", Profil::Personnel),
        ("paiements.expliquer_rejet", Profil::Personnel),
    ] {
        ent.ia_tache_ouvrir(etab, admin, "admin", code, profil, true, None).await.unwrap_or_else(|e| panic!("{code} : {e}"));
    }
    for code in ["paiements.resume_file", "paiements.suggerer_identification", "paiements.expliquer_rejet"] {
        let r = ent.ia_tache_executer(etab, compta, ent_auth::Role::Compta.as_str(), code).await.unwrap_or_else(|e| panic!("{code} : {e}"));
        assert!(!r.texte.is_empty() && !r.avec_modele, "{code}");
        assert!(!r.texte.contains("FR7"), "{code} : jamais d'IBAN");
    }
    let file = ent.ia_tache_executer(etab, compta, ent_auth::Role::Compta.as_str(), "paiements.resume_file").await.unwrap();
    for ligne in ["reste à régler : 0", "Contestations encore ouvertes : 0", "à identifier : 0", "prêtes à rapprocher : 0"] {
        assert!(file.texte.contains(ligne), "{ligne} : {}", file.texte);
    }
    // L'ouverture aux familles n'existe pas encore (lots CH12 et CH13) : le payeur reste refusé.
    assert!(ent.ia_tache_ouvrir(etab, admin, "admin", "paiements.expliquer_rejet", Profil::Responsable, true, None).await.is_err());
    assert!(ent.ia_tache_executer(etab, parent, "parent", "paiements.expliquer_rejet").await.is_err());
    assert!(ent.ia_tache_executer(etab, parent, "parent", "paiements.resume_file").await.is_err());
    assert!(ent.ia_tache_executer(etab, compta, ent_auth::Role::Compta.as_str(), "paiements.preparer_relance").await.is_err());
}
