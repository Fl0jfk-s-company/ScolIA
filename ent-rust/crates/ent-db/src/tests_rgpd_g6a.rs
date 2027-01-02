//! Socle 27, palier G6a : gels, échéances, conservation intermédiaire. Base exigée sous `CI` ou
//! `ENT_EXIGER_BASE` (RG-D03).

use super::*;
use crate::conservation_moteur::{FaitGenerateur, GelSaisie, GelSysteme, MotifGel};
use chrono::{Months, NaiveDate};
use sqlx::Row;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {
        })
        .await,
    )
}

const DIR: &str = "direction";
const CAT: &str = "vs.appel";

async fn jour(ent: &PgEnt, etab: Uuid) -> NaiveDate {
    ent.aujourdhui_etablissement(etab).await.expect("jour")
}

fn gel(objet: Uuid, revue: NaiveDate) -> GelSaisie {
    GelSaisie {
        objet_type: "eleve".into(),
        objet_id: objet,
        motif: MotifGel::Contentieux,
        reference_id: None,
        note: Some("recours devant le tribunal administratif".into()),
        revue_le: revue,
    }
}

async fn compte(ent: &PgEnt, table: &str, etab: Uuid, where_: &str) -> i64 {
    sqlx::query(&format!(
        "SELECT count(*) AS n FROM {table} WHERE etablissement_id = $1 {where_}"
    ))
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .expect("compte")
    .get("n")
}

#[tokio::test]
async fn g6a_gel_pose_leve_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = jour(&ent, etab).await;
    let revue = j + chrono::Days::new(90);
    let objet = Uuid::new_v4();

    // Droits : le professeur ne gèle rien.
    assert!(ent
        .conservation_geler(etab, cast.prof.user_id, "prof", gel(objet, revue))
        .await
        .is_err());
    // Revue passée ou trop lointaine, note trop courte, motif posé par le système : refus.
    assert!(ent
        .conservation_geler(etab, dir, DIR, gel(objet, j))
        .await
        .is_err());
    assert!(ent
        .conservation_geler(
            etab,
            dir,
            DIR,
            gel(objet, j.checked_add_months(Months::new(61)).unwrap())
        )
        .await
        .is_err());
    let mut court = gel(objet, revue);
    court.note = Some("x".into());
    assert!(ent.conservation_geler(etab, dir, DIR, court).await.is_err());
    let mut droit = gel(objet, revue);
    droit.motif = MotifGel::DemandeDroit;
    assert!(ent.conservation_geler(etab, dir, DIR, droit).await.is_err());
    assert!(!ent.objet_gele(etab, "eleve", objet).await.unwrap());

    // Pose, idempotente.
    let g = ent
        .conservation_geler(etab, dir, DIR, gel(objet, revue))
        .await
        .expect("pose");
    let g2 = ent
        .conservation_geler(etab, dir, DIR, gel(objet, revue))
        .await
        .expect("rejeu");
    assert_eq!(g.id, g2.id);
    assert!(ent.objet_gele(etab, "eleve", objet).await.unwrap());
    assert!(!ent.objet_gele(etab, "eleve", Uuid::new_v4()).await.unwrap());

    // Prolonger la revue.
    let g3 = ent
        .conservation_prolonger_revue(etab, dir, DIR, g.id, revue + chrono::Days::new(30))
        .await
        .expect("prolonge");
    assert_eq!(g3.revue_le, revue + chrono::Days::new(30));
    assert!(ent
        .conservation_prolonger_revue(etab, dir, DIR, g.id, j)
        .await
        .is_err());

    // Levée : motif exigé ; le gel levé reste en base ; on ne rouvre pas.
    assert!(ent
        .conservation_lever_gel(etab, dir, DIR, g.id, "x")
        .await
        .is_err());
    ent.conservation_lever_gel(etab, dir, DIR, g.id, "décision du tribunal rendue")
        .await
        .expect("lève");
    assert!(!ent.objet_gele(etab, "eleve", objet).await.unwrap());
    assert!(ent
        .conservation_lever_gel(etab, dir, DIR, g.id, "encore une fois")
        .await
        .is_err());
    let tous = ent.conservation_gels(etab, dir, DIR, false).await.unwrap();
    let l = tous
        .iter()
        .find(|x| x.id == g.id)
        .expect("gel levé conservé");
    assert!(l.leve_le.is_some());
    assert!(ent
        .conservation_gels(etab, dir, DIR, true)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != g.id));

    // Journal : pose, revue_prolongee, leve — en ajout seul ; le gel ne se supprime ni ne se rouvre.
    let n = compte(
        &ent,
        "cons_gel_journal",
        etab,
        &format!("AND gel_id = '{}'", g.id),
    )
    .await;
    assert_eq!(n, 3);
    assert!(
        sqlx::query("DELETE FROM cons_gel_journal WHERE gel_id = $1")
            .bind(g.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE cons_gel_journal SET evenement = 'pose' WHERE gel_id = $1")
            .bind(g.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM cons_gel WHERE id = $1")
        .bind(g.id)
        .execute(ent.pool())
        .await
        .is_err());
    assert!(sqlx::query("UPDATE cons_gel SET leve_le = NULL, leve_origine = NULL, leve_par_compte_id = NULL, leve_motif = NULL WHERE id = $1")
        .bind(g.id).execute(ent.pool()).await.is_err());
}

#[tokio::test]
async fn g6a_gel_systeme_demande_ouverte_et_reference() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = jour(&ent, etab).await;
    let revue = j + chrono::Days::new(60);
    let objet = Uuid::new_v4();
    let (d1, d2) = (Uuid::new_v4(), Uuid::new_v4());
    let sys = |r| GelSysteme {
        objet_type: "eleve".into(),
        objet_id: objet,
        motif: MotifGel::DemandeDroit,
        reference_id: Some(r),
        revue_le: revue,
    };
    assert!(ent.conservation_geler_systeme(etab, sys(d1)).await.unwrap());
    assert!(
        !ent.conservation_geler_systeme(etab, sys(d1)).await.unwrap(),
        "rejeu sans doublon"
    );
    assert!(ent.conservation_geler_systeme(etab, sys(d2)).await.unwrap());
    let manuel = ent
        .conservation_geler(etab, dir, DIR, gel(objet, revue))
        .await
        .unwrap();

    // Une personne ne lève pas à la main le gel d'une demande ouverte (R-RG19).
    let gels = ent.conservation_gels(etab, dir, DIR, true).await.unwrap();
    let g_demande = gels
        .iter()
        .find(|g| g.reference_id == Some(d1))
        .expect("gel de demande");
    assert!(ent
        .conservation_lever_gel(etab, dir, DIR, g_demande.id, "on lève quand même")
        .await
        .is_err());

    // La clôture de la demande 1 ne lève que son gel.
    assert_eq!(
        ent.conservation_lever_gels_de_reference(etab, MotifGel::DemandeDroit, d1, "demande close")
            .await
            .unwrap(),
        1
    );
    assert!(
        ent.objet_gele(etab, "eleve", objet).await.unwrap(),
        "d2 et le contentieux subsistent"
    );
    ent.conservation_lever_gels_de_reference(etab, MotifGel::DemandeDroit, d2, "demande close")
        .await
        .unwrap();
    assert!(
        ent.objet_gele(etab, "eleve", objet).await.unwrap(),
        "le gel manuel subsiste"
    );
    ent.conservation_lever_gel(etab, dir, DIR, manuel.id, "contentieux terminé")
        .await
        .unwrap();
    assert!(!ent.objet_gele(etab, "eleve", objet).await.unwrap());
}

#[tokio::test]
async fn g6a_rappel_de_revue_une_fois_par_echeance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = jour(&ent, etab).await;
    let revue = j + chrono::Days::new(10);
    let g = ent
        .conservation_geler(etab, dir, DIR, gel(Uuid::new_v4(), revue))
        .await
        .unwrap();
    assert!(ent
        .conservation_gels_a_revoir(etab, j)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != g.id));
    let apres = revue + chrono::Days::new(1);
    assert!(ent
        .conservation_gels_a_revoir(etab, apres)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == g.id));
    ent.conservation_gels_a_revoir(etab, apres).await.unwrap();
    let rappels = compte(
        &ent,
        "cons_gel_journal",
        etab,
        &format!("AND gel_id = '{}' AND evenement = 'rappel_revue'", g.id),
    )
    .await;
    assert_eq!(rappels, 1, "un rappel par échéance de revue");
    // Le passage de fond prévient les personnes qui posent les gels (RGP-274).
    let midi = apres.and_hms_opt(12, 0, 0).unwrap().and_utc();
    assert!(ent.conservation_rappeler_gels(etab, midi).await.unwrap());
    // Prolonger rouvre le rappel pour la nouvelle échéance.
    ent.conservation_prolonger_revue(etab, dir, DIR, g.id, revue + chrono::Days::new(20))
        .await
        .unwrap();
    let t = ent
        .conservation_tableau(etab, dir, DIR, apres)
        .await
        .unwrap();
    assert!(t.gels_ouverts >= 1);
}

#[tokio::test]
async fn g6a_echeances_intermediaire_et_retour() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = jour(&ent, etab).await;
    let objet = Uuid::new_v4();
    let fait = j.checked_sub_months(Months::new(24)).unwrap();
    let f = || FaitGenerateur {
        categorie: CAT.into(),
        objet_type: "eleve".into(),
        objet_id: objet,
        le: fait,
        eleve_id: None,
    };

    // Sans règle validée (R-RG1) : aucune échéance.
    assert!(ent
        .conservation_enregistrer_fait(etab, f())
        .await
        .unwrap()
        .is_none());
    assert!(ent
        .conservation_enregistrer_fait(
            etab,
            FaitGenerateur {
                categorie: "inconnue.x".into(),
                ..f()
            }
        )
        .await
        .is_err());

    // Le DPO valide la règle.
    ent.charger_catalogue_conservation(etab, dir, DIR)
        .await
        .unwrap();
    let (dpo, role) = crate::tests_rgpd_g1::donner_role_dpo(&ent, &cast).await;
    ent.valider_regle_conservation(etab, dpo, role, CAT)
        .await
        .expect("validation");

    let e = ent
        .conservation_enregistrer_fait(etab, f())
        .await
        .unwrap()
        .expect("échéance");
    assert_eq!(e.etat, "actif");
    assert_eq!(
        e.intermediaire_le,
        Some(fait.checked_add_months(Months::new(12)).unwrap())
    );
    assert_eq!(
        e.sort_le,
        Some(fait.checked_add_months(Months::new(132)).unwrap())
    );
    // Idempotent : un autre fait n'écrase pas l'échéance (R-RG39).
    let autre = FaitGenerateur { le: j, ..f() };
    let e2 = ent
        .conservation_enregistrer_fait(etab, autre)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(e2.fait_generateur_le, fait);

    // L'utilité courante est échue : passage en intermédiaire, rejoué sans effet.
    assert!(!ent
        .objet_en_intermediaire(etab, "eleve", objet)
        .await
        .unwrap());
    let cr = ent
        .conservation_passer_en_intermediaire(etab, j)
        .await
        .unwrap();
    assert!(cr.passes >= 1);
    assert!(ent
        .objet_en_intermediaire(etab, "eleve", objet)
        .await
        .unwrap());
    let cr2 = ent
        .conservation_passer_en_intermediaire(etab, j)
        .await
        .unwrap();
    assert_eq!(cr2.passes, 0);
    assert!(compte(&ent, "cons_execution", etab, "AND nature = 'intermediaire'").await >= 2);

    // Lecture : droit exigé ; le professeur est refusé.
    assert!(ent
        .conservation_lire_intermediaire(etab, cast.prof.user_id, "prof", None)
        .await
        .is_err());
    let lus = ent
        .conservation_lire_intermediaire(etab, dir, DIR, Some(CAT))
        .await
        .unwrap();
    assert!(lus.iter().any(|v| v.objet_id == objet));

    // Tableau : volumes et échéances à douze mois ; catégories non validées comptées.
    let t = ent.conservation_tableau(etab, dir, DIR, j).await.unwrap();
    assert!(t
        .volumes
        .iter()
        .any(|v| v.categorie == CAT && v.intermediaires >= 1));
    assert!(t.categories_non_validees < crate::conservation::CATALOGUE.len() as i64);

    // La liste de l'écran (RGP-275) nomme l'élève et sa catégorie.
    let page = ent.conservation_intermediaire_page(etab, dir, DIR).await.unwrap();
    assert!(page.iter().any(|d| d.objet_id == objet && d.categorie == CAT && !d.categorie_libelle.is_empty()));
    assert!(ent.conservation_intermediaire_page(etab, cast.prof.user_id, "prof").await.is_err());

    // Retour à l'utilité courante : motif exigé, droit exigé, ligne fermée.
    assert!(ent
        .conservation_rendre_a_utilite_courante(
            etab,
            cast.prof.user_id,
            "prof",
            CAT,
            "eleve",
            objet,
            "retour de l'élève"
        )
        .await
        .is_err());
    assert!(ent
        .conservation_rendre_a_utilite_courante(etab, dir, DIR, CAT, "eleve", objet, "x")
        .await
        .is_err());
    ent.conservation_rendre_a_utilite_courante(
        etab,
        dir,
        DIR,
        CAT,
        "eleve",
        objet,
        "retour de l'élève",
    )
    .await
    .unwrap();
    assert!(!ent
        .objet_en_intermediaire(etab, "eleve", objet)
        .await
        .unwrap());
    assert!(ent
        .conservation_rendre_a_utilite_courante(
            etab,
            dir,
            DIR,
            CAT,
            "eleve",
            objet,
            "deuxième fois"
        )
        .await
        .is_err());
    // L'objet rendu n'est pas repassé en intermédiaire par la passe suivante.
    ent.conservation_passer_en_intermediaire(etab, j)
        .await
        .unwrap();
    assert!(!ent
        .objet_en_intermediaire(etab, "eleve", objet)
        .await
        .unwrap());
}

/// G6b : une demande de droit ouverte gèle son sujet ; sa clôture lève son gel et seulement le sien.
#[tokio::test]
async fn g6b_gels_suivent_les_demandes_de_droit() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = jour(&ent, etab).await;
    let v = ent
        .droits_saisir_au_guichet(
            etab,
            dir,
            DIR,
            crate::droits_demandes::SaisieDemande {
                canal: "courrier",
                recue_le: j,
                demandeur_compte_id: None,
                demandeur_personne_id: None,
                demandeur_nom_saisi: Some("Famille Granger"),
                demandeur_contact: Some("courrier postal"),
                qualite: "soi_meme",
                sujet_type: "eleve",
                sujet_id: Some(cast.eleve_lea_id),
                sujet_nom_saisi: None,
                droits: &["acces"],
                perimetre_texte: Some("tout le dossier scolaire"),
                perimetre_du: None,
                perimetre_au: None,
            },
        )
        .await
        .expect("saisie");
    let manuel = ent
        .conservation_geler(
            etab,
            dir,
            DIR,
            gel(cast.eleve_lea_id, j + chrono::Days::new(40)),
        )
        .await
        .unwrap();
    let cr = ent
        .conservation_synchroniser_gels_demandes(etab, j)
        .await
        .unwrap();
    assert!(cr.poses >= 1);
    assert!(ent
        .objet_gele(etab, "eleve", cast.eleve_lea_id)
        .await
        .unwrap());
    let cr2 = ent
        .conservation_synchroniser_gels_demandes(etab, j)
        .await
        .unwrap();
    assert_eq!(cr2.poses, 0, "idempotent");
    assert_eq!(cr2.leves, 0);

    // La demande est refusée : son gel tombe, le contentieux manuel reste.
    sqlx::query(
        "UPDATE rgp_demande SET etat = 'refusee', refus_motif = 'demande manifestement infondée',
                close_le = now(), close_par_compte_id = $2 WHERE id = $1",
    )
    .bind(v.id)
    .bind(dir)
    .execute(ent.pool())
    .await
    .expect("refus");
    let cr3 = ent
        .conservation_synchroniser_gels_demandes(etab, j)
        .await
        .unwrap();
    assert_eq!(cr3.leves, 1);
    assert!(
        ent.objet_gele(etab, "eleve", cast.eleve_lea_id)
            .await
            .unwrap(),
        "le gel manuel subsiste"
    );
    ent.conservation_lever_gel(etab, dir, DIR, manuel.id, "contentieux terminé")
        .await
        .unwrap();
    assert!(!ent
        .objet_gele(etab, "eleve", cast.eleve_lea_id)
        .await
        .unwrap());
}

#[tokio::test]
async fn g6b_faits_en_lot_comptent_les_categories_sans_regle() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let j = jour(&ent, etab).await;
    let mk = |cat: &str| FaitGenerateur {
        categorie: cat.into(),
        objet_type: "eleve".into(),
        objet_id: Uuid::new_v4(),
        le: j,
        eleve_id: None,
    };
    let cr = ent
        .conservation_enregistrer_faits(
            etab,
            vec![mk("vs.appel"), mk("vs.appel"), mk("scol.registre")],
        )
        .await
        .unwrap();
    assert_eq!(cr.enregistres + cr.sans_regle_validee, 3);
    assert!(ent
        .conservation_enregistrer_faits(etab, vec![mk("inconnue.x")])
        .await
        .is_err());
}
