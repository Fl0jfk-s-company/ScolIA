//! Socle 25, lots P6a (situations, relances) et P7 (crédits, remboursements) : migrations 5509 et 5510.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::paiements_recouvrement::*;
use crate::tests_paiements_p3::{
    annee_alea, compta, creancier_pret, d, direction, famille, labo, PARENT,
};
use ent_auth::Action;
use ent_types::finances::ReglementBody;
use ent_types::paiements_recouvrement::*;
use uuid::Uuid;

const IBAN_CRED: &str = "FR14 2004 1010 0505 0001 3M02 606";

fn situation(foyer: Uuid, code: &str) -> OuvrirSituationBody {
    OuvrirSituationBody {
        foyer_id: foyer,
        code: code.into(),
        motif: "Décision de la comptabilité".into(),
        debut: None,
    }
}

pub(crate) async fn exporteurs(ent: &PgEnt, c: &LaboCast) -> Vec<(Uuid, &'static str)> {
    let mut v = Vec::new();
    for p in [compta(c), direction(c)] {
        if ent
            .a_action_etablissement(c.etablissement_id, p.0, p.1, Action::FacturationExporter)
            .await
            .unwrap()
        {
            v.push(p);
        }
    }
    v
}

#[tokio::test]
async fn situation_suspend_les_relances_et_se_clot() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let an = annee_alea();
    // Une facture dont l'échéance est dépassée depuis 40 jours : une relance est due.
    let en_retard = aujourd_hui() - chrono::Duration::days(40);
    let f = famille(&ent, &c, lea, &[(1, 10_000, en_retard)]).await;
    let _ = an;

    // La famille et le professeur ne posent rien.
    assert!(matches!(
        ent.ouvrir_situation_for_actor(etab, lea, PARENT, &situation(f.foyer, "deuil"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.situations_for_actor(etab, lea, PARENT, None, false)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Situation inconnue, motif vide.
    assert!(matches!(
        ent.ouvrir_situation_for_actor(etab, gu, gr, &situation(f.foyer, "inconnue"))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let mut vide = situation(f.foyer, "deuil");
    vide.motif = "  ".into();
    assert!(matches!(
        ent.ouvrir_situation_for_actor(etab, gu, gr, &vide).await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // « Oubli » ne suspend rien : la relance est proposée.
    let oubli = ent
        .ouvrir_situation_for_actor(etab, gu, gr, &situation(f.foyer, "oubli"))
        .await
        .unwrap();
    assert!(!oubli.suspend_relances);
    let rap = ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap();
    assert!(
        rap.proposees.iter().any(|r| r.foyer_id == f.foyer),
        "oubli : la relance est due"
    );
    // Une seconde situation identique ouverte est refusée.
    assert!(matches!(
        ent.ouvrir_situation_for_actor(etab, gu, gr, &situation(f.foyer, "oubli"))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let relance = rap
        .proposees
        .iter()
        .find(|r| r.foyer_id == f.foyer)
        .unwrap()
        .id;

    // Un deuil suspend : la confirmation d'une relance déjà proposée est refusée.
    let deuil = ent
        .ouvrir_situation_for_actor(etab, gu, gr, &situation(f.foyer, "deuil"))
        .await
        .unwrap();
    assert!(deuil.suspend_relances);
    assert!(matches!(
        ent.decider_relance_for_actor(etab, gu, gr, relance, true)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let (susp,): (bool,) = sqlx::query_as("SELECT ent_pay_relances_suspendues($1, $2, $3)")
        .bind(etab)
        .bind(f.foyer)
        .bind(aujourd_hui())
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(susp);

    // Close : elle ne change plus, et la suspension tombe.
    let close = ent
        .clore_situation_for_actor(
            etab,
            gu,
            gr,
            deuil.id,
            &CloreSituationBody {
                motif: "Fin du deuil".into(),
            },
        )
        .await
        .unwrap();
    assert!(close.fin.is_some());
    assert!(matches!(
        ent.clore_situation_for_actor(
            etab,
            gu,
            gr,
            deuil.id,
            &CloreSituationBody {
                motif: "encore".into()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        sqlx::query("UPDATE ent_pay_situation SET motif = 'autre' WHERE id = $1")
            .bind(deuil.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "une situation close ne change plus"
    );
    assert!(sqlx::query("DELETE FROM ent_pay_situation WHERE id = $1")
        .bind(deuil.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    let (susp,): (bool,) = sqlx::query_as("SELECT ent_pay_relances_suspendues($1, $2, $3)")
        .bind(etab)
        .bind(f.foyer)
        .bind(aujourd_hui())
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(!susp);
    let liste = ent
        .situations_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap();
    assert_eq!(liste.len(), 1, "seul « oubli » reste ouverte");

    // Aucune relance n'est jamais adressée à un non-payeur : la notification va aux seuls payeurs du foyer.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'fin.relance' AND destinataire_user_id = $2")
        .bind(etab)
        .bind(c.prof.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn palier_trois_exige_le_n3_et_la_prescription_alerte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    // Facture dont l'échéance a 20 mois : alerte de prescription.
    let ancienne = aujourd_hui() - chrono::Duration::days(20 * 31);
    let f = famille(&ent, &c, lea, &[(1, 12_345, ancienne)]).await;
    let alertes = ent
        .alertes_prescription_for_actor(etab, gu, gr)
        .await
        .unwrap();
    let a = alertes
        .iter()
        .find(|a| a.foyer_id == f.foyer)
        .expect("alerte de prescription");
    assert!(a.mois_ecoules >= ALERTE_PRESCRIPTION_MOIS);
    assert_eq!(a.reste_centimes, 12_345);
    assert!(matches!(
        ent.alertes_prescription_for_actor(etab, lea, PARENT).await,
        Err(EntDbError::Forbidden)
    ));
    // Et le palier 3 est N3 : celui qui n'a pas `facturation.exporter` ne confirme pas.
    let sans_n3 = !ent
        .a_action_etablissement(etab, gu, gr, Action::FacturationExporter)
        .await
        .unwrap();
    if sans_n3 {
        let rap = ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap();
        if let Some(r) = rap
            .proposees
            .iter()
            .find(|r| r.foyer_id == f.foyer && palier_exige_n3(r.palier))
        {
            assert!(matches!(
                ent.decider_relance_for_actor(etab, gu, gr, r.id, true)
                    .await,
                Err(EntDbError::Forbidden)
            ));
        }
    }
}

/// Foyer, facture à venir et un trop-perçu : retourne (famille, id du crédit).
pub(crate) async fn credit_prepare(
    ent: &PgEnt,
    c: &LaboCast,
    trop: i64,
) -> (crate::tests_paiements_p3::Famille, Uuid) {
    let etab = c.etablissement_id;
    let (gu, gr) = compta(c);
    let lea = c.parent_lea.user_id;
    let an = annee_alea();
    let f = famille(ent, c, lea, &[(1, 5_000, d(an, 3, 5))]).await;
    // Le payeur règle 5 000 + `trop` : la facture est soldée, `trop` reste au crédit.
    ent.enregistrer_reglement_for_actor(
        etab,
        gu,
        gr,
        &ReglementBody {
            foyer_id: f.foyer,
            montant_centimes: 5_000 + trop,
            moyen: "virement".into(),
            reference: None,
            recu_le: None,
        },
    )
    .await
    .unwrap();
    let rap = ent.ouvrir_credits_for_actor(etab, gu, gr).await.unwrap();
    let credit = rap
        .crees
        .iter()
        .find(|x| x.foyer_id == f.foyer)
        .expect("crédit repris")
        .id;
    (f, credit)
}

#[tokio::test]
async fn credit_ne_nait_qu_une_fois_et_ne_depasse_jamais() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (f, credit) = credit_prepare(&ent, &c, 3_000).await;
    // Idempotent : une seconde reprise ne recrée rien pour ce foyer.
    let encore = ent.ouvrir_credits_for_actor(etab, gu, gr).await.unwrap();
    assert!(!encore.crees.iter().any(|x| x.foyer_id == f.foyer));
    let liste = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].reste_centimes, 3_000);
    assert_eq!(liste[0].libelle_origine, "Trop-perçu");
    // Un mouvement qui dépasse le reste est refusé en base.
    let r = sqlx::query(
        "INSERT INTO ent_pay_credit_mouvement (id, etablissement_id, credit_id, type, montant_centimes, remboursement_id) VALUES ($1, $2, $3, 'remboursement', 3001, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(credit)
    .bind(Uuid::new_v4())
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
    // Un crédit de geste exige un motif et une origine connue.
    let mut b = CreerCreditBody {
        foyer_id: f.foyer,
        origine: "caution".into(),
        montant_centimes: 20_000,
        motif: "Caution de fin d'année".into(),
    };
    assert_eq!(
        ent.creer_credit_for_actor(etab, gu, gr, &b)
            .await
            .unwrap()
            .reste_centimes,
        20_000
    );
    b.origine = "trop_percu".into();
    assert!(matches!(
        ent.creer_credit_for_actor(etab, gu, gr, &b).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Un crédit ne se modifie pas (montant) et ne se supprime pas.
    assert!(
        sqlx::query("UPDATE ent_pay_credit SET montant_centimes = 9999 WHERE id = $1")
            .bind(credit)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_pay_credit WHERE id = $1")
        .bind(credit)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn imputation_acceptee_par_le_payeur_jamais_sur_un_autre_foyer() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let (f, credit) = credit_prepare(&ent, &c, 3_000).await;
    let an = annee_alea();
    // Pièce à venir du même foyer : 8 000 €, et une pièce d'un autre foyer (même payeur de test, foyer distinct).
    let a_venir = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Pièce à venir','emise',8000, now())")
        .bind(a_venir)
        .bind(etab)
        .bind(f.foyer)
        .bind(format!("F7-{}", &a_venir.simple().to_string()[..10]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let autre = famille(&ent, &c, lea, &[(1, 8_000, d(an, 9, 5))]).await;

    // Le personnel n'impute pas à la place du payeur : l'acceptation est celui du payeur.
    assert!(matches!(
        ent.imputer_credit_famille(
            etab,
            gu,
            gr,
            credit,
            &ImputerCreditBody {
                facture_id: a_venir,
                montant_centimes: None
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Une pièce d'un autre foyer : refusée.
    assert!(matches!(
        ent.imputer_credit_famille(
            etab,
            lea,
            PARENT,
            credit,
            &ImputerCreditBody {
                facture_id: autre.facture,
                montant_centimes: None
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Un montant au-delà du reste : refusé.
    assert!(matches!(
        ent.imputer_credit_famille(
            etab,
            lea,
            PARENT,
            credit,
            &ImputerCreditBody {
                facture_id: a_venir,
                montant_centimes: Some(3_001)
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Acceptation : 1 000 € d'abord, puis tout le reste.
    let i = ent
        .imputer_credit_famille(
            etab,
            lea,
            PARENT,
            credit,
            &ImputerCreditBody {
                facture_id: a_venir,
                montant_centimes: Some(1_000),
            },
        )
        .await
        .unwrap();
    assert_eq!(i.credit.reste_centimes, 2_000);
    let i = ent
        .imputer_credit_famille(
            etab,
            lea,
            PARENT,
            credit,
            &ImputerCreditBody {
                facture_id: a_venir,
                montant_centimes: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(i.credit.reste_centimes, 0);
    assert!(matches!(
        ent.imputer_credit_famille(
            etab,
            lea,
            PARENT,
            credit,
            &ImputerCreditBody {
                facture_id: a_venir,
                montant_centimes: Some(1)
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Le trigger refuse aussi une imputation posée à la main vers un autre foyer.
    let (g, c2) = credit_prepare(&ent, &c, 500).await;
    let r = sqlx::query(
        "INSERT INTO ent_pay_credit_mouvement (id, etablissement_id, credit_id, type, montant_centimes, facture_id) VALUES ($1, $2, $3, 'imputation', 100, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c2)
    .bind(autre.facture)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "aucun crédit imputé sur un autre payeur");
    let _ = g;
}

#[tokio::test]
async fn remboursement_virement_vers_le_mandat_double_validation_et_restitution() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    creancier_pret(&ent, &c, IBAN_CRED).await;
    let (f, credit) = credit_prepare(&ent, &c, 6_000).await;

    // La famille voit son crédit avec l'IBAN **masqué**, jamais en clair.
    let mine = ent
        .credits_famille_for_actor(etab, lea, PARENT)
        .await
        .unwrap();
    let vu = mine
        .iter()
        .find(|x| x.id == credit)
        .expect("crédit visible du payeur");
    let masque = vu.iban_masque.clone().expect("mandat actif");
    assert!(
        masque.contains('*') || masque.contains('•') || masque.contains('X'),
        "{masque}"
    );
    assert!(!masque.replace(' ', "").contains("20041010050500013M02606"));
    assert!(matches!(
        ent.credits_famille_for_actor(etab, gu, gr).await,
        Err(EntDbError::Forbidden)
    ));

    // Mode inconnu ; au-delà du reste.
    assert!(matches!(
        ent.demander_remboursement_famille(
            etab,
            lea,
            PARENT,
            credit,
            &DemanderRemboursementBody {
                mode: "paypal".into(),
                montant_centimes: None
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.demander_remboursement_famille(
            etab,
            lea,
            PARENT,
            credit,
            &DemanderRemboursementBody {
                mode: "virement".into(),
                montant_centimes: Some(6_001)
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Demande de 4 000 € par le payeur : le montant est réservé aussitôt.
    let dem = ent
        .demander_remboursement_famille(
            etab,
            lea,
            PARENT,
            credit,
            &DemanderRemboursementBody {
                mode: "virement".into(),
                montant_centimes: Some(4_000),
            },
        )
        .await
        .unwrap();
    assert_eq!(dem.statut, "a_valider");
    let apres = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), false)
        .await
        .unwrap();
    assert_eq!(apres[0].reste_centimes, 2_000);
    let id = apres[0].remboursements[0].id;
    assert!(apres[0].remboursements[0].iban_masque.is_some());
    // Un autre payeur ne demande rien sur ce crédit.
    assert!(matches!(
        ent.demander_remboursement_famille(
            etab,
            c.parent_tom.user_id,
            PARENT,
            credit,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: None
            }
        )
        .await,
        Err(EntDbError::Domain(_)) | Err(EntDbError::Forbidden)
    ));

    // La remise exige la validation ; le comptable sans N3 ne valide pas.
    assert!(matches!(
        ent.remettre_remboursement_for_actor(
            etab,
            gu,
            gr,
            id,
            &RemettreRemboursementBody {
                reference: "R1".into()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_)) | Err(EntDbError::Forbidden)
    ));
    let ex = exporteurs(&ent, &c).await;
    assert!(
        !ex.is_empty(),
        "le jeu de labo a au moins un détenteur du N3"
    );
    let (vu1, vr1) = ex[0];
    let v = ent
        .valider_remboursement_for_actor(etab, vu1, vr1, id)
        .await
        .unwrap();
    assert_eq!(v.statut, "valide", "sous le seuil : une validation suffit");
    // Remise puis exécution (constat sans relevé).
    assert!(matches!(
        ent.executer_remboursement_for_actor(
            etab,
            gu,
            gr,
            id,
            &ExecuterRemboursementBody {
                execute_le: aujourd_hui(),
                mention: None
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let r = ent
        .remettre_remboursement_for_actor(
            etab,
            vu1,
            vr1,
            id,
            &RemettreRemboursementBody {
                reference: "Dépôt portail".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.statut, "remis");
    assert!(matches!(
        ent.annuler_remboursement_for_actor(
            etab,
            gu,
            gr,
            id,
            &AnnulerRemboursementBody {
                motif: "trop tard".into()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let e = ent
        .executer_remboursement_for_actor(
            etab,
            gu,
            gr,
            id,
            &ExecuterRemboursementBody {
                execute_le: aujourd_hui(),
                mention: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(e.statut, "execute");
    assert_eq!(e.execute_mention.as_deref(), Some("constaté sans relevé"));
    assert!(
        sqlx::query("UPDATE ent_pay_remboursement SET montant_centimes = 1 WHERE id = $1")
            .bind(id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // La banque renvoie finalement le virement : le montant revient au crédit, une seule fois, et le payeur est prévenu.
    let reste = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), false)
        .await
        .unwrap()[0]
        .reste_centimes;
    let rejet = RejeterRemboursementBody {
        rejete_le: aujourd_hui(),
        motif: "Compte clos".into(),
    };
    let trop_tot = RejeterRemboursementBody {
        rejete_le: aujourd_hui() - chrono::Duration::days(1),
        ..rejet.clone()
    };
    assert!(ent
        .rejeter_remboursement_for_actor(etab, gu, gr, id, &trop_tot)
        .await
        .is_err());
    let rj = ent
        .rejeter_remboursement_for_actor(etab, gu, gr, id, &rejet)
        .await
        .unwrap();
    assert_eq!(
        (rj.statut.as_str(), rj.motif_rejet.as_deref()),
        ("rejete", Some("Compte clos"))
    );
    let rendu = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), false)
        .await
        .unwrap()[0]
        .reste_centimes;
    assert_eq!(rendu, reste + rj.montant_centimes);
    assert!(matches!(
        ent.rejeter_remboursement_for_actor(etab, gu, gr, id, &rejet)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let avis: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'paiements.remboursement_rejete'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(avis >= 1);

    // Annulation avant la remise : le montant revient au crédit.
    let dem2 = ent
        .demander_remboursement_for_actor(
            etab,
            gu,
            gr,
            credit,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: Some(1_500),
            },
        )
        .await
        .unwrap();
    assert_eq!(dem2.iban_masque, None);
    let a = ent
        .annuler_remboursement_for_actor(
            etab,
            gu,
            gr,
            dem2.id,
            &AnnulerRemboursementBody {
                motif: "Erreur de saisie".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(a.statut, "annule");
    assert!(matches!(
        ent.rejeter_remboursement_for_actor(etab, gu, gr, dem2.id, &rejet)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let fin = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), false)
        .await
        .unwrap();
    assert_eq!(fin[0].reste_centimes, rendu);

    // Le demandeur ne valide jamais sa propre demande.
    if ex.iter().any(|p| p.0 == gu) {
        let d3 = ent
            .demander_remboursement_for_actor(
                etab,
                gu,
                gr,
                credit,
                &DemanderRemboursementBody {
                    mode: "cheque".into(),
                    montant_centimes: Some(100),
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            ent.valider_remboursement_for_actor(etab, gu, gr, d3.id)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ));
    }
    // Le virement vers un foyer sans mandat actif est refusé : l'IBAN n'est pas vérifié.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'suspendu' WHERE id = $1")
        .bind(f.mandat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(matches!(
        ent.demander_remboursement_for_actor(
            etab,
            gu,
            gr,
            credit,
            &DemanderRemboursementBody {
                mode: "virement".into(),
                montant_centimes: Some(100)
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn seconde_validation_au_dela_du_seuil_par_une_autre_personne() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (f, credit) = credit_prepare(&ent, &c, 100_000).await;
    let ex = exporteurs(&ent, &c).await;
    // Le seuil est posé à 500 € pour ce foyer de test.
    let maj = sqlx::query("UPDATE ent_fin_parametres SET lot_seuil_seconde_validation_centimes = 50000 WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    if maj.rows_affected() == 0 {
        sqlx::query("INSERT INTO ent_fin_parametres (etablissement_id, lot_seuil_seconde_validation_centimes) VALUES ($1, 50000)")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    let dem = ent
        .demander_remboursement_for_actor(
            etab,
            gu,
            gr,
            credit,
            &DemanderRemboursementBody {
                mode: "virement".into(),
                montant_centimes: Some(80_000),
            },
        )
        .await
        .unwrap();
    assert!(dem.seconde_validation_requise);
    let _ = f;
    let valideurs: Vec<_> = ex.iter().filter(|p| p.0 != gu).copied().collect();
    if valideurs.len() >= 2 {
        let a = ent
            .valider_remboursement_for_actor(etab, valideurs[0].0, valideurs[0].1, dem.id)
            .await
            .unwrap();
        assert_eq!(a.statut, "attente_seconde_validation");
        assert!(
            matches!(
                ent.valider_remboursement_for_actor(etab, valideurs[0].0, valideurs[0].1, dem.id)
                    .await,
                Err(EntDbError::ConflitDossier(_))
            ),
            "même personne"
        );
        let b = ent
            .valider_remboursement_for_actor(etab, valideurs[1].0, valideurs[1].1, dem.id)
            .await
            .unwrap();
        assert_eq!(b.statut, "valide");
    } else if let Some(p) = valideurs.first() {
        let a = ent
            .valider_remboursement_for_actor(etab, p.0, p.1, dem.id)
            .await
            .unwrap();
        assert_eq!(a.statut, "attente_seconde_validation");
        assert!(matches!(
            ent.valider_remboursement_for_actor(etab, p.0, p.1, dem.id)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ));
    }
    sqlx::query("UPDATE ent_fin_parametres SET lot_seuil_seconde_validation_centimes = 5000000 WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}
