//! Socle 37 orientation : fait d'entretien partagé, fiche Avenir (délégation, lectures), import de résultats, mode doublon,
//! intervenants et rappels, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_externes::NouvelIntervenant;
use crate::orientation_fait_psy::NouveauFaitPsy;
use crate::orientation_fiche_suite::{NouvelleDelegation, NouvelleDemandeCorrection};
use crate::orientation_or1::MajModeCampagne;
use crate::orientation_or5::OuvertureCampagne;
use crate::orientation_or5_suite::ImportResultats;
use crate::tests_paie_rh1::donner;
use chrono::Utc;
use uuid::Uuid;

#[tokio::test]
async fn suite37_fait_psy_delegation_import_doublon_rappels() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let psy = cast.psys[0].user_id;
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    donner(&ent, etab, psy, &["suivi.psy.saisir"]).await;

    let nv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, 'Suite', 'Or37', 'actif', (now() - interval '15 years')::date, now(), now())")
        .bind(nv).bind(etab).execute(pool).await.unwrap();
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: nv,
        user_id: par,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();

    // ── Fait d'entretien : la psychologue seule ; la famille ne le voit que s'il est coché.
    let jour = Utc::now().date_naive() - chrono::Duration::days(2);
    let fait = |famille| NouveauFaitPsy {
        eleve_id: nv,
        tenu_le: jour,
        avec_famille: famille,
    };
    assert!(interdit(
        ent.orientation_fait_psy_partager_for_actor(etab, cpe, "cpe", fait(false))
            .await
    ));
    let id = ent
        .orientation_fait_psy_partager_for_actor(etab, psy, "psy", fait(false))
        .await
        .unwrap();
    let psy_vu = |v: &[crate::orientation_or10::EvenementFil]| {
        v.iter().filter(|e| e.nature == "psychologue").count()
    };
    assert_eq!(
        psy_vu(
            &ent.orientation_fil_for_actor(etab, adm, "administratif", Some(nv))
                .await
                .unwrap()
        ),
        1
    );
    assert_eq!(
        psy_vu(
            &ent.orientation_fil_for_actor(etab, par, "parent", Some(nv))
                .await
                .unwrap()
        ),
        0,
        "par défaut, pas la famille"
    );
    ent.orientation_fait_psy_retirer_for_actor(etab, psy, "psy", id)
        .await
        .unwrap();
    ent.orientation_fait_psy_partager_for_actor(etab, psy, "psy", fait(true))
        .await
        .unwrap();
    assert_eq!(
        psy_vu(
            &ent.orientation_fil_for_actor(etab, par, "parent", Some(nv))
                .await
                .unwrap()
        ),
        1
    );

    // ── Fiche Avenir : la direction seule délègue et lit le journal ; la famille ne demande pas de correction.
    assert!(interdit(
        ent.orientation_fiche_deleguer_for_actor(
            etab,
            adm,
            "administratif",
            nv,
            NouvelleDelegation {
                delegue_user_id: cpe
            }
        )
        .await
    ));
    ent.orientation_fiche_deleguer_for_actor(
        etab,
        dir,
        "direction",
        nv,
        NouvelleDelegation {
            delegue_user_id: cpe,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.orientation_fiche_delegations_for_actor(etab, dir, "direction", nv)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        ent.orientation_fiche_sources_for_actor(etab, cpe, "cpe", nv)
            .await
            .is_ok(),
        "le délégué rédige"
    );
    assert!(interdit(
        ent.orientation_fiche_lectures_for_actor(etab, cpe, "cpe", nv)
            .await
    ));
    assert!(interdit(
        ent.orientation_fiche_correction_demander_for_actor(
            etab,
            par,
            "parent",
            NouvelleDemandeCorrection {
                texte: "Corriger".into()
            }
        )
        .await
    ));

    // ── Import de résultats : une ligne fausse est rejetée avec son numéro, sans rien bloquer.
    let _ = ent
        .orientation_aff_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            OuvertureCampagne {
                annee_id: None,
                nb_voeux_max: None,
            },
        )
        .await;
    assert!(interdit(
        ent.orientation_aff_resultats_importer_for_actor(
            etab,
            par,
            "parent",
            ImportResultats {
                contenu: "x".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_aff_resultats_importer_for_actor(
            etab,
            adm,
            "administratif",
            ImportResultats {
                contenu: "\n".into()
            }
        )
        .await
    ));
    let b = ent
        .orientation_aff_resultats_importer_for_actor(
            etab,
            adm,
            "administratif",
            ImportResultats {
                contenu: "ine;tour;issue;code_bcn;uai;rang\nINCONNU;1;non_affecte".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (b.enregistres, b.rejets.len(), b.rejets[0].ligne),
        (0, 1, 2)
    );
    let p = ent
        .orientation_aff_preparer_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert_eq!(
        p.voeux_crees, 0,
        "aucune formation reliée : rien n'est inventé"
    );

    // ── Mode doublon sans accord : aucune relance aux familles.
    let mode = |m: &str| MajModeCampagne {
        annee_id: None,
        mode: m.into(),
        avis_familles: false,
    };
    ent.orientation_mode_maj_for_actor(etab, dir, "direction", mode("doublon"))
        .await
        .unwrap();
    assert!(ent
        .orientation_aff_relancer_for_actor(etab, adm, "administratif")
        .await
        .is_err());
    ent.orientation_mode_maj_for_actor(etab, dir, "direction", mode("reel"))
        .await
        .unwrap();

    // ── Intervenants : gestionnaires seuls ; un lien inconnu ne dit rien.
    let i = || NouvelIntervenant {
        nom: "Mme Intervenante".into(),
        structure: None,
        domaine: None,
        courriel: None,
        telephone: None,
    };
    assert!(interdit(
        ent.orientation_intervenant_ajouter_for_actor(etab, par, "parent", i())
            .await
    ));
    ent.orientation_intervenant_ajouter_for_actor(etab, adm, "administratif", i())
        .await
        .unwrap();
    assert!(ent
        .orientation_lien_externe_consulter(etab, Uuid::new_v4(), "faux")
        .await
        .is_err());

    // ── Rappels : rejouables.
    ent.orientation_rappels(etab).await.unwrap();
    ent.orientation_rappels(etab).await.unwrap();
}
