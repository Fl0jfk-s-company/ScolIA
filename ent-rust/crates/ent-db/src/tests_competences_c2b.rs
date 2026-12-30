//! Socle 22, lot C2 : compétences saisies dans la grille d'une évaluation (feature `labo`).

use crate::competences_c2b::{ChoisirElements, SaisieCase, SaisirColonnes};
use crate::tests_competences_c2::referentiel;
use crate::tests_evaluations::{labo, monde};
use ent_types::evaluations_v3::{
    AnnulerEvaluationV3Body, CelluleSaisieDto, CreerEvaluationV3Body, SaisieLotBody,
};
use uuid::Uuid;

fn case(eleve: Uuid, element: Uuid, statut: Option<&str>, niveau: Option<&str>) -> SaisieCase {
    SaisieCase {
        eleve_id: eleve,
        element_id: element,
        statut: statut.map(str::to_string),
        niveau: niveau.map(str::to_string),
        motif: None,
    }
}

#[tokio::test]
async fn les_competences_se_saisissent_dans_la_grille_de_l_evaluation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, eleve, autre) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        m.eleves[0],
        m.eleves[1],
    );
    let (e1, e2) = referentiel(&ent, etab, dir).await;
    // Le monde vit dans l'année scolaire courante : « aujourd'hui » borné à l'année, comme sa période de notes.
    let (debut, fin): (chrono::NaiveDate, chrono::NaiveDate) = sqlx::query_as(
        "SELECT a.date_debut, a.date_fin FROM ent_classe c JOIN ent_annee_scolaire a ON a.id = c.annee_id WHERE c.id = $1",
    )
    .bind(m.classe)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let j = domain_eleve::horloge::jour_paris().clamp(debut, fin);
    let jour = || j;
    let maintenant = jour().and_hms_opt(12, 0, 0).unwrap().and_utc();
    let ev = ent
        .eva_v3_creer_evaluation_for_actor(
            etab,
            prof,
            "prof",
            jour(),
            maintenant,
            &CreerEvaluationV3Body {
                cours_id: m.cours_maths,
                titre: "Contrôle".into(),
                date_eval: jour(),
                bareme_m: 20_000,
                coef_m: 1_000,
                comptage: None,
                hors_bareme_autorise: false,
                sous_matiere_id: None,
                restreinte_a: vec![],
                publication: None,
                publication_prevue_le: None,
                annoncee: false,
            },
        )
        .await
        .unwrap();

    let g = ent
        .competences_grille_for_actor(etab, prof, "prof", jour(), ev.id)
        .await
        .unwrap();
    assert!(g.peut_saisir && g.elements.is_empty());
    assert!([e1, e2]
        .iter()
        .all(|e| g.disponibles.iter().any(|x| x.id == *e)));
    assert!(
        ent.competences_grille_for_actor(etab, m.autre_prof, "prof", jour(), ev.id)
            .await
            .is_err(),
        "professeur d'un autre cours"
    );
    for role in ["parent", "eleve"] {
        assert!(ent
            .competences_grille_for_actor(etab, cast.parent_lea.user_id, role, jour(), ev.id)
            .await
            .is_err());
    }

    let g = ent
        .competences_grille_elements_for_actor(
            etab,
            prof,
            "prof",
            jour(),
            ev.id,
            ChoisirElements {
                element_ids: vec![e1, e2, e1],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        g.elements.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![e1, e2]
    );

    let saisir = |saisies| {
        ent.competences_grille_saisir_for_actor(
            etab,
            prof,
            "prof",
            jour(),
            ev.id,
            SaisirColonnes { saisies },
        )
    };
    let lire = |g: &crate::competences_c2b::GrilleCompetences, eleve: Uuid, element: Uuid| {
        let c = g
            .eleves
            .iter()
            .find(|l| l.eleve_id == eleve)
            .unwrap()
            .cases
            .iter()
            .find(|c| c.element_id == element)
            .unwrap();
        (c.statut.clone(), c.niveau_code.clone())
    };
    let g = saisir(vec![
        case(eleve, e1, Some("positionne"), Some("fragile")),
        case(autre, e1, Some("non_evalue"), None),
    ])
    .await
    .unwrap();
    assert_eq!(
        lire(&g, eleve, e1),
        (Some("positionne".into()), Some("fragile".into()))
    );
    // Aucun statut converti en niveau ; un refus n'enregistre rien du lot.
    assert!(saisir(vec![
        case(eleve, e2, Some("positionne"), Some("fragile")),
        case(autre, e1, Some("non_evalue"), Some("fragile"))
    ])
    .await
    .is_err());
    assert!(saisir(vec![case(eleve, e2, Some("absent"), None)])
        .await
        .is_err());
    let g = saisir(vec![case(
        eleve,
        e1,
        Some("positionne"),
        Some("satisfaisante"),
    )])
    .await
    .unwrap();
    assert_eq!(lire(&g, eleve, e1).1.as_deref(), Some("satisfaisante"));
    assert_eq!(lire(&g, eleve, e2), (None, None));
    let vivants = ent
        .competences_positionnements_eleve_for_actor(etab, prof, "prof", eleve, Some(e1))
        .await
        .unwrap();
    assert_eq!(
        vivants
            .iter()
            .map(|p| (p.source.clone(), p.version, p.date))
            .collect::<Vec<_>>(),
        vec![("evaluation".into(), 2, jour())]
    );

    // Un élément positionné ne se retire pas de l'évaluation ; vider la case l'annule sans le supprimer.
    assert!(ent
        .competences_grille_elements_for_actor(
            etab,
            prof,
            "prof",
            jour(),
            ev.id,
            ChoisirElements {
                element_ids: vec![e2]
            }
        )
        .await
        .is_err());
    let g = saisir(vec![case(autre, e1, None, None)]).await.unwrap();
    assert_eq!(lire(&g, autre, e1), (None, None));

    // Élève positionné puis noté absent : son positionnement s'annule (R-C5) et il ne se positionne plus.
    saisir(vec![case(autre, e2, Some("positionne"), Some("fragile"))])
        .await
        .unwrap();
    ent.eva_v3_saisir_lot_for_actor(
        etab,
        prof,
        "prof",
        jour(),
        &SaisieLotBody {
            origine: None,
            cours_id: m.cours_maths,
            cellules: vec![CelluleSaisieDto {
                evaluation_id: ev.id,
                eleve_id: autre,
                texte: "abs".into(),
                version_attendue: None,
                motif: None,
            }],
        },
    )
    .await
    .unwrap();
    assert!(
        saisir(vec![case(autre, e2, Some("positionne"), Some("fragile"))])
            .await
            .is_err()
    );
    let g = ent
        .competences_grille_for_actor(etab, prof, "prof", jour(), ev.id)
        .await
        .unwrap();
    assert_eq!(
        g.eleves
            .iter()
            .find(|l| l.eleve_id == autre)
            .unwrap()
            .empeche
            .as_deref(),
        Some("absent")
    );
    assert_eq!(lire(&g, autre, e2), (None, None));
    let annules = ent
        .competences_positionnements_eleve_for_actor(etab, prof, "prof", autre, Some(e2))
        .await
        .unwrap();
    assert!(!annules.is_empty() && annules.iter().all(|p| p.annule_le.is_some()));
    // Plus aucun jugement vivant sur e2 : l'élément se retire.
    ent.competences_grille_elements_for_actor(
        etab,
        prof,
        "prof",
        jour(),
        ev.id,
        ChoisirElements {
            element_ids: vec![e1],
        },
    )
    .await
    .unwrap();

    // CC-19 : l'évaluation annulée annule ses positionnements, historique gardé.
    let version: i32 = sqlx::query_scalar("SELECT version FROM eva_evaluation WHERE id = $1")
        .bind(ev.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    ent.eva_v3_annuler_evaluation_for_actor(
        etab,
        prof,
        "prof",
        jour(),
        maintenant,
        ev.id,
        &AnnulerEvaluationV3Body {
            motif: "erreur de sujet".into(),
            version_attendue: version,
        },
    )
    .await
    .unwrap();
    let apres = ent
        .competences_positionnements_eleve_for_actor(etab, prof, "prof", eleve, Some(e1))
        .await
        .unwrap();
    assert!(apres.iter().all(|p| p.annule_le.is_some()) && !apres.is_empty());
}
