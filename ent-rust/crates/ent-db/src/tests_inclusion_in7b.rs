//! Socle 35 inclusion, lot IN7b : tutorat (désignation d'un tuteur adulte ou pair, rencontres, clôture, lectures),
//! éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::inclusion_in7b::{DesignerTuteur, NouvelleRencontre};
use crate::service::{EntDbError, PgEnt};
use chrono::Duration;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Option<Uuid>, nom: &str) -> Uuid {
    let pool = ent.pool_verif();
    if let Some(u) = user {
        let existant: Option<Uuid> = sqlx::query_scalar(
            "SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE g.etablissement_id = $1 AND p.user_id = $2")
            .bind(etab).bind(u).fetch_optional(pool).await.unwrap();
        if let Some(id) = existant {
            return id;
        }
    }
    let personne = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(personne)
    .bind(etab)
    .bind(format!("{nom} {personne}"))
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    let agent = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
        .bind(agent).bind(etab).bind(personne).execute(pool).await.unwrap();
    agent
}

#[tokio::test]
async fn in7b_tutorat_adulte_pair_rencontres_et_cloture() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, compta, par) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
    );
    let pp = cast.profs[0].user_id;
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Deux élèves de plus dans une classe dont `pp` est professeur principal ; un agent avec compte (tuteur adulte).
    let (eleve, pair, annee, classe) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    for (id, nom) in [(eleve, "Tutore"), (pair, "Pair")] {
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, $3, 'Fictif7b', 'actif')")
            .bind(id).bind(etab).bind(nom).execute(pool).await.unwrap();
    }
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, $3, $4, $5, false)")
        .bind(annee).bind(etab).bind(format!("S7b-{annee}")).bind(aujourdhui).bind(aujourdhui + Duration::days(400)).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, $4, 'S7b')")
        .bind(classe).bind(etab).bind(annee).bind(format!("S7b-{classe}")).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(eleve).bind(classe).bind(aujourdhui).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id, professeur_principal)
                 VALUES ($1, $2, $3, $4, 'Français', $5, true)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(pp).bind(classe).execute(pool).await.unwrap();
    let agent_cpe = agent_de(&ent, etab, Some(cpe), "Vie scolaire").await;
    let agent_sans_compte = agent_de(&ent, etab, None, "Sans compte").await;

    let adulte = |a: Option<Uuid>| DesignerTuteur {
        eleve_id: eleve,
        agent_id: a,
        eleve_pair_id: None,
        accord_famille_eleve: false,
        accord_famille_pair: false,
        objectif: "Organiser son travail".into(),
    };
    let paire = |p: Uuid, a: bool, b: bool| DesignerTuteur {
        eleve_id: eleve,
        agent_id: None,
        eleve_pair_id: Some(p),
        accord_famille_eleve: a,
        accord_famille_pair: b,
        objectif: "Réviser ensemble".into(),
    };

    // Désignation : droits, forme, tuteur valide.
    assert!(interdit(
        ent.inclusion_tutorat_designer_for_actor(etab, par, "parent", adulte(Some(agent_cpe)))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_tutorat_designer_for_actor(etab, compta, "compta", adulte(Some(agent_cpe)))
            .await
    ));
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(etab, pp, "prof", adulte(None))
                .await
        ),
        "ni adulte ni pair"
    );
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(
                etab,
                pp,
                "prof",
                DesignerTuteur {
                    eleve_pair_id: Some(pair),
                    ..adulte(Some(agent_cpe))
                }
            )
            .await
        ),
        "pas les deux"
    );
    assert!(refus(
        ent.inclusion_tutorat_designer_for_actor(
            etab,
            pp,
            "prof",
            DesignerTuteur {
                objectif: "  ".into(),
                ..adulte(Some(agent_cpe))
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_tutorat_designer_for_actor(
            etab,
            pp,
            "prof",
            DesignerTuteur {
                objectif: "Compenser sa dyslexie".into(),
                ..adulte(Some(agent_cpe))
            }
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(
                etab,
                pp,
                "prof",
                adulte(Some(agent_sans_compte))
            )
            .await
        ),
        "tuteur sans compte"
    );
    assert!(refus(
        ent.inclusion_tutorat_designer_for_actor(etab, pp, "prof", adulte(Some(Uuid::new_v4())))
            .await
    ));
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(etab, pp, "prof", paire(pair, true, false))
                .await
        ),
        "accord des deux familles"
    );
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(etab, pp, "prof", paire(eleve, true, true))
                .await
        ),
        "pas soi-même"
    );
    assert!(introuvable(
        ent.inclusion_tutorat_designer_for_actor(
            etab,
            dir,
            "direction",
            paire(Uuid::new_v4(), true, true)
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(etab, pp, "prof", paire(pair, true, true))
                .await
        ),
        "le pair se désigne par le référent ou la direction"
    );
    assert!(refus(
        ent.inclusion_tutorat_designer_for_actor(etab, cpe, "cpe", paire(pair, true, true))
            .await
    ));
    let t1 = ent
        .inclusion_tutorat_designer_for_actor(etab, pp, "prof", adulte(Some(agent_cpe)))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(
                etab,
                dir,
                "direction",
                adulte(Some(agent_cpe))
            )
            .await
        ),
        "déjà tuteur"
    );
    let t2 = ent
        .inclusion_tutorat_designer_for_actor(etab, dir, "direction", paire(pair, true, true))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(
                etab,
                dir,
                "direction",
                paire(pair, true, true)
            )
            .await
        ),
        "pair déjà tuteur"
    );
    assert!(
        refus(
            ent.inclusion_tutorat_designer_for_actor(
                etab,
                dir,
                "direction",
                DesignerTuteur {
                    eleve_id: pair,
                    eleve_pair_id: Some(eleve),
                    ..paire(eleve, true, true)
                }
            )
            .await
        ),
        "pas de tutorat croisé"
    );

    // Rencontres : le tuteur adulte (ici le CPE, qui gère aussi) et ceux qui gèrent ; dates et notes contrôlées.
    let r = |j: i64, n: Option<&str>| NouvelleRencontre {
        le: aujourdhui + Duration::days(j),
        note: n.map(String::from),
    };
    assert!(interdit(
        ent.inclusion_tutorat_rencontre_noter_for_actor(etab, par, "parent", t1, r(0, None))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_tutorat_rencontre_noter_for_actor(etab, compta, "compta", t1, r(0, None))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_tutorat_rencontre_noter_for_actor(
            etab,
            pp,
            "prof",
            Uuid::new_v4(),
            r(0, None)
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_tutorat_rencontre_noter_for_actor(etab, pp, "prof", t1, r(1, None))
                .await
        ),
        "pas dans le futur"
    );
    assert!(
        refus(
            ent.inclusion_tutorat_rencontre_noter_for_actor(etab, pp, "prof", t1, r(-1, None))
                .await
        ),
        "pas avant le début"
    );
    assert!(refus(
        ent.inclusion_tutorat_rencontre_noter_for_actor(
            etab,
            pp,
            "prof",
            t1,
            r(0, Some("Il est dyslexique"))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_tutorat_rencontre_noter_for_actor(
            etab,
            pp,
            "prof",
            t1,
            r(0, Some(&"x".repeat(301)))
        )
        .await
    ));
    ent.inclusion_tutorat_rencontre_noter_for_actor(
        etab,
        cpe,
        "cpe",
        t1,
        r(0, Some("Point sur l'agenda")),
    )
    .await
    .unwrap();
    ent.inclusion_tutorat_rencontre_noter_for_actor(etab, pp, "prof", t1, r(0, None))
        .await
        .unwrap();
    ent.inclusion_tutorat_rencontre_noter_for_actor(
        etab,
        dir,
        "direction",
        t2,
        r(0, Some("Révision de maths")),
    )
    .await
    .unwrap();
    let rec = ent
        .inclusion_tutorat_rencontres_for_actor(etab, cpe, "cpe", t1)
        .await
        .unwrap();
    assert_eq!(
        (rec.len(), rec.iter().filter(|x| x.note.is_some()).count()),
        (2, 1)
    );
    assert!(interdit(
        ent.inclusion_tutorat_rencontres_for_actor(etab, par, "parent", t1)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_tutorat_rencontres_for_actor(etab, compta, "compta", t1)
            .await
    ));

    // Lectures : mes tutorés (tuteur adulte), fiche de l'élève (gestion), famille sans identité du pair ni notes.
    let mt = ent
        .inclusion_mes_tutores_for_actor(etab, cpe, "cpe")
        .await
        .unwrap();
    assert!(mt.iter().any(|m| m.tutorat_id == t1
        && m.eleve_id == eleve
        && m.derniere_rencontre == Some(aujourdhui)));
    assert!(ent
        .inclusion_mes_tutores_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .all(|m| m.tutorat_id != t1));
    assert!(interdit(
        ent.inclusion_mes_tutores_for_actor(etab, par, "parent")
            .await
    ));
    let fiche = ent
        .inclusion_tutorats_for_actor(etab, pp, "prof", eleve)
        .await
        .unwrap();
    assert_eq!(fiche.len(), 2);
    assert!(fiche.iter().any(|t| t.id == t2
        && t.nature == "pair"
        && t.tuteur_eleve_id == Some(pair)
        && t.rencontres == 1));
    assert!(introuvable(
        ent.inclusion_tutorats_for_actor(etab, compta, "compta", eleve)
            .await
    ));
    assert!(interdit(
        ent.inclusion_tutorats_for_actor(etab, par, "parent", eleve)
            .await
    ));
    // Un tutorat sur Léa pour tester la vue famille.
    let tl = ent
        .inclusion_tutorat_designer_for_actor(
            etab,
            dir,
            "direction",
            DesignerTuteur {
                eleve_id: lea,
                agent_id: None,
                eleve_pair_id: Some(pair),
                accord_famille_eleve: true,
                accord_famille_pair: true,
                objectif: "Réviser ensemble".into(),
            },
        )
        .await
        .unwrap();
    ent.inclusion_tutorat_rencontre_noter_for_actor(
        etab,
        dir,
        "direction",
        tl,
        r(0, Some("Note interne")),
    )
    .await
    .unwrap();
    let mf = ent
        .inclusion_mon_tutorat_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(mf
        .iter()
        .any(|m| m.nature == "pair" && m.rencontres == vec![aujourdhui]));
    assert!(
        !serde_json::to_string(&mf)
            .unwrap()
            .contains(&pair.to_string()),
        "identité du pair non exposée"
    );
    assert!(
        !serde_json::to_string(&mf).unwrap().contains("Note interne"),
        "notes non exposées"
    );
    assert!(interdit(
        ent.inclusion_mon_tutorat_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_mon_tutorat_for_actor(etab, pp, "prof", lea)
            .await
    ));

    // Un professeur tuteur adulte, sans droit de gestion : note et lit ses rencontres, ne clôt pas, ne voit pas les autres tutorats.
    if let Some(autre) = cast.profs.get(1).map(|p| p.user_id) {
        let agent_prof = agent_de(&ent, etab, Some(autre), "Prof tuteur").await;
        let t3 = ent
            .inclusion_tutorat_designer_for_actor(etab, dir, "direction", adulte(Some(agent_prof)))
            .await
            .unwrap();
        ent.inclusion_tutorat_rencontre_noter_for_actor(
            etab,
            autre,
            "prof",
            t3,
            r(0, Some("Premier point")),
        )
        .await
        .unwrap();
        assert_eq!(
            ent.inclusion_tutorat_rencontres_for_actor(etab, autre, "prof", t3)
                .await
                .unwrap()
                .len(),
            1
        );
        assert!(
            introuvable(
                ent.inclusion_tutorat_clore_for_actor(etab, autre, "prof", t3)
                    .await
            ),
            "le tuteur ne clôt pas"
        );
        assert!(introuvable(
            ent.inclusion_tutorat_rencontre_noter_for_actor(etab, autre, "prof", t2, r(0, None))
                .await
        ));
        assert!(introuvable(
            ent.inclusion_tutorat_rencontres_for_actor(etab, autre, "prof", t2)
                .await
        ));
        assert!(ent
            .inclusion_mes_tutores_for_actor(etab, autre, "prof")
            .await
            .unwrap()
            .iter()
            .any(|m| m.tutorat_id == t3));
        ent.inclusion_tutorat_clore_for_actor(etab, dir, "direction", t3)
            .await
            .unwrap();
    }

    // Clôture : ceux qui gèrent seulement, une fois ; plus de rencontre ensuite ; la fin et l'ajout sont gardés en SQL.
    assert!(interdit(
        ent.inclusion_tutorat_clore_for_actor(etab, par, "parent", t1)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_tutorat_clore_for_actor(etab, compta, "compta", t1)
            .await
    ));
    ent.inclusion_tutorat_clore_for_actor(etab, pp, "prof", t1)
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_tutorat_clore_for_actor(etab, pp, "prof", t1)
            .await
    ));
    assert!(refus(
        ent.inclusion_tutorat_rencontre_noter_for_actor(etab, cpe, "cpe", t1, r(0, None))
            .await
    ));
    assert!(ent
        .inclusion_mes_tutores_for_actor(etab, cpe, "cpe")
        .await
        .unwrap()
        .iter()
        .all(|m| m.tutorat_id != t1));
    assert!(
        sqlx::query("UPDATE ent_inc_tutorat SET objectif = 'autre' WHERE id = $1")
            .bind(t2)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_inc_tutorat WHERE id = $1")
        .bind(t2)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_inc_tutorat_rencontre SET note = 'x' WHERE tutorat_id = $1")
            .bind(t2)
            .execute(pool)
            .await
            .is_err()
    );
    // Un nouveau tutorat avec le même tuteur redevient possible après la clôture.
    ent.inclusion_tutorat_designer_for_actor(etab, pp, "prof", adulte(Some(agent_cpe)))
        .await
        .unwrap();
}
