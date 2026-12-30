//! Paquet L4 : calendrier officiel par fichier, référentiels globaux, maquette et dotation, exports.

use crate::maquette::{DotationSaisie, MaquetteSaisie};
use crate::structure_offre::OffreSaisie;
use crate::tests_d022_bis::labo;
use crate::tests_structure_s3::{acteur_de, etab_avec_annee};
use chrono::NaiveDate;
use uuid::Uuid;

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

const ICS: &str = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20261017\nDTEND;VALUE=DATE:20261102\nSUMMARY:Vacances de la Toussaint\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20270703\nSUMMARY:Début des Vacances d'Été\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20301017\nDTEND;VALUE=DATE:20301102\nSUMMARY:Vacances de la Toussaint\nEND:VEVENT\nEND:VCALENDAR\n";

#[tokio::test]
async fn calendrier_officiel_depuis_le_fichier() {
    let Some((ent, c)) = labo().await else { return };
    let m = etab_avec_annee(&ent, "2026-2027", d(2026, 9, 1), d(2027, 8, 31), false).await;
    let dir = acteur_de(m.etab, &c.direction);
    let apercu = ent
        .structure_calendrier_importer_ics(&dir, m.annee, ICS, true)
        .await
        .unwrap();
    assert_eq!(apercu.ajoutees, 2);
    assert!(!apercu.ecrit);
    let r = ent
        .structure_calendrier_importer_ics(&dir, m.annee, ICS, false)
        .await
        .unwrap();
    assert!(r.ecrit);
    let evs = ent
        .structure_calendrier_evenements(&dir, m.annee, None, false)
        .await
        .unwrap();
    assert_eq!(evs.len(), 2);
    assert!(evs.iter().all(|e| e.origine == "import"));
    assert_eq!(evs[1].au, d(2027, 8, 31));
    let encore = ent
        .structure_calendrier_importer_ics(&dir, m.annee, ICS, false)
        .await
        .unwrap();
    assert_eq!(encore.ajoutees, 0);
    // Les mêmes vacances sous un autre nom (saisies ou adoptées) ne sont pas doublées.
    let renomme = ICS.replace("Vacances de la Toussaint", "Vacances d'automne");
    let autre = ent
        .structure_calendrier_importer_ics(&dir, m.annee, &renomme, true)
        .await
        .unwrap();
    assert_eq!(autre.ajoutees, 0);
    let prof = acteur_de(m.etab, &c.prof);
    assert!(ent
        .structure_calendrier_importer_ics(&prof, m.annee, ICS, false)
        .await
        .is_err());
}

#[tokio::test]
async fn maquette_dotation_et_exports() {
    let Some((ent, c)) = labo().await else { return };
    let m = etab_avec_annee(&ent, "2026-2027", d(2026, 9, 1), d(2027, 8, 31), false).await;
    let dir = acteur_de(m.etab, &c.direction);
    let niveau = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,'6E','Sixième')")
        .bind(niveau)
        .bind(m.etab)
        .execute(ent.pool())
        .await
        .unwrap();
    for code in ["6A", "6B"] {
        sqlx::query(
            "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau_id)
             VALUES ($1,$2,$3,$4,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(m.etab)
        .bind(m.annee)
        .bind(code)
        .bind(niveau)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    let offre = ent
        .structure_offre_creer(
            &dir,
            OffreSaisie {
                annee_id: m.annee,
                code: "MATHS6".into(),
                libelle: "Mathématiques".into(),
                matiere_id: None,
                modalite: "commun".into(),
                code_modalite_election: None,
                admission: None,
                hors_contrat: false,
                capacite: None,
                ouvert_aux_voeux: false,
                public_type: Some("classe".into()),
                date_limite_choix: None,
                ordre: None,
                niveau_ids: vec![niveau],
                mef_ids: vec![],
            },
        )
        .await
        .unwrap()
        .id;
    let saisie = |h: f64| MaquetteSaisie {
        annee_id: m.annee,
        offre_id: offre,
        niveau_id: Some(niveau),
        heures_eleve: h,
        heures_dedoublement: 0.0,
    };
    ent.structure_maquette_definir(&dir, saisie(4.0))
        .await
        .unwrap();
    // La même ligne saisie de nouveau remplace la précédente.
    ent.structure_maquette_definir(&dir, saisie(4.5))
        .await
        .unwrap();
    ent.structure_dotation_ajouter(
        &dir,
        DotationSaisie {
            annee_id: m.annee,
            nature: "heures_poste".into(),
            heures: 8.0,
            source: Some("Rectorat".into()),
            notifiee_le: None,
        },
    )
    .await
    .unwrap();
    let t = ent.structure_heures(&dir, m.annee).await.unwrap();
    assert_eq!(t.maquette.len(), 1);
    assert_eq!(t.maquette[0].structures, 2);
    assert!((t.besoin_total - 9.0).abs() < 1e-9 && (t.ecart + 1.0).abs() < 1e-9);
    // Une ligne « tous les niveaux » ne recompte pas les classes du niveau qui a sa propre ligne.
    ent.structure_maquette_definir(
        &dir,
        MaquetteSaisie {
            niveau_id: None,
            ..saisie(3.0)
        },
    )
    .await
    .unwrap();
    let t = ent.structure_heures(&dir, m.annee).await.unwrap();
    assert!((t.besoin_total - 9.0).abs() < 1e-9, "{}", t.besoin_total);
    ent.structure_dotation_annuler(&dir, t.dotation[0].id)
        .await
        .unwrap();
    assert!(ent
        .structure_heures(&dir, m.annee)
        .await
        .unwrap()
        .dotation
        .is_empty());
    let classes = ent
        .structure_export_csv(&dir, m.annee, "classes")
        .await
        .unwrap();
    assert!(classes.contains("6A;6A;Sixième;0"), "{classes}");
    for quoi in ["groupes", "cours", "salles"] {
        ent.structure_export_csv(&dir, m.annee, quoi).await.unwrap();
    }
    assert!(ent
        .structure_export_csv(&dir, m.annee, "eleves")
        .await
        .is_err());
    let prof = acteur_de(m.etab, &c.prof);
    assert!(ent
        .structure_maquette_definir(&prof, saisie(2.0))
        .await
        .is_err());
}

#[tokio::test]
async fn referentiels_globaux_charges_et_recherches() {
    let Some((ent, _)) = labo().await else { return };
    let n = Uuid::new_v4().simple().to_string()[..6].to_string();
    let communes =
        format!("TYPECOM,COM,LIBELLE\nCOM,99901,Évry-{n}\nARM,99902,Évry-{n} quartier\n");
    assert_eq!(
        ent.referentiel_communes_charger(&communes, "2026", "essai")
            .await
            .unwrap(),
        1
    );
    let trouve = ent
        .referentiel_communes(&format!("evry-{n}"))
        .await
        .unwrap();
    assert_eq!(trouve.len(), 1);
    assert!(ent.referentiel_communes("e").await.unwrap().is_empty());
    ent.referentiel_pays_charger(&format!("COG,LIBCOG\n99999,Zz{n}\n"), "2026", "essai")
        .await
        .unwrap();
    assert_eq!(
        ent.referentiel_pays(&format!("zz{n}")).await.unwrap().len(),
        1
    );
    let ban = format!(
        "numero;rep;nom_voie;code_postal;code_insee;nom_commune\n12;bis;Rue des {n};99000;99901;Évry\n4;;Rue des {n};99000;99901;Évry\n"
    );
    assert_eq!(
        ent.referentiel_adresses_charger(&ban, "2026-12", "essai")
            .await
            .unwrap(),
        2
    );
    let r = ent
        .referentiel_adresses(&format!("12 bis rue des {n}"), Some("99000"))
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].numero, "12 bis");
    assert_eq!(
        ent.referentiel_adresses(&format!("rue des {n}"), None)
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(ent.referentiel_versions().await.unwrap().len() >= 3);
}
