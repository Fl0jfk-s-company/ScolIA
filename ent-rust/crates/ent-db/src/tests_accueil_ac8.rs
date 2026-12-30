//! Socle 14, lot AC8 « appel d'un parent » : déclaration d'accueil existante (lot 131) par le profil accueil, et bascule
//! de l'avis d'absence regroupé (AS5) par la direction. Sans `ENT_DATABASE_URL`, scénario ignoré en local.

use crate::ntf::catalogue::ABSENCE_CONSTATEE;
use crate::tests_agenda_ag0::labo;
use crate::DeclarerAbsence;

#[tokio::test]
async fn l_accueil_declare_l_appel_d_un_parent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, user) = (cast.etablissement_id, cast.administratif.user_id);
    let jour = domain_eleve::horloge::jour_paris();
    let appel = DeclarerAbsence {
        etablissement_id: etab,
        eleve_id: cast.eleve_lea_id,
        debut_jour: jour,
        debut_heure: None,
        fin_jour: jour,
        fin_heure: None,
        motif: "maladie".into(),
        commentaire: None,
        declarant_nom: Some("Mme Granger".into()),
        declarant_qualite: Some("mère".into()),
        piece_document_id: None,
    };
    let d = ent
        .declarer_absence_accueil(user, "accueil", appel.clone())
        .await
        .unwrap();
    assert_eq!(d.source, "accueil");
    // Renvoi après une coupure : la même déclaration, pas une seconde.
    assert_eq!(
        ent.declarer_absence_accueil(user, "accueil", appel.clone())
            .await
            .unwrap()
            .id,
        d.id
    );
    let mut sans_nom = appel;
    sans_nom.declarant_nom = None;
    assert!(ent
        .declarer_absence_accueil(user, "accueil", sans_nom)
        .await
        .is_err());
}

#[tokio::test]
async fn l_avis_regroupe_suit_le_reglage_de_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let role = cast.direction.role.as_str();
    for via in [false, true] {
        ent.ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, Some(via), None)
            .await
            .unwrap();
        assert_eq!(
            ent.param_famille_for_actor(etab, dir, role)
                .await
                .unwrap()
                .avis_demi_journee_actif,
            via
        );
    }
    assert!(ent
        .ntf_regler_nature_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            ABSENCE_CONSTATEE.code,
            Some(false),
            None
        )
        .await
        .is_err());
}
