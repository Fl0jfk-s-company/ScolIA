//! Socle 37 orientation : fait d'entretien partagé, fiche Avenir (délégation, lectures), import de résultats, mode doublon,
//! intervenants et rappels, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_externes::NouvelIntervenant;
use crate::orientation_fait_psy::NouveauFaitPsy;
use crate::orientation_fiche_suite::{ChoixSource, NouvelleDelegation, NouvelleDemandeCorrection};
use crate::orientation_or1::MajModeCampagne;
use crate::orientation_or5::OuvertureCampagne;
use crate::orientation_or5_suite::ImportResultats;
use crate::tests_paie_rh1::donner;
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
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap() - chrono::Duration::days(2);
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
    // ── Reprise : le sort d'une appréciation est retenu, un texte changé depuis est signalé.
    let appreciation = Uuid::new_v4();
    let posee = sqlx::query("INSERT INTO eva_appreciation (id, etablissement_id, periode_id, eleve_id, type, texte, etat, auteur)
         SELECT $1, $2, p.id, $3, 'generale', 'Élève investi.', 'validee', $4 FROM ent_periode p JOIN ent_annee_scolaire a ON a.id = p.annee_id AND a.courante
          WHERE p.etablissement_id = $2 LIMIT 1")
        .bind(appreciation).bind(etab).bind(nv).bind(dir).execute(pool).await.unwrap();
    assert_eq!(posee.rows_affected(), 1);
    let choisir = |c: Option<&str>| ChoixSource { choix: c.map(str::to_string) };
    assert!(interdit(ent.orientation_fiche_source_choisir_for_actor(etab, par, "parent", nv, appreciation, choisir(Some("ecartee"))).await));
    assert!(refus(ent.orientation_fiche_source_choisir_for_actor(etab, cpe, "cpe", nv, appreciation, choisir(Some("autre"))).await));
    ent.orientation_fiche_source_choisir_for_actor(etab, cpe, "cpe", nv, appreciation, choisir(Some("ecartee"))).await.unwrap();
    let sources = ent.orientation_fiche_sources_for_actor(etab, cpe, "cpe", nv).await.unwrap();
    assert!(sources.iter().any(|x| x.id == appreciation && x.choix.as_deref() == Some("ecartee") && x.texte_vu.is_none()));
    sqlx::query("UPDATE eva_appreciation SET texte = 'Élève très investi.', version = version + 1, modifie_par = $2 WHERE id = $1").bind(appreciation).bind(dir).execute(pool).await.unwrap();
    let sources = ent.orientation_fiche_sources_for_actor(etab, cpe, "cpe", nv).await.unwrap();
    assert!(sources.iter().any(|x| x.id == appreciation && x.texte_vu.as_deref() == Some("Élève investi.")));
    ent.orientation_fiche_source_choisir_for_actor(etab, cpe, "cpe", nv, appreciation, choisir(None)).await.unwrap();
    let sources = ent.orientation_fiche_sources_for_actor(etab, cpe, "cpe", nv).await.unwrap();
    assert!(sources.iter().any(|x| x.id == appreciation && x.choix.is_none()));
    // ── Avis du chef : pré-rempli depuis le dernier conseil de classe de l'année.
    assert!(ent.orientation_avis_suggestion_for_actor(etab, adm, "administratif", nv).await.unwrap().is_none());
    let conseil = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_conseil_classe (id, etablissement_id, classe, periode_libelle, jour, heure, created_by_user_id) VALUES ($1, $2, '3Z', 'T2', ent_aujourdhui_etab($2), '17:00', $3)")
        .bind(conseil).bind(etab).bind(dir).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_conseil_classe_dossier (id, etablissement_id, conseil_id, eleve_id, avis_orientation) VALUES ($1, $2, $3, $4, 'Très favorable.')")
        .bind(Uuid::new_v4()).bind(etab).bind(conseil).bind(nv).execute(pool).await.unwrap();
    assert_eq!(ent.orientation_avis_suggestion_for_actor(etab, adm, "administratif", nv).await.unwrap().map(|a| a.texte_conseil).as_deref(), Some("Très favorable."));
    assert!(interdit(ent.orientation_avis_suggestion_for_actor(etab, par, "parent", nv).await));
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
    // L'ouverture de la campagne prévient les élèves de 3ᵉ et leurs responsables (sur une année à part, pour ce test seul).
    let annee = Uuid::new_v4();
    let code = annee.simple().to_string()[..8].to_string();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, '2040-09-01', '2041-07-05')")
        .bind(annee).bind(etab).bind(format!("2040-{code}")).execute(pool).await.unwrap();
    let niveau: Uuid = sqlx::query_scalar("WITH n AS (INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, '3e', 'Troisième') ON CONFLICT DO NOTHING RETURNING id)
         SELECT id FROM n UNION ALL SELECT id FROM ent_niveau WHERE etablissement_id = $2 AND code = '3e' LIMIT 1")
        .bind(Uuid::new_v4()).bind(etab).fetch_one(pool).await.unwrap();
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau_id) VALUES ($1, $2, $3, '3Z', '3e Z', $4)")
        .bind(classe).bind(etab).bind(annee).bind(niveau).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES ($1, $2, $3, $4, $5, '2040-09-02')")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(nv).bind(classe).execute(pool).await.unwrap();
    ent.orientation_aff_campagne_ouvrir_for_actor(etab, adm, "administratif", OuvertureCampagne { annee_id: Some(annee), nb_voeux_max: None, prevenir: None })
        .await
        .unwrap();
    let prevenus: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'orientation.affectation_ouverte'")
        .bind(etab).bind(par).fetch_one(pool).await.unwrap();
    assert_eq!(prevenus, 1);
    let _ = ent
        .orientation_aff_campagne_ouvrir_for_actor(
            etab,
            adm,
            "administratif",
            OuvertureCampagne {
                annee_id: None,
                nb_voeux_max: None,
                prevenir: None,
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

    // ── Rappels : le professeur principal d'un élève sans fiche Avenir est prévenu sur son compte ; rejouable sans doublon.
    let prof = cast.prof.user_id;
    let agent = crate::tests_suivi_so1::agent(&ent, etab, prof).await;
    let (annee, classe): (Uuid, Uuid) = sqlx::query_as(
        "SELECT a.id, c.id FROM ent_annee_scolaire a JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.annee_id = a.id
          WHERE a.etablissement_id = $1 AND a.courante LIMIT 1")
        .bind(etab).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES (gen_random_uuid(), $1, $2, $3, $4, ent_aujourdhui_etab($1) - 1)")
        .bind(etab).bind(annee).bind(nv).bind(classe).execute(pool).await.unwrap();
    let mission: Uuid = sqlx::query_scalar(
        "INSERT INTO ent_mission (id, etablissement_id, type_id, agent_id, du)
         SELECT gen_random_uuid(), $1, t.id, $2, ent_aujourdhui_etab($1) - 30 FROM ent_mission_type t
          WHERE t.code = 'professeur_principal' AND t.etablissement_id IS NULL RETURNING id")
        .bind(etab).bind(agent).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_mission_perimetre (id, etablissement_id, mission_id, nature, cible_id) VALUES (gen_random_uuid(), $1, $2, 'classe', $3)")
        .bind(etab).bind(mission).bind(classe).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_ori_psup_voeu (id, etablissement_id, eleve_id, annee_id, type_formation, formation_libelle, declare_par) VALUES (gen_random_uuid(), $1, $2, $3, 'but', 'BUT informatique', $4)")
        .bind(etab).bind(nv).bind(annee).bind(adm).execute(pool).await.unwrap();
    sqlx::query("UPDATE ent_ori_calendrier_date SET retire_le = now() WHERE etablissement_id = $1 AND nature = 'fiche_avenir_limite' AND retire_le IS NULL")
        .bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_ori_calendrier_date (id, etablissement_id, annee_id, nature, le, source, saisi_par) VALUES (gen_random_uuid(), $1, $2, 'fiche_avenir_limite', ent_aujourdhui_etab($1) + 3, 'essai', $3)")
        .bind(etab).bind(annee).bind(adm).execute(pool).await.unwrap();
    ent.orientation_rappels(etab).await.unwrap();
    ent.orientation_rappels(etab).await.unwrap();
    let avis: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'parcoursup.fiche_a_preparer'")
        .bind(etab).bind(prof).fetch_one(pool).await.unwrap();
    assert_eq!(avis, 1);
}
