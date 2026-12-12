//! Socle 22, lot C7a : échelles propres à un élément (CECRL, LSL, acquis) et motif interne d'un « non évaluable » (CC-17).
//! Tests contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use crate::competences_c1::{AjouterElement, CreerReferentiel};
use crate::competences_c2::Positionner;
use crate::tests_evaluations::{labo, monde};
use uuid::Uuid;

fn item(code: &str) -> AjouterElement {
    AjouterElement {
        parent_id: None,
        nature: "item".into(),
        code: code.into(),
        libelle_officiel: format!("Officiel {code}"),
        libelle_famille: Some(format!("Famille {code}")),
        composante: Some("d2".into()),
        ordre: None,
        niveaux: vec![],
    }
}

fn pos(
    eleve: Uuid,
    element: Uuid,
    statut: &str,
    niveau: Option<&str>,
    motif: Option<&str>,
) -> Positionner {
    Positionner {
        eleve_id: eleve,
        element_id: element,
        date: None,
        statut: statut.into(),
        niveau: niveau.map(str::to_string),
        motif: motif.map(str::to_string),
    }
}

#[tokio::test]
async fn un_element_de_langue_se_positionne_sur_le_cecrl_et_l_echelle_suit_la_nouvelle_version() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, eleve) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        m.eleves[0],
    );
    let code = format!("L{}", &Uuid::new_v4().simple().to_string()[..6]);
    let r = ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code,
                libelle: "Langues".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await
        .unwrap();
    let v = r.versions[0].id;
    let langue = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("EO"))
        .await
        .unwrap();
    let autre = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("AUT"))
        .await
        .unwrap();

    // Une échelle inconnue, ou posée par un professeur, est refusée ; l'échelle de la maîtrise reste le défaut.
    assert!(ent
        .competences_element_echelle_definir_for_actor(
            etab,
            dir,
            "direction",
            langue.id,
            Some("maitrise".into())
        )
        .await
        .is_err());
    assert!(ent
        .competences_element_echelle_definir_for_actor(
            etab,
            prof,
            "prof",
            langue.id,
            Some("cecrl".into())
        )
        .await
        .is_err());
    let e = ent
        .competences_element_echelle_definir_for_actor(
            etab,
            dir,
            "direction",
            langue.id,
            Some("cecrl".into()),
        )
        .await
        .unwrap();
    assert_eq!(e.echelle.as_deref(), Some("cecrl"));
    assert_eq!(
        ent.competences_element_echelle_for_actor(etab, dir, "direction", langue.id)
            .await
            .unwrap()
            .echelle
            .as_deref(),
        Some("cecrl")
    );
    assert_eq!(
        ent.competences_element_echelle_for_actor(etab, dir, "direction", autre.id)
            .await
            .unwrap()
            .echelle,
        None
    );
    ent.competences_version_publier_for_actor(etab, dir, "direction", v)
        .await
        .unwrap();

    // Une version publiée ne change plus : l'échelle ne se règle plus dessus.
    assert!(ent
        .competences_element_echelle_definir_for_actor(etab, dir, "direction", langue.id, None)
        .await
        .is_err());

    // Le niveau du CECRL est accepté sur l'élément de langue, refusé sur l'autre (échelle de l'année) et inversement.
    let p = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, langue.id, "positionne", Some("b1"), None),
        )
        .await
        .unwrap();
    assert_eq!(
        (p.niveau_code.as_deref(), p.echelle_code.as_deref()),
        (Some("b1"), Some("cecrl"))
    );
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, langue.id, "positionne", Some("satisfaisante"), None)
        )
        .await
        .is_err());
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, autre.id, "positionne", Some("b1"), None)
        )
        .await
        .is_err());
    let q = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, autre.id, "positionne", Some("satisfaisante"), None),
        )
        .await
        .unwrap();
    assert_eq!(q.echelle_code.as_deref(), Some("maitrise"));

    // Le nouveau brouillon garde l'échelle de l'élément copié.
    let b = ent
        .competences_brouillon_ouvrir_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    let copie = b.elements.iter().find(|x| x.code == "EO").unwrap();
    assert_eq!(
        ent.competences_element_echelle_for_actor(etab, dir, "direction", copie.id)
            .await
            .unwrap()
            .echelle
            .as_deref(),
        Some("cecrl")
    );
    // On peut aussi la retirer sur le brouillon.
    let sans = ent
        .competences_element_echelle_definir_for_actor(etab, dir, "direction", copie.id, None)
        .await
        .unwrap();
    assert_eq!(sans.echelle, None);
}

#[tokio::test]
async fn un_non_evaluable_porte_un_motif_interne_que_la_famille_ne_lit_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, eleve) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        m.eleves[0],
    );
    let code = format!("U{}", &Uuid::new_v4().simple().to_string()[..6]);
    let r = ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code,
                libelle: "Français langue seconde".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await
        .unwrap();
    let v = r.versions[0].id;
    let e = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("CE"))
        .await
        .unwrap();
    ent.competences_version_publier_for_actor(etab, dir, "direction", v)
        .await
        .unwrap();

    // Sans motif, avec un motif inconnu, ou un motif sur un autre statut : refusé.
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e.id, "non_evaluable", None, None)
        )
        .await
        .is_err());
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e.id, "non_evaluable", None, Some("flemme"))
        )
        .await
        .is_err());
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e.id, "non_evalue", None, Some("autre"))
        )
        .await
        .is_err());
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e.id, "positionne", Some("fragile"), Some("autre"))
        )
        .await
        .is_err());

    let p = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(
                eleve,
                e.id,
                "non_evaluable",
                None,
                Some("allophone_premiere_annee"),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            p.statut.as_str(),
            p.motif_non_evaluable.as_deref(),
            p.niveau_code
        ),
        ("non_evaluable", Some("allophone_premiere_annee"), None)
    );

    // Corriger vers « positionné » efface le motif (la base impose « motif si et seulement si non évaluable »).
    let c = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e.id, "positionne", Some("fragile"), None),
        )
        .await
        .unwrap();
    assert_eq!((c.id, c.version, c.motif_non_evaluable), (p.id, 2, None));
    let d = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(
                eleve,
                e.id,
                "non_evaluable",
                None,
                Some("adaptation_dispositif"),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        d.motif_non_evaluable.as_deref(),
        Some("adaptation_dispositif")
    );

    // La base elle-même refuse un « non évaluable » sans motif et un motif sur un autre statut.
    for sql in [
        "UPDATE cmp_positionnement SET motif_non_evaluable_code = NULL WHERE etablissement_id = $1 AND id = $2",
        "UPDATE cmp_positionnement SET motif_non_evaluable_code = 'inconnu' WHERE etablissement_id = $1 AND id = $2",
    ] {
        assert!(sqlx::query(sql).bind(etab).bind(d.id).execute(ent.pool_verif()).await.is_err(), "{sql}");
    }

    // La famille qui voit les notes lit le positionnement publié, jamais le motif.
    sqlx::query(
        "UPDATE cmp_positionnement SET publie_le = now() WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(d.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let famille = ent
        .competences_positionnements_eleve_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            eleve,
            None,
        )
        .await
        .unwrap();
    let vu = famille
        .iter()
        .find(|x| x.id == d.id)
        .expect("publié, lisible");
    assert_eq!(
        (vu.statut.as_str(), vu.motif_non_evaluable.as_deref()),
        ("non_evaluable", None)
    );
    let perso = ent
        .competences_positionnements_eleve_for_actor(etab, prof, "prof", eleve, None)
        .await
        .unwrap();
    assert_eq!(
        perso
            .iter()
            .find(|x| x.id == d.id)
            .unwrap()
            .motif_non_evaluable
            .as_deref(),
        Some("adaptation_dispositif")
    );
}
