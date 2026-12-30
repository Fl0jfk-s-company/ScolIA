//! Passe de sécurité du 25 décembre 2026, volet RGPD : départs et accès après la sortie d'un élève protégé ou en
//! conflit d'intérêts, et règles d'export du registre.

use crate::conservation_sortie::DatesFermeture;
use crate::eleve_confidentialite::PoserConfidentialite;
use crate::registre_donnees::classer;
use crate::service::EntDbError;
use crate::tests_sante_s3::labo;
use chrono::Utc;
use domain_eleve::{DomainError, SortirEleve};
use ent_types::inscriptions::DepartSaisieBody;

#[tokio::test]
async fn un_eleve_protege_n_apparait_ni_aux_departs_ni_aux_acces() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.eleve_lea_id);
    let (adm, dir) = (c.administratif.user_id, c.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.sortir(SortirEleve {
        etablissement_id: etab,
        eleve_id: lea,
        date_sortie: jour,
        motif_sortie: Some("demenagement".into()),
        actor_user_id: Some(adm.to_string()),
    })
    .await
    .unwrap();
    let voit_depart = |qui, role: &'static str| {
        let ent = &ent;
        async move {
            ent.departs_for_actor(etab, qui, role)
                .await
                .unwrap()
                .iter()
                .any(|d| d.eleve_id == lea)
        }
    };
    let voit_acces = |qui, role: &'static str| {
        let ent = &ent;
        async move {
            ent.sorties_acces(etab, qui, role)
                .await
                .unwrap()
                .iter()
                .any(|s| s.sortie.eleve_id == lea)
        }
    };
    assert!(
        voit_depart(adm, "administratif").await && voit_acces(adm, "administratif").await,
        "élève ordinaire"
    );
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: lea,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: Some(jour),
            au: None,
            acteur: dir,
        },
        Utc::now(),
    )
    .await
    .unwrap();
    assert!(!voit_depart(adm, "administratif").await);
    assert!(!voit_acces(adm, "administratif").await);
    assert!(voit_depart(dir, "direction").await && voit_acces(dir, "direction").await);
    let dates = DatesFermeture {
        eleve: jour,
        famille: Some(jour),
    };
    let r = ent
        .sortie_choisir_dates(
            etab,
            adm,
            "administratif",
            lea,
            dates,
            "demande de la famille",
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
        "{r:?}"
    );
}

#[tokio::test]
async fn un_agent_en_conflit_ne_saisit_pas_le_depart() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea, dir) = (c.etablissement_id, c.eleve_lea_id, c.direction.user_id);
    sqlx::query(
        "INSERT INTO ent_conflit_interet (id, etablissement_id, user_id, eleve_id, nature, origine, declare_par)
         VALUES (gen_random_uuid(), $1, $2, $3, 'proche', 'direction', $2)",
    )
    .bind(etab)
    .bind(dir)
    .bind(lea)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let saisie = DepartSaisieBody {
        eleve_id: lea,
        date_depart: ent.aujourdhui_etablissement(etab).await.unwrap(),
        motif: None,
    };
    let r = ent
        .saisir_depart_for_actor(etab, dir, "direction", &saisie)
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
}

/// Ce qui n'est pas publié et les notes internes ne partent pas dans l'extrait.
#[test]
fn le_registre_borne_l_export_des_bulletins_et_des_notes_internes() {
    for table in [
        "ent_bulletin",
        "ent_conseil_classe_dossier",
        "ent_conseil_classe_dossier_journal",
    ] {
        assert!(classer(table).unwrap().export_si.is_some(), "{table}");
    }
    assert!(classer("ent_asd_relance_pause")
        .unwrap()
        .colonnes_hors_export
        .contains(&"motif"));
    assert!(classer("ent_sortie_autorisation_detail")
        .unwrap()
        .colonnes_hors_export
        .contains(&"ecart_motif"));
}
