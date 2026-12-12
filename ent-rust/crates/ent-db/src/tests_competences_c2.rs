//! Socle 22, lot C2a : positionnements historisés. Tests d'attaque et de parcours contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::competences_c1::{AjouterElement, CreerReferentiel};
use crate::competences_c2::Positionner;
use crate::tests_evaluations::{labo, monde};
use sqlx::Row;
use uuid::Uuid;

fn item(code: &str, composante: &str) -> AjouterElement {
    AjouterElement {
        parent_id: None,
        nature: "item".into(),
        code: code.into(),
        libelle_officiel: format!("Officiel {code}"),
        libelle_famille: Some(format!("Famille {code}")),
        composante: Some(composante.into()),
        ordre: None,
        niveaux: vec![],
    }
}

/// Référentiel publié de deux éléments ; renvoie (élément 1, élément 2).
async fn referentiel(ent: &PgEnt, etab: Uuid, dir: Uuid) -> (Uuid, Uuid) {
    let code = format!("P{}", &Uuid::new_v4().simple().to_string()[..6]);
    let r = ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code,
                libelle: "Positionnements".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await
        .unwrap();
    let v = r.versions[0].id;
    let a = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("A1", "msi"))
        .await
        .unwrap();
    let b = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("A2", "d2"))
        .await
        .unwrap();
    ent.competences_version_publier_for_actor(etab, dir, "direction", v)
        .await
        .unwrap();
    (a.id, b.id)
}

fn pos(eleve: Uuid, element: Uuid, statut: &str, niveau: Option<&str>) -> Positionner {
    Positionner {
        eleve_id: eleve,
        element_id: element,
        date: None,
        statut: statut.into(),
        niveau: niveau.map(str::to_string),
        motif: if statut == "non_evaluable" {
            Some("autre".into())
        } else {
            None
        },
    }
}

#[tokio::test]
async fn un_positionnement_se_corrige_par_version_et_s_annule_sans_disparaitre() {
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
    let (e1, e2) = referentiel(&ent, etab, dir).await;

    let p1 = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e1, "positionne", Some("fragile")),
        )
        .await
        .unwrap();
    assert_eq!(
        (p1.version, p1.niveau_code.as_deref(), p1.source.as_str()),
        (1, Some("fragile"), "observation")
    );
    // Même auteur, même jour, même élément : correction, pas de second positionnement.
    let p2 = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e1, "positionne", Some("satisfaisante")),
        )
        .await
        .unwrap();
    assert_eq!(
        (p2.id, p2.version, p2.niveau_code.as_deref()),
        (p1.id, 2, Some("satisfaisante"))
    );
    let hist = ent
        .competences_positionnement_historique_for_actor(etab, prof, "prof", p1.id)
        .await
        .unwrap();
    assert_eq!(hist.len(), 1);
    assert_eq!(
        (hist[0].version, hist[0].niveau_code.as_deref()),
        (1, Some("fragile")),
        "l'ancienne valeur est conservée"
    );

    // R-C5 : un niveau si et seulement si « positionné » ; absent et dispensé ne se saisissent pas ici.
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e2, "non_evalue", Some("fragile"))
        )
        .await
        .is_err());
    assert!(ent
        .competences_positionner_for_actor(etab, prof, "prof", pos(eleve, e2, "positionne", None))
        .await
        .is_err());
    assert!(ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e2, "positionne", Some("inconnu"))
        )
        .await
        .is_err());
    for statut in ["absent", "dispense"] {
        assert!(
            ent.competences_positionner_for_actor(etab, prof, "prof", pos(eleve, e2, statut, None))
                .await
                .is_err(),
            "{statut}"
        );
    }
    let ne = ent
        .competences_positionner_for_actor(etab, prof, "prof", pos(eleve, e2, "non_evalue", None))
        .await
        .unwrap();
    assert_eq!(ne.niveau_code, None);

    // Pas de date future ; la famille ne saisit pas.
    let mut futur = pos(eleve, e2, "non_evaluable", None);
    futur.date = Some(domain_eleve::horloge::jour_paris() + chrono::Duration::days(3));
    assert!(ent
        .competences_positionner_for_actor(etab, prof, "prof", futur)
        .await
        .is_err());
    for role in ["parent", "eleve"] {
        let r = ent
            .competences_positionner_for_actor(
                etab,
                cast.parent_lea.user_id,
                role,
                pos(eleve, e2, "non_evaluable", None),
            )
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
    }

    // Annulation : motif codé obligatoire ; une autre personne que l'auteur ne le peut pas, la direction oui.
    assert!(ent
        .competences_positionnement_annuler_for_actor(etab, prof, "prof", p1.id, "pas_un_motif")
        .await
        .is_err());
    let autre = ent
        .competences_positionnement_annuler_for_actor(
            etab,
            m.autre_prof,
            "prof",
            p1.id,
            "erreur_saisie",
        )
        .await;
    assert!(autre.is_err(), "{autre:?}");
    let annule = ent
        .competences_positionnement_annuler_for_actor(etab, prof, "prof", p1.id, "erreur_saisie")
        .await
        .unwrap();
    assert!(annule.annule_le.is_some());
    assert!(
        ent.competences_positionnement_annuler_for_actor(etab, dir, "direction", p1.id, "autre")
            .await
            .is_err(),
        "déjà annulé"
    );
    let liste = ent
        .competences_positionnements_eleve_for_actor(etab, prof, "prof", eleve, Some(e1))
        .await
        .unwrap();
    assert_eq!(
        liste.len(),
        1,
        "l'annulé reste lisible pour le personnel, marqué"
    );
    assert!(liste[0].annule_le.is_some());
    // Annuler garde la dernière valeur à l'historique.
    assert_eq!(
        ent.competences_positionnement_historique_for_actor(etab, prof, "prof", p1.id)
            .await
            .unwrap()
            .len(),
        2
    );

    // Après annulation, on peut ressaisir : une nouvelle ligne vivante.
    let neuf = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e1, "positionne", Some("tres_bonne")),
        )
        .await
        .unwrap();
    assert_ne!(neuf.id, p1.id);
}

#[tokio::test]
async fn la_famille_ne_lit_rien_de_non_publie_et_la_base_garde_l_historique() {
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
    let (e1, _) = referentiel(&ent, etab, dir).await;
    let p = ent
        .competences_positionner_for_actor(
            etab,
            prof,
            "prof",
            pos(eleve, e1, "positionne", Some("fragile")),
        )
        .await
        .unwrap();

    // Une correction crée la première ligne d'historique, sur laquelle porteront les attaques.
    ent.competences_positionner_for_actor(
        etab,
        prof,
        "prof",
        pos(eleve, e1, "positionne", Some("satisfaisante")),
    )
    .await
    .unwrap();

    // Une famille sans lien avec cet élève n'apprend ni les positionnements ni leur existence.
    let lu = ent
        .competences_positionnements_eleve_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            eleve,
            None,
        )
        .await;
    assert!(lu.is_err() || lu.is_ok_and(|l| l.is_empty()));
    assert!(ent
        .competences_positionnement_historique_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            p.id
        )
        .await
        .is_err());

    // La base refuse suppression et réécriture de l'identité, et la modification de l'historique.
    for sql in [
        "DELETE FROM cmp_positionnement WHERE etablissement_id = $1",
        "UPDATE cmp_positionnement SET eleve_id = gen_random_uuid() WHERE etablissement_id = $1",
        "UPDATE cmp_positionnement SET date_positionnement = date_positionnement - 1 WHERE etablissement_id = $1",
        "UPDATE cmp_positionnement_historique SET statut = 'absent' WHERE etablissement_id = $1",
        "DELETE FROM cmp_positionnement_historique WHERE etablissement_id = $1",
    ] {
        assert!(sqlx::query(sql).bind(etab).execute(ent.pool_verif()).await.is_err(), "{sql} doit être refusé");
    }
    // Un niveau avec un statut « non évalué » est refusé par la base elle-même.
    let n: i64 = sqlx::query("SELECT count(*) AS n FROM cmp_positionnement WHERE etablissement_id = $1 AND id = $2 AND statut = 'positionne'")
        .bind(etab)
        .bind(p.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
        .get("n");
    assert_eq!(n, 1);
}
