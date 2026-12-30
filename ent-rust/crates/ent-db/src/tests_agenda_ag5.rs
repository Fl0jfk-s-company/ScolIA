//! Socle 19, lot AG5 (tranche 1) : campagnes de rendez-vous, contre la base locale de labo (`labo`).
//! Règles : R-AG4 (jamais deux familles sur un créneau), R-AG24 (plafonds), R-AG12 (via le moteur AG4),
//! la famille ne voit que les hôtes habilités et jamais par qui un créneau est pris.

use super::*;
use crate::tests_agenda_ag0::labo as labo_ag0;
use crate::tests_agenda_ag4::nettoyer_rdv;
use chrono::{Duration, NaiveTime, Utc};
use ent_auth::Role;
use ent_types::agenda::*;
use uuid::Uuid;

async fn nettoyer_campagnes(ent: &PgEnt, etab: Uuid) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    for t in [
        "ent_agenda_campagne_attente",
        "ent_agenda_campagne_creneau",
        "ent_agenda_campagne_hote",
        "ent_agenda_campagne",
    ] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1"))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    nettoyer_rdv(ent, etab).await;
}

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let (ent, cast) = labo_ag0().await?;
    nettoyer_campagnes(&ent, cast.etablissement_id).await;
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

fn nouvelle(nom: &str) -> NouvelleCampagne {
    NouvelleCampagne {
        nom: nom.into(),
        nature: None,
        duree_min: Some(10),
        ouverture_le: None,
        fermeture_le: None,
        plafond_par_famille: None,
        un_par_hote: None,
    }
}

fn generation(jours: i64, de: (u32, u32), a: (u32, u32)) -> GenererCreneaux {
    GenererCreneaux {
        hote_user_id: None,
        jour: domain_eleve::horloge::jour_paris() + Duration::days(jours),
        heure_debut: NaiveTime::from_hms_opt(de.0, de.1, 0).unwrap(),
        heure_fin: NaiveTime::from_hms_opt(a.0, a.1, 0).unwrap(),
        eviter_occupations: None,
    }
}

/// Campagne prête : l'hôte est la direction, 6 créneaux de 17 h à 18 h dans 10 jours, ouverte.
async fn campagne_ouverte(ent: &PgEnt, c: &LaboCast) -> CampagneVue {
    let d = dir(c);
    let v = ent
        .agenda_campagne_creer(&d, nouvelle("Rencontres de décembre"))
        .await
        .unwrap();
    ent.agenda_campagne_ajouter_hote(
        &d,
        v.id,
        AjouterHoteCampagne {
            user_id: c.direction.user_id,
            salle_id: None,
            modalite: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.agenda_campagne_generer(&d, v.id, generation(10, (17, 0), (18, 0)))
            .await
            .unwrap(),
        6
    );
    ent.agenda_campagne_statut(&d, v.id, "ouvrir")
        .await
        .unwrap()
}

#[tokio::test]
async fn monter_ouvrir_et_valider_les_entrees() {
    let Some((ent, c)) = labo().await else { return };
    let d = dir(&c);
    // Droits : un parent ou un professeur ne monte pas de campagne.
    let prof = Acteur {
        etablissement_id: c.etablissement_id,
        user_id: c.prof.user_id,
        role: Role::Prof.as_str(),
    };
    assert!(ent
        .agenda_campagne_creer(&prof, nouvelle("x"))
        .await
        .is_err());
    assert!(ent
        .agenda_campagnes(&parent(&c, c.parent_lea.user_id))
        .await
        .is_err());
    // Entrées invalides.
    let mut n = nouvelle("  ");
    assert!(ent.agenda_campagne_creer(&d, n.clone()).await.is_err());
    n = nouvelle("Ok");
    n.duree_min = Some(3);
    assert!(ent.agenda_campagne_creer(&d, n.clone()).await.is_err());
    n.duree_min = Some(10);
    n.nature = Some("psychologue".into());
    assert!(
        ent.agenda_campagne_creer(&d, n).await.is_err(),
        "jamais une nature restreinte"
    );
    // Ouvrir sans créneau est refusé ; un parent ne peut pas être hôte.
    let v = ent
        .agenda_campagne_creer(&d, nouvelle("Soirée"))
        .await
        .unwrap();
    assert!(ent
        .agenda_campagne_statut(&d, v.id, "ouvrir")
        .await
        .is_err());
    assert!(ent
        .agenda_campagne_ajouter_hote(
            &d,
            v.id,
            AjouterHoteCampagne {
                user_id: c.parent_lea.user_id,
                salle_id: None,
                modalite: None
            }
        )
        .await
        .is_err());
    let ajoute = AjouterHoteCampagne {
        user_id: c.direction.user_id,
        salle_id: None,
        modalite: None,
    };
    ent.agenda_campagne_ajouter_hote(&d, v.id, ajoute.clone())
        .await
        .unwrap();
    assert!(
        ent.agenda_campagne_ajouter_hote(&d, v.id, ajoute)
            .await
            .is_err(),
        "pas de doublon"
    );
    // Génération : 6 créneaux, rejouée = 0 de plus ; passé refusé.
    let g = generation(10, (17, 0), (18, 0));
    assert_eq!(
        ent.agenda_campagne_generer(&d, v.id, g.clone())
            .await
            .unwrap(),
        6
    );
    assert_eq!(ent.agenda_campagne_generer(&d, v.id, g).await.unwrap(), 0);
    assert!(ent
        .agenda_campagne_generer(&d, v.id, generation(-2, (17, 0), (18, 0)))
        .await
        .is_err());
    let apercu = ent.agenda_campagne_lire(&d, v.id).await.unwrap();
    assert_eq!(
        (
            apercu.creneaux_total,
            apercu.creneaux_reserves,
            apercu.hotes.len()
        ),
        (6, 0, 1)
    );
    let ouverte = ent
        .agenda_campagne_statut(&d, v.id, "ouvrir")
        .await
        .unwrap();
    assert_eq!(ouverte.statut, "ouverte");
    assert!(
        ent.agenda_campagne_statut(&d, v.id, "ouvrir")
            .await
            .is_err(),
        "déjà ouverte"
    );
    assert_eq!(
        ent.agenda_campagne_statut(&d, v.id, "suspendre")
            .await
            .unwrap()
            .statut,
        "suspendue"
    );
    assert_eq!(
        ent.agenda_campagne_statut(&d, v.id, "fermer")
            .await
            .unwrap()
            .statut,
        "close"
    );
    assert!(
        ent.agenda_campagne_statut(&d, v.id, "ouvrir")
            .await
            .is_err(),
        "close est définitive"
    );
    nettoyer_campagnes(&ent, c.etablissement_id).await;
}

#[tokio::test]
async fn reserver_plafonds_liberation_et_isolement() {
    let Some((ent, c)) = labo().await else { return };
    let v = campagne_ouverte(&ent, &c).await;
    let lea = parent(&c, c.parent_lea.user_id);
    let tom = parent(&c, c.parent_tom.user_id);
    // Léa voit les créneaux de la campagne pour son enfant, pas pour celui d'un autre foyer.
    let l = ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap();
    assert_eq!(l.len(), 6);
    assert!(l.iter().all(|x| x.libre && x.deja_reserve_rdv_id.is_none()));
    assert!(ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_tom_id)
        .await
        .is_err());
    // Réservation : un rendez-vous confirmé du moteur AG4.
    let rdv = ent
        .agenda_campagne_reserver(
            &lea,
            l[0].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id,
            },
        )
        .await
        .unwrap();
    assert_eq!(rdv.statut, "confirme");
    assert!(rdv.debut.is_some());
    // Même créneau par une autre famille : refusé ; il apparaît pris, sans dire par qui.
    assert!(ent
        .agenda_campagne_reserver(
            &tom,
            l[0].id,
            ReserverCreneau {
                eleve_id: c.eleve_tom_id
            }
        )
        .await
        .is_err());
    let vu_tom = ent
        .agenda_campagne_creneaux(&tom, v.id, c.eleve_tom_id)
        .await
        .unwrap();
    assert_eq!(vu_tom.iter().filter(|x| !x.libre).count(), 1);
    assert!(vu_tom.iter().all(|x| x.deja_reserve_rdv_id.is_none()));
    // Un seul rendez-vous par hôte et par enfant.
    assert!(ent
        .agenda_campagne_reserver(
            &lea,
            l[1].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id
            }
        )
        .await
        .is_err());
    // Réserver pour un enfant qui n'est pas le sien : introuvable.
    assert!(ent
        .agenda_campagne_reserver(
            &lea,
            l[1].id,
            ReserverCreneau {
                eleve_id: c.eleve_tom_id
            }
        )
        .await
        .is_err());
    // L'organisateur voit 1 réservé sur 6.
    let a = ent.agenda_campagne_lire(&dir(&c), v.id).await.unwrap();
    assert_eq!((a.creneaux_total, a.creneaux_reserves), (6, 1));
    // Annulation : le créneau se libère et la famille suivante le prend.
    ent.agenda_rdv_annuler(&lea, rdv.id, None).await.unwrap();
    assert_eq!(
        ent.agenda_campagne_lire(&dir(&c), v.id)
            .await
            .unwrap()
            .creneaux_reserves,
        0
    );
    let pris = ent
        .agenda_campagne_reserver(
            &tom,
            l[0].id,
            ReserverCreneau {
                eleve_id: c.eleve_tom_id,
            },
        )
        .await
        .unwrap();
    assert_eq!(pris.statut, "confirme");
    // Un créneau réservé ne se bloque pas ; un créneau libre, si ; il disparaît alors de la famille.
    assert!(ent
        .agenda_campagne_bloquer(&dir(&c), l[0].id, true)
        .await
        .is_err());
    ent.agenda_campagne_bloquer(&dir(&c), l[2].id, true)
        .await
        .unwrap();
    assert_eq!(
        ent.agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
            .await
            .unwrap()
            .len(),
        5
    );
    assert!(ent
        .agenda_campagne_reserver(
            &lea,
            l[2].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id
            }
        )
        .await
        .is_err());
    // Un parent ne bloque rien.
    assert!(ent
        .agenda_campagne_bloquer(&lea, l[3].id, true)
        .await
        .is_err());
    // Fermeture : plus de réservation.
    ent.agenda_campagne_statut(&dir(&c), v.id, "fermer")
        .await
        .unwrap();
    assert!(ent
        .agenda_campagne_reserver(
            &lea,
            l[3].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id
            }
        )
        .await
        .is_err());
    assert!(ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .is_err());
    nettoyer_campagnes(&ent, c.etablissement_id).await;
}

#[tokio::test]
async fn deux_familles_un_seul_creneau() {
    let Some((ent, c)) = labo().await else { return };
    let v = campagne_ouverte(&ent, &c).await;
    let lea = parent(&c, c.parent_lea.user_id);
    let tom = parent(&c, c.parent_tom.user_id);
    let l = ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap();
    let cible = l[1].id;
    let (r1, r2) = tokio::join!(
        ent.agenda_campagne_reserver(
            &lea,
            cible,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id
            }
        ),
        ent.agenda_campagne_reserver(
            &tom,
            cible,
            ReserverCreneau {
                eleve_id: c.eleve_tom_id
            }
        ),
    );
    assert_eq!(
        r1.is_ok() as u8 + r2.is_ok() as u8,
        1,
        "exactement une famille obtient le créneau"
    );
    assert_eq!(
        ent.agenda_campagne_lire(&dir(&c), v.id)
            .await
            .unwrap()
            .creneaux_reserves,
        1
    );
    nettoyer_campagnes(&ent, c.etablissement_id).await;
}

#[tokio::test]
async fn plafond_par_famille_et_generation_evite_les_rendez_vous() {
    let Some((ent, c)) = labo().await else { return };
    let d = dir(&c);
    // Plafond de 1 : un seul rendez-vous par famille, même avec « un par hôte » levé.
    let mut n = nouvelle("Plafond");
    n.plafond_par_famille = Some(1);
    n.un_par_hote = Some(false);
    let v = ent.agenda_campagne_creer(&d, n).await.unwrap();
    ent.agenda_campagne_ajouter_hote(
        &d,
        v.id,
        AjouterHoteCampagne {
            user_id: c.direction.user_id,
            salle_id: None,
            modalite: None,
        },
    )
    .await
    .unwrap();
    // Un rendez-vous individuel déjà confirmé de l'hôte sur 17 h : les créneaux qui le chevauchent sont omis.
    let debut = (domain_eleve::horloge::jour_paris() + Duration::days(12))
        .and_hms_opt(15, 0, 0)
        .unwrap()
        .and_utc();
    ent.agenda_rdv_proposer(
        &d,
        ProposerRdv {
            eleve_id: c.eleve_lea_id,
            nature: None,
            motif_categorie: "resultats".into(),
            motif_detail: None,
            creneaux: vec![CreneauPropose {
                debut,
                fin: debut + Duration::minutes(30),
            }],
            modalite: None,
            salle_id: None,
            lieu_texte: Some("Bureau".into()),
            inviter_eleve: false,
            obligatoire: false,
            deja_convenu: true,
        },
    )
    .await
    .unwrap();
    // Plage 14 h 50 UTC-ish : on vise large (13 h à 17 h locales) pour couvrir 15 h UTC quel que soit le fuseau.
    let crees = ent
        .agenda_campagne_generer(
            &d,
            v.id,
            GenererCreneaux {
                hote_user_id: None,
                jour: debut.date_naive(),
                heure_debut: NaiveTime::from_hms_opt(13, 0, 0).unwrap(),
                heure_fin: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                eviter_occupations: None,
            },
        )
        .await
        .unwrap();
    assert!(
        crees > 0 && crees < 24,
        "des créneaux omis autour du rendez-vous existant : {crees}"
    );
    ent.agenda_campagne_statut(&d, v.id, "ouvrir")
        .await
        .unwrap();
    let lea = parent(&c, c.parent_lea.user_id);
    let l = ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap();
    ent.agenda_campagne_reserver(
        &lea,
        l[0].id,
        ReserverCreneau {
            eleve_id: c.eleve_lea_id,
        },
    )
    .await
    .unwrap();
    assert!(
        ent.agenda_campagne_reserver(
            &lea,
            l[5].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id
            }
        )
        .await
        .is_err(),
        "plafond de la famille atteint"
    );
    nettoyer_campagnes(&ent, c.etablissement_id).await;
}

#[tokio::test]
async fn hotes_possibles_pour_une_demande_de_la_famille() {
    let Some((ent, c)) = labo().await else { return };
    let lea = parent(&c, c.parent_lea.user_id);
    let hotes = ent
        .agenda_rdv_hotes_possibles(&lea, c.eleve_lea_id)
        .await
        .unwrap();
    assert!(
        hotes.iter().any(|h| h.user_id == c.direction.user_id),
        "la direction est sollicitable"
    );
    assert!(hotes
        .iter()
        .all(|h| h.user_id != c.parent_lea.user_id && h.role != "parent"));
    // Jamais pour l'enfant d'un autre foyer, ni pour un membre du personnel.
    assert!(ent
        .agenda_rdv_hotes_possibles(&lea, c.eleve_tom_id)
        .await
        .is_err());
    assert!(ent
        .agenda_rdv_hotes_possibles(&dir(&c), c.eleve_lea_id)
        .await
        .is_err());
    nettoyer_campagnes(&ent, c.etablissement_id).await;
}

#[tokio::test]
async fn liste_d_attente_place_proposee_puis_expiree() {
    let Some((ent, c)) = labo().await else { return };
    let d = dir(&c);
    let lea = parent(&c, c.parent_lea.user_id);
    let tom = parent(&c, c.parent_tom.user_id);
    // Un seul créneau : il se remplit tout de suite.
    let v = ent
        .agenda_campagne_creer(&d, nouvelle("Attente"))
        .await
        .unwrap();
    ent.agenda_campagne_ajouter_hote(
        &d,
        v.id,
        AjouterHoteCampagne {
            user_id: c.direction.user_id,
            salle_id: None,
            modalite: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.agenda_campagne_generer(&d, v.id, generation(10, (17, 0), (17, 10)))
            .await
            .unwrap(),
        1
    );
    ent.agenda_campagne_statut(&d, v.id, "ouvrir")
        .await
        .unwrap();
    let inscription = |eleve| InscrireAttente {
        hote_user_id: c.direction.user_id,
        eleve_id: eleve,
    };
    // Tant qu'il reste une place, on réserve : pas d'attente.
    assert!(ent
        .agenda_campagne_attente_inscrire(&tom, v.id, inscription(c.eleve_tom_id))
        .await
        .is_err());
    let l = ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap();
    let rdv = ent
        .agenda_campagne_reserver(
            &lea,
            l[0].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id,
            },
        )
        .await
        .unwrap();
    // Complet : Tom s'inscrit (une fois), Léa (déjà servie) et un autre foyer pour Léa non.
    let w = ent
        .agenda_campagne_attente_inscrire(&tom, v.id, inscription(c.eleve_tom_id))
        .await
        .unwrap();
    assert_eq!(w.statut, "attente");
    assert!(ent
        .agenda_campagne_attente_inscrire(&tom, v.id, inscription(c.eleve_tom_id))
        .await
        .is_err());
    assert!(ent
        .agenda_campagne_attente_inscrire(&lea, v.id, inscription(c.eleve_lea_id))
        .await
        .is_err());
    assert!(ent
        .agenda_campagne_attente_inscrire(&tom, v.id, inscription(c.eleve_lea_id))
        .await
        .is_err());
    assert_eq!(
        ent.agenda_campagne_attentes(&lea).await.unwrap().len(),
        0,
        "chacun ne voit que les siennes"
    );
    // Rien de libre : rien n'est proposé.
    assert_eq!(
        ent.agenda_campagne_attente_servir(Utc::now(), Some(c.etablissement_id))
            .await
            .unwrap(),
        0
    );
    // Désistement de Léa : la place est proposée à Tom, retenue pour lui.
    ent.agenda_rdv_annuler(&lea, rdv.id, None).await.unwrap();
    assert_eq!(
        ent.agenda_campagne_attente_servir(Utc::now(), Some(c.etablissement_id))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.agenda_campagne_attente_servir(Utc::now(), Some(c.etablissement_id))
            .await
            .unwrap(),
        0,
        "idempotent"
    );
    let mes = ent.agenda_campagne_attentes(&tom).await.unwrap();
    assert_eq!(
        (mes[0].statut.as_str(), mes[0].creneau_id.is_some()),
        ("propose", true)
    );
    assert!(ent
        .agenda_campagne_reserver(
            &lea,
            l[0].id,
            ReserverCreneau {
                eleve_id: c.eleve_lea_id
            }
        )
        .await
        .is_err());
    assert!(ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap()
        .iter()
        .all(|x| !x.libre));
    // Tom accepte en réservant : la proposition est servie.
    let pris = ent
        .agenda_campagne_reserver(
            &tom,
            mes[0].creneau_id.unwrap(),
            ReserverCreneau {
                eleve_id: c.eleve_tom_id,
            },
        )
        .await
        .unwrap();
    assert_eq!(pris.statut, "confirme");
    assert!(ent.agenda_campagne_attentes(&tom).await.unwrap().is_empty());
    // Expiration : Tom se désiste et se réinscrit ; sa proposition passe le délai et la place se libère.
    ent.agenda_rdv_annuler(&tom, pris.id, None).await.unwrap();
    let w2 = ent
        .agenda_campagne_attente_inscrire(&tom, v.id, inscription(c.eleve_tom_id))
        .await;
    assert!(
        w2.is_err(),
        "la place est libre : on réserve, on ne s'inscrit pas"
    );
    let l2 = ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap();
    ent.agenda_campagne_reserver(
        &lea,
        l2[0].id,
        ReserverCreneau {
            eleve_id: c.eleve_lea_id,
        },
    )
    .await
    .unwrap();
    let w3 = ent
        .agenda_campagne_attente_inscrire(&tom, v.id, inscription(c.eleve_tom_id))
        .await
        .unwrap();
    let rdv_lea = ent.agenda_rdv_miens(&lea).await.unwrap();
    let actif = rdv_lea.iter().find(|r| r.statut == "confirme").unwrap();
    ent.agenda_rdv_annuler(&lea, actif.id, None).await.unwrap();
    assert_eq!(
        ent.agenda_campagne_attente_servir(Utc::now(), Some(c.etablissement_id))
            .await
            .unwrap(),
        1
    );
    sqlx::query("UPDATE ent_agenda_campagne_attente SET propose_jusqua = now() - interval '1 minute' WHERE id = $1")
        .bind(w3.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        ent.agenda_campagne_attente_servir(Utc::now(), Some(c.etablissement_id))
            .await
            .unwrap(),
        0
    );
    assert!(
        ent.agenda_campagne_attentes(&tom).await.unwrap().is_empty(),
        "proposition expirée"
    );
    let l3 = ent
        .agenda_campagne_creneaux(&lea, v.id, c.eleve_lea_id)
        .await
        .unwrap();
    assert!(l3[0].libre, "la place est de nouveau libre pour tous");
    nettoyer_campagnes(&ent, c.etablissement_id).await;
}

#[tokio::test]
async fn duplication_et_planning_reserves_au_personnel() {
    let Some((ent, c)) = labo().await else { return };
    let d = dir(&c);
    let v = campagne_ouverte(&ent, &c).await;
    let copie = ent
        .agenda_campagne_dupliquer(&d, v.id, "Rencontres de mars")
        .await
        .unwrap();
    assert_eq!(
        (
            copie.statut.as_str(),
            copie.creneaux_total,
            copie.hotes.len()
        ),
        ("brouillon", 0, 1)
    );
    assert!(ent
        .agenda_campagne_dupliquer(&d, Uuid::new_v4(), "x")
        .await
        .is_err());
    // Personne n'a réservé : planning vide ; une famille n'y accède jamais.
    assert!(ent
        .agenda_campagne_planning(&d, Some(v.id))
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .agenda_campagne_planning(&d, None)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .agenda_campagne_planning(&parent(&c, c.parent_lea.user_id), None)
        .await
        .is_err());
}

#[tokio::test]
async fn hotes_d_une_classe_familles_sans_rendez_vous_et_relance() {
    let Some((ent, c)) = labo().await else { return };
    let d = dir(&c);
    let etab = c.etablissement_id;
    let classe = crate::tests_agenda_ag0::classe_4b(&ent, etab).await;
    crate::tests_agenda_ag0::donner_service(&ent, etab, c.prof.user_id, classe).await;
    let v = ent
        .agenda_campagne_creer(&d, nouvelle("Parents-professeurs 4B"))
        .await
        .unwrap();
    let v = ent
        .agenda_campagne_ajouter_hotes_classe(
            &d,
            v.id,
            AjouterHotesClasse {
                classe_id: classe,
                modalite: None,
            },
        )
        .await
        .unwrap();
    assert!(
        !v.hotes.is_empty(),
        "les professeurs de la classe deviennent hôtes"
    );
    // Rejoué : rien en double.
    let v2 = ent
        .agenda_campagne_ajouter_hotes_classe(
            &d,
            v.id,
            AjouterHotesClasse {
                classe_id: classe,
                modalite: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(v2.hotes.len(), v.hotes.len());
    assert!(
        ent.agenda_campagne_relancer(&d, v.id).await.is_err(),
        "pas ouverte : aucun message"
    );
    let sans = ent.agenda_campagne_sans_rdv(&d, v.id).await.unwrap();
    assert!(
        sans.iter().any(|x| x.eleve_id == c.eleve_lea_id),
        "{sans:?}"
    );
    assert!(ent
        .agenda_campagne_sans_rdv(&parent(&c, c.parent_lea.user_id), v.id)
        .await
        .is_err());
    ent.agenda_campagne_generer(&d, v.id, generation(10, (17, 0), (18, 0)))
        .await
        .unwrap();
    ent.agenda_campagne_statut(&d, v.id, "ouvrir")
        .await
        .unwrap();
    assert!(ent.agenda_campagne_relancer(&d, v.id).await.unwrap() > 0);
    nettoyer_campagnes(&ent, etab).await;
}
