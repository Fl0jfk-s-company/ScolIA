//! Socle 35 inclusion, lot IN4a : accompagnement humain (affectation, plages, notes), éprouvé contre PostgreSQL
//! (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in4a::{
    AffecterAccompagnant, DefinirPlages, NouvelleNote, PlageSaisie, TerminerAccompagnement,
};
use crate::service::{EntDbError, PgEnt};
use chrono::NaiveTime;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn conflit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

/// Personne et agent rattachés à un compte (idempotent).
async fn agent_de(ent: &PgEnt, etab: Uuid, user: Option<Uuid>, nom: &str) -> Uuid {
    let pool = ent.pool_verif();
    let existant: Option<Uuid> = match user {
        Some(u) => sqlx::query_scalar(
            "SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE g.etablissement_id = $1 AND p.user_id = $2")
            .bind(etab).bind(u).fetch_optional(pool).await.unwrap(),
        None => None,
    };
    if let Some(id) = existant {
        return id;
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

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

fn plage(nature: &str, jour: i16, debut: NaiveTime, fin: NaiveTime) -> PlageSaisie {
    PlageSaisie {
        nature: nature.into(),
        jour_semaine: jour,
        debut,
        fin,
    }
}

fn aff(eleve: Uuid, agent: Uuid, genre: &str, minutes: i32) -> AffecterAccompagnant {
    AffecterAccompagnant {
        eleve_id: eleve,
        agent_id: agent,
        type_accompagnement: genre.into(),
        minutes_notifiees: minutes,
        du: None,
        temporaire: false,
    }
}

#[tokio::test]
async fn in4a_affectation_plages_notes_et_fin_de_l_accompagnement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof, par) = (
        cast.direction.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    // L'accompagnante A et un autre membre du personnel B (sans accompagnement), tous deux au profil « personnel ».
    let (user_a, user_b) = (cast.administratif.user_id, cast.cpe.user_id);
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let pool = ent.pool_verif();
    let agent_a = agent_de(&ent, etab, Some(user_a), "Accompagnante A").await;
    let agent_sans_compte = agent_de(&ent, etab, None, "Sans compte").await;

    // Affectation : gestionnaires seulement, type et minutes valides, élève actif, agent avec compte, pas de doublon.
    assert!(interdit(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            prof,
            "prof",
            aff(lea, agent_a, "individuelle", 600)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            par,
            "parent",
            aff(lea, agent_a, "individuelle", 600)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, agent_a, "magique", 600)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, agent_a, "individuelle", 4000)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, agent_sans_compte, "individuelle", 600)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(Uuid::new_v4(), agent_a, "individuelle", 600)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, Uuid::new_v4(), "individuelle", 600)
        )
        .await
    ));
    let acc_lea = ent
        .inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, agent_a, "individuelle", 1200),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            acc_lea.minutes_notifiees,
            acc_lea.au.is_none(),
            acc_lea.plages.len()
        ),
        (1200, true, 0)
    );
    assert!(
        conflit(
            ent.inclusion_accompagnement_affecter_for_actor(
                etab,
                dir,
                "direction",
                aff(lea, agent_a, "individuelle", 600)
            )
            .await
        ),
        "déjà accompagné"
    );
    let acc_tom = ent
        .inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(tom, agent_a, "mutualisee", 300),
        )
        .await
        .unwrap();
    assert!(evenements(&ent, etab, "inclusion.accompagnement_affecte").await >= 2);

    // Plages : le lundi 8 h–10 h et la pause méridienne pour Léa ; Tom chevauche Léa de 9 h à 9 h 30 (signalé, accepté).
    let pl = |v: Vec<PlageSaisie>| DefinirPlages { plages: v };
    assert!(interdit(
        ent.inclusion_plages_definir_for_actor(
            etab,
            prof,
            "prof",
            acc_lea.id,
            pl(vec![plage("cours", 1, t(8, 0), t(10, 0))])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_plages_definir_for_actor(
            etab,
            dir,
            "direction",
            acc_lea.id,
            pl(vec![plage("recre", 1, t(8, 0), t(10, 0))])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_plages_definir_for_actor(
            etab,
            dir,
            "direction",
            acc_lea.id,
            pl(vec![plage("cours", 8, t(8, 0), t(10, 0))])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_plages_definir_for_actor(
            etab,
            dir,
            "direction",
            acc_lea.id,
            pl(vec![plage("cours", 1, t(10, 0), t(8, 0))])
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_plages_definir_for_actor(
                etab,
                dir,
                "direction",
                acc_lea.id,
                pl(vec![
                    plage("cours", 1, t(8, 0), t(10, 0)),
                    plage("cours", 1, t(9, 0), t(11, 0))
                ])
            )
            .await
        ),
        "deux plages qui se chevauchent"
    );
    assert!(
        refus(
            ent.inclusion_plages_definir_for_actor(
                etab,
                dir,
                "direction",
                acc_lea.id,
                pl(vec![plage(
                    "cours",
                    1,
                    NaiveTime::from_hms_opt(8, 0, 30).unwrap(),
                    t(10, 0)
                )])
            )
            .await
        ),
        "à la minute"
    );
    assert!(introuvable(
        ent.inclusion_plages_definir_for_actor(etab, dir, "direction", Uuid::new_v4(), pl(vec![]))
            .await
    ));
    let r = ent
        .inclusion_plages_definir_for_actor(
            etab,
            dir,
            "direction",
            acc_lea.id,
            pl(vec![
                plage("cours", 1, t(8, 0), t(10, 0)),
                plage("pause_meridienne", 1, t(12, 0), t(13, 0)),
            ]),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            r.conflits.len(),
            r.accompagnement.plages.len(),
            r.accompagnement.minutes_planifiees
        ),
        (0, 2, 180)
    );
    let r = ent
        .inclusion_plages_definir_for_actor(
            etab,
            dir,
            "direction",
            acc_tom.id,
            pl(vec![plage("cours", 1, t(9, 0), t(9, 30))]),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.conflits.len(), r.conflits[0].autre_accompagnement_id),
        (1, acc_lea.id),
        "chevauchement signalé, jamais bloquant"
    );
    assert_eq!(r.accompagnement.minutes_planifiees, 30);
    // Remplacer les plages retire les anciennes (la ligne reste) ; le même créneau ne se signale pas contre lui-même.
    let r = ent
        .inclusion_plages_definir_for_actor(
            etab,
            dir,
            "direction",
            acc_tom.id,
            pl(vec![plage("cours", 2, t(9, 0), t(9, 30))]),
        )
        .await
        .unwrap();
    assert_eq!((r.conflits.len(), r.accompagnement.plages.len()), (0, 1));
    let anciennes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inc_plage WHERE accompagnement_id = $1 AND retire_le IS NOT NULL",
    )
    .bind(acc_tom.id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(anciennes, 1);
    assert!(
        sqlx::query("DELETE FROM ent_inc_plage WHERE accompagnement_id = $1")
            .bind(acc_tom.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("UPDATE ent_inc_plage SET debut = '07:00' WHERE accompagnement_id = $1 AND retire_le IS NULL").bind(acc_tom.id).execute(pool).await.is_err());

    // Lectures du référent et synthèse agrégée : aucun nom d'accompagnant dans la synthèse.
    assert!(interdit(
        ent.inclusion_accompagnements_for_actor(etab, prof, "prof", None, false)
            .await
    ));
    let l = ent
        .inclusion_accompagnements_for_actor(etab, dir, "direction", Some(lea), false)
        .await
        .unwrap();
    assert_eq!((l.len(), l[0].id, l[0].agent_id), (1, acc_lea.id, agent_a));
    assert!(interdit(
        ent.inclusion_accompagnement_synthese_for_actor(etab, prof, "prof")
            .await
    ));
    let s = ent
        .inclusion_accompagnement_synthese_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let ligne = |e: Uuid| {
        s.iter()
            .find(|x| x.eleve_id == e)
            .map(|x| (x.minutes_notifiees, x.minutes_planifiees))
    };
    assert_eq!(
        (ligne(lea), ligne(tom)),
        (Some((1200, 180)), Some((300, 30)))
    );
    assert!(!serde_json::to_string(&s)
        .unwrap()
        .contains("Accompagnante A"));

    // L'accompagnante : ses élèves, ses plages, les libellés des mesures diffusées, rien d'autre (R-INC10).
    let mes = ent
        .inclusion_mes_accompagnes_for_actor(etab, user_a, "personnel")
        .await
        .unwrap();
    assert_eq!(mes.len(), 2);
    let de_lea = mes.iter().find(|m| m.eleve_id == lea).unwrap();
    let attendues: Vec<String> = sqlx::query_scalar("SELECT code FROM ent_amenagement WHERE eleve_id = $1 AND actif AND inc_version_id IS NOT NULL ORDER BY code")
        .bind(lea).fetch_all(pool).await.unwrap();
    assert_eq!(
        de_lea
            .mesures
            .iter()
            .map(|m| m.code.clone())
            .collect::<Vec<_>>(),
        attendues
    );
    assert_eq!(de_lea.plages.len(), 2);
    let brut = serde_json::to_string(&mes).unwrap();
    assert!(
        !brut.contains("dossier") && !brut.contains("piste"),
        "ni dispositif ni piste"
    );
    assert!(
        ent.inclusion_mes_accompagnes_for_actor(etab, user_b, "personnel")
            .await
            .unwrap()
            .is_empty(),
        "personne d'autre n'y voit rien"
    );
    assert!(interdit(
        ent.inclusion_mes_accompagnes_for_actor(etab, par, "parent")
            .await
    ));

    // Notes d'observation : l'accompagnante de cet accompagnement seulement ; sans diagnostic ; scellées ; ajout seul.
    let note = |s: &str| NouvelleNote { texte: s.into() };
    assert!(interdit(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            user_b,
            "personnel",
            acc_lea.id,
            note("Lecture à voix haute utile")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            prof,
            "prof",
            acc_lea.id,
            note("Lecture à voix haute utile")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            user_a,
            "personnel",
            acc_lea.id,
            note("   ")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            user_a,
            "personnel",
            acc_lea.id,
            note(&"a".repeat(601))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            user_a,
            "personnel",
            acc_lea.id,
            note("Léa est dyslexique")
        )
        .await
    ));
    let nid = ent
        .inclusion_accompagnement_noter_for_actor(
            etab,
            user_a,
            "personnel",
            acc_lea.id,
            note("Une consigne reformulée à voix basse l'aide à démarrer"),
        )
        .await
        .unwrap();
    let brut: String =
        sqlx::query_scalar("SELECT texte FROM ent_inc_note_accompagnement WHERE id = $1")
            .bind(nid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(brut.starts_with("enc:v1:"), "texte scellé au repos");
    assert!(
        sqlx::query("DELETE FROM ent_inc_note_accompagnement WHERE id = $1")
            .bind(nid)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(evenements(&ent, etab, "inclusion.note_accompagnement").await >= 1);
    // Lecture : le référent et l'auteure ; ni un collègue, ni un professeur, ni la famille.
    let vues = ent
        .inclusion_accompagnement_notes_for_actor(etab, dir, "direction", acc_lea.id)
        .await
        .unwrap();
    assert_eq!(
        (vues.len(), vues[0].texte.as_str()),
        (1, "Une consigne reformulée à voix basse l'aide à démarrer")
    );
    assert_eq!(
        ent.inclusion_accompagnement_notes_for_actor(etab, user_a, "personnel", acc_lea.id)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(interdit(
        ent.inclusion_accompagnement_notes_for_actor(etab, user_b, "personnel", acc_lea.id)
            .await
    ));
    assert!(interdit(
        ent.inclusion_accompagnement_notes_for_actor(etab, prof, "prof", acc_lea.id)
            .await
    ));
    assert!(interdit(
        ent.inclusion_accompagnement_notes_for_actor(etab, par, "parent", acc_lea.id)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_accompagnement_notes_for_actor(etab, dir, "direction", Uuid::new_v4())
            .await
    ));

    // Fin d'un accompagnement : motif codé, accès fermé le jour même, une seule fois ; la ligne reste.
    assert!(interdit(
        ent.inclusion_accompagnement_terminer_for_actor(
            etab,
            prof,
            "prof",
            acc_tom.id,
            TerminerAccompagnement {
                motif: "fin_mission".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_terminer_for_actor(
            etab,
            dir,
            "direction",
            acc_tom.id,
            TerminerAccompagnement {
                motif: "caprice".into()
            }
        )
        .await
    ));
    ent.inclusion_accompagnement_terminer_for_actor(
        etab,
        dir,
        "direction",
        acc_tom.id,
        TerminerAccompagnement {
            motif: "fin_mission".into(),
        },
    )
    .await
    .unwrap();
    assert!(introuvable(
        ent.inclusion_accompagnement_terminer_for_actor(
            etab,
            dir,
            "direction",
            acc_tom.id,
            TerminerAccompagnement {
                motif: "fin_mission".into()
            }
        )
        .await
    ));
    let mes = ent
        .inclusion_mes_accompagnes_for_actor(etab, user_a, "personnel")
        .await
        .unwrap();
    assert_eq!(
        mes.iter().map(|m| m.eleve_id).collect::<Vec<_>>(),
        vec![lea]
    );
    assert!(
        introuvable(
            ent.inclusion_plages_definir_for_actor(etab, dir, "direction", acc_tom.id, pl(vec![]))
                .await
        ),
        "plus de plages sur un accompagnement clos"
    );
    let clos = ent
        .inclusion_accompagnements_for_actor(etab, dir, "direction", Some(tom), true)
        .await
        .unwrap();
    assert_eq!(
        (clos.len(), clos[0].motif_fin.as_deref()),
        (1, Some("fin_mission"))
    );
    assert!(ent
        .inclusion_accompagnements_for_actor(etab, dir, "direction", Some(tom), false)
        .await
        .unwrap()
        .is_empty());
    assert!(
        sqlx::query("UPDATE ent_inc_accompagnement SET type = 'collective' WHERE id = $1")
            .bind(acc_lea.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_inc_accompagnement SET motif_fin = 'autre' WHERE id = $1")
            .bind(acc_tom.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_accompagnement WHERE id = $1")
            .bind(acc_tom.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Une fois clos, l'accompagnement de Tom ne reçoit plus de note de l'accompagnante.
    assert!(interdit(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            user_a,
            "personnel",
            acc_tom.id,
            note("Encore une idée")
        )
        .await
    ));

    // Fin du dernier accompagnement : l'accompagnante ne voit plus rien ; Tom peut être de nouveau accompagné.
    ent.inclusion_accompagnement_terminer_for_actor(
        etab,
        dir,
        "direction",
        acc_lea.id,
        TerminerAccompagnement {
            motif: "autre".into(),
        },
    )
    .await
    .unwrap();
    assert!(ent
        .inclusion_mes_accompagnes_for_actor(etab, user_a, "personnel")
        .await
        .unwrap()
        .is_empty());
    assert!(
        interdit(
            ent.inclusion_accompagnement_notes_for_actor(etab, user_a, "personnel", acc_lea.id)
                .await
        ),
        "plus d'accès après la fin"
    );
    ent.inclusion_accompagnement_affecter_for_actor(
        etab,
        dir,
        "direction",
        aff(tom, agent_a, "mutualisee", 300),
    )
    .await
    .unwrap();
    let id: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_inc_accompagnement WHERE eleve_id = $1 AND au IS NULL",
    )
    .bind(tom)
    .fetch_one(pool)
    .await
    .unwrap();
    ent.inclusion_accompagnement_terminer_for_actor(
        etab,
        dir,
        "direction",
        id,
        TerminerAccompagnement {
            motif: "autre".into(),
        },
    )
    .await
    .unwrap();
    // Un accompagnement qui commence dans le futur n'ouvre aucun accès : rien vu, rien noté, rien lu.
    let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let futur = ent
        .inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            AffecterAccompagnant {
                du: Some(jour + chrono::Duration::days(10)),
                ..aff(lea, agent_a, "individuelle", 600)
            },
        )
        .await
        .unwrap();
    assert!(ent
        .inclusion_mes_accompagnes_for_actor(etab, user_a, "personnel")
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.inclusion_accompagnement_noter_for_actor(
            etab,
            user_a,
            "personnel",
            futur.id,
            note("Trop tôt")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_accompagnement_notes_for_actor(etab, user_a, "personnel", futur.id)
            .await
    ));
    ent.inclusion_accompagnement_terminer_for_actor(
        etab,
        dir,
        "direction",
        futur.id,
        TerminerAccompagnement {
            motif: "autre".into(),
        },
    )
    .await
    .unwrap();
    // Remplacement (INC-187, INC-188) : le remplaçant reprend les plages et voit l'élève jusqu'à la date, pas au-delà.
    let agent_b = agent_de(&ent, etab, Some(user_b), "Remplaçante B").await;
    let base = ent
        .inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, agent_a, "individuelle", 600),
        )
        .await
        .unwrap();
    let rempl = |agent_id: Uuid, jusqu_au: chrono::NaiveDate| crate::inclusion_in4a::Remplacer {
        agent_id,
        jusqu_au,
    };
    assert!(refus(
        ent.inclusion_accompagnement_remplacer_for_actor(
            etab,
            dir,
            "direction",
            base.id,
            rempl(agent_b, jour - chrono::Duration::days(1))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_accompagnement_remplacer_for_actor(
            etab,
            dir,
            "direction",
            base.id,
            rempl(agent_a, jour)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_accompagnement_remplacer_for_actor(
            etab,
            prof,
            "prof",
            base.id,
            rempl(agent_b, jour)
        )
        .await
    ));
    let r = ent
        .inclusion_accompagnement_remplacer_for_actor(
            etab,
            dir,
            "direction",
            base.id,
            rempl(agent_b, jour + chrono::Duration::days(3)),
        )
        .await
        .unwrap();
    assert!(r.temporaire && r.fin_prevue == Some(jour + chrono::Duration::days(3)));
    assert!(ent
        .inclusion_mes_accompagnes_for_actor(etab, user_b, "personnel")
        .await
        .unwrap()
        .iter()
        .any(|m| m.eleve_id == lea));
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = 'replica'")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_inc_accompagnement SET du = $2, fin_prevue = $2 WHERE id = $1")
        .bind(r.id)
        .bind(jour - chrono::Duration::days(1))
        .execute(&mut *tx)
        .await
        .unwrap();
    // La ligne en regard échoit à la même date que le remplacement.
    sqlx::query(
        "UPDATE ent_aesh_affectation f SET date_debut = $2, date_fin = $2 FROM ent_inc_reprise x
                  WHERE x.source = 'aesh' AND x.cible_id = $1 AND f.id = x.source_id",
    )
    .bind(r.id)
    .bind(jour - chrono::Duration::days(1))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert!(
        ent.inclusion_mes_accompagnes_for_actor(etab, user_b, "personnel")
            .await
            .unwrap()
            .is_empty(),
        "l'accès s'éteint seul"
    );
    assert!(
        !ent.inclusion_mes_acces_for_actor(etab, user_b, "cpe")
            .await
            .unwrap()
            .accompagnant,
        "le menu se ferme aussi"
    );
    // Échu : la même personne s'affecte ensuite pour de bon.
    let durable = ent
        .inclusion_accompagnement_affecter_for_actor(
            etab,
            dir,
            "direction",
            aff(lea, agent_b, "individuelle", 300),
        )
        .await
        .unwrap();
    ent.inclusion_accompagnement_terminer_for_actor(
        etab,
        dir,
        "direction",
        durable.id,
        TerminerAccompagnement {
            motif: "autre".into(),
        },
    )
    .await
    .unwrap();
    // Les synthèses ne comptent pas le remplacement en double, et la fin de l'origine l'emporte.
    let r2 = ent
        .inclusion_accompagnement_remplacer_for_actor(
            etab,
            dir,
            "direction",
            base.id,
            rempl(agent_b, jour + chrono::Duration::days(3)),
        )
        .await
        .unwrap();
    let synthese = ent
        .inclusion_accompagnement_synthese_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        synthese
            .iter()
            .find(|x| x.eleve_id == lea)
            .map(|x| x.minutes_notifiees),
        Some(600)
    );
    ent.inclusion_accompagnement_terminer_for_actor(
        etab,
        dir,
        "direction",
        base.id,
        TerminerAccompagnement {
            motif: "depart_eleve".into(),
        },
    )
    .await
    .unwrap();
    assert!(
        ent.inclusion_mes_accompagnes_for_actor(etab, user_b, "personnel")
            .await
            .unwrap()
            .is_empty(),
        "le remplaçant s'arrête avec l'origine"
    );
    let ouverts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inc_accompagnement WHERE id = $1 AND au IS NULL",
    )
    .bind(r2.id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ouverts, 0);
    let miroirs: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_aesh_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND (date_fin IS NULL OR date_fin >= $3)")
        .bind(etab).bind(lea).bind(jour).fetch_one(pool).await.unwrap();
    assert_eq!(miroirs, 0, "plus d'affectation lue par les autres modules");
    // Chaque acte est tracé sans contenu.
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inc_acces WHERE objet = 'accompagnement' AND acteur_user_id = $1",
    )
    .bind(dir)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(traces >= 8);
}
