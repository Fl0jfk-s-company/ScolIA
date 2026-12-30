//! Socle 37 orientation, lot OR4 : carnet de parcours (visibilité par entrée, commentaires, export), éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or4::{ModifEntree, NouvelleEntree};
use crate::service::{EntDbError, RefusMetier};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn entree(titre: &str, visibilite: Option<&str>) -> NouvelleEntree {
    NouvelleEntree {
        nature: "reflexion".into(),
        titre: titre.into(),
        contenu: Some("Ce que je retiens du forum".into()),
        formation_id: None,
        activite_id: None,
        visibilite: visibilite.map(Into::into),
    }
}

#[tokio::test]
async fn or4_carnet_visibilite_commentaires_export() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let Some(el) = cast.eleves.iter().find(|e| e.compte.is_some()) else {
        return eprintln!("skip: aucun compte élève seedé");
    };
    let (eleve, compte, parent) = (
        el.id,
        el.compte.as_ref().unwrap().user_id,
        el.parent.user_id,
    );
    let (adm, cpe, prof, par_autre) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.prof.user_id,
        cast.eleves
            .iter()
            .find(|e| e.id != eleve)
            .map(|e| e.parent.user_id),
    );
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    const ELV: &str = "eleve";

    // Écriture : l'élève seul ; validations ; préréglage « équipe ».
    assert!(interdit(
        ent.orientation_carnet_ecrire_for_actor(etab, parent, "parent", entree("Mon idée", None))
            .await
    ));
    assert!(interdit(
        ent.orientation_carnet_ecrire_for_actor(
            etab,
            adm,
            "administratif",
            entree("Mon idée", None)
        )
        .await
    ));
    assert!(refus(
        ent.orientation_carnet_ecrire_for_actor(etab, compte, ELV, entree(" ", None))
            .await
    ));
    assert!(refus(
        ent.orientation_carnet_ecrire_for_actor(
            etab,
            compte,
            ELV,
            NouvelleEntree {
                nature: "autre".into(),
                ..entree("x", None)
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_carnet_ecrire_for_actor(etab, compte, ELV, entree("x", Some("publique")))
            .await
    ));
    assert!(
        refus(
            ent.orientation_carnet_ecrire_for_actor(
                etab,
                compte,
                ELV,
                NouvelleEntree {
                    nature: "formation".into(),
                    ..entree("Lycée", None)
                }
            )
            .await
        ),
        "formation du catalogue obligatoire"
    );
    assert!(ent
        .orientation_carnet_ecrire_for_actor(
            etab,
            compte,
            ELV,
            NouvelleEntree {
                nature: "formation".into(),
                formation_id: Some(Uuid::new_v4()),
                ..entree("Lycée", None)
            }
        )
        .await
        .is_err());
    assert!(
        ent.orientation_carnet_ecrire_for_actor(
            etab,
            compte,
            ELV,
            NouvelleEntree {
                activite_id: Some(Uuid::new_v4()),
                ..entree("Retour", None)
            }
        )
        .await
        .is_err(),
        "activité où l'élève n'est pas inscrit"
    );
    let marque = Uuid::new_v4().simple().to_string()[..6].to_string();
    let t = |s: &str| format!("{s} {marque}");
    let e_equipe = ent
        .orientation_carnet_ecrire_for_actor(etab, compte, ELV, entree(&t("Équipe"), None))
        .await
        .unwrap();
    let e_priv = ent
        .orientation_carnet_ecrire_for_actor(
            etab,
            compte,
            ELV,
            entree(&t("Privée"), Some("privee")),
        )
        .await
        .unwrap();
    let e_fam = ent
        .orientation_carnet_ecrire_for_actor(
            etab,
            compte,
            ELV,
            entree(&t("Famille"), Some("partagee_famille")),
        )
        .await
        .unwrap();

    // Lecture : l'élève voit tout ; l'équipe jamais le privé ; la famille seulement ce qui lui est partagé ; la vie scolaire rien.
    let titres = |v: &[crate::orientation_or4::EntreeVue]| {
        v.iter()
            .filter(|x| x.titre.ends_with(&marque))
            .map(|x| x.id)
            .collect::<Vec<_>>()
    };
    let l_eleve = ent
        .orientation_carnet_for_actor(etab, compte, ELV, None)
        .await
        .unwrap();
    assert_eq!(titres(&l_eleve).len(), 3);
    let l_equipe = ent
        .orientation_carnet_for_actor(etab, adm, "administratif", Some(eleve))
        .await
        .unwrap();
    let ids = titres(&l_equipe);
    assert!(
        ids.contains(&e_equipe) && ids.contains(&e_fam) && !ids.contains(&e_priv),
        "le privé n'est jamais lu par le personnel"
    );
    let l_fam = ent
        .orientation_carnet_for_actor(etab, parent, "parent", Some(eleve))
        .await
        .unwrap();
    let ids = titres(&l_fam);
    assert!(
        ids == vec![e_fam],
        "la famille ne lit que le partagé famille"
    );
    assert!(interdit(
        ent.orientation_carnet_for_actor(etab, cpe, "cpe", Some(eleve))
            .await
    ));
    assert!(
        interdit(
            ent.orientation_carnet_for_actor(etab, prof, "prof", Some(eleve))
                .await
        ),
        "un professeur qui n'est pas PP de l'élève"
    );
    if let Some(p) = par_autre {
        assert!(
            ent.orientation_carnet_for_actor(etab, p, "parent", Some(eleve))
                .await
                .is_err(),
            "la famille d'un autre élève"
        );
    }

    // Commentaires : personnel habilité, entrée partagée seulement ; l'élève les voit ; la famille ceux de son périmètre.
    assert!(interdit(
        ent.orientation_carnet_commenter_for_actor(etab, parent, "parent", e_fam, "Bravo".into())
            .await
    ));
    assert!(
        ent.orientation_carnet_commenter_for_actor(
            etab,
            adm,
            "administratif",
            e_priv,
            "Bravo".into()
        )
        .await
        .is_err(),
        "du privé, un tiers ne sait rien"
    );
    assert!(refus(
        ent.orientation_carnet_commenter_for_actor(
            etab,
            adm,
            "administratif",
            e_equipe,
            " ".into()
        )
        .await
    ));
    ent.orientation_carnet_commenter_for_actor(
        etab,
        adm,
        "administratif",
        e_equipe,
        "Piste intéressante, voyons les portes ouvertes".into(),
    )
    .await
    .unwrap();
    ent.orientation_carnet_commenter_for_actor(etab, adm, "administratif", e_fam, "Bravo".into())
        .await
        .unwrap();
    let l_eleve = ent
        .orientation_carnet_for_actor(etab, compte, ELV, None)
        .await
        .unwrap();
    assert_eq!(
        l_eleve
            .iter()
            .find(|x| x.id == e_equipe)
            .unwrap()
            .commentaires
            .len(),
        1
    );
    let l_fam = ent
        .orientation_carnet_for_actor(etab, parent, "parent", Some(eleve))
        .await
        .unwrap();
    assert_eq!(
        l_fam
            .iter()
            .find(|x| x.id == e_fam)
            .unwrap()
            .commentaires
            .len(),
        1
    );
    assert!(
        !l_fam.iter().any(|x| x.id == e_equipe),
        "ni l'entrée ni son commentaire côté famille"
    );

    // L'élève retire le partage : l'entrée et ses commentaires disparaissent pour l'équipe ; plus de commentaire possible.
    let v = l_eleve.iter().find(|x| x.id == e_equipe).unwrap().version;
    assert!(conflit(
        ent.orientation_carnet_modifier_for_actor(
            etab,
            compte,
            ELV,
            e_equipe,
            ModifEntree {
                titre: t("Équipe"),
                contenu: None,
                visibilite: "privee".into(),
                version: v + 5
            }
        )
        .await
    ));
    assert!(interdit(
        ent.orientation_carnet_modifier_for_actor(
            etab,
            parent,
            "parent",
            e_equipe,
            ModifEntree {
                titre: "x".into(),
                contenu: None,
                visibilite: "privee".into(),
                version: v
            }
        )
        .await
    ));
    ent.orientation_carnet_modifier_for_actor(
        etab,
        compte,
        ELV,
        e_equipe,
        ModifEntree {
            titre: t("Équipe"),
            contenu: None,
            visibilite: "privee".into(),
            version: v,
        },
    )
    .await
    .unwrap();
    assert!(!titres(
        &ent.orientation_carnet_for_actor(etab, adm, "administratif", Some(eleve))
            .await
            .unwrap()
    )
    .contains(&e_equipe));
    assert!(ent
        .orientation_carnet_commenter_for_actor(
            etab,
            adm,
            "administratif",
            e_equipe,
            "Encore".into()
        )
        .await
        .is_err());

    // Suppression logique : rien ne reste visible ; une entrée supprimée ne se réécrit plus.
    ent.orientation_carnet_supprimer_for_actor(etab, compte, ELV, e_fam)
        .await
        .unwrap();
    assert!(!titres(
        &ent.orientation_carnet_for_actor(etab, parent, "parent", Some(eleve))
            .await
            .unwrap()
    )
    .contains(&e_fam));
    assert!(ent
        .orientation_carnet_supprimer_for_actor(etab, compte, ELV, e_fam)
        .await
        .is_err());
    assert!(sqlx::query(
        "UPDATE ent_ori_carnet_entree SET titre = 'autre' WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(e_fam)
    .execute(pool)
    .await
    .is_err());
    // Gardes SQL : l'élève d'une entrée ne change pas ; aucune suppression physique ; commentaire en ajout seul.
    assert!(sqlx::query(
        "UPDATE ent_ori_carnet_entree SET eleve_id = $3 WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(e_priv)
    .bind(Uuid::new_v4())
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "DELETE FROM ent_ori_carnet_entree WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(e_priv)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "UPDATE ent_ori_carnet_commentaire SET texte = 'x' WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(pool)
    .await
    .is_err());

    // Export : tout, privé compris, pour l'élève seul.
    assert!(interdit(
        ent.orientation_carnet_exporter_for_actor(etab, parent, "parent")
            .await
    ));
    let ex = ent
        .orientation_carnet_exporter_for_actor(etab, compte, ELV)
        .await
        .unwrap();
    assert_eq!(ex.eleve_id, eleve);
    assert!(
        ex.entrees.iter().any(|x| x.id == e_priv)
            && ex.entrees.iter().any(|x| x.id == e_equipe)
            && !ex.entrees.iter().any(|x| x.id == e_fam)
    );
}
