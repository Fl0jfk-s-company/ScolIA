//! Socle 42, lot V10a (migration 731) : programmation annuelle des sorties et voyages, indicateurs de pilotage.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v0a::Cadre;
use crate::voyages_programmation::{DecisionProgrammation, ProgrammationSaisie};
use ent_auth::Role;

fn saisie(titre: &str) -> ProgrammationSaisie {
    ProgrammationSaisie {
        annee_id: None,
        titre: titre.into(),
        forme: "voyage".into(),
        destination: "france".into(),
        public_vise: Some("Les 4es".into()),
        objectifs: None,
        effectif_prevu: Some(30),
        budget_previsionnel: Some("12500,50".into()),
    }
}

fn valider() -> DecisionProgrammation {
    DecisionProgrammation {
        decision: "valider".into(),
        motif: None,
        deliberation_le: None,
        reference: Some("CA-2026-04".into()),
        version: 1,
    }
}

/// Proposer, modifier (verrou de version), valider, relier à une sortie : le budget global suit et l'historique est complet.
#[tokio::test]
async fn programmation_de_la_proposition_a_la_realisation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let p = c
        .ent
        .voyage_programmation_proposer(&prof, saisie("Rome"))
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.version, p.budget_previsionnel_centimes),
        ("proposee", 1, 1_250_050)
    );
    // Version périmée : refusée ; version courante : acceptée.
    let mut s = saisie("Rome et Naples");
    assert!(c
        .ent
        .voyage_programmation_modifier(&prof, p.id, 7, s.clone())
        .await
        .is_err());
    s.budget_previsionnel = Some("13000".into());
    let p = c
        .ent
        .voyage_programmation_modifier(&prof, p.id, 1, s)
        .await
        .unwrap();
    assert_eq!((p.version, p.budget_previsionnel_centimes), (2, 1_300_000));
    // Seule la direction décide ; un professeur ne valide pas son propre projet.
    let mut d = valider();
    d.version = 2;
    assert!(c
        .ent
        .voyage_programmation_decider(&prof, p.id, d.clone())
        .await
        .is_err());
    let p = c
        .ent
        .voyage_programmation_decider(&dir, p.id, d)
        .await
        .unwrap();
    assert_eq!(p.etat, "validee");
    let liste = c.ent.voyage_programmation_lister(&dir, None).await.unwrap();
    assert_eq!(liste.budget_valide_centimes, 1_300_000);
    // Rattachement à la sortie réelle ; une même sortie ne réalise qu'un projet.
    let s = c.creer("Rome", "voyage").await;
    let p = c
        .ent
        .voyage_programmation_relier(&dir, p.id, s.id)
        .await
        .unwrap();
    assert_eq!((p.etat.as_str(), p.sortie_id), ("realisee", Some(s.id)));
    let p2 = c
        .ent
        .voyage_programmation_proposer(&prof, saisie("Autre"))
        .await
        .unwrap();
    let mut d2 = valider();
    d2.version = 1;
    let p2 = c
        .ent
        .voyage_programmation_decider(&dir, p2.id, d2)
        .await
        .unwrap();
    assert!(c
        .ent
        .voyage_programmation_relier(&dir, p2.id, s.id)
        .await
        .is_err());
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM ent_sortie_programmation_fait WHERE etablissement_id = $1 AND programmation_id = $2 ORDER BY a, action",
    )
    .bind(c.etab)
    .bind(p.id)
    .fetch_all(c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        actions.len(),
        4,
        "proposée, modifiée, validée, réalisée : {actions:?}"
    );
}

/// Un refus exige un motif ; un projet décidé ne se modifie plus ; l'historique est en ajout seul ; la famille est écartée.
#[tokio::test]
async fn refus_motive_historique_en_ajout_seul_et_droits() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let p = c
        .ent
        .voyage_programmation_proposer(&prof, saisie("Londres"))
        .await
        .unwrap();
    let sans_motif = DecisionProgrammation {
        decision: "refuser".into(),
        motif: None,
        deliberation_le: None,
        reference: None,
        version: 1,
    };
    assert!(c
        .ent
        .voyage_programmation_decider(&dir, p.id, sans_motif)
        .await
        .is_err());
    let avec = DecisionProgrammation {
        decision: "refuser".into(),
        motif: Some("Budget".into()),
        deliberation_le: None,
        reference: None,
        version: 1,
    };
    let p = c
        .ent
        .voyage_programmation_decider(&dir, p.id, avec)
        .await
        .unwrap();
    assert_eq!(p.etat, "refusee");
    assert!(c
        .ent
        .voyage_programmation_modifier(&prof, p.id, p.version, saisie("Londres bis"))
        .await
        .is_err());
    // Forme et destination incohérentes : refusées avant la base.
    let mut inco = saisie("Incohérent");
    inco.forme = "sans_nuitee".into();
    inco.destination = "etranger".into();
    assert!(c
        .ent
        .voyage_programmation_proposer(&prof, inco)
        .await
        .is_err());
    // Historique en ajout seul.
    let r = sqlx::query("DELETE FROM ent_sortie_programmation_fait WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    // Un parent ne voit ni la programmation ni les indicateurs.
    let parent = c.a(c.parent, Role::Parent);
    assert!(c
        .ent
        .voyage_programmation_lister(&parent, None)
        .await
        .is_err());
    assert!(c.ent.voyage_indicateurs(&parent, None).await.is_err());
}

/// Les indicateurs sont des nombres : sans sortie, tout est à zéro et le coût moyen absent ; la programmation validée compte.
#[tokio::test]
async fn indicateurs_sans_nom_et_sans_division_par_zero() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let i = c.ent.voyage_indicateurs(&dir, None).await.unwrap();
    assert_eq!(
        (
            i.participants,
            i.partis,
            i.taux_depart_bps,
            i.cout_moyen_centimes
        ),
        (0, 0, None, None)
    );
    let p = c
        .ent
        .voyage_programmation_proposer(&prof, saisie("Berlin"))
        .await
        .unwrap();
    let i = c.ent.voyage_indicateurs(&dir, None).await.unwrap();
    assert_eq!((i.programmation_proposee, i.programmation_validee), (1, 0));
    c.ent
        .voyage_programmation_decider(&dir, p.id, valider())
        .await
        .unwrap();
    let i = c.ent.voyage_indicateurs(&dir, None).await.unwrap();
    assert_eq!(
        (
            i.programmation_proposee,
            i.programmation_validee,
            i.programmation_budget_valide_centimes
        ),
        (0, 1, 1_250_050)
    );
    let json = serde_json::to_string(&i).unwrap();
    assert!(
        !json.contains("Berlin"),
        "aucun intitulé de projet dans les indicateurs"
    );
}
