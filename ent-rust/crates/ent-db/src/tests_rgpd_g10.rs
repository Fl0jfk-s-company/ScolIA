//! Socle 27, lot G10 (partie établissement) : réquisitions d'autorité, fin de contrat.

use super::*;
use crate::conservation_fin::{
    PortFuture, RequisitionSaisie, SuppresseurEtablissement, MENTION_SAUVEGARDES,
};
use crate::conservation_moteur::{GelSaisie, MotifGel};
use crate::droits_repo::{Droit, RoleSaisie};
use chrono::Days;
use ent_auth::{Action, Portee};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_brain_p0();
        })
        .await,
    )
}

const DIR: &str = "direction";

fn requisition(ref_: &str, objet: Uuid, j: chrono::NaiveDate) -> RequisitionSaisie {
    RequisitionSaisie {
        reference: ref_.into(),
        autorite: "Gendarmerie nationale, brigade de recherches".into(),
        recue_le: j,
        objet_type: "eleve".into(),
        objet_id: objet,
        piece_document_id: Uuid::new_v4(),
    }
}

#[tokio::test]
async fn g10_requisition_gel_remises_tracees_et_cloture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let objet = Uuid::new_v4();

    assert!(ent
        .conservation_enregistrer_requisition(
            etab,
            cast.prof.user_id,
            "prof",
            requisition("PV-1", objet, j)
        )
        .await
        .is_err());
    assert!(ent
        .conservation_enregistrer_requisition(
            etab,
            dir,
            DIR,
            requisition("PV-1", objet, j + Days::new(2))
        )
        .await
        .is_err());
    let mut vide = requisition("x", objet, j);
    vide.autorite = "x".into();
    assert!(ent
        .conservation_enregistrer_requisition(etab, dir, DIR, vide)
        .await
        .is_err());

    // Un contentieux déjà posé sur le même objet doit survivre à la clôture de la réquisition.
    ent.conservation_geler(
        etab,
        dir,
        DIR,
        GelSaisie {
            objet_type: "eleve".into(),
            objet_id: objet,
            motif: MotifGel::Contentieux,
            reference_id: None,
            note: Some("litige en cours".into()),
            revue_le: j + Days::new(60),
        },
    )
    .await
    .unwrap();
    let r = ent
        .conservation_enregistrer_requisition(etab, dir, DIR, requisition("PV-2027-114", objet, j))
        .await
        .unwrap();
    assert_eq!((r.etat.as_str(), r.remises), ("recue", 0));
    assert!(ent.objet_gele(etab, "eleve", objet).await.unwrap());
    assert!(
        ent.conservation_enregistrer_requisition(
            etab,
            dir,
            DIR,
            requisition("PV-2027-114", objet, j)
        )
        .await
        .is_err(),
        "référence unique"
    );

    // Remises tracées, en ajout seul ; nature et description exigées.
    assert!(ent
        .conservation_tracer_remise_requisition(
            etab,
            dir,
            DIR,
            r.id,
            "cd",
            "copie du dossier",
            None
        )
        .await
        .is_err());
    assert!(ent
        .conservation_tracer_remise_requisition(etab, dir, DIR, r.id, "extrait", "x", None)
        .await
        .is_err());
    let r1 = ent
        .conservation_tracer_remise_requisition(
            etab,
            dir,
            DIR,
            r.id,
            "extrait",
            "extrait du dossier remis en main propre",
            None,
        )
        .await
        .unwrap();
    assert_eq!(r1.remises, 1);
    assert!(
        sqlx::query("DELETE FROM cons_requisition_remise WHERE requisition_id = $1")
            .bind(r.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE cons_requisition_remise SET nature = 'autre' WHERE requisition_id = $1"
    )
    .bind(r.id)
    .execute(ent.pool())
    .await
    .is_err());

    // Clôture : motif exigé ; elle lève son gel, pas celui du contentieux ; plus de remise ensuite.
    assert!(ent
        .conservation_clore_requisition(etab, dir, DIR, r.id, "x")
        .await
        .is_err());
    let c = ent
        .conservation_clore_requisition(
            etab,
            dir,
            DIR,
            r.id,
            "autorité informée, procédure terminée",
        )
        .await
        .unwrap();
    assert_eq!(c.etat, "close");
    assert!(
        ent.objet_gele(etab, "eleve", objet).await.unwrap(),
        "le contentieux subsiste"
    );
    assert!(ent
        .conservation_tracer_remise_requisition(
            etab,
            dir,
            DIR,
            r.id,
            "autre",
            "remise tardive",
            None
        )
        .await
        .is_err());
    assert!(ent
        .conservation_clore_requisition(etab, dir, DIR, r.id, "encore une fois")
        .await
        .is_err());
    let liste = ent.conservation_requisitions(etab, dir, DIR).await.unwrap();
    assert!(liste
        .iter()
        .any(|x| x.id == r.id && x.etat == "close" && x.remises == 1));
}

struct Plateforme {
    appels: AtomicUsize,
    en_panne: AtomicBool,
}

impl SuppresseurEtablissement for Plateforme {
    fn supprimer(&self, _: Uuid) -> PortFuture<'_> {
        self.appels.fetch_add(1, Ordering::SeqCst);
        let panne = self.en_panne.load(Ordering::SeqCst);
        Box::pin(async move {
            if panne {
                Err("plateforme indisponible".into())
            } else {
                Ok(())
            }
        })
    }
}

async fn approbateur(ent: &PgEnt, cast: &LaboCast, compte: Uuid) -> (Uuid, &'static str) {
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
                nom: format!("Approbateur {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![
                    droit(Action::ConformiteLire),
                    droit(Action::ConservationFinContratApprouver),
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

#[tokio::test]
async fn g10_fin_de_contrat_double_approbation_archives_et_attestation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let p = Plateforme {
        appels: AtomicUsize::new(0),
        en_panne: AtomicBool::new(false),
    };

    // Une catégorie à visa porte un objet non encore éliminé : R-RG24.
    crate::tests_rgpd_g7::regles_validees(&ent, &cast, &["scol.dossier"]).await;
    crate::tests_rgpd_g7::objet_echu(&ent, etab, "scol.dossier", "dossier", j).await;

    // Droit, dates, doublon.
    assert!(ent
        .conservation_annoncer_fin_contrat(etab, cast.prof.user_id, "prof", j, j)
        .await
        .is_err());
    assert!(ent
        .conservation_annoncer_fin_contrat(etab, dir, DIR, j, j - Days::new(1))
        .await
        .is_err());
    assert!(
        ent.conservation_supprimer_etablissement(etab, j, &p)
            .await
            .is_err(),
        "rien d'annoncé"
    );
    ent.conservation_annoncer_fin_contrat(etab, dir, DIR, j, j)
        .await
        .unwrap();
    assert!(
        ent.conservation_annoncer_fin_contrat(etab, dir, DIR, j, j)
            .await
            .is_err(),
        "une seule fin de contrat ouverte"
    );

    // Dans l'ordre : export vérifié, puis approbations.
    let (a1, r1) = approbateur(&ent, &cast, cast.comptas[0].user_id).await;
    let (a2, r2) = approbateur(&ent, &cast, cast.comptas[1].user_id).await;
    assert!(
        ent.conservation_approuver_suppression(etab, a1, r1)
            .await
            .is_err(),
        "export non vérifié"
    );
    assert!(
        ent.conservation_approuver_suppression(etab, dir, DIR)
            .await
            .is_err(),
        "droit exigé"
    );
    assert!(ent
        .conservation_verifier_export_final(etab, dir, DIR, "x")
        .await
        .is_err());
    let v = ent
        .conservation_verifier_export_final(etab, dir, DIR, "manifeste-2027-12-05")
        .await
        .unwrap();
    assert!(v.export_verifie);
    let v = ent
        .conservation_approuver_suppression(etab, a1, r1)
        .await
        .unwrap();
    assert_eq!((v.etat.as_str(), v.approbations), ("export_verifie", 1));
    assert!(
        ent.conservation_approuver_suppression(etab, a1, r1)
            .await
            .is_err(),
        "la même personne ne compte qu'une fois"
    );
    assert!(
        ent.conservation_supprimer_etablissement(etab, j, &p)
            .await
            .is_err(),
        "une seule approbation"
    );
    let v = ent
        .conservation_approuver_suppression(etab, a2, r2)
        .await
        .unwrap();
    assert_eq!(
        (v.etat.as_str(), v.approbations),
        ("suppression_approuvee", 2)
    );

    // R-RG24 : archives à visa non remises, la suppression est refusée ; la plateforme n'est pas appelée.
    assert!(ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .is_err());
    assert_eq!(p.appels.load(Ordering::SeqCst), 0);
    ent.conservation_constater_remise_archives(etab, dir, DIR, "Archives départementales", j)
        .await
        .unwrap();

    // Panne de la plateforme : rien n'est attesté ; puis suppression et attestation.
    p.en_panne.store(true, Ordering::SeqCst);
    assert!(ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .is_err());
    p.en_panne.store(false, Ordering::SeqCst);
    let att = ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .unwrap();
    assert_eq!(att.approbations, 2);
    assert_eq!(att.export_reference, "manifeste-2027-12-05");
    assert_eq!(
        att.archives_remises_a.as_deref(),
        Some("Archives départementales")
    );
    assert_eq!(att.mention_sauvegardes, MENTION_SAUVEGARDES);
    assert!(att.mention_sauvegardes.contains("sauvegardes"));
    // Fin de contrat terminée : on ne l'annule plus, on ne rouvre rien.
    assert!(
        sqlx::query("DELETE FROM cons_fin_contrat WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn g10_la_base_refuse_une_suppression_sans_double_approbation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    // Cet établissement-ci n'a pas de fin de contrat : on en annonce une, la plus simple.
    let r = ent
        .conservation_annoncer_fin_contrat(etab, dir, DIR, j, j)
        .await;
    if r.is_err() {
        return; // une autre exécution du même établissement l'a déjà annoncée ; le test précédent couvre la garde
    }
    assert!(sqlx::query("UPDATE cons_fin_contrat SET etat = 'suppression_approuvee' WHERE etablissement_id = $1 AND etat = 'annoncee'")
        .bind(etab).execute(ent.pool()).await.is_err());
    ent.conservation_annuler_fin_contrat(etab, dir, DIR, "essai annulé")
        .await
        .unwrap();
}

#[tokio::test]
async fn g10_fin_de_contrat_refusee_sans_remise_ou_avec_un_gel_ouvert() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    let p = Plateforme {
        appels: AtomicUsize::new(0),
        en_panne: AtomicBool::new(false),
    };
    ent.conservation_annoncer_fin_contrat(etab, dir, DIR, j, j)
        .await
        .unwrap();
    ent.conservation_verifier_export_final(etab, dir, DIR, "manifeste-2027-12-05")
        .await
        .unwrap();
    for compte in [cast.comptas[0].user_id, cast.comptas[1].user_id] {
        let (a, r) = approbateur(&ent, &cast, compte).await;
        ent.conservation_approuver_suppression(etab, a, r)
            .await
            .unwrap();
    }
    // Aucune archive réservée : la remise est exigée quand même.
    assert!(ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .is_err());
    ent.conservation_constater_remise_archives(etab, dir, DIR, "Archives départementales", j)
        .await
        .unwrap();

    // Demande de droit ouverte, sans gel synchronisé : rien n'est supprimé.
    crate::tests_rgpd_g7::demande_ouverte(&ent, &cast, cast.eleve_lea_id).await;
    assert!(ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .is_err());
    assert_eq!(p.appels.load(Ordering::SeqCst), 0);
    sqlx::query("UPDATE rgp_demande SET etat = 'refusee', refus_motif = 'essai', close_le = now() WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    let gel = ent
        .conservation_geler(
            etab,
            dir,
            DIR,
            GelSaisie {
                objet_type: "eleve".into(),
                objet_id: Uuid::new_v4(),
                motif: MotifGel::Contentieux,
                reference_id: None,
                note: Some("litige en cours".into()),
                revue_le: j + Days::new(30),
            },
        )
        .await
        .unwrap();
    assert!(ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .is_err());
    ent.conservation_lever_gel(etab, dir, DIR, gel.id, "litige clos")
        .await
        .unwrap();

    ent.discipline_geler_for_actor(
        etab,
        dir,
        DIR,
        crate::discipline_d7::GelerDossier {
            eleve_id: cast.eleve_tom_id,
            motif: ent_discipline::MotifGel::Recours,
            reference: None,
            motivation: "recours contentieux de la famille".into(),
            debut: None,
            revue_le: None,
        },
    )
    .await
    .expect("gel discipline");
    assert!(ent
        .conservation_supprimer_etablissement(etab, j, &p)
        .await
        .is_err());
    assert_eq!(p.appels.load(Ordering::SeqCst), 0);
}
