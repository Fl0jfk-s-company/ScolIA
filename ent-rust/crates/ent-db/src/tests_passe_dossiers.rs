//! Un élève à confidentialité renforcée reste hors des listes, recherches et fichiers de qui ne voit pas sa fiche :
//! apprentissage, journal des envois, reprises de fichiers, déclaration dictée, suivi d'accompagnement (feature `labo`).

use super::*;
use crate::eleve_confidentialite::PoserConfidentialite;
use crate::ntf::pilotage::FiltreJournal;
use crate::ntf::retours::Rappel;
use crate::tests_paie_rh1::donner;
use chrono::{Datelike, Duration, Utc};
use uuid::Uuid;

const ROLE: &str = "administratif";

async fn decor(droits: &[&str]) -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    donner(
        &ent,
        cast.etablissement_id,
        cast.administratif.user_id,
        droits,
    )
    .await;
    Some((ent, cast))
}

async fn proteger(ent: &PgEnt, cast: &LaboCast, eleve: Uuid) {
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: cast.etablissement_id,
            eleve_id: eleve,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: None,
            au: None,
            acteur: cast.direction.user_id,
        },
        Utc::now(),
    )
    .await
    .unwrap();
}

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

#[tokio::test]
async fn apprentissage_d_un_eleve_protege() {
    let Some((ent, cast)) = decor(&["apprentissage.contrats", "apprentissage.livret"]).await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.direction.user_id,
    );
    donner(
        &ent,
        etab,
        dir,
        &["apprentissage.contrats", "apprentissage.livret"],
    )
    .await;
    let contrat = crate::tests_cfa::contrat(&ent, etab, dir, "scolia", "BTS-X").await;
    let eleve: Uuid =
        sqlx::query_scalar("SELECT eleve_id FROM ent_apprentissage_contrat WHERE id = $1")
            .bind(contrat)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let annee = ent.aujourdhui_etablissement(etab).await.unwrap().year() - 1;
    let alerte = ent
        .alerte_signaler(etab, adm, ROLE, contrat, "difficulte", "Retards en centre")
        .await
        .unwrap();
    assert!(ent
        .contrats_suivis(etab, adm, ROLE)
        .await
        .unwrap()
        .iter()
        .any(|c| c.id == contrat));
    assert!(ent.recaps_contrat(etab, adm, ROLE, contrat).await.is_ok());
    assert!(ent
        .export_sifa(etab, adm, ROLE, annee)
        .await
        .unwrap()
        .contains("Cfa"));

    proteger(&ent, &cast, eleve).await;
    assert!(ent
        .contrats_suivis(etab, adm, ROLE)
        .await
        .unwrap()
        .iter()
        .all(|c| c.id != contrat));
    assert!(ent
        .alertes_ouvertes(etab, adm, ROLE)
        .await
        .unwrap()
        .iter()
        .all(|a| a.contrat_id != contrat));
    let lundi = {
        let j = ent.aujourdhui_etablissement(etab).await.unwrap() - Duration::days(14);
        j - Duration::days(i64::from(j.weekday().num_days_from_monday()))
    };
    assert!(introuvable(
        ent.recaps_contrat(etab, adm, ROLE, contrat).await
    ));
    assert!(introuvable(
        ent.recap_preparer(etab, adm, ROLE, contrat, lundi).await
    ));
    assert!(introuvable(
        ent.contrat_lire(etab, adm, ROLE, contrat).await.map(|_| ())
    ));
    assert!(introuvable(
        ent.livret_du_contrat(etab, adm, ROLE, contrat, false)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.visites_du_contrat(etab, adm, ROLE, contrat)
            .await
            .map(|_| ())
    ));
    // Les gestes suivent la même règle que la lecture, y compris à partir d'une pièce du contrat.
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    assert!(introuvable(
        ent.contacts_employeur(etab, adm, ROLE, contrat)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.contrat_terminer(etab, adm, ROLE, contrat, jour).await
    ));
    assert!(introuvable(
        ent.alerte_traiter(etab, adm, ROLE, alerte, "Vu").await
    ));
    ent.alerte_traiter(etab, dir, "direction", alerte, "Vu")
        .await
        .unwrap();
    // Le fichier officiel ne part pas incomplet : la direction l'établit, et l'export est tracé.
    assert!(matches!(
        ent.export_sifa(etab, adm, ROLE, annee).await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(ent
        .export_sifa(etab, dir, "direction", annee)
        .await
        .unwrap()
        .contains("Cfa"));
    assert!(ent
        .contrats_suivis(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|c| c.id == contrat));
}

#[tokio::test]
async fn journal_des_envois_et_sms_recus() {
    let Some((ent, cast)) = decor(&["notifications.gerer", "notifications.avis_voir"]).await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm) = (cast.etablissement_id, cast.administratif.user_id);
    let personne = Uuid::new_v4();
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1,$2,'Envoi','Camille')")
        .bind(personne)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_personne_coordonnee (id, etablissement_id, personne_id, type, valeur, du) VALUES ($1,$2,$3,'mobile','+33698765432','2020-01-01')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(personne)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien) VALUES ($1,$2,$3,$4,'autre')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(personne)
        .execute(pool)
        .await
        .unwrap();
    let sms = Rappel::SmsRecu {
        reference: "in-dossier",
        expediteur: "+33698765432",
        texte: "Harry est chez moi",
    };
    ent.ntf_appliquer_rappel(etab, sms).await.unwrap();
    let filtre = FiltreJournal {
        eleve_id: Some(cast.eleve_lea_id),
        ..Default::default()
    };
    assert!(ent
        .ntf_journal_for_actor(etab, adm, ROLE, filtre.clone())
        .await
        .is_ok());
    let vu = ent
        .ntf_sms_entrants_for_actor(etab, adm, ROLE)
        .await
        .unwrap();
    assert_eq!(
        (vu[0].personne_id, vu[0].texte.as_str()),
        (Some(personne), "Harry est chez moi")
    );

    proteger(&ent, &cast, cast.eleve_lea_id).await;
    assert!(introuvable(
        ent.ntf_journal_for_actor(etab, adm, ROLE, filtre.clone())
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.ntf_preuve_for_actor(etab, adm, ROLE, filtre)
            .await
            .map(|_| ())
    ));
    let vu = ent
        .ntf_sms_entrants_for_actor(etab, adm, ROLE)
        .await
        .unwrap();
    assert_eq!((vu.len(), vu[0].personne_id), (1, None));
    assert!(
        !vu[0].texte.contains("Harry") && vu[0].expediteur.is_empty(),
        "{vu:?}"
    );
    let dir = ent
        .ntf_sms_entrants_for_actor(etab, cast.direction.user_id, "direction")
        .await
        .unwrap();
    assert_eq!(dir[0].texte, "Harry est chez moi");
}

#[tokio::test]
async fn reprise_d_absences_et_suivi_d_accompagnement() {
    let Some((ent, cast)) = decor(&["imports.appliquer", "accompagnement.gerer"]).await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, lea) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let (nom, prenom): (String, String) =
        sqlx::query_as("SELECT nom, prenom FROM ent_eleve WHERE id = $1")
            .bind(lea)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    sqlx::query("UPDATE ent_eleve SET ine = '987654321ZZ' WHERE id = $1")
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let contenu = format!("Nom;Prénom;Date de naissance;INE;Date;Type;Motif\n{nom};{prenom};;987654321ZZ;07/10/2025;ABS;\n");
    let d = ent_types::reprise_fichiers::domaine("absences").unwrap();
    let t = crate::reprise_fichiers::lire_tableau(&contenu).unwrap();
    let r = ent
        .reprise_essai_for_actor(
            etab,
            adm,
            ROLE,
            &ent_types::reprise_fichiers::EssaiBody {
                domaine: "absences".into(),
                source: "charlemagne".into(),
                nom_fichier: "fictif.csv".into(),
                contenu,
                correspondance: ent_types::reprise_fichiers::Correspondance {
                    colonnes: crate::reprise_fichiers::proposer_colonnes(d, &t.titres),
                    valeurs: vec![],
                },
                nom_seul_accepte: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.lot.pretes, 1, "{:?}", r.lignes);
    sqlx::query("INSERT INTO ent_eleve_dispositif (id, etablissement_id, eleve_id, kind, date_debut) VALUES ($1,$2,$3,'pps',ent_aujourdhui_etab($2) - 100)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let lot = r.lot.id;
    assert_eq!(
        ent.reprise_lignes_for_actor(etab, adm, ROLE, lot, 0)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.reprise_comparer_absences_for_actor(etab, adm, ROLE, lot)
            .await
            .unwrap()
            .total,
        1
    );
    let suivi = |a: crate::inclusion_reprise::ApercuReprise| {
        a.dispositifs.iter().any(|x| x.eleve_id == lea)
    };
    assert!(suivi(
        ent.inclusion_reprise_apercu_for_actor(etab, adm, ROLE)
            .await
            .unwrap()
    ));

    proteger(&ent, &cast, lea).await;
    assert!(ent
        .reprise_lignes_for_actor(etab, adm, ROLE, lot, 0)
        .await
        .unwrap()
        .is_empty());
    let c = ent
        .reprise_comparer_absences_for_actor(etab, adm, ROLE, lot)
        .await
        .unwrap();
    assert_eq!((c.total, c.concordantes), (0, 0));
    assert!(!suivi(
        ent.inclusion_reprise_apercu_for_actor(etab, adm, ROLE)
            .await
            .unwrap()
    ));
    assert!(introuvable(
        ent.inclusion_candidats_for_actor(etab, adm, ROLE, Some(lea))
            .await
            .map(|_| ())
    ));
    assert_eq!(
        ent.reprise_lignes_for_actor(etab, cast.direction.user_id, "direction", lot, 0)
            .await
            .unwrap()
            .len(),
        1
    );
}
