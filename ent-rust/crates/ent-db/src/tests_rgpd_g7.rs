//! Socle 27, lot G7 : lots d'élimination (proposition, échantillon, double validation, visa, annulation).

use super::*;
use crate::conservation_moteur::{FaitGenerateur, GelSaisie, MotifGel};
use crate::droits_repo::{Droit, RoleSaisie};
use chrono::{Days, Months, NaiveDate};
use ent_auth::{Action, Portee};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

const DIR: &str = "direction";

/// Règles validées pour les catégories du test (par un DPO), idempotent.
pub(crate) async fn regles_validees(ent: &PgEnt, cast: &LaboCast, codes: &[&str]) {
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    ent.charger_catalogue_conservation(etab, dir, DIR)
        .await
        .unwrap();
    let (dpo, role) = crate::tests_rgpd_g1::donner_role_dpo(ent, cast).await;
    for c in codes {
        let _ = ent.valider_regle_conservation(etab, dpo, role, c).await;
    }
}

/// Établissement où une seule personne valide : réglage décoché (deux par défaut, `l26_deux_personnes_par_defaut`).
async fn une_seule_personne(ent: &PgEnt, etab: Uuid, dir: Uuid) {
    ent.acces_reglage_modifier(etab, dir, DIR, "suppression_deux_personnes", 0)
        .await
        .unwrap();
}

/// Donne le droit de valider les lots à un compte du personnel.
pub(crate) async fn relecteur(ent: &PgEnt, cast: &LaboCast, compte: Uuid) -> (Uuid, &'static str) {
    let etab = cast.etablissement_id;
    let droit = |action| Droit {
        action,
        portee: Portee::Etablissement,
        cibles: vec![],
    };
    let role = ent
        .creer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            RoleSaisie {
                nom: format!("Relecteur {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![
                    droit(Action::ConformiteLire),
                    droit(Action::ConservationLotsValider),
                ],
            },
        )
        .await
        .expect("rôle");
    ent.attribuer_role_for_actor(etab, cast.admin.user_id, "admin", role.id, compte, None)
        .await
        .expect("attribution");
    (compte, "personnel")
}

/// Un objet en conservation intermédiaire dont le sort final est échu.
pub(crate) async fn objet_echu(ent: &PgEnt, etab: Uuid, cat: &str, ot: &str, j: NaiveDate) -> Uuid {
    let id = Uuid::new_v4();
    let fait = j.checked_sub_months(Months::new(140)).unwrap();
    ent.conservation_enregistrer_fait(
        etab,
        FaitGenerateur {
            categorie: cat.into(),
            objet_type: ot.into(),
            objet_id: id,
            le: fait,
            eleve_id: None,
        },
    )
    .await
    .unwrap()
    .expect("règle validée");
    id
}

async fn en_intermediaire(ent: &PgEnt, etab: Uuid, j: NaiveDate) {
    ent.conservation_passer_en_intermediaire(etab, j)
        .await
        .unwrap();
}

#[tokio::test]
async fn g7_double_validation_pour_des_dossiers_d_eleves() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "vs.appel";

    // Sans règle validée (R-RG1), aucun lot.
    assert!(ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .is_err());
    regles_validees(&ent, &cast, &[cat]).await;
    let (a, b, gele) = (
        objet_echu(&ent, etab, cat, "eleve", j).await,
        objet_echu(&ent, etab, cat, "eleve", j).await,
        objet_echu(&ent, etab, cat, "eleve", j).await,
    );
    en_intermediaire(&ent, etab, j).await;
    ent.conservation_geler(
        etab,
        dir,
        DIR,
        GelSaisie {
            objet_type: "eleve".into(),
            objet_id: gele,
            motif: MotifGel::Contentieux,
            reference_id: None,
            note: Some("litige en cours".into()),
            revue_le: j + Days::new(30),
        },
    )
    .await
    .unwrap();

    assert!(ent
        .conservation_proposer_lot(etab, cast.prof.user_id, "prof", cat, j)
        .await
        .is_err());
    let n = ent
        .conservation_simuler_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap();
    assert!(n >= 2);
    let lot = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("lot");
    assert_eq!(
        lot.validations_requises, 2,
        "deux personnes pour détruire des dossiers d'élèves (R-RG7)"
    );
    assert_eq!(lot.etat, "propose");
    let dans: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cons_lot_objet WHERE lot_id = $1 AND objet_id = $2",
    )
    .bind(lot.id)
    .bind(gele)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(dans, 0, "un objet gelé n'entre dans aucun lot");
    assert!(
        ent.conservation_proposer_lot(etab, dir, DIR, cat, j)
            .await
            .is_err(),
        "un seul lot ouvert par catégorie"
    );

    let (r1, role1) = relecteur(&ent, &cast, cast.comptas[0].user_id).await;
    let (r2, role2) = relecteur(&ent, &cast, cast.comptas[1].user_id).await;
    // Valider avant d'avoir ouvert l'échantillon : refus.
    assert!(ent
        .conservation_valider_lot(etab, r1, role1, lot.id)
        .await
        .is_err());
    // L'échantillon est reproductible et réservé aux relecteurs.
    assert!(ent
        .conservation_ouvrir_echantillon(etab, dir, DIR, lot.id)
        .await
        .is_err());
    let e1 = ent
        .conservation_ouvrir_echantillon(etab, r1, role1, lot.id)
        .await
        .unwrap();
    let e2 = ent
        .conservation_ouvrir_echantillon(etab, r2, role2, lot.id)
        .await
        .unwrap();
    assert!(!e1.is_empty());
    assert_eq!(
        e1.iter().map(|o| o.objet_id).collect::<Vec<_>>(),
        e2.iter().map(|o| o.objet_id).collect::<Vec<_>>()
    );

    // Retrait motivé d'un objet (avant toute validation) : il retourne en conservation intermédiaire.
    assert!(ent
        .conservation_retirer_du_lot(etab, dir, DIR, lot.id, "eleve", b, "x")
        .await
        .is_err());
    let v = ent
        .conservation_retirer_du_lot(
            etab,
            dir,
            DIR,
            lot.id,
            "eleve",
            b,
            "dossier réclamé par la famille",
        )
        .await
        .unwrap();
    assert_eq!(v.objets_retires, 1);
    let etat_b: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(b)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat_b, "intermediaire");

    // Première validation : le lot reste en relecture ; la même personne ne compte pas deux fois.
    let v = ent
        .conservation_valider_lot(etab, r1, role1, lot.id)
        .await
        .unwrap();
    assert_eq!((v.etat.as_str(), v.validations_faites), ("en_relecture", 1));
    assert!(ent
        .conservation_valider_lot(etab, r1, role1, lot.id)
        .await
        .is_err());
    assert!(!ent.conservation_lot_executable(etab, lot.id).await.unwrap());
    assert!(ent
        .conservation_retirer_du_lot(
            etab,
            dir,
            DIR,
            lot.id,
            "eleve",
            a,
            "trop tard pour un retrait"
        )
        .await
        .is_err());
    // La base refuse aussi de passer en exécution avec une seule validation sur deux.
    assert!(
        sqlx::query("UPDATE cons_lot SET etat = 'valide' WHERE id = $1")
            .bind(lot.id)
            .execute(ent.pool())
            .await
            .is_err()
    );

    let v = ent
        .conservation_valider_lot(etab, r2, role2, lot.id)
        .await
        .unwrap();
    assert_eq!(v.etat, "valide");
    assert!(ent.conservation_lot_executable(etab, lot.id).await.unwrap());
    let bord = ent
        .conservation_bordereau(etab, dir, DIR, lot.id)
        .await
        .unwrap();
    assert_eq!(
        (bord.categorie.as_str(), bord.sort_final.as_str()),
        (cat, "destruction")
    );
    assert!(bord.objets >= 1 && bord.premier_fait_le.is_some());

    // Preuve : un lot ne se supprime pas ; le journal est en ajout seul.
    assert!(sqlx::query("DELETE FROM cons_lot WHERE id = $1")
        .bind(lot.id)
        .execute(ent.pool())
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM cons_lot_journal WHERE lot_id = $1")
            .bind(lot.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn g7_lot_soumis_a_visa_ne_s_execute_pas_sans_visa() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "scol.dossier";
    regles_validees(&ent, &cast, &[cat]).await;
    objet_echu(&ent, etab, cat, "dossier", j).await;
    en_intermediaire(&ent, etab, j).await;
    une_seule_personne(&ent, etab, dir).await;
    let lot = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("lot");
    assert!(lot.visa_exige);
    assert_eq!(lot.validations_requises, 1);
    let (r, role) = relecteur(&ent, &cast, cast.administratifs[0].user_id).await;
    ent.conservation_ouvrir_echantillon(etab, r, role, lot.id)
        .await
        .unwrap();
    // Rien ne se valide tant que le choix des dossiers à garder pour les archives n'est pas noté, fût-il « aucun ».
    assert!(ent
        .conservation_valider_lot(etab, r, role, lot.id)
        .await
        .is_err());
    ent.conservation_trier_lot(
        etab,
        dir,
        DIR,
        lot.id,
        &ent_types::conservation::TriArchivesReq {
            critere: "aucun".into(),
            pas: None,
            initiales: None,
        },
    )
    .await
    .unwrap();
    let v = ent
        .conservation_valider_lot(etab, r, role, lot.id)
        .await
        .unwrap();
    assert_eq!(v.etat, "a_viser");
    assert!(
        !ent.conservation_lot_executable(etab, lot.id).await.unwrap(),
        "R-RG6 : pas de visa, pas d'exécution"
    );
    // Même en SQL direct, la base refuse l'exécution sans visa.
    assert!(
        sqlx::query("UPDATE cons_lot SET etat = 'en_execution' WHERE id = $1")
            .bind(lot.id)
            .execute(ent.pool())
            .await
            .is_err()
    );

    // Visa : droit, champs, date.
    assert!(ent
        .conservation_saisir_visa(
            etab,
            cast.prof.user_id,
            "prof",
            lot.id,
            "V-2027-14",
            j,
            "Archives départementales",
            None
        )
        .await
        .is_err());
    assert!(ent
        .conservation_saisir_visa(
            etab,
            dir,
            DIR,
            lot.id,
            "x",
            j,
            "Archives départementales",
            None
        )
        .await
        .is_err());
    assert!(ent
        .conservation_saisir_visa(
            etab,
            dir,
            DIR,
            lot.id,
            "V-2027-14",
            j + Days::new(3),
            "Archives départementales",
            None
        )
        .await
        .is_err());
    // R-RG6 : la référence sans la pièce ne suffit pas.
    assert!(ent
        .conservation_saisir_visa(
            etab,
            dir,
            DIR,
            lot.id,
            "V-2027-14",
            j,
            "Archives départementales",
            None
        )
        .await
        .is_err());
    let v = ent
        .conservation_saisir_visa(
            etab,
            dir,
            DIR,
            lot.id,
            "V-2027-14",
            j,
            "Archives départementales",
            Some(Uuid::new_v4()),
        )
        .await
        .unwrap();
    assert_eq!(v.etat, "vise");
    assert!(ent.conservation_lot_executable(etab, lot.id).await.unwrap());
    assert!(ent
        .conservation_saisir_visa(
            etab,
            dir,
            DIR,
            lot.id,
            "V-2027-15",
            j,
            "Archives départementales",
            None
        )
        .await
        .is_err());
    // Le lot visé n'est plus amendable mais reste annulable tant qu'il n'est pas exécuté.
    let v = ent
        .conservation_annuler_lot(etab, dir, DIR, lot.id, "visa à reprendre")
        .await
        .unwrap();
    assert_eq!(v.etat, "annule");
}

#[tokio::test]
async fn g7_annulation_rend_les_objets_et_autorise_un_nouveau_lot() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "fin.piece";
    regles_validees(&ent, &cast, &[cat]).await;
    let o = objet_echu(&ent, etab, cat, "facture", j).await;
    en_intermediaire(&ent, etab, j).await;
    let lot = ent
        .conservation_proposer_lot_systeme(etab, cat, j)
        .await
        .unwrap()
        .expect("lot système");
    let etat: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(o)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat, "dans_lot");
    assert!(ent
        .conservation_annuler_lot(etab, dir, DIR, lot.id, "x")
        .await
        .is_err());
    ent.conservation_annuler_lot(etab, dir, DIR, lot.id, "fenêtre reportée")
        .await
        .unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(o)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat, "intermediaire");
    assert!(ent
        .conservation_annuler_lot(etab, dir, DIR, lot.id, "encore une fois")
        .await
        .is_err());
    let nouveau = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("nouveau lot");
    assert_ne!(nouveau.id, lot.id);
    let tous = ent.conservation_lots(etab, dir, DIR).await.unwrap();
    assert!(tous.iter().any(|l| l.id == lot.id && l.etat == "annule"));
}

// ─── G8 : exécution ─────────────────────────────────────────────────────────────────────────────────

use crate::conservation_execution::{ExecuteurSortFinal, PortFuture, Resultat};
use std::collections::HashSet;
use std::sync::Mutex;

#[derive(Default)]
struct Executeur {
    appels: Mutex<Vec<Uuid>>,
    en_panne: Mutex<HashSet<Uuid>>,
    subsistent: Mutex<HashSet<Uuid>>,
}

impl ExecuteurSortFinal for Executeur {
    fn executer(
        &self,
        _: Uuid,
        _: &str,
        _: &str,
        _: &str,
        objet: Uuid,
    ) -> PortFuture<'_, Resultat> {
        self.appels.lock().unwrap().push(objet);
        let panne = self.en_panne.lock().unwrap().contains(&objet);
        Box::pin(async move {
            if panne {
                Err("socle_indisponible".to_string())
            } else {
                Ok(Resultat::Detruit)
            }
        })
    }
    fn subsiste(&self, _: Uuid, _: &str, objet: Uuid) -> PortFuture<'_, bool> {
        let s = self.subsistent.lock().unwrap().contains(&objet);
        Box::pin(async move { Ok(s) })
    }
}

impl Executeur {
    fn nb(&self, o: Uuid) -> usize {
        self.appels
            .lock()
            .unwrap()
            .iter()
            .filter(|x| **x == o)
            .count()
    }
}

#[tokio::test]
async fn g8_execution_par_objet_gel_dernier_instant_certificat_et_rejeu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "fin.piece";
    regles_validees(&ent, &cast, &[cat]).await;
    une_seule_personne(&ent, etab, dir).await;
    // Un lot déjà exécuté d'un autre test peut exister : on part d'objets neufs et d'un lot propre.
    let (a, b, c) = (
        objet_echu(&ent, etab, cat, "facture", j).await,
        objet_echu(&ent, etab, cat, "facture", j).await,
        objet_echu(&ent, etab, cat, "facture", j).await,
    );
    en_intermediaire(&ent, etab, j).await;
    let lot = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("lot");
    let ex = Executeur::default();

    // Non validé : pas d'exécution.
    assert!(ent
        .conservation_executer_lot(etab, lot.id, &ex)
        .await
        .is_err());
    let (r, role) = relecteur(&ent, &cast, cast.comptas[0].user_id).await;
    ent.conservation_ouvrir_echantillon(etab, r, role, lot.id)
        .await
        .unwrap();
    assert_eq!(
        ent.conservation_valider_lot(etab, r, role, lot.id)
            .await
            .unwrap()
            .etat,
        "valide"
    );

    // Un gel posé APRÈS la validation protège encore l'objet ; un socle en panne laisse un refus motivé.
    // Un gel de créance ne se pose pas à la main : c'est le système qui le pose.
    ent.conservation_geler_systeme(
        etab,
        crate::conservation_moteur::GelSysteme {
            objet_type: "facture".into(),
            objet_id: a,
            motif: MotifGel::Creance,
            reference_id: Some(Uuid::new_v4()),
            revue_le: j + Days::new(30),
        },
    )
    .await
    .unwrap();
    ex.en_panne.lock().unwrap().insert(b);

    let cr = ent
        .conservation_executer_lot(etab, lot.id, &ex)
        .await
        .unwrap();
    assert_eq!((cr.detruits, cr.refuses, cr.lot_termine), (1, 2, true));
    assert_eq!(
        ex.nb(a),
        0,
        "l'exécuteur n'est jamais appelé sur un objet gelé"
    );
    assert_eq!((ex.nb(b), ex.nb(c)), (1, 1));
    let etat_a: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(a)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    let etat_c: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(c)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(
        (etat_a.as_str(), etat_c.as_str()),
        ("intermediaire", "execute")
    );
    let raison: String =
        sqlx::query_scalar("SELECT resultat_raison FROM cons_lot_objet WHERE objet_id = $1")
            .bind(b)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(raison, "socle_indisponible");

    // Un lot exécuté ne se rejoue pas, ne s'annule pas, et son certificat existe.
    assert!(ent
        .conservation_executer_lot(etab, lot.id, &ex)
        .await
        .is_err());
    assert!(ent
        .conservation_annuler_lot(etab, dir, DIR, lot.id, "trop tard")
        .await
        .is_err());
    let cert = ent
        .conservation_certificat(etab, dir, DIR, lot.id)
        .await
        .unwrap();
    assert_eq!((cert.detruits, cert.refuses), (1, 2));
    assert!(ent
        .conservation_certificat(etab, cast.prof.user_id, "prof", lot.id)
        .await
        .is_err());

    // Contrôle J+1 : la donnée de c subsiste chez son socle.
    assert_eq!(
        ent.conservation_controler_lot(etab, lot.id, &ex)
            .await
            .unwrap(),
        0
    );
    ex.subsistent.lock().unwrap().insert(c);
    assert_eq!(
        ent.conservation_controler_lot(etab, lot.id, &ex)
            .await
            .unwrap(),
        1
    );

    // Rejeu après restauration : seuls les objets traités après l'instant restauré.
    let rejeu = Executeur::default();
    assert!(
        ent.conservation_rejouer_lots(
            etab,
            chrono::Utc::now() - chrono::Duration::hours(1),
            &rejeu
        )
        .await
        .unwrap()
            >= 1
    );
    assert_eq!(rejeu.nb(c), 1);
    assert_eq!(
        ent.conservation_rejouer_lots(
            etab,
            chrono::Utc::now() + chrono::Duration::hours(1),
            &rejeu
        )
        .await
        .unwrap(),
        0
    );
    rejeu.en_panne.lock().unwrap().insert(c);
    assert!(ent
        .conservation_rejouer_lots(
            etab,
            chrono::Utc::now() - chrono::Duration::hours(1),
            &rejeu
        )
        .await
        .is_err());
}

// ─── Gardes de dernier instant ──────────────────────────────────────────────────────────────────────

/// Valide un lot à deux personnes (dossiers d'élèves).
async fn valider_a_deux(ent: &PgEnt, cast: &LaboCast, lot: Uuid) {
    let etab = cast.etablissement_id;
    for compte in [cast.comptas[0].user_id, cast.comptas[1].user_id] {
        let (r, role) = relecteur(ent, cast, compte).await;
        ent.conservation_ouvrir_echantillon(etab, r, role, lot)
            .await
            .unwrap();
        ent.conservation_valider_lot(etab, r, role, lot)
            .await
            .unwrap();
    }
}

/// Saisit au guichet une demande d'accès (ouverte, sans synchronisation des gels).
pub(crate) async fn demande_ouverte(ent: &PgEnt, cast: &LaboCast, eleve: Uuid) {
    let etab = cast.etablissement_id;
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.droits_saisir_au_guichet(
        etab,
        cast.direction.user_id,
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
            sujet_id: Some(eleve),
            sujet_nom_saisi: None,
            droits: &["acces"],
            perimetre_texte: Some("dossier de l'élève"),
            perimetre_du: None,
            perimetre_au: None,
        },
    )
    .await
    .expect("saisie");
}

struct SansEffet;

impl crate::conservation_sortie::PortsSortie for SansEffet {
    fn prevenir_famille(
        &self,
        _: Uuid,
        _: Uuid,
        _: crate::conservation_sortie::DatesFermeture,
    ) -> crate::conservation_sortie::PortFuture<'_> {
        Box::pin(async { Ok(()) })
    }
    fn couper_diffusions(&self, _: Uuid, _: Uuid) -> crate::conservation_sortie::PortFuture<'_> {
        Box::pin(async { Ok(()) })
    }
    fn desactiver_compte(&self, _: Uuid, _: Uuid) -> crate::conservation_sortie::PortFuture<'_> {
        Box::pin(async { Ok(()) })
    }
    fn fermer_famille(&self, _: Uuid, _: Uuid) -> crate::conservation_sortie::PortFuture<'_> {
        Box::pin(async { Ok(()) })
    }
    fn reactiver_compte(&self, _: Uuid, _: Uuid) -> crate::conservation_sortie::PortFuture<'_> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn g8_un_retour_apres_validation_protege_le_dossier() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "vs.appel";
    regles_validees(&ent, &cast, &[cat]).await;
    let (revenu, rendu, ferme) = (
        objet_echu(&ent, etab, cat, "eleve", j).await,
        objet_echu(&ent, etab, cat, "eleve", j).await,
        objet_echu(&ent, etab, cat, "eleve", j).await,
    );
    en_intermediaire(&ent, etab, j).await;
    let lot = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("lot");
    valider_a_deux(&ent, &cast, lot.id).await;

    ent.conservation_declarer_sortie(etab, revenu, j, j)
        .await
        .unwrap();
    ent.conservation_reintegrer(etab, dir, DIR, revenu, "retour de l'élève", &SansEffet)
        .await
        .unwrap();
    ent.conservation_rendre_a_utilite_courante(
        etab,
        dir,
        DIR,
        cat,
        "eleve",
        rendu,
        "erreur de saisie",
    )
    .await
    .unwrap();
    // Conservation intermédiaire fermée sans passer par ces gestes : l'exécution le voit quand même.
    sqlx::query(
        "UPDATE cons_intermediaire SET rendu_le = now(), rendu_par_compte_id = $2, rendu_motif = 'retour'
          WHERE objet_id = $1",
    )
    .bind(ferme)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    let retires: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cons_lot_objet WHERE lot_id = $1 AND retire_le IS NOT NULL",
    )
    .bind(lot.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(retires, 2);
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cons_lot_journal WHERE lot_id = $1 AND evenement = 'objet_retire'",
    )
    .bind(lot.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, 2);

    let ex = Executeur::default();
    let cr = ent
        .conservation_executer_lot(etab, lot.id, &ex)
        .await
        .unwrap();
    assert_eq!((cr.detruits, cr.refuses), (0, 1));
    assert_eq!((ex.nb(revenu), ex.nb(rendu), ex.nb(ferme)), (0, 0, 0));
    let raison: String =
        sqlx::query_scalar("SELECT resultat_raison FROM cons_lot_objet WHERE objet_id = $1")
            .bind(ferme)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(raison, "rendu");
    // L'échéance quitte le circuit : pas de nouveau lot sans nouveau fait, et un nouveau fait la relance.
    let etat = || async {
        sqlx::query_scalar::<_, String>("SELECT etat FROM cons_echeance WHERE objet_id = $1")
            .bind(ferme)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
    };
    assert_eq!(etat().await, "exclu");
    assert!(ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .is_none());
    ent.conservation_enregistrer_fait(
        etab,
        FaitGenerateur {
            categorie: cat.into(),
            objet_type: "eleve".into(),
            objet_id: ferme,
            le: j,
            eleve_id: None,
        },
    )
    .await
    .unwrap()
    .expect("règle validée");
    assert_eq!(etat().await, "actif");
}

#[tokio::test]
async fn g7_g8_une_demande_ouverte_bloque_sans_synchronisation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "vs.appel";
    regles_validees(&ent, &cast, &[cat]).await;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    for eleve in [lea, tom] {
        ent.conservation_enregistrer_fait(
            etab,
            FaitGenerateur {
                categorie: cat.into(),
                objet_type: "eleve".into(),
                objet_id: eleve,
                le: j.checked_sub_months(Months::new(140)).unwrap(),
                eleve_id: None,
            },
        )
        .await
        .unwrap()
        .expect("règle validée");
    }
    en_intermediaire(&ent, etab, j).await;
    demande_ouverte(&ent, &cast, lea).await;
    assert_eq!(
        ent.conservation_simuler_lot(etab, dir, DIR, cat, j)
            .await
            .unwrap(),
        1
    );
    let lot = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("lot");
    assert_eq!(
        lot.objets, 1,
        "l'élève visé par une demande ouverte reste hors du lot"
    );
    valider_a_deux(&ent, &cast, lot.id).await;
    demande_ouverte(&ent, &cast, tom).await;
    let ex = Executeur::default();
    let cr = ent
        .conservation_executer_lot(etab, lot.id, &ex)
        .await
        .unwrap();
    assert_eq!((cr.detruits, cr.refuses), (0, 1));
    assert_eq!(ex.nb(tom), 0);
    let raison: String =
        sqlx::query_scalar("SELECT resultat_raison FROM cons_lot_objet WHERE objet_id = $1")
            .bind(tom)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(raison, "demande_ouverte");
}

#[tokio::test]
async fn g8_deux_executions_concurrentes_n_eliminent_qu_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cat = "fin.piece";
    regles_validees(&ent, &cast, &[cat]).await;
    une_seule_personne(&ent, etab, dir).await;
    let o = objet_echu(&ent, etab, cat, "facture", j).await;
    en_intermediaire(&ent, etab, j).await;
    let lot = ent
        .conservation_proposer_lot(etab, dir, DIR, cat, j)
        .await
        .unwrap()
        .expect("lot");
    let (r, role) = relecteur(&ent, &cast, cast.comptas[0].user_id).await;
    ent.conservation_ouvrir_echantillon(etab, r, role, lot.id)
        .await
        .unwrap();
    ent.conservation_valider_lot(etab, r, role, lot.id)
        .await
        .unwrap();
    let ex = Executeur::default();
    let (a, b) = tokio::join!(
        ent.conservation_executer_lot(etab, lot.id, &ex),
        ent.conservation_executer_lot(etab, lot.id, &ex)
    );
    // La seconde peut arriver après la fin de la première : elle est alors refusée.
    let detruits: usize = [a, b].into_iter().flatten().map(|c| c.detruits).sum();
    assert_eq!((detruits, ex.nb(o)), (1, 1));
    let etat: String = sqlx::query_scalar("SELECT etat FROM cons_echeance WHERE objet_id = $1")
        .bind(o)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "execute");
}
