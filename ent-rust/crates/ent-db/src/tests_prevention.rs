//! Prévention des atteintes aux élèves (migration 7010), contre PostgreSQL (labo) : la campagne n'est ouverte qu'à la
//! direction et aux personnes désignées ; les entretiens restent fermés à l'enseignant du binôme ; le responsable
//! titulaire de l'autorité parentale écrit et retire son opposition ; la séance exige le binôme et les familles
//! informées ; les faits graves restent à la direction. Chaque test travaille dans un établissement supplémentaire.

use super::*;
use chrono::{Datelike, Duration};
use ent_types::prevention::*;
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some(ent)
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Forbidden) | Err(EntDbError::Refus(RefusMetier::Interdit, _))
    )
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

/// Une classe de l'année, avec l'élève affecté.
async fn classe(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let rentree = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    // L'année qui contient aujourd'hui : l'établissement du jeu d'essai, partagé, peut en porter plusieurs, et une
    // année prise au hasard refuse l'affectation (`affectation_hors_annee`).
    let annee: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin
          ORDER BY date_debut DESC, id LIMIT 1",
    )
        .bind(etab)
        .bind(jour)
        .fetch_optional(ent.pool_verif())
        .await
        .unwrap();
    let annee = match annee {
        Some(a) => a,
        None => {
            let a = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin)
                 VALUES ($1, $2, 'Année de la prévention', make_date($3, 9, 1), make_date($3 + 1, 8, 31))",
            )
            .bind(a)
            .bind(etab)
            .bind(rentree)
            .execute(ent.pool_verif())
            .await
            .unwrap();
            a
        }
    };
    let debut_annee: chrono::NaiveDate = sqlx::query_scalar(
        "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let c = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, 'PREV', '6e Prévention')",
    )
    .bind(c)
    .bind(etab)
    .bind(annee)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Une affectation de classe ouverte à la fois : celle de la semence, s'il y en a une, est remplacée.
    sqlx::query("DELETE FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL")
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .bind(c)
    .bind((jour - Duration::days(30)).max(debut_annee))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    c
}

#[tokio::test]
async fn prevention_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let prof = (cast.prof.user_id, "prof");
    let parent = (cast.parent_lea.user_id, "parent");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let classe = classe(&ent, etab, lea).await;
    let annee = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    } as i16;

    let nouvelle = NouvelleCampagneBody {
        nature: "vss".into(),
        annee,
        passation_debut: jour,
        passation_fin: jour + Duration::days(30),
    };
    assert!(interdit(
        ent.prev_creer_campagne_for_actor(etab, cpe.0, cpe.1, &nouvelle)
            .await
    ));
    let c = ent
        .prev_creer_campagne_for_actor(etab, dir.0, dir.1, &nouvelle)
        .await
        .expect("campagne");
    assert!(
        refuse(
            ent.prev_creer_campagne_for_actor(etab, dir.0, dir.1, &nouvelle)
                .await
        ),
        "une par an"
    );

    // Sans désignation, la campagne n'existe pas pour les autres.
    assert!(ent
        .prev_campagnes_for_actor(etab, prof.0, prof.1)
        .await
        .unwrap()
        .is_empty());
    assert!(introuvable(
        ent.prev_campagne_for_actor(etab, prof.0, prof.1, c.id)
            .await
    ));
    assert!(interdit(
        ent.prev_campagne_for_actor(etab, parent.0, parent.1, c.id)
            .await
    ));
    for (user, qualite) in [(prof.0, "enseignant"), (cpe.0, "formee")] {
        ent.prev_designer_for_actor(
            etab,
            dir.0,
            dir.1,
            c.id,
            &DesignerBody {
                user_id: user,
                qualite: qualite.into(),
            },
        )
        .await
        .unwrap();
    }
    assert!(
        refuse(
            ent.prev_designer_for_actor(
                etab,
                dir.0,
                dir.1,
                c.id,
                &DesignerBody {
                    user_id: parent.0,
                    qualite: "formee".into()
                }
            )
            .await
        ),
        "un parent n'est pas désigné"
    );

    let seance = NouvelleSeanceBody {
        classe_id: classe,
        prevue_le: jour,
        enseignant_user_id: Some(prof.0),
        formee_user_id: Some(cpe.0),
    };
    assert!(interdit(
        ent.prev_prevoir_seance_for_actor(etab, prof.0, prof.1, c.id, &seance)
            .await
    ));
    ent.prev_prevoir_seance_for_actor(etab, dir.0, dir.1, c.id, &seance)
        .await
        .unwrap();
    assert!(
        refuse(
            ent.prev_prevoir_seance_for_actor(etab, dir.0, dir.1, c.id, &seance)
                .await
        ),
        "un double clic ne fait pas deux séances"
    );

    // La famille ne voit rien avant d'être informée.
    assert!(ent
        .prev_famille_for_actor(etab, parent.0, parent.1)
        .await
        .unwrap()
        .is_empty());
    let d = ent
        .prev_campagne_for_actor(etab, prof.0, prof.1, c.id)
        .await
        .unwrap();
    assert!(!d.peut_gerer && !d.voit_entretiens);
    let sid = d.seances[0].id;
    let faite = EtatSeanceBody {
        etat: "faite".into(),
        recueillis: Some(1),
        nominatifs: Some(1),
        preoccupants: Some(1),
    };
    assert!(
        refuse(
            ent.prev_seance_etat_for_actor(etab, prof.0, prof.1, sid, &faite)
                .await
        ),
        "familles d'abord"
    );
    assert!(
        ent.prev_informer_familles_for_actor(etab, dir.0, dir.1, c.id)
            .await
            .unwrap()
            >= 1
    );

    // Opposition en ligne du titulaire de l'autorité parentale, puis retrait.
    let vues = ent
        .prev_famille_for_actor(etab, parent.0, parent.1)
        .await
        .unwrap();
    assert_eq!(vues.len(), 1);
    assert!(vues[0].peut_ecrire && !vues[0].opposee);
    ent.prev_famille_opposition_for_actor(etab, parent.0, parent.1, c.id, lea, true)
        .await
        .unwrap();
    let d = ent
        .prev_campagne_for_actor(etab, prof.0, prof.1, c.id)
        .await
        .unwrap();
    assert_eq!(
        d.seances[0].opposes.len(),
        1,
        "le binôme voit à qui ne pas proposer"
    );
    assert!(
        d.oppositions.is_empty(),
        "la liste de toutes les classes n'est pas pour l'enseignant"
    );
    // Un enseignant désigné, mais d'une autre séance, ne voit ni ne tient celle-ci.
    ent.prev_designer_for_actor(
        etab,
        dir.0,
        dir.1,
        c.id,
        &DesignerBody {
            user_id: dir.0,
            qualite: "enseignant".into(),
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE ent_prev_seance SET enseignant_user_id = $2 WHERE id = $1")
        .bind(sid)
        .bind(dir.0)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let vue = ent
        .prev_campagne_for_actor(etab, prof.0, prof.1, c.id)
        .await
        .unwrap();
    assert!(vue.seances.is_empty() && vue.enveloppes.is_empty());
    assert!(introuvable(
        ent.prev_seance_etat_for_actor(etab, prof.0, prof.1, sid, &faite)
            .await
    ));
    sqlx::query("UPDATE ent_prev_seance SET enseignant_user_id = $2 WHERE id = $1")
        .bind(sid)
        .bind(prof.0)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Le papier de l'autre responsable s'ajoute une fois.
    ent.prev_opposition_papier_for_actor(etab, dir.0, dir.1, c.id, lea)
        .await
        .unwrap();
    assert!(refuse(
        ent.prev_opposition_papier_for_actor(etab, dir.0, dir.1, c.id, lea)
            .await
    ));
    let papier = ent
        .prev_campagne_for_actor(etab, dir.0, dir.1, c.id)
        .await
        .unwrap()
        .oppositions
        .into_iter()
        .find(|o| o.origine == "papier")
        .unwrap();
    ent.prev_retirer_opposition_for_actor(etab, dir.0, dir.1, papier.id)
        .await
        .unwrap();
    assert!(
        introuvable(
            ent.prev_famille_opposition_for_actor(
                etab,
                parent.0,
                parent.1,
                c.id,
                cast.eleve_tom_id,
                true
            )
            .await
        ),
        "pas l'enfant d'un autre"
    );
    ent.prev_famille_opposition_for_actor(etab, parent.0, parent.1, c.id, lea, false)
        .await
        .unwrap();
    assert!(ent
        .prev_campagne_for_actor(etab, dir.0, dir.1, c.id)
        .await
        .unwrap()
        .oppositions
        .is_empty());

    // La séance : comptes sans nom, puis enveloppe avec sa date de destruction.
    ent.prev_seance_etat_for_actor(etab, prof.0, prof.1, sid, &faite)
        .await
        .unwrap();
    ent.prev_sceller_for_actor(
        etab,
        prof.0,
        prof.1,
        &NouvelleEnveloppeBody {
            seance_id: sid,
            nature: "violence".into(),
            nombre: 1,
            lieu: "Armoire du bureau de direction".into(),
            scellee_le: jour,
        },
    )
    .await
    .unwrap();
    let reportee = EtatSeanceBody {
        etat: "reportee".into(),
        recueillis: None,
        nominatifs: None,
        preoccupants: None,
    };
    assert!(
        refuse(
            ent.prev_seance_etat_for_actor(etab, prof.0, prof.1, sid, &reportee)
                .await
        ),
        "l'enveloppe prouve la séance"
    );
    let enveloppe = ent
        .prev_campagne_for_actor(etab, dir.0, dir.1, c.id)
        .await
        .unwrap()
        .enveloppes[0]
        .id;
    assert!(
        refuse(
            ent.prev_detruire_for_actor(etab, dir.0, dir.1, enveloppe)
                .await
        ),
        "pas avant la date"
    );

    // Entretiens : la personne formée, jamais l'enseignant.
    let ouvrir = NouvelEntretienBody {
        eleve_id: lea,
        origine: "questionnaire".into(),
    };
    assert!(interdit(
        ent.prev_ouvrir_entretien_for_actor(etab, prof.0, prof.1, c.id, &ouvrir)
            .await
    ));
    ent.prev_ouvrir_entretien_for_actor(etab, cpe.0, cpe.1, c.id, &ouvrir)
        .await
        .unwrap();
    let d = ent
        .prev_campagne_for_actor(etab, cpe.0, cpe.1, c.id)
        .await
        .unwrap();
    assert_eq!(d.entretiens.len(), 1);
    assert_eq!(d.enveloppes[0].detruire_apres.year(), jour.year() + 5);
    assert!(ent
        .prev_campagne_for_actor(etab, prof.0, prof.1, c.id)
        .await
        .unwrap()
        .entretiens
        .is_empty());
    let fait = EntretienFaitBody {
        fait_le: jour,
        suite: "information_preoccupante".into(),
        parents_informes: true,
    };
    ent.prev_entretien_fait_for_actor(etab, cpe.0, cpe.1, d.entretiens[0].id, &fait)
        .await
        .unwrap();
    assert!(refuse(
        ent.prev_entretien_fait_for_actor(etab, cpe.0, cpe.1, d.entretiens[0].id, &fait)
            .await
    ));

    // Faits graves : la direction seule ; la transmission se note une fois.
    let fg = NouveauFaitGraveBody {
        categorie: "violence_physique".into(),
        date_faits: jour,
        resume: "Bagarre avec blessé.".into(),
    };
    assert!(interdit(
        ent.prev_noter_fait_grave_for_actor(etab, cpe.0, cpe.1, &fg)
            .await
    ));
    assert!(interdit(
        ent.prev_faits_graves_for_actor(etab, cpe.0, cpe.1).await
    ));
    ent.prev_noter_fait_grave_for_actor(etab, dir.0, dir.1, &fg)
        .await
        .unwrap();
    let f = ent
        .prev_faits_graves_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(f[0].transmis_le.is_none());
    let t = TransmissionFaitBody {
        transmis_le: jour,
        reference: Some("FE-1".into()),
    };
    ent.prev_transmettre_fait_grave_for_actor(etab, dir.0, dir.1, f[0].id, &t)
        .await
        .unwrap();
    assert!(refuse(
        ent.prev_transmettre_fait_grave_for_actor(etab, dir.0, dir.1, f[0].id, &t)
            .await
    ));

    // Campagne close : plus de geste.
    ent.prev_clore_campagne_for_actor(etab, dir.0, dir.1, c.id)
        .await
        .unwrap();
    assert!(refuse(
        ent.prev_prevoir_seance_for_actor(etab, dir.0, dir.1, c.id, &seance)
            .await
    ));
    assert!(ent
        .prev_famille_for_actor(etab, parent.0, parent.1)
        .await
        .unwrap()
        .is_empty());
}
