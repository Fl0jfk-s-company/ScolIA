//! Socle 35 inclusion, lot IN8a : dispositifs collectifs ULIS, UPE2A, SEGPA (appartenances, inclusions, bilans,
//! positionnement UPE2A), éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::inclusion_in8a::{
    EntreeCollectif, NiveauCompetence, NouveauBilan, NouveauCollectif, NouveauPositionnement,
    NouvelleInclusion, SortieCollectif,
};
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

async fn eleve_fictif(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, $3, 'Fictif8a', 'actif')")
        .bind(id).bind(etab).bind(nom).execute(ent.pool_verif()).await.unwrap();
    id
}

fn collectif(nature: &str, libelle: &str, agent: Option<Uuid>) -> NouveauCollectif {
    NouveauCollectif {
        nature: nature.into(),
        libelle: libelle.into(),
        coordonnateur_agent_id: agent,
    }
}

fn niveau(c: &str, n: &str) -> NiveauCompetence {
    NiveauCompetence {
        competence: c.into(),
        niveau: n.into(),
    }
}

#[tokio::test]
async fn in8a_collectifs_appartenances_inclusions_bilans_et_positionnement() {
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
    let sel = Uuid::new_v4().simple().to_string();
    let (e1, e2) = (
        eleve_fictif(&ent, etab, "Premier8a").await,
        eleve_fictif(&ent, etab, "Second8a").await,
    );
    let agent_cpe = agent_de(&ent, etab, Some(cpe), "Coordonnateur").await;
    let agent_sans_compte = agent_de(&ent, etab, None, "Sans compte").await;

    // Création : la gestion seulement ; nature, libellé et coordonnateur contrôlés ; pas de doublon.
    assert!(interdit(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            par,
            "parent",
            collectif("ulis", &format!("U-{sel}"), None)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            compta,
            "compta",
            collectif("ulis", &format!("U-{sel}"), None)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            cpe,
            "cpe",
            collectif("ulis", &format!("U-{sel}"), None)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("clis", &format!("U-{sel}"), None)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("ulis", "  ", None)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("ulis", &"x".repeat(121), None)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("ulis", &format!("U-{sel}"), Some(agent_sans_compte))
        )
        .await
    ));
    let ulis = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("ulis", &format!("U-{sel}"), Some(agent_cpe)),
        )
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_collectif_creer_for_actor(
                etab,
                dir,
                "direction",
                collectif("ulis", &format!("u-{sel}"), None)
            )
            .await
        ),
        "doublon"
    );
    let upe = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("upe2a", &format!("P-{sel}"), None),
        )
        .await
        .unwrap();
    let segpa = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("segpa", &format!("S-{sel}"), None),
        )
        .await
        .unwrap();

    // Liste : la gestion voit tout, le coordonnateur ses dispositifs, les autres rien.
    let l = ent
        .inclusion_collectifs_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!([ulis, upe, segpa]
        .iter()
        .all(|id| l.iter().any(|c| c.id == *id)));
    let l = ent
        .inclusion_collectifs_for_actor(etab, cpe, "cpe")
        .await
        .unwrap();
    assert!(l.iter().any(|c| c.id == ulis) && l.iter().all(|c| c.id != upe));
    assert!(ent
        .inclusion_collectifs_for_actor(etab, compta, "compta")
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.inclusion_collectifs_for_actor(etab, par, "parent")
            .await
    ));

    // Appartenance : coordonnateur ou gestion ; un seul dispositif de chaque nature à la fois.
    let entree = |e: Uuid| EntreeCollectif { eleve_id: e };
    assert!(interdit(
        ent.inclusion_collectif_entrer_for_actor(etab, par, "parent", ulis, entree(e1))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_collectif_entrer_for_actor(etab, compta, "compta", ulis, entree(e1))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_collectif_entrer_for_actor(etab, pp, "prof", ulis, entree(e1))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_collectif_entrer_for_actor(
            etab,
            dir,
            "direction",
            Uuid::new_v4(),
            entree(e1)
        )
        .await
    ));
    assert!(
        introuvable(
            ent.inclusion_collectif_entrer_for_actor(
                etab,
                cpe,
                "cpe",
                ulis,
                entree(Uuid::new_v4())
            )
            .await
        ),
        "élève inconnu"
    );
    assert!(
        introuvable(
            ent.inclusion_collectif_entrer_for_actor(etab, cpe, "cpe", upe, entree(e1))
                .await
        ),
        "pas coordonnateur de l'UPE2A"
    );
    let m1 = ent
        .inclusion_collectif_entrer_for_actor(etab, cpe, "cpe", ulis, entree(e1))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_collectif_entrer_for_actor(etab, dir, "direction", ulis, entree(e1))
                .await
        ),
        "déjà en ULIS"
    );
    let m2 = ent
        .inclusion_collectif_entrer_for_actor(etab, dir, "direction", upe, entree(e2))
        .await
        .unwrap();
    let m1s = ent
        .inclusion_collectif_entrer_for_actor(etab, dir, "direction", segpa, entree(e1))
        .await
        .unwrap();
    let ml = ent
        .inclusion_collectif_entrer_for_actor(etab, dir, "direction", ulis, entree(lea))
        .await
        .unwrap();
    let membres = ent
        .inclusion_collectif_membres_for_actor(etab, cpe, "cpe", ulis)
        .await
        .unwrap();
    assert!(membres.iter().any(|m| m.id == m1 && m.eleve_id == e1));
    assert!(introuvable(
        ent.inclusion_collectif_membres_for_actor(etab, cpe, "cpe", upe)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_collectif_membres_for_actor(etab, compta, "compta", ulis)
            .await
    ));
    assert!(interdit(
        ent.inclusion_collectif_membres_for_actor(etab, par, "parent", ulis)
            .await
    ));

    // Inclusions par matière.
    let incl = |m: &str| NouvelleInclusion {
        matiere: m.into(),
        classe_accueil_id: None,
    };
    assert!(interdit(
        ent.inclusion_inclusion_planifier_for_actor(etab, par, "parent", m1, incl("Mathématiques"))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_inclusion_planifier_for_actor(
            etab,
            compta,
            "compta",
            m1,
            incl("Mathématiques")
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_inclusion_planifier_for_actor(etab, pp, "prof", m1, incl("Mathématiques"))
            .await
    ));
    assert!(
        introuvable(
            ent.inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m2, incl("Français"))
                .await
        ),
        "autre dispositif"
    );
    assert!(refus(
        ent.inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m1, incl("  "))
            .await
    ));
    assert!(refus(
        ent.inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m1, incl(&"x".repeat(81)))
            .await
    ));
    let i1 = ent
        .inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m1, incl("Mathématiques"))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_inclusion_planifier_for_actor(
                etab,
                cpe,
                "cpe",
                m1,
                incl("mathématiques")
            )
            .await
        ),
        "doublon"
    );
    ent.inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m1, incl("EPS"))
        .await
        .unwrap();
    ent.inclusion_inclusion_planifier_for_actor(etab, dir, "direction", m2, incl("Français"))
        .await
        .unwrap();
    ent.inclusion_inclusion_planifier_for_actor(etab, dir, "direction", ml, incl("Sport"))
        .await
        .unwrap();
    let vues = ent
        .inclusion_inclusions_eleve_for_actor(etab, dir, "direction", e1)
        .await
        .unwrap();
    assert_eq!(vues.len(), 2);
    assert!(vues.iter().all(|v| v.nature == "ulis"));
    assert!(introuvable(
        ent.inclusion_inclusions_eleve_for_actor(etab, compta, "compta", e1)
            .await
    ));
    assert!(interdit(
        ent.inclusion_inclusions_eleve_for_actor(etab, par, "parent", e1)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_inclusion_retirer_for_actor(etab, pp, "prof", i1)
            .await
    ));
    assert!(interdit(
        ent.inclusion_inclusion_retirer_for_actor(etab, par, "parent", i1)
            .await
    ));
    ent.inclusion_inclusion_retirer_for_actor(etab, cpe, "cpe", i1)
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_inclusion_retirer_for_actor(etab, cpe, "cpe", i1)
                .await
        ),
        "déjà terminée"
    );
    assert_eq!(
        ent.inclusion_inclusions_eleve_for_actor(etab, dir, "direction", e1)
            .await
            .unwrap()
            .len(),
        1
    );
    // On peut de nouveau inclure dans la matière retirée.
    ent.inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m1, incl("Mathématiques"))
        .await
        .unwrap();

    // Bilan par période : scellé, un par période, ajout seul.
    let bilan = |p: &str, t: &str| NouveauBilan {
        periode: p.into(),
        texte: t.into(),
    };
    assert!(interdit(
        ent.inclusion_bilan_ajouter_for_actor(
            etab,
            par,
            "parent",
            m1,
            bilan("T1", "Bon trimestre")
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_bilan_ajouter_for_actor(
            etab,
            compta,
            "compta",
            m1,
            bilan("T1", "Bon trimestre")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_bilan_ajouter_for_actor(etab, cpe, "cpe", m1, bilan("", "Bon trimestre"))
            .await
    ));
    assert!(refus(
        ent.inclusion_bilan_ajouter_for_actor(etab, cpe, "cpe", m1, bilan("T1", "  "))
            .await
    ));
    assert!(refus(
        ent.inclusion_bilan_ajouter_for_actor(etab, cpe, "cpe", m1, bilan("T1", &"x".repeat(4001)))
            .await
    ));
    let b1 = ent
        .inclusion_bilan_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            m1,
            bilan("T1", "Très bonne intégration en mathématiques"),
        )
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_bilan_ajouter_for_actor(etab, dir, "direction", m1, bilan("t1", "Autre"))
                .await
        ),
        "une fois par période"
    );
    let stocke: String =
        sqlx::query_scalar("SELECT texte FROM ent_inc_inclusion_bilan WHERE id = $1")
            .bind(b1)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(
        stocke.starts_with("enc:v1:") && !stocke.contains("mathématiques"),
        "bilan scellé"
    );
    let lus = ent
        .inclusion_bilans_for_actor(etab, cpe, "cpe", m1)
        .await
        .unwrap();
    assert!(lus.len() == 1 && lus[0].texte.contains("mathématiques"));
    assert!(introuvable(
        ent.inclusion_bilans_for_actor(etab, compta, "compta", m1)
            .await
    ));
    assert!(interdit(
        ent.inclusion_bilans_for_actor(etab, par, "parent", m1)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_bilans_for_actor(etab, cpe, "cpe", m2).await
    ));
    assert!(
        sqlx::query("UPDATE ent_inc_inclusion_bilan SET periode = 'x' WHERE id = $1")
            .bind(b1)
            .execute(pool)
            .await
            .is_err()
    );

    // Positionnement UPE2A : seulement en UPE2A ; ni nationalité ni pays ; ajout seul.
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let pos =
        |le: chrono::NaiveDate, langue: &str, n: Vec<NiveauCompetence>| NouveauPositionnement {
            le,
            langue_scolarisation: langue.into(),
            niveaux: n,
        };
    assert!(
        refus(
            ent.inclusion_positionnement_ajouter_for_actor(
                etab,
                cpe,
                "cpe",
                m1,
                pos(jour, "ar", vec![niveau("expression_orale", "a1")])
            )
            .await
        ),
        "pas en ULIS"
    );
    assert!(interdit(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            par,
            "parent",
            m2,
            pos(jour, "uk", vec![niveau("expression_orale", "a1")])
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            m2,
            pos(jour, "uk", vec![niveau("expression_orale", "a1")])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(jour, "ukraine", vec![niveau("expression_orale", "a1")])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(jour, "u1", vec![niveau("expression_orale", "a1")])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(jour, "uk", vec![])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(jour, "uk", vec![niveau("lecture", "a1")])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(jour, "uk", vec![niveau("expression_orale", "z9")])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(
                jour,
                "uk",
                vec![
                    niveau("expression_orale", "a1"),
                    niveau("expression_orale", "a2")
                ]
            )
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_positionnement_ajouter_for_actor(
            etab,
            dir,
            "direction",
            m2,
            pos(
                jour + Duration::days(1),
                "uk",
                vec![niveau("expression_orale", "a1")]
            )
        )
        .await
    ));
    ent.inclusion_positionnement_ajouter_for_actor(
        etab,
        dir,
        "direction",
        m2,
        pos(
            jour,
            "UK",
            vec![
                niveau("expression_orale", "a1"),
                niveau("comprehension_ecrite", "pre_a1"),
            ],
        ),
    )
    .await
    .unwrap();
    assert!(
        refus(
            ent.inclusion_positionnement_ajouter_for_actor(
                etab,
                dir,
                "direction",
                m2,
                pos(jour, "uk", vec![niveau("expression_orale", "a2")])
            )
            .await
        ),
        "déjà positionnée ce jour"
    );
    let ps = ent
        .inclusion_positionnements_for_actor(etab, dir, "direction", m2)
        .await
        .unwrap();
    assert!(ps.len() == 2 && ps.iter().all(|p| p.langue_scolarisation == "uk"));
    assert!(interdit(
        ent.inclusion_positionnements_for_actor(etab, par, "parent", m2)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_positionnements_for_actor(etab, compta, "compta", m2)
            .await
    ));
    assert!(
        sqlx::query("DELETE FROM ent_inc_positionnement WHERE membre_id = $1")
            .bind(m2)
            .execute(pool)
            .await
            .is_err()
    );
    // Aucune colonne de nationalité ni de pays dans le lot (R-INC25).
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns WHERE table_name IN ('ent_inc_positionnement', 'ent_inc_collectif_eleve', 'ent_inc_collectif')
            AND (column_name ILIKE '%nationalit%' OR column_name ILIKE '%pays%' OR column_name ILIKE '%origine%')")
        .fetch_one(pool).await.unwrap();
    assert_eq!(n, 0);

    // Famille : l'appartenance et les matières, jamais les bilans ni les positionnements.
    let mf = ent
        .inclusion_mon_collectif_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(mf
        .iter()
        .any(|m| m.nature == "ulis" && m.matieres == vec!["Sport".to_string()]));
    assert!(interdit(
        ent.inclusion_mon_collectif_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_mon_collectif_for_actor(etab, pp, "prof", lea)
            .await
    ));

    // Coordonnateur : seule la gestion le change ; le coordonnateur retiré perd la main.
    assert!(introuvable(
        ent.inclusion_collectif_coordonnateur_for_actor(etab, cpe, "cpe", ulis, None)
            .await
    ));
    assert!(refus(
        ent.inclusion_collectif_coordonnateur_for_actor(
            etab,
            dir,
            "direction",
            ulis,
            Some(agent_sans_compte)
        )
        .await
    ));
    ent.inclusion_collectif_coordonnateur_for_actor(etab, dir, "direction", segpa, Some(agent_cpe))
        .await
        .unwrap();
    assert!(!ent
        .inclusion_collectif_membres_for_actor(etab, cpe, "cpe", segpa)
        .await
        .unwrap()
        .is_empty());

    // Sortie : bilan scellé facultatif, fin des inclusions, une seule fois ; plus rien ensuite.
    assert!(interdit(
        ent.inclusion_collectif_sortir_for_actor(
            etab,
            par,
            "parent",
            m1,
            SortieCollectif::default()
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_collectif_sortir_for_actor(
            etab,
            compta,
            "compta",
            m1,
            SortieCollectif::default()
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_collectif_sortir_for_actor(
            etab,
            cpe,
            "cpe",
            m1,
            SortieCollectif {
                bilan: Some("x".repeat(4001))
            }
        )
        .await
    ));
    ent.inclusion_collectif_sortir_for_actor(
        etab,
        cpe,
        "cpe",
        m1,
        SortieCollectif {
            bilan: Some("Parcours très positif".into()),
        },
    )
    .await
    .unwrap();
    let sealed: String =
        sqlx::query_scalar("SELECT bilan FROM ent_inc_collectif_eleve WHERE id = $1")
            .bind(m1)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(
        sealed.starts_with("enc:v1:") && !sealed.contains("positif"),
        "bilan de sortie scellé"
    );
    assert!(refus(
        ent.inclusion_collectif_sortir_for_actor(etab, cpe, "cpe", m1, SortieCollectif::default())
            .await
    ));
    assert!(refus(
        ent.inclusion_inclusion_planifier_for_actor(etab, cpe, "cpe", m1, incl("Anglais"))
            .await
    ));
    assert!(refus(
        ent.inclusion_bilan_ajouter_for_actor(etab, cpe, "cpe", m1, bilan("T2", "Suite"))
            .await
    ));
    assert!(ent
        .inclusion_inclusions_eleve_for_actor(etab, dir, "direction", e1)
        .await
        .unwrap()
        .is_empty());
    let apres = ent
        .inclusion_bilans_for_actor(etab, cpe, "cpe", m1)
        .await
        .unwrap();
    assert!(
        apres
            .iter()
            .any(|b| b.periode == "Sortie" && b.texte.contains("positif")),
        "bilan de sortie lisible"
    );
    assert!(
        sqlx::query("UPDATE ent_inc_collectif_eleve SET du = du - 1 WHERE id = $1")
            .bind(m1)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_collectif_eleve WHERE id = $1")
            .bind(m1)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_inc_inclusion SET matiere = 'x' WHERE membre_id = $1")
            .bind(m1)
            .execute(pool)
            .await
            .is_err()
    );
    // Un élève sorti peut entrer de nouveau.
    ent.inclusion_collectif_entrer_for_actor(etab, cpe, "cpe", ulis, entree(e1))
        .await
        .unwrap();

    // Fermeture : gestion seulement, quand plus personne n'y est ; plus d'entrée ensuite.
    assert!(introuvable(
        ent.inclusion_collectif_fermer_for_actor(etab, cpe, "cpe", ulis)
            .await
    ));
    assert!(
        refus(
            ent.inclusion_collectif_fermer_for_actor(etab, dir, "direction", upe)
                .await
        ),
        "élève encore en cours"
    );
    ent.inclusion_collectif_sortir_for_actor(
        etab,
        dir,
        "direction",
        m2,
        SortieCollectif::default(),
    )
    .await
    .unwrap();
    ent.inclusion_collectif_sortir_for_actor(
        etab,
        dir,
        "direction",
        m1s,
        SortieCollectif::default(),
    )
    .await
    .unwrap();
    ent.inclusion_collectif_fermer_for_actor(etab, dir, "direction", upe)
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_collectif_fermer_for_actor(etab, dir, "direction", upe)
            .await
    ));
    assert!(
        refus(
            ent.inclusion_collectif_entrer_for_actor(etab, dir, "direction", upe, entree(e2))
                .await
        ),
        "dispositif fermé"
    );
    assert!(refus(
        ent.inclusion_collectif_coordonnateur_for_actor(etab, dir, "direction", upe, None)
            .await
    ));
    assert!(
        sqlx::query("UPDATE ent_inc_collectif SET libelle = 'x' WHERE id = $1")
            .bind(upe)
            .execute(pool)
            .await
            .is_err()
    );
    // Les positionnements d'un dispositif fermé restent lisibles.
    assert_eq!(
        ent.inclusion_positionnements_for_actor(etab, dir, "direction", m2)
            .await
            .unwrap()
            .len(),
        2
    );
    // Le journal ne contient que des identifiants et des actes (objet `collectif`), aucun contenu.
    let tr: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE etablissement_id = $1 AND objet = 'collectif' AND acteur_user_id = $2")
        .bind(etab).bind(cpe).fetch_one(pool).await.unwrap();
    assert!(tr > 0);
}

/// Lot IN8b (INC-236) : alerte à l'échéance de la durée d'accueil en UPE2A.
#[tokio::test]
async fn in8b_echeances_upe2a_droits_et_fenetre() {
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
    let sel = Uuid::new_v4().simple().to_string();
    let e1 = eleve_fictif(&ent, etab, "Echeance8b").await;
    let agent_cpe = agent_de(&ent, etab, Some(cpe), "Coordonnateur8b").await;
    let upe = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("upe2a", &format!("E-{sel}"), Some(agent_cpe)),
        )
        .await
        .unwrap();
    let ulis = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("ulis", &format!("EU-{sel}"), None),
        )
        .await
        .unwrap();
    let e2 = eleve_fictif(&ent, etab, "Ulis8b").await;
    let m1 = ent
        .inclusion_collectif_entrer_for_actor(
            etab,
            dir,
            "direction",
            upe,
            EntreeCollectif { eleve_id: e1 },
        )
        .await
        .unwrap();
    ent.inclusion_collectif_entrer_for_actor(
        etab,
        dir,
        "direction",
        ulis,
        EntreeCollectif { eleve_id: e2 },
    )
    .await
    .unwrap();

    // Droits : rôle non personnel « interdit » ; délai borné.
    assert!(interdit(
        ent.inclusion_upe2a_echeances_for_actor(etab, par, "parent", 60)
            .await
    ));
    assert!(refus(
        ent.inclusion_upe2a_echeances_for_actor(etab, dir, "direction", 367)
            .await
    ));
    assert!(refus(
        ent.inclusion_upe2a_echeances_for_actor(etab, dir, "direction", -1)
            .await
    ));
    // Entré aujourd'hui : l'échéance est à 12 mois, hors d'une fenêtre de 60 jours ; dans une fenêtre d'un an.
    let proches = ent
        .inclusion_upe2a_echeances_for_actor(etab, dir, "direction", 60)
        .await
        .unwrap();
    assert!(proches.iter().all(|x| x.eleve_id != e1));
    let tous = ent
        .inclusion_upe2a_echeances_for_actor(etab, dir, "direction", 366)
        .await
        .unwrap();
    let v = tous
        .iter()
        .find(|x| x.eleve_id == e1)
        .expect("élève d'UPE2A dans la fenêtre d'un an");
    assert_eq!(v.membre_id, m1);
    assert!(
        v.jours_restants >= 365 && v.jours_restants <= 366,
        "{}",
        v.jours_restants
    );
    assert!(
        tous.iter().all(|x| x.eleve_id != e2),
        "un élève d'ULIS n'est pas concerné"
    );
    // Le coordonnateur voit son dispositif ; un personnel sans dispositif ne voit rien.
    assert!(ent
        .inclusion_upe2a_echeances_for_actor(etab, cpe, "cpe", 366)
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve_id == e1));
    let _ = compta;
    assert!(ent
        .inclusion_upe2a_echeances_for_actor(etab, cast.profs[0].user_id, "prof", 366)
        .await
        .unwrap()
        .is_empty());
    // Une entrée ancienne (date reculée sous le verrou de la garde) serait en retard : couvert par la fenêtre négative.
}

async fn nb_avis(ent: &PgEnt, etab: Uuid, kind: &str, user: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = $2 AND destinataire_user_id = $3")
        .bind(etab).bind(kind).bind(user).fetch_one(ent.pool_verif()).await.unwrap()
}

#[tokio::test]
async fn in8b_inc232_les_professeurs_du_cours_sont_prevenus() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    if cast.profs.len() < 2 {
        return eprintln!("skip: deux professeurs requis");
    }
    let etab = cast.etablissement_id;
    let (dir, par) = (cast.direction.user_id, cast.parent_lea.user_id);
    let (prof_maths, prof_autre) = (cast.profs[0].user_id, cast.profs[1].user_id);
    let pool = ent.pool_verif();
    let sel = Uuid::new_v4().simple().to_string();
    agent_de(&ent, etab, Some(prof_maths), "ProfMaths8b").await;
    agent_de(&ent, etab, Some(prof_autre), "ProfAutre8b").await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Une année ouverte, deux classes, deux matières du référentiel, trois services ouverts.
    let (annee, classe, autre_classe, maths, francais) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, $3, $4, $5, false)")
        .bind(annee).bind(etab).bind(format!("8b-{annee}")).bind(jour - Duration::days(30)).bind(jour + Duration::days(300)).execute(pool).await.unwrap();
    for (c, code) in [(classe, "A"), (autre_classe, "B")] {
        sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, $4, $5)")
            .bind(c).bind(etab).bind(annee).bind(format!("8b{code}-{sel}")).bind(format!("4e{code}")).execute(pool).await.unwrap();
    }
    for (m, code, lib) in [(maths, "MA", "Mathématiques"), (francais, "FR", "Français")] {
        sqlx::query(
            "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $4)",
        )
        .bind(m)
        .bind(etab)
        .bind(format!("{code}-{sel}"))
        .bind(lib)
        .execute(pool)
        .await
        .unwrap();
    }
    for (u, c, m) in [
        (prof_maths, classe, maths),
        (prof_autre, classe, francais),
        (prof_autre, autre_classe, maths),
    ] {
        sqlx::query("INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, classe_id) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(u).bind(m).bind(c).execute(pool).await.unwrap();
    }

    let eleve = eleve_fictif(&ent, etab, "Accueilli8b").await;
    let ulis = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            collectif("ulis", &format!("A8b-{sel}"), None),
        )
        .await
        .unwrap();
    let membre = ent
        .inclusion_collectif_entrer_for_actor(
            etab,
            dir,
            "direction",
            ulis,
            EntreeCollectif { eleve_id: eleve },
        )
        .await
        .unwrap();
    let avec = |m: &str, c: Option<Uuid>| NouvelleInclusion {
        matiere: m.into(),
        classe_accueil_id: c,
    };

    // Classe inconnue : refus net, rien n'est créé.
    assert!(refus(
        ent.inclusion_inclusion_planifier_prevenir_for_actor(
            etab,
            dir,
            "direction",
            membre,
            avec("Mathématiques", Some(Uuid::new_v4()))
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_inclusion_planifier_prevenir_for_actor(
            etab,
            par,
            "parent",
            membre,
            avec("Mathématiques", Some(classe))
        )
        .await
    ));

    // Matière saisie sans accent et en minuscules : le professeur de mathématiques de la classe, lui seul, est prévenu.
    let p = ent
        .inclusion_inclusion_planifier_prevenir_for_actor(
            etab,
            dir,
            "direction",
            membre,
            avec("mathematiques", Some(classe)),
        )
        .await
        .unwrap();
    assert_eq!(p.professeurs_prevenus, 1);
    assert_eq!(
        nb_avis(&ent, etab, "inclusion_accueil", prof_maths).await,
        1
    );
    assert_eq!(
        nb_avis(&ent, etab, "inclusion_accueil", prof_autre).await,
        0,
        "ni l'autre matière ni l'autre classe"
    );
    let (titre, corps): (String, String) = sqlx::query_as(
        "SELECT titre, corps FROM ent_notification WHERE etablissement_id = $1 AND kind = 'inclusion_accueil' AND destinataire_user_id = $2")
        .bind(etab).bind(prof_maths).fetch_one(pool).await.unwrap();
    assert_eq!(titre, "Nouvel accueil dans votre cours");
    assert!(corps.contains("Mathématiques") && corps.contains("4eA"));
    assert!(
        !corps.contains("Accueilli8b")
            && !corps.to_lowercase().contains("ulis")
            && !corps.contains("mathematiques"),
        "{corps}"
    );

    // Une matière sans professeur dans la classe : aucun avis, pas d'erreur.
    let p2 = ent
        .inclusion_inclusion_planifier_prevenir_for_actor(
            etab,
            dir,
            "direction",
            membre,
            avec("Sport", Some(classe)),
        )
        .await
        .unwrap();
    assert_eq!(p2.professeurs_prevenus, 0);
    // Sans classe d'accueil (comportement d'avant) : aucun avis.
    ent.inclusion_inclusion_planifier_prevenir_for_actor(
        etab,
        dir,
        "direction",
        membre,
        avec("Arts", None),
    )
    .await
    .unwrap();

    // La classe d'accueil est figée en SQL.
    assert!(
        sqlx::query("UPDATE ent_inc_inclusion SET classe_accueil_id = $2 WHERE id = $1")
            .bind(p.id)
            .bind(autre_classe)
            .execute(pool)
            .await
            .is_err()
    );

    // Fin : le retrait prévient une fois ; un second retrait est refusé sans nouvel avis.
    ent.inclusion_inclusion_retirer_for_actor(etab, dir, "direction", p.id)
        .await
        .unwrap();
    assert_eq!(
        nb_avis(&ent, etab, "inclusion_accueil_fin", prof_maths).await,
        1
    );
    assert!(refus(
        ent.inclusion_inclusion_retirer_for_actor(etab, dir, "direction", p.id)
            .await
    ));
    assert_eq!(
        nb_avis(&ent, etab, "inclusion_accueil_fin", prof_maths).await,
        1
    );

    // Sortie du dispositif : les inclusions encore ouvertes avec classe prévenent aussi.
    let p3 = ent
        .inclusion_inclusion_planifier_prevenir_for_actor(
            etab,
            dir,
            "direction",
            membre,
            avec("Français", Some(classe)),
        )
        .await
        .unwrap();
    assert_eq!(p3.professeurs_prevenus, 1);
    ent.inclusion_collectif_sortir_for_actor(
        etab,
        dir,
        "direction",
        membre,
        SortieCollectif::default(),
    )
    .await
    .unwrap();
    assert_eq!(
        nb_avis(&ent, etab, "inclusion_accueil_fin", prof_autre).await,
        1
    );
}
