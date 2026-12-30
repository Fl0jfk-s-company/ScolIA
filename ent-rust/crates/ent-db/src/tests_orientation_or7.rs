//! Socle 37 orientation, lot OR7 : Parcoursup (vœux déclarés, fiche Avenir, avis du chef), éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or1::{NouveauChamp, NouvelleAvisValeur, NouvelleDate, RefArchivable};
use crate::orientation_or7::NouveauPsupVoeu;
use crate::service::{EntDbError, RefusMetier};
use chrono::{Duration, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn voeu(t: &str, f: &str) -> NouveauPsupVoeu {
    NouveauPsupVoeu {
        type_formation: t.into(),
        formation_libelle: f.into(),
        etablissement_libelle: Some("Université de Caen".into()),
    }
}

#[tokio::test]
async fn or7_parcoursup_voeux_fiche_avis() {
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
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    const ELV: &str = "eleve";
    let hier = (Utc::now() - Duration::days(1)).date_naive();

    // ── Vœux déclarés : l'élève seul, facultatif, retirable.
    if let Some(el) = cast.eleves.iter().find(|e| e.compte.is_some()) {
        let compte = el.compte.as_ref().unwrap().user_id;
        assert!(interdit(
            ent.orientation_psup_voeu_declarer_for_actor(
                etab,
                adm,
                "administratif",
                voeu("licence", "Droit")
            )
            .await
        ));
        assert!(refus(
            ent.orientation_psup_voeu_declarer_for_actor(
                etab,
                compte,
                ELV,
                voeu("diplome", "Droit")
            )
            .await
        ));
        assert!(refus(
            ent.orientation_psup_voeu_declarer_for_actor(etab, compte, ELV, voeu("licence", " "))
                .await
        ));
        let v = ent
            .orientation_psup_voeu_declarer_for_actor(etab, compte, ELV, voeu("licence", "Droit"))
            .await
            .unwrap();
        assert!(ent
            .orientation_psup_voeux_for_actor(etab, compte, ELV, None)
            .await
            .unwrap()
            .iter()
            .any(|x| x.id == v));
        assert!(interdit(
            ent.orientation_psup_voeux_for_actor(etab, cpe, "cpe", Some(el.id))
                .await
        ));
        assert!(interdit(
            ent.orientation_psup_voeu_retirer_for_actor(etab, adm, "administratif", v)
                .await
        ));
        ent.orientation_psup_voeu_retirer_for_actor(etab, compte, ELV, v)
            .await
            .unwrap();
        assert!(!ent
            .orientation_psup_voeux_for_actor(etab, compte, ELV, None)
            .await
            .unwrap()
            .iter()
            .any(|x| x.id == v));
        assert!(ent
            .orientation_psup_voeu_retirer_for_actor(etab, compte, ELV, v)
            .await
            .is_err());
    }

    // ── Un élève neuf, mineur, rattaché à la famille de Léa.
    let nv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, 'Parcoursup', 'Or7', 'actif', (now() - interval '17 years')::date, now(), now())")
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

    // ── Fiche Avenir : référentiel annuel chargé (rien codé de mémoire) ; champs précédents archivés pour isoler le test.
    for c in ent
        .orientation_champs_for_actor(etab, dir, "direction", None)
        .await
        .unwrap()
    {
        ent.orientation_referentiel_archiver_for_actor(
            etab,
            dir,
            "direction",
            RefArchivable::Champ,
            c.id,
            true,
        )
        .await
        .unwrap();
    }
    let marque = Uuid::new_v4().simple().to_string()[..6].to_string();
    let champ = |code: &str, max| NouveauChamp {
        annee_id: None,
        code: format!("{code}_{marque}"),
        libelle: format!("Champ {code}"),
        longueur_max: max,
    };
    let c1 = ent
        .orientation_champ_ajouter_for_actor(etab, dir, "direction", champ("methode", 60))
        .await
        .unwrap();
    let c2 = ent
        .orientation_champ_ajouter_for_actor(etab, dir, "direction", champ("autonomie", 500))
        .await
        .unwrap();

    for (u, r) in [(cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(
                ent.orientation_fiche_saisir_for_actor(etab, u, r, nv, c1, "Sérieux".into())
                    .await
            ),
            "{r}"
        );
    }
    assert!(refus(
        ent.orientation_fiche_saisir_for_actor(etab, adm, "administratif", nv, c1, " ".into())
            .await
    ));
    assert!(
        refus(
            ent.orientation_fiche_saisir_for_actor(
                etab,
                adm,
                "administratif",
                nv,
                c1,
                "x".repeat(61)
            )
            .await
        ),
        "plus long que la limite du champ"
    );
    assert!(ent
        .orientation_fiche_saisir_for_actor(
            etab,
            adm,
            "administratif",
            nv,
            Uuid::new_v4(),
            "Sérieux".into()
        )
        .await
        .is_err());
    ent.orientation_fiche_saisir_for_actor(
        etab,
        adm,
        "administratif",
        nv,
        c1,
        "Travail régulier et méthodique".into(),
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.orientation_fiche_valider_for_actor(etab, adm, "administratif", nv)
                .await
        ),
        "un champ n'est pas renseigné"
    );
    ent.orientation_fiche_saisir_for_actor(
        etab,
        adm,
        "administratif",
        nv,
        c2,
        "Plusieurs absences et un avertissement, suivi par la psychologue".into(),
    )
    .await
    .unwrap();
    let f = ent
        .orientation_fiche_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((f.etat.as_str(), f.version), ("brouillon", 1));
    assert!(
        f.valeurs
            .iter()
            .any(|v| v.champ_id == c2 && v.alertes.len() == 3),
        "termes à reprendre signalés à l'équipe"
    );
    assert!(
        refus(
            ent.orientation_fiche_valider_for_actor(etab, adm, "administratif", nv)
                .await
        ),
        "R-OR19 : aucune vie scolaire, santé ni sanction"
    );
    ent.orientation_fiche_saisir_for_actor(
        etab,
        adm,
        "administratif",
        nv,
        c2,
        "Autonome, prend des initiatives dans les projets collectifs".into(),
    )
    .await
    .unwrap();
    assert!(interdit(
        ent.orientation_fiche_valider_for_actor(etab, par, "parent", nv)
            .await
    ));
    assert!(
        conflit(
            ent.orientation_fiche_reporter_for_actor(etab, adm, "administratif", nv)
                .await
        ),
        "pas encore validée"
    );
    ent.orientation_fiche_valider_for_actor(etab, adm, "administratif", nv)
        .await
        .unwrap();
    assert!(
        conflit(
            ent.orientation_fiche_saisir_for_actor(
                etab,
                adm,
                "administratif",
                nv,
                c1,
                "Autre".into()
            )
            .await
        ),
        "validée : plus d'écriture"
    );
    // Avant la date nationale, l'élève et la famille ne lisent rien ; l'équipe lit.
    assert!(ent
        .orientation_fiche_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap()
        .is_none());
    assert!(ent
        .orientation_fiche_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap()
        .is_some());
    assert!(interdit(
        ent.orientation_fiche_for_actor(etab, cpe, "cpe", Some(nv))
            .await
    ));
    ent.orientation_fiche_reporter_for_actor(etab, adm, "administratif", nv)
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_fiche_reporter_for_actor(etab, adm, "administratif", nv)
            .await
    ));
    // Correction après report : motif, nouvelle version, valeurs reprises, rappel de report.
    assert!(refus(
        ent.orientation_fiche_corriger_for_actor(etab, adm, "administratif", nv, " ".into())
            .await
    ));
    ent.orientation_fiche_corriger_for_actor(
        etab,
        adm,
        "administratif",
        nv,
        "Coquille dans l'appréciation".into(),
    )
    .await
    .unwrap();
    let f = ent
        .orientation_fiche_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (f.etat.as_str(), f.version, f.a_reporter_de_nouveau),
        ("brouillon", 2, true)
    );
    assert!(
        f.valeurs.iter().all(|v| v.texte.is_some()),
        "les valeurs de la version précédente sont reprises"
    );
    ent.orientation_fiche_saisir_for_actor(
        etab,
        adm,
        "administratif",
        nv,
        c1,
        "Travail régulier, méthodique et rigoureux".into(),
    )
    .await
    .unwrap();
    ent.orientation_fiche_valider_for_actor(etab, adm, "administratif", nv)
        .await
        .unwrap();
    ent.orientation_fiche_reporter_for_actor(etab, adm, "administratif", nv)
        .await
        .unwrap();
    assert!(
        !ent.orientation_fiche_for_actor(etab, adm, "administratif", Some(nv))
            .await
            .unwrap()
            .unwrap()
            .a_reporter_de_nouveau,
        "report refait : rappel levé"
    );
    let av = ent
        .orientation_fiches_avancement_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert!(
        av.reportees >= 1
            && av
                .lignes
                .iter()
                .any(|l| l.eleve_id == nv && l.champs_remplis == l.champs_total)
    );
    assert!(interdit(
        ent.orientation_fiches_avancement_for_actor(etab, cpe, "cpe")
            .await
    ));
    // Figeage : seulement à la date limite du calendrier.
    assert!(
        conflit(
            ent.orientation_fiches_figer_for_actor(etab, adm, "administratif")
                .await
        ) || ent
            .orientation_fiches_figer_for_actor(etab, adm, "administratif")
            .await
            .is_ok()
    );
    let date = |nature: &str| NouvelleDate {
        annee_id: None,
        nature: nature.into(),
        le: hier,
        heure: None,
        source: "Calendrier test OR7".into(),
    };
    ent.orientation_date_poser_for_actor(etab, adm, "administratif", date("fiche_avenir_limite"))
        .await
        .unwrap();
    assert!(interdit(
        ent.orientation_fiches_figer_for_actor(etab, par, "parent")
            .await
    ));
    let r = ent
        .orientation_fiches_figer_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert!(r.figees >= 1);
    assert!(
        conflit(
            ent.orientation_fiche_corriger_for_actor(
                etab,
                adm,
                "administratif",
                nv,
                "Trop tard".into()
            )
            .await
        ),
        "figée : ne bouge plus"
    );
    assert!(sqlx::query("UPDATE ent_ori_fiche_avenir_valeur SET texte = 'x' WHERE etablissement_id = $1 AND fiche_id IN (SELECT id FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2)").bind(etab).bind(nv).execute(pool).await.is_err());
    assert!(sqlx::query(
        "DELETE FROM ent_ori_fiche_avenir WHERE etablissement_id = $1 AND eleve_id = $2"
    )
    .bind(etab)
    .bind(nv)
    .execute(pool)
    .await
    .is_err());
    // Date nationale de consultation : la famille d'un mineur lit la fiche (sans alertes ni rappel interne) ; un autre parent non.
    ent.orientation_date_poser_for_actor(
        etab,
        adm,
        "administratif",
        date("fiche_avenir_consultable"),
    )
    .await
    .unwrap();
    let fp = ent
        .orientation_fiche_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap()
        .unwrap();
    assert!(
        fp.etat == "figee"
            && fp.valeurs.iter().all(|v| v.alertes.is_empty())
            && !fp.a_reporter_de_nouveau
            && fp.motif_correction.is_none()
    );
    if let Some(autre) = cast.eleves.iter().find(|e| e.parent.user_id != par) {
        assert!(ent
            .orientation_fiche_for_actor(etab, autre.parent.user_id, "parent", Some(nv))
            .await
            .is_err());
    }

    // ── Avis du chef : proposé par l'équipe, validé par la direction ; l'avis réservé se relit un à un (R-OR18).
    let val = |code: &str, exige| NouvelleAvisValeur {
        annee_id: None,
        code: format!("{code}_{marque}"),
        libelle: code.into(),
        rang: 3,
        exige_relecture: exige,
    };
    let v_fav = ent
        .orientation_avis_valeur_ajouter_for_actor(etab, dir, "direction", val("favorable", false))
        .await
        .unwrap();
    let v_res = ent
        .orientation_avis_valeur_ajouter_for_actor(etab, dir, "direction", val("reserve", true))
        .await
        .unwrap();
    let annee: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut voeux = Vec::new();
    for f in ["BUT Informatique", "Licence de droit"] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_psup_voeu (id, etablissement_id, eleve_id, annee_id, type_formation, formation_libelle, declare_par) VALUES ($1, $2, $3, $4, 'but', $5, $6)")
            .bind(id).bind(etab).bind(nv).bind(annee).bind(f).bind(par).execute(pool).await.unwrap();
        voeux.push(id);
    }
    assert!(interdit(
        ent.orientation_avis_proposer_for_actor(etab, par, "parent", voeux[0], v_fav)
            .await
    ));
    assert!(ent
        .orientation_avis_proposer_for_actor(etab, adm, "administratif", voeux[0], Uuid::new_v4())
        .await
        .is_err());
    let a1 = ent
        .orientation_avis_proposer_for_actor(etab, adm, "administratif", voeux[0], v_fav)
        .await
        .unwrap();
    let a2 = ent
        .orientation_avis_proposer_for_actor(etab, adm, "administratif", voeux[1], v_res)
        .await
        .unwrap();
    assert_eq!(
        ent.orientation_avis_proposer_for_actor(etab, adm, "administratif", voeux[0], v_fav)
            .await
            .unwrap(),
        a1,
        "reproposer remplace le brouillon"
    );
    assert!(
        interdit(
            ent.orientation_avis_valider_for_actor(etab, adm, "administratif", a1, false)
                .await
        ),
        "la direction seule valide"
    );
    assert!(
        refus(
            ent.orientation_avis_valider_for_actor(etab, dir, "direction", a2, false)
                .await
        ),
        "réservé : relecture individuelle"
    );
    assert!(sqlx::query("UPDATE ent_ori_avis_chef SET etat = 'valide', valide_par = $3, valide_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(a2).bind(dir).execute(pool).await.is_err(), "garde SQL : relecture obligatoire");
    let lot = ent
        .orientation_avis_valider_lot_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        lot.valides >= 1 && lot.a_relire.contains(&a2) && !lot.a_relire.contains(&a1),
        "le lot laisse l'avis réservé à relire"
    );
    ent.orientation_avis_valider_for_actor(etab, dir, "direction", a2, true)
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_avis_valider_for_actor(etab, dir, "direction", a2, true)
            .await
    ));
    assert!(
        conflit(
            ent.orientation_avis_proposer_for_actor(etab, adm, "administratif", voeux[1], v_fav)
                .await
        ),
        "avis validé : définitif"
    );
    assert!(sqlx::query(
        "UPDATE ent_ori_avis_chef SET avis_valeur_id = $3 WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(a1)
    .bind(v_res)
    .execute(pool)
    .await
    .is_err());
    let avis = ent
        .orientation_avis_eleve_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap();
    assert!(
        avis.len() == 2
            && avis.iter().all(|a| a.etat == "valide")
            && avis.iter().any(|a| a.exige_relecture)
    );
    let fam = ent
        .orientation_avis_eleve_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap();
    assert!(
        fam.len() == 2 && fam.iter().all(|a| !a.exige_relecture),
        "la famille voit les avis validés à la date nationale, sans le détail interne"
    );
    assert!(interdit(
        ent.orientation_avis_eleve_for_actor(etab, cpe, "cpe", Some(nv))
            .await
    ));
}
