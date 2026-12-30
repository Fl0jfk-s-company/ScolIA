//! Socle 51, lots PBA0 et PBA1 : statut d'apprenant daté. Scénarios contre la base locale de test (feature `labo`) ; sans
//! `ENT_DATABASE_URL`, ils sont ignorés.

use super::*;
use crate::postbac_pba1::*;
use crate::scolarite::InscriptionAnnuelle;
use chrono::{Duration, NaiveDate};
use domain_eleve::{EtatInscription, StatutApprenant};
use uuid::Uuid;

const ADM: &str = "administratif";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

async fn eleve_inscrit(
    ent: &PgEnt,
    etab: Uuid,
    admin: Uuid,
    statut: StatutApprenant,
) -> (Uuid, Uuid, Uuid) {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    let e = ent
        .create_eleve(domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: format!("Pba{nom}"),
            prenom: "Zoé".into(),
            ine: None,
            sexe: Some("F".into()),
            date_naissance: NaiveDate::from_ymd_opt(2008, 3, 14),
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(aujourdhui() - Duration::days(60)),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let i = ent
        .enregistrer_inscription_annuelle(
            ADM,
            InscriptionAnnuelle {
                etablissement_id: etab,
                eleve_id: e.id,
                annee_id: annee,
                niveau_id: None,
                mef_id: None,
                statut_apprenant: statut,
                etat: EtatInscription::EnCours,
                redoublement: Some(false),
                source: "saisie".into(),
                acteur: Some(admin),
            },
        )
        .await
        .unwrap();
    (e.id, i.id, annee)
}

fn cmd(
    etab: Uuid,
    eleve: Uuid,
    statut: StatutApprenant,
    date: NaiveDate,
    source: &str,
) -> ChangementStatut {
    ChangementStatut {
        etablissement_id: etab,
        eleve_id: eleve,
        statut,
        date_effet: date,
        source: source.into(),
        source_ref: None,
        motif: None,
    }
}

async fn colonne(ent: &PgEnt, insc: Uuid) -> String {
    let (s,): (String,) =
        sqlx::query_as("SELECT statut_apprenant FROM ent_eleve_inscription WHERE id = $1")
            .bind(insc)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    s
}

/// PBA-102 à PBA-104, R-PBA2 : périodes sans chevauchement, changement daté, historique intact, projection, journal.
#[tokio::test]
async fn statut_date_ouvrir_changer_historique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin) = (cast.etablissement_id, cast.administratif.user_id);
    let (eleve, insc, _) = eleve_inscrit(&ent, etab, admin, StatutApprenant::Scolaire).await;
    let debut = aujourdhui() - Duration::days(60);
    let p1 = ent
        .statut_ouvrir(
            admin,
            ADM,
            cmd(etab, eleve, StatutApprenant::Scolaire, debut, "inscription"),
        )
        .await
        .unwrap();
    assert_eq!(
        (p1.statut.as_str(), p1.du, p1.au),
        ("scolaire", debut, None)
    );
    // Une seule première ouverture.
    assert!(ent
        .statut_ouvrir(
            admin,
            ADM,
            cmd(etab, eleve, StatutApprenant::Scolaire, debut, "inscription")
        )
        .await
        .is_err());
    // Contrat signé il y a 5 jours : apprenti depuis cette date, PAS depuis le début de l'année.
    let signe = aujourdhui() - Duration::days(5);
    let p2 = ent
        .statut_changer(
            admin,
            ADM,
            cmd(etab, eleve, StatutApprenant::Apprenti, signe, "contrat"),
        )
        .await
        .unwrap();
    assert_eq!((p2.statut.as_str(), p2.du), ("apprenti", signe));
    let h = ent
        .statut_historique(etab, admin, ADM, eleve)
        .await
        .unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!(
        (h[0].statut.as_str(), h[0].au),
        ("scolaire", Some(signe)),
        "l'ancien statut est fermé, non réécrit"
    );
    // Libre-service : l'apprenti connecté voit ses propres périodes ; un autre compte ne voit rien.
    let compte = cast.cpe.user_id;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(compte)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mien = ent.mon_statut_apprenant(etab, compte).await.unwrap();
    assert_eq!(
        mien.iter().map(|p| p.statut.as_str()).collect::<Vec<_>>(),
        vec!["scolaire", "apprenti"]
    );
    assert!(ent
        .mon_statut_apprenant(etab, Uuid::new_v4())
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.statut_apprenant_a(etab, eleve, signe - Duration::days(1))
            .await
            .unwrap()
            .as_deref(),
        Some("scolaire")
    );
    assert_eq!(
        ent.statut_apprenant_a(etab, eleve, aujourdhui())
            .await
            .unwrap()
            .as_deref(),
        Some("apprenti")
    );
    assert_eq!(
        ent.statut_apprenant_a(etab, eleve, debut - Duration::days(1))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        colonne(&ent, insc).await,
        "apprenti",
        "la colonne annuelle suit (projection)"
    );
    // Refus : même statut, date non postérieure au début, source inconnue, pièce sur une source sans pièce.
    assert!(ent
        .statut_changer(
            admin,
            ADM,
            cmd(
                etab,
                eleve,
                StatutApprenant::Apprenti,
                aujourdhui(),
                "contrat"
            )
        )
        .await
        .is_err());
    assert!(ent
        .statut_changer(
            admin,
            ADM,
            cmd(etab, eleve, StatutApprenant::Etudiant, signe, "contrat")
        )
        .await
        .is_err());
    assert!(ent
        .statut_changer(
            admin,
            ADM,
            cmd(
                etab,
                eleve,
                StatutApprenant::Etudiant,
                aujourdhui(),
                "magie"
            )
        )
        .await
        .is_err());
    let mut avec_piece = cmd(
        etab,
        eleve,
        StatutApprenant::Etudiant,
        aujourdhui(),
        "inscription",
    );
    avec_piece.source_ref = Some(Uuid::new_v4());
    assert!(ent.statut_changer(admin, ADM, avec_piece).await.is_err());
    // Rupture le lendemain du dernier changement : « sans contrat ».
    ent.statut_changer(
        admin,
        ADM,
        cmd(
            etab,
            eleve,
            StatutApprenant::ApprentiSansContrat,
            aujourdhui(),
            "rupture",
        ),
    )
    .await
    .unwrap();
    assert_eq!(colonne(&ent, insc).await, "apprenti_sans_contrat");
    // La base elle-même protège : chevauchement, réécriture, suppression d'une période en vigueur, journal en ajout seul.
    let chev = sqlx::query(
        "INSERT INTO ent_eleve_statut (id, etablissement_id, eleve_id, scolarisation_id, statut, du, source) \
         SELECT gen_random_uuid(), etablissement_id, eleve_id, scolarisation_id, 'etudiant', du, 'decision' FROM ent_eleve_statut WHERE eleve_id = $1 LIMIT 1",
    )
    .bind(eleve)
    .execute(ent.pool_verif())
    .await;
    assert!(chev.is_err(), "deux périodes ne se chevauchent pas");
    assert!(
        sqlx::query("UPDATE ent_eleve_statut SET statut = 'autre' WHERE eleve_id = $1")
            .bind(eleve)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_eleve_statut SET au = NULL WHERE eleve_id = $1 AND au IS NOT NULL"
    )
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_eleve_statut WHERE eleve_id = $1")
            .bind(eleve)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_eleve_statut_journal SET motif = 'x' WHERE eleve_id = $1")
            .bind(eleve)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_eleve_statut_journal WHERE eleve_id = $1")
            .bind(eleve)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 5, "ouvert, ferme, change, ferme, change");
    // Droits : un parent ne gère pas les statuts.
    assert!(matches!(
        ent.statut_changer(
            cast.parent_lea.user_id,
            "parent",
            cmd(
                etab,
                cast.eleve_lea_id,
                StatutApprenant::Etudiant,
                aujourdhui(),
                "decision"
            )
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// Un changement à venir s'annule ; un statut en vigueur ne s'annule jamais.
#[tokio::test]
async fn statut_a_venir_annulable() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin) = (cast.etablissement_id, cast.administratif.user_id);
    let (eleve, insc, _) = eleve_inscrit(&ent, etab, admin, StatutApprenant::Scolaire).await;
    let debut = aujourdhui() - Duration::days(60);
    ent.statut_ouvrir(
        admin,
        ADM,
        cmd(etab, eleve, StatutApprenant::Scolaire, debut, "inscription"),
    )
    .await
    .unwrap();
    let futur = aujourdhui() + Duration::days(10);
    let p = ent
        .statut_changer(
            admin,
            ADM,
            cmd(etab, eleve, StatutApprenant::Apprenti, futur, "contrat"),
        )
        .await
        .unwrap();
    assert_eq!(
        ent.statut_apprenant_a(etab, eleve, aujourdhui())
            .await
            .unwrap()
            .as_deref(),
        Some("scolaire")
    );
    assert_eq!(
        colonne(&ent, insc).await,
        "scolaire",
        "la projection ne devance pas le contrat"
    );
    ent.statut_annuler_a_venir(
        admin,
        ADM,
        etab,
        eleve,
        p.id,
        Some("contrat non signé".into()),
    )
    .await
    .unwrap();
    let h = ent
        .statut_historique(etab, admin, ADM, eleve)
        .await
        .unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].au, None, "la période précédente est rouverte");
    // Un statut déjà en vigueur ne s'annule pas.
    assert!(ent
        .statut_annuler_a_venir(admin, ADM, etab, eleve, h[0].id, None)
        .await
        .is_err());
}

/// PBA0 / PBD-01 : la colonne annuelle d'une année commencée n'est pas réécrite quand des faits existent.
#[tokio::test]
async fn statut_annee_commencee_non_reecrit() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin) = (cast.etablissement_id, cast.administratif.user_id);
    let (eleve, insc, annee) = eleve_inscrit(&ent, etab, admin, StatutApprenant::Scolaire).await;
    let ecrire = |s: StatutApprenant| {
        ent.enregistrer_inscription_annuelle(
            ADM,
            InscriptionAnnuelle {
                etablissement_id: etab,
                eleve_id: eleve,
                annee_id: annee,
                niveau_id: None,
                mef_id: None,
                statut_apprenant: s,
                etat: EtatInscription::EnCours,
                redoublement: Some(false),
                source: "saisie".into(),
                acteur: Some(admin),
            },
        )
    };
    // Année commencée, aucun fait : la correction reste libre.
    ecrire(StatutApprenant::Apprenti).await.unwrap();
    ecrire(StatutApprenant::Scolaire).await.unwrap();
    // Un fait d'assiduité apparaît : le statut ne se réécrit plus.
    sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif) VALUES (gen_random_uuid(), $1, $2, $3, $3, (SELECT code FROM ent_absence_motif LIMIT 1))")
        .bind(etab)
        .bind(eleve)
        .bind(aujourdhui() - Duration::days(20))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ecrire(StatutApprenant::Apprenti).await.is_err(),
        "réécriture refusée"
    );
    assert_eq!(colonne(&ent, insc).await, "scolaire");
    // Réécrire la même valeur reste possible (autres champs de l'inscription).
    ecrire(StatutApprenant::Scolaire).await.unwrap();
    // Le chemin légitime : un changement daté.
    ent.statut_ouvrir(
        admin,
        ADM,
        cmd(
            etab,
            eleve,
            StatutApprenant::Scolaire,
            aujourdhui() - Duration::days(60),
            "inscription",
        ),
    )
    .await
    .unwrap();
    ent.statut_changer(
        admin,
        ADM,
        cmd(
            etab,
            eleve,
            StatutApprenant::Apprenti,
            aujourdhui() - Duration::days(1),
            "contrat",
        ),
    )
    .await
    .unwrap();
    assert_eq!(colonne(&ent, insc).await, "apprenti");
    // Avec des périodes, la colonne n'est plus saisissable à la main.
    assert!(ecrire(StatutApprenant::Scolaire).await.is_err());
}

/// PBA-105 : la reprise propose, « autre » n'est jamais converti seul.
#[tokio::test]
async fn statut_reprise_autre_jamais_converti_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin) = (cast.etablissement_id, cast.administratif.user_id);
    let (e_sc, i_sc, _) = eleve_inscrit(&ent, etab, admin, StatutApprenant::Scolaire).await;
    let (e_au, i_au, _) = eleve_inscrit(&ent, etab, admin, StatutApprenant::Autre).await;
    let props = ent.statut_proposer_reprise(etab, admin, ADM).await.unwrap();
    let ps = props
        .iter()
        .find(|p| p.eleve_id == e_sc)
        .expect("proposition scolaire");
    assert_eq!(ps.statut_propose.as_deref(), Some("scolaire"));
    let pa = props
        .iter()
        .find(|p| p.eleve_id == e_au)
        .expect("proposition autre");
    assert_eq!(pa.statut_propose, None);
    // Un statut différent de la colonne ne passe pas par la reprise.
    assert!(ent
        .statut_appliquer_reprise(
            admin,
            ADM,
            etab,
            i_sc,
            Some(StatutApprenant::Etudiant),
            None
        )
        .await
        .is_err());
    let p = ent
        .statut_appliquer_reprise(admin, ADM, etab, i_sc, None, None)
        .await
        .unwrap();
    assert_eq!(
        (p.statut.as_str(), p.source.as_str()),
        ("scolaire", "reprise")
    );
    // « autre » : ni sans choix, ni sans motif.
    assert!(ent
        .statut_appliquer_reprise(admin, ADM, etab, i_au, None, Some("vérifié".into()))
        .await
        .is_err());
    assert!(ent
        .statut_appliquer_reprise(
            admin,
            ADM,
            etab,
            i_au,
            Some(StatutApprenant::Etudiant),
            None
        )
        .await
        .is_err());
    let p = ent
        .statut_appliquer_reprise(
            admin,
            ADM,
            etab,
            i_au,
            Some(StatutApprenant::Etudiant),
            Some("BTS, vérifié avec la direction".into()),
        )
        .await
        .unwrap();
    assert_eq!(p.statut, "etudiant");
    // Une fois reprise, l'élève n'est plus proposé.
    let props = ent.statut_proposer_reprise(etab, admin, ADM).await.unwrap();
    assert!(props
        .iter()
        .all(|p| p.eleve_id != e_sc && p.eleve_id != e_au));
    let _ = e_au;
}
