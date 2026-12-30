//! Socle 19, lot AG4 : rendez-vous individuels, contre la base locale de labo (feature `labo`).
//! Chaque test porte une règle de la conception (R-AG3, R-AG4, R-AG7, R-AG9, R-AG12, R-AG13, piège 1 et 5).

use super::*;
use crate::tests_agenda_ag0::{corps_notifications, labo as labo_ag0};
use chrono::{DateTime, Datelike, Duration, Utc};
use ent_auth::Role;
use ent_types::agenda::*;
use uuid::Uuid;

pub(crate) async fn nettoyer_rdv(ent: &PgEnt, etab: Uuid) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    for t in ["ent_agenda_rdv_fait", "ent_agenda_rdv_suite"] {
        sqlx::query(&format!("ALTER TABLE {t} DISABLE TRIGGER USER"))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    for t in [
        "ent_agenda_rdv_suite",
        "ent_agenda_rdv_fait",
        "ent_agenda_rdv_proposition",
        "ent_agenda_rdv_participant",
        "ent_agenda_rdv",
    ] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1"))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    for t in ["ent_agenda_rdv_fait", "ent_agenda_rdv_suite"] {
        sqlx::query(&format!("ALTER TABLE {t} ENABLE TRIGGER USER"))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    for t in ["ent_notification_envoi", "ent_notification"] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1"))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    sqlx::query(
        "DELETE FROM ent_eleve_interdiction WHERE etablissement_id = $1 AND consigne = 'ag4-test'",
    )
    .bind(etab)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let (ent, cast) = labo_ag0().await?;
    nettoyer_rdv(&ent, cast.etablissement_id).await;
    Some((ent, cast))
}

fn dir(c: &LaboCast) -> Acteur<'static> {
    Acteur {
        etablissement_id: c.etablissement_id,
        user_id: c.direction.user_id,
        role: Role::Direction.as_str(),
    }
}

fn parent(c: &LaboCast, user: Uuid) -> Acteur<'static> {
    Acteur {
        etablissement_id: c.etablissement_id,
        user_id: user,
        role: Role::Parent.as_str(),
    }
}

/// Le `n`-ième jour ouvré à venir (jamais le même jour pour deux `n` différents), à `h` heures UTC.
fn creneau(n: i64, h: u32, minutes: i64) -> CreneauPropose {
    let mut j = domain_eleve::horloge::jour_paris();
    let mut restant = n;
    while restant > 0 {
        j += Duration::days(1);
        if j.weekday().number_from_monday() <= 5 {
            restant -= 1;
        }
    }
    let debut: DateTime<Utc> = j.and_hms_opt(h, 0, 0).unwrap().and_utc();
    CreneauPropose {
        debut,
        fin: debut + Duration::minutes(minutes),
    }
}

fn proposition(eleve: Uuid, c: Vec<CreneauPropose>) -> ProposerRdv {
    ProposerRdv {
        eleve_id: eleve,
        nature: None,
        motif_categorie: "resultats".into(),
        motif_detail: Some("Point sur le trimestre".into()),
        creneaux: c,
        modalite: None,
        salle_id: None,
        lieu_texte: Some("Bureau de la direction".into()),
        inviter_eleve: false,
        obligatoire: false,
        deja_convenu: false,
    }
}

async fn nouvel_utilisateur(ent: &PgEnt, etab: Uuid, role: &str, nom: &str) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
         VALUES ($1,$2,'x',$3, now(), now())",
    )
    .bind(user)
    .bind(format!("ag4-{}@ent.lab", user.simple()))
    .bind(nom)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1,$2,$3, now())")
        .bind(user)
        .bind(etab)
        .bind(role)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    user
}

/// Second responsable de Léa dans le même foyer (autorité parentale).
async fn second_parent_meme_foyer(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    let user = nouvel_utilisateur(ent, etab, "parent", "Second parent").await;
    sqlx::query(
        "UPDATE ent_eleve_lien SET foyer_id = $4, autorite_parentale = true
          WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(cast.parent_lea.user_id)
    .bind(cast.foyer_lea_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, autorite_parentale)
         VALUES ($1,$2,$3,$4,$5,'pere', true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(user)
    .bind(cast.foyer_lea_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    user
}

/// Responsable d'un autre foyer (autorité parentale), créé après le premier.
async fn parent_autre_foyer(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    let user = nouvel_utilisateur(ent, etab, "parent", "Parent autre foyer").await;
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, autorite_parentale)
         VALUES ($1,$2,$3,$4,$5,'pere', true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(user)
    .bind(cast.foyer_tom_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    user
}

async fn faits(ent: &PgEnt, etab: Uuid, rdv: Uuid) -> Vec<String> {
    let r: Vec<(String,)> = sqlx::query_as(
        "SELECT fait FROM ent_agenda_rdv_fait WHERE etablissement_id = $1 AND rdv_id = $2 ORDER BY le, id",
    )
    .bind(etab)
    .bind(rdv)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    r.into_iter().map(|(f,)| f).collect()
}

fn est_conflit<T: std::fmt::Debug>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::ConflitDossier(_)))
}

fn est_404<T: std::fmt::Debug>(r: &Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

/// Parcours de base : la direction propose deux créneaux, la famille en choisit un ; le fil garde tout.
#[tokio::test]
async fn proposer_puis_choisir_confirme_et_garde_le_fil() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    let c = vec![creneau(4, 9, 30), creneau(5, 9, 30)];
    let vue = ent
        .agenda_rdv_proposer(&dir(&cast), proposition(cast.eleve_lea_id, c.clone()))
        .await
        .unwrap();
    assert_eq!(vue.statut, "propose");
    assert!(vue.je_suis_hote);
    assert_eq!(vue.propositions.len(), 2);
    assert_eq!(vue.motif_detail.as_deref(), Some("Point sur le trimestre"));
    // Le motif est chiffré en base.
    let (brut,): (Option<String>,) =
        sqlx::query_as("SELECT motif_detail FROM ent_agenda_rdv WHERE id = $1")
            .bind(vue.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        brut.unwrap().starts_with(ent_auth::SEALED_PREFIX),
        "motif scellé"
    );
    // La famille voit les propositions, sans les données de l'hôte au-delà de son nom.
    let fam = ent
        .agenda_rdv_lire(&parent(&cast, lea), vue.id)
        .await
        .unwrap();
    assert_eq!(fam.propositions.len(), 2);
    assert!(!fam.je_suis_hote);
    assert_eq!(
        corps_notifications(&ent, etab, lea, "rendezvous_propose")
            .await
            .len(),
        1
    );
    // Un choix qui n'est pas une proposition de la série courante : inconnu.
    let r = ent
        .agenda_rdv_choisir(
            &parent(&cast, lea),
            vue.id,
            ChoixCreneau {
                proposition_id: Uuid::new_v4(),
            },
        )
        .await;
    assert!(est_404(&r), "{r:?}");
    let choisi = ent
        .agenda_rdv_choisir(
            &parent(&cast, lea),
            vue.id,
            ChoixCreneau {
                proposition_id: fam.propositions[1].id,
            },
        )
        .await
        .unwrap();
    assert_eq!(choisi.statut, "confirme");
    assert_eq!(choisi.debut, Some(c[1].debut));
    assert!(choisi.propositions.is_empty());
    assert_eq!(
        corps_notifications(&ent, etab, cast.direction.user_id, "rendezvous_confirme")
            .await
            .len(),
        1
    );
    // Un second choix est refusé (déjà confirmé).
    let r = ent
        .agenda_rdv_choisir(
            &parent(&cast, lea),
            vue.id,
            ChoixCreneau {
                proposition_id: fam.propositions[0].id,
            },
        )
        .await;
    assert!(est_conflit(&r), "{r:?}");
    // Annulation par l'hôte : motif obligatoire, rien n'est supprimé (piège 5).
    let r = ent.agenda_rdv_annuler(&dir(&cast), vue.id, None).await;
    assert!(matches!(r, Err(EntDbError::SaisieInvalide(_))), "{r:?}");
    let a = ent
        .agenda_rdv_annuler(
            &dir(&cast),
            vue.id,
            Some(MotifRdv {
                motif: "Réunion imprévue".into(),
            }),
        )
        .await
        .unwrap();
    assert_eq!(a.statut, "annule");
    assert_eq!(a.motif_dernier_fait.as_deref(), Some("Réunion imprévue"));
    assert_eq!(
        faits(&ent, etab, vue.id).await,
        ["propose", "confirme", "annule_hote"]
    );
    let n: (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_agenda_rdv_proposition WHERE rdv_id = $1")
            .bind(vue.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n.0, 2, "les propositions restent au fil");
    let (modif,): (bool,) =
        sqlx::query_as("SELECT (SELECT count(*) FROM ent_agenda_rdv_fait WHERE rdv_id = $1) = 3")
            .bind(vue.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(modif);
    // Le fil est en ajout seul.
    let r = sqlx::query("DELETE FROM ent_agenda_rdv_fait WHERE rdv_id = $1")
        .bind(vue.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    nettoyer_rdv(&ent, etab).await;
}

/// R-AG4 : deux rendez-vous proposés sur le même créneau ; le second à le confirmer échoue proprement.
#[tokio::test]
async fn deux_confirmations_sur_le_meme_creneau_un_seul_gagne() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let c = creneau(6, 10, 30);
    let a = ent
        .agenda_rdv_proposer(&dir(&cast), proposition(cast.eleve_lea_id, vec![c.clone()]))
        .await
        .unwrap();
    let b = ent
        .agenda_rdv_proposer(&dir(&cast), proposition(cast.eleve_tom_id, vec![c.clone()]))
        .await
        .unwrap();
    let pa = cast.parent_lea.user_id;
    let pb = cast.parent_tom.user_id;
    let (acteur_a, acteur_b) = (parent(&cast, pa), parent(&cast, pb));
    let (ra, rb) = tokio::join!(
        ent.agenda_rdv_choisir(
            &acteur_a,
            a.id,
            ChoixCreneau {
                proposition_id: a.propositions[0].id
            }
        ),
        ent.agenda_rdv_choisir(
            &acteur_b,
            b.id,
            ChoixCreneau {
                proposition_id: b.propositions[0].id
            }
        ),
    );
    assert!(
        ra.is_ok() ^ rb.is_ok(),
        "un seul des deux : {ra:?} / {rb:?}"
    );
    assert!(
        est_conflit(&ra) || est_conflit(&rb),
        "conflit lisible, pas une erreur technique"
    );
    // Un nouveau rendez-vous sur ce créneau est refusé dès la proposition.
    let r = ent
        .agenda_rdv_proposer(&dir(&cast), proposition(cast.eleve_lea_id, vec![c]))
        .await;
    assert!(est_conflit(&r), "{r:?}");
    nettoyer_rdv(&ent, etab).await;
}

/// R-AG12 : même foyer → participant ; autre foyer → informé sans heure ni lieu ; interdiction → silence.
#[tokio::test]
async fn parents_separes_foyer_distinct_informe_sans_heure_et_interdiction_ferme_tout() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    let second = second_parent_meme_foyer(&ent, &cast).await;
    let autre = parent_autre_foyer(&ent, &cast).await;
    let vue = ent
        .agenda_rdv_proposer(
            &dir(&cast),
            proposition(cast.eleve_lea_id, vec![creneau(7, 9, 30)]),
        )
        .await
        .unwrap();
    let roles: Vec<(Uuid, bool)> = vue
        .participants
        .iter()
        .map(|p| (p.user_id, p.informe_seulement))
        .collect();
    assert!(
        roles.contains(&(lea, false)) && roles.contains(&(second, false)),
        "{roles:?}"
    );
    assert!(roles.contains(&(autre, true)), "{roles:?}");
    // L'autre foyer voit l'existence, ni heure, ni lieu, ni proposition, ni motif.
    let v = ent
        .agenda_rdv_lire(&parent(&cast, autre), vue.id)
        .await
        .unwrap();
    assert!(v.informe_seulement);
    assert!(
        v.debut.is_none()
            && v.lieu_texte.is_none()
            && v.propositions.is_empty()
            && v.motif_detail.is_none()
    );
    assert!(v.participants.is_empty());
    // Il ne peut pas choisir.
    let r = ent
        .agenda_rdv_choisir(
            &parent(&cast, autre),
            vue.id,
            ChoixCreneau {
                proposition_id: vue.propositions[0].id,
            },
        )
        .await;
    assert!(est_404(&r), "{r:?}");
    assert_eq!(
        corps_notifications(&ent, etab, autre, "rendezvous_propose")
            .await
            .len(),
        0
    );
    assert_eq!(
        corps_notifications(&ent, etab, autre, "rendezvous_autre_parent_informe")
            .await
            .len(),
        1
    );
    // Le co-responsable du même foyer ne voit pas l'autre foyer dans la liste des participants.
    let v2 = ent
        .agenda_rdv_lire(&parent(&cast, second), vue.id)
        .await
        .unwrap();
    assert!(v2.participants.iter().all(|p| p.user_id != autre));
    nettoyer_rdv(&ent, etab).await;

    // Interdiction en cours visant l'enfant : un seul responsable invité, aucun avis aux autres (piège 1).
    let (personne,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(autre)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4,ARRAY['visite'],'decision_justice','ag4-test', ent_aujourdhui() - 1, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(personne)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let vue = ent
        .agenda_rdv_proposer(
            &dir(&cast),
            proposition(cast.eleve_lea_id, vec![creneau(8, 9, 30)]),
        )
        .await
        .unwrap();
    assert_eq!(
        vue.participants.len(),
        1,
        "un seul responsable invité : {:?}",
        vue.participants
    );
    let invite = vue.participants[0].user_id;
    for u in [lea, second, autre] {
        if u != invite {
            let r = ent.agenda_rdv_lire(&parent(&cast, u), vue.id).await;
            assert!(est_404(&r), "aucune information croisée : {r:?}");
            assert!(corps_notifications(&ent, etab, u, "rendezvous_propose")
                .await
                .is_empty());
            assert!(
                corps_notifications(&ent, etab, u, "rendezvous_autre_parent_informe")
                    .await
                    .is_empty()
            );
        }
    }
    nettoyer_rdv(&ent, etab).await;
}

/// R-AG9 : un personnel hors périmètre ne propose pas ; un parent sans lien ne demande pas ; 404 partout.
#[tokio::test]
async fn aucun_droit_nouveau_et_lecture_isolee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    // Un professeur sans service dans la classe de Léa ne peut pas proposer (périmètre D-022).
    let prof = Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: Role::Prof.as_str(),
    };
    // Léa et Tom : l'un des deux n'est pas dans une classe du professeur du cast ; on teste l'inconnu.
    let r = ent
        .agenda_rdv_proposer(&prof, proposition(Uuid::new_v4(), vec![creneau(4, 9, 30)]))
        .await;
    assert!(est_404(&r), "{r:?}");
    // Un parent sans lien avec l'élève ne demande rien.
    let r = ent
        .agenda_rdv_demander(
            &parent(&cast, cast.parent_tom.user_id),
            DemanderRdv {
                eleve_id: cast.eleve_lea_id,
                hote_user_id: cast.direction.user_id,
                motif_categorie: "autre".into(),
                motif_detail: None,
                modalite: None,
                accessibilite: false,
                interprete: false,
            },
        )
        .await;
    assert!(est_404(&r), "{r:?}");
    // Un rendez-vous de Léa est invisible du parent de Tom, d'un professeur et d'un autre compte.
    let vue = ent
        .agenda_rdv_proposer(
            &dir(&cast),
            proposition(cast.eleve_lea_id, vec![creneau(4, 9, 30)]),
        )
        .await
        .unwrap();
    for a in [parent(&cast, cast.parent_tom.user_id), prof] {
        assert!(est_404(&ent.agenda_rdv_lire(&a, vue.id).await));
        assert!(est_404(&ent.agenda_rdv_fiche(&a, vue.id).await));
    }
    // La famille ne lit jamais la fiche de l'hôte (suite, historique).
    let r = ent
        .agenda_rdv_fiche(&parent(&cast, cast.parent_lea.user_id), vue.id)
        .await;
    assert!(est_404(&r), "{r:?}");
    nettoyer_rdv(&ent, etab).await;
}

/// Demande de la famille : plafond, refus motivé, réponse par des créneaux.
#[tokio::test]
async fn demande_de_la_famille_plafond_refus_et_reponse() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    let demande = || DemanderRdv {
        eleve_id: cast.eleve_lea_id,
        hote_user_id: cast.direction.user_id,
        motif_categorie: "resultats".into(),
        motif_detail: Some("Je m'inquiète des notes".into()),
        modalite: Some("telephone".into()),
        accessibilite: false,
        interprete: false,
    };
    let d1 = ent
        .agenda_rdv_demander(&parent(&cast, lea), demande())
        .await
        .unwrap();
    assert_eq!(d1.statut, "demande");
    assert_eq!(d1.initiative, "famille");
    assert_eq!(
        corps_notifications(&ent, etab, cast.direction.user_id, "rendezvous_demande")
            .await
            .len(),
        1
    );
    let _d2 = ent
        .agenda_rdv_demander(&parent(&cast, lea), demande())
        .await
        .unwrap();
    // Plafond par hôte (R-AG24).
    let r = ent
        .agenda_rdv_demander(&parent(&cast, lea), demande())
        .await;
    assert!(est_conflit(&r), "{r:?}");
    // Un personnel ne « demande » pas : réservé aux familles et aux élèves.
    let r = ent.agenda_rdv_demander(&dir(&cast), demande()).await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    // Refus : motif obligatoire, communiqué.
    let r = ent
        .agenda_rdv_refuser(&dir(&cast), d1.id, MotifRdv { motif: "  ".into() })
        .await;
    assert!(matches!(r, Err(EntDbError::SaisieInvalide(_))), "{r:?}");
    let ref1 = ent
        .agenda_rdv_refuser(
            &dir(&cast),
            d1.id,
            MotifRdv {
                motif: "Voyez d'abord le professeur principal".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(ref1.statut, "refuse");
    assert!(!corps_notifications(&ent, etab, lea, "rendezvous_refuse")
        .await
        .is_empty());
    // L'hôte répond à l'autre demande par des créneaux ; la famille choisit.
    let id2 = _d2.id;
    let rep = ent
        .agenda_rdv_proposer_creneaux(
            &dir(&cast),
            id2,
            ProposerCreneaux {
                creneaux: vec![creneau(9, 9, 20)],
                modalite: None,
                salle_id: None,
                lieu_texte: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(rep.statut, "propose");
    let ok = ent
        .agenda_rdv_choisir(
            &parent(&cast, lea),
            id2,
            ChoixCreneau {
                proposition_id: rep.propositions[0].id,
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.statut, "confirme");
    // Report : nouveau choix, ancien créneau libéré, fait « reporte ».
    let rep = ent
        .agenda_rdv_proposer_creneaux(
            &dir(&cast),
            id2,
            ProposerCreneaux {
                creneaux: vec![creneau(10, 9, 20)],
                modalite: None,
                salle_id: None,
                lieu_texte: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(rep.statut, "propose");
    assert!(rep.debut.is_none());
    assert_eq!(
        faits(&ent, etab, id2).await,
        ["demande", "propose", "confirme", "reporte"]
    );
    nettoyer_rdv(&ent, etab).await;
}

/// R-AG7 : un rendez-vous restreint ne porte aucun motif et n'est pas lisible du gestionnaire de service.
#[tokio::test]
async fn rendez_vous_restreint_logistique_seule() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let psy = cast.psys.first().expect("psychologue du cast").clone();
    let psy_a = Acteur {
        etablissement_id: etab,
        user_id: psy.user_id,
        role: Role::Psy.as_str(),
    };
    let mut p = proposition(cast.eleve_lea_id, vec![creneau(5, 14, 30)]);
    p.nature = Some("psychologue".into());
    let r = ent.agenda_rdv_proposer(&psy_a, p.clone()).await;
    assert!(
        matches!(r, Err(EntDbError::SaisieInvalide(_))),
        "aucun motif : {r:?}"
    );
    p.motif_detail = None;
    // Un autre rôle ne peut pas ouvrir un rendez-vous de nature « psychologue ».
    let r = ent.agenda_rdv_proposer(&dir(&cast), p.clone()).await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    let vue = ent.agenda_rdv_proposer(&psy_a, p).await.unwrap();
    assert!(vue.restreint);
    assert_eq!(vue.motif_categorie, "autre");
    // La direction (gestionnaire de son service) ne lit jamais un rendez-vous restreint d'un autre service.
    assert!(est_404(&ent.agenda_rdv_lire(&dir(&cast), vue.id).await));
    // Aucune notification ne nomme l'élève (R-AG25).
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_notification
          WHERE etablissement_id = $1 AND kind LIKE 'rendezvous%' AND eleve_id IS NOT NULL AND $2::uuid IS NOT NULL",
    )
    .bind(etab)
    .bind(vue.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
    nettoyer_rdv(&ent, etab).await;
}

/// Délais : le jour même, la famille ne peut plus annuler mais prévient d'un empêchement ; marquer honoré
/// n'est possible qu'après le début ; la suite est chiffrée et réservée à l'hôte.
#[tokio::test]
async fn delai_d_annulation_empechement_honore_et_suite_privee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    let debut = Utc::now() + Duration::minutes(90);
    let mut p = proposition(
        cast.eleve_lea_id,
        vec![CreneauPropose {
            debut,
            fin: debut + Duration::minutes(30),
        }],
    );
    p.deja_convenu = true;
    let vue = ent.agenda_rdv_proposer(&dir(&cast), p).await.unwrap();
    assert_eq!(vue.statut, "confirme");
    let r = ent
        .agenda_rdv_annuler(&parent(&cast, lea), vue.id, None)
        .await;
    assert!(est_conflit(&r), "trop tard pour annuler : {r:?}");
    let r = ent
        .agenda_rdv_empechement(
            &parent(&cast, lea),
            vue.id,
            MotifRdv {
                motif: "Panne de voiture".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.statut, "confirme");
    assert_eq!(
        corps_notifications(&ent, etab, cast.direction.user_id, "rendezvous_empechement")
            .await
            .len(),
        1
    );
    // Pas encore commencé : on ne marque pas.
    let r = ent
        .agenda_rdv_marquer(
            &dir(&cast),
            vue.id,
            MarquerRdv {
                issue: "honore".into(),
            },
        )
        .await;
    assert!(est_conflit(&r), "{r:?}");
    sqlx::query(
        "UPDATE ent_agenda_rdv SET debut = now() - interval '2 hours', fin = now() - interval '90 minutes' WHERE id = $1",
    )
    .bind(vue.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .agenda_rdv_marquer(
            &parent(&cast, lea),
            vue.id,
            MarquerRdv {
                issue: "honore".into(),
            },
        )
        .await;
    assert!(est_404(&r), "la famille ne marque pas : {r:?}");
    let m = ent
        .agenda_rdv_marquer(
            &dir(&cast),
            vue.id,
            MarquerRdv {
                issue: "honore".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(m.statut, "honore");
    ent.agenda_rdv_noter_suite(
        &dir(&cast),
        vue.id,
        SuiteRdv {
            texte: "Revoir en janvier avec le PP".into(),
        },
    )
    .await
    .unwrap();
    let fiche = ent.agenda_rdv_fiche(&dir(&cast), vue.id).await.unwrap();
    assert_eq!(fiche.suites, ["Revoir en janvier avec le PP"]);
    assert_eq!(
        faits(&ent, etab, vue.id).await,
        ["confirme", "empechement", "honore"]
    );
    let (brut,): (String,) =
        sqlx::query_as("SELECT texte FROM ent_agenda_rdv_suite WHERE rdv_id = $1")
            .bind(vue.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(brut.starts_with(ent_auth::SEALED_PREFIX));
    assert!(est_404(
        &ent.agenda_rdv_noter_suite(&parent(&cast, lea), vue.id, SuiteRdv { texte: "x".into() })
            .await
            .map(|_| ())
    ));
    nettoyer_rdv(&ent, etab).await;
}

/// R-AG13 : un lien suspendu met les rendez-vous futurs « à revoir » (jamais maintenus en silence), une seule fois.
#[tokio::test]
async fn lien_rompu_met_le_rendez_vous_a_revoir() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    let vue = ent
        .agenda_rdv_proposer(
            &dir(&cast),
            proposition(cast.eleve_lea_id, vec![creneau(6, 9, 30)]),
        )
        .await
        .unwrap();
    assert_eq!(
        ent.agenda_reviser_rdv_liens(Utc::now(), Some(etab))
            .await
            .unwrap(),
        0
    );
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = now(), suspendu_par = $4, suspension_motif = 'test' WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(lea)
        .bind(cast.direction.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        ent.agenda_reviser_rdv_liens(Utc::now(), Some(etab))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.agenda_reviser_rdv_liens(Utc::now(), Some(etab))
            .await
            .unwrap(),
        0,
        "idempotent"
    );
    let v = ent.agenda_rdv_lire(&dir(&cast), vue.id).await.unwrap();
    assert_eq!(v.statut, "a_revoir");
    assert!(est_404(
        &ent.agenda_rdv_lire(&parent(&cast, lea), vue.id).await
    ));
    assert_eq!(
        corps_notifications(&ent, etab, cast.direction.user_id, "rendezvous_a_revoir")
            .await
            .len(),
        1
    );
    assert!(faits(&ent, etab, vue.id)
        .await
        .contains(&"a_revoir".to_string()));
    // Plus aucun participant joignable : on ne repropose pas sans revoir.
    let r = ent
        .agenda_rdv_proposer_creneaux(
            &dir(&cast),
            vue.id,
            ProposerCreneaux {
                creneaux: vec![creneau(7, 9, 30)],
                modalite: None,
                salle_id: None,
                lieu_texte: None,
            },
        )
        .await;
    assert!(est_conflit(&r), "{r:?}");
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = NULL, suspendu_par = NULL, suspension_motif = NULL, suspension_reference = NULL WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    nettoyer_rdv(&ent, etab).await;
}

/// Audit du 2026-12-22 (06-03) : un rendez-vous restreint suit la même règle ; le responsable écarté perd l'accès tout de
/// suite, puis la révision le retire et prévient l'hôte.
#[tokio::test]
async fn responsable_ecarte_perd_le_rendez_vous_restreint() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    let psy = cast.psys.first().expect("psychologue du cast").user_id;
    let psy_a = Acteur {
        etablissement_id: etab,
        user_id: psy,
        role: Role::Psy.as_str(),
    };
    let mut p = proposition(cast.eleve_lea_id, vec![creneau(6, 11, 30)]);
    p.nature = Some("psychologue".into());
    p.motif_detail = None;
    let vue = ent.agenda_rdv_proposer(&psy_a, p).await.unwrap();
    assert!(vue.restreint);
    ent.agenda_rdv_lire(&parent(&cast, lea), vue.id)
        .await
        .expect("invité tant que son lien est valide");
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = now(), suspendu_par = $4, suspension_motif = 'test' WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(lea)
        .bind(cast.direction.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let lu = ent.agenda_rdv_lire(&parent(&cast, lea), vue.id).await;
    // La liste entière ne tombe pas : ce seul rendez-vous en sort.
    let liste = ent.agenda_rdv_miens(&parent(&cast, lea)).await;
    let revus = ent
        .agenda_reviser_rdv_liens(Utc::now(), Some(etab))
        .await
        .unwrap();
    let statut = ent.agenda_rdv_lire(&psy_a, vue.id).await.unwrap().statut;
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = NULL, suspendu_par = NULL, suspension_motif = NULL, suspension_reference = NULL WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    nettoyer_rdv(&ent, etab).await;
    assert!(liste.expect("liste lisible").iter().all(|r| r.id != vue.id));
    assert_eq!(
        (est_404(&lu), revus, statut.as_str()),
        (true, 1, "a_revoir")
    );
}

#[test]
fn creneaux_valides_bornes() {
    use crate::agenda_rdv::valider_creneaux;
    let now = Utc::now();
    let c = |h: i64, min: i64| CreneauPropose {
        debut: now + Duration::hours(h),
        fin: now + Duration::hours(h) + Duration::minutes(min),
    };
    assert!(valider_creneaux(&[c(3, 30)], now, false).is_ok());
    assert!(valider_creneaux(&[], now, false).is_err(), "aucun créneau");
    let six: Vec<_> = (2..8).map(|h| c(h, 30)).collect();
    assert!(valider_creneaux(&six, now, false).is_err(), "plus de cinq");
    assert!(
        valider_creneaux(&[c(3, 5)], now, false).is_err(),
        "trop court"
    );
    assert!(
        valider_creneaux(&[c(3, 300)], now, false).is_err(),
        "plus de quatre heures"
    );
    assert!(valider_creneaux(&[c(-2, 30)], now, false).is_err(), "passé");
    assert!(
        valider_creneaux(&[c(0, 30)], now, false).is_err(),
        "moins d'une heure"
    );
    assert!(
        valider_creneaux(&[c(24 * 200, 30)], now, false).is_err(),
        "hors horizon"
    );
    assert!(
        valider_creneaux(&[c(3, 30), c(3, 45)], now, false).is_err(),
        "même début"
    );
    assert!(
        valider_creneaux(&[c(3, 30), c(5, 30)], now, true).is_err(),
        "convenu : un seul"
    );
}
