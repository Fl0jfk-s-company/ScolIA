//! Socle 30, lot CH3b : confirmation d'un brouillon d'action, contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Confirmer exécute une fois, journalise l'origine `assistant:<id>`, un rejeu ne ré-exécute pas ; autrui : introuvable | `confirmation_execute_une_fois` |
//! | État changé entre l'aperçu et la confirmation : `refuse_reverification`, rien d'exécuté | `etat_change_rien_execute` |
//! | N3 sans passkey refusé ; échec d'exécution : aucun fait, brouillon `echec` ; droit retiré : refusé | `n3_echec_et_droits` |

use crate::brouillons::{NouveauBrouillon, OrigineBrouillon};
use crate::ia_confirmation::{CommandeIa, Futur, IssueConfirmation, Simulation};
use crate::ia_repo::IaReglageModif;
use crate::service::PgEnt;
use crate::tests_evaluations::labo;
use crate::tests_paie_rh1::donner;
use domain_eleve::brouillon::{Parametre, Valeur};
use ent_auth::Action;
use sqlx::PgConnection;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

/// Commande de test : écrit une ligne `domaine = 'test_ia'` au journal métier ; l'état simulé dépend d'un drapeau.
struct Fausse {
    etat: &'static AtomicBool,
    echouer: bool,
}

impl CommandeIa for Fausse {
    fn code(&self) -> &'static str {
        "test.commande"
    }
    fn droit(&self) -> Action {
        Action::IaUtiliser
    }
    fn simuler<'a>(
        &'a self,
        _c: &'a mut PgConnection,
        _e: Uuid,
        _a: Uuid,
        _p: &'a [Parametre],
    ) -> Futur<'a, Simulation> {
        let s = if self.etat.load(Ordering::SeqCst) {
            "etat-B"
        } else {
            "etat-A"
        };
        Box::pin(async move {
            Ok(Simulation {
                etat_simule: s.into(),
                apercu_texte: format!("aperçu {s}"),
            })
        })
    }
    fn executer<'a>(
        &'a self,
        conn: &'a mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        _role: &'a str,
        _p: &'a [Parametre],
        _r: &'a [(String, Uuid)],
        origine: &'a str,
        cle: Uuid,
    ) -> Futur<'a, ()> {
        let echouer = self.echouer;
        Box::pin(async move {
            sqlx::query(
                "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at, origine)
                 VALUES ($1,$2,NULL,'test_ia','test.execute',$3,'{}'::jsonb,false,$4, now(), $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(cle.to_string())
            .bind(acteur)
            .bind(origine)
            .execute(&mut *conn)
            .await
            .map_err(crate::internat_nuit::db)?;
            if echouer {
                return Err(crate::service::EntDbError::SaisieInvalide("échec simulé"));
            }
            Ok(())
        })
    }
}

fn brouillon(auteur: Uuid, niveau: &str) -> NouveauBrouillon {
    NouveauBrouillon {
        origine: OrigineBrouillon::Assistant,
        commande_code: "test.commande".into(),
        auteur_user_id: Some(auteur),
        destinataire: None,
        regle_execution_id: None,
        conversation_id: None,
        niveau: niveau.into(),
        apercu_texte: "aperçu etat-A".into(),
        commentaire_ia: None,
        parametres: vec![Parametre {
            nom: "n".into(),
            valeur: Valeur::Entier(1),
        }],
        elements: vec![],
        etat_simule: "etat-A".into(),
        validite_minutes: None,
        session_creation_id: None,
    }
}

async fn preparer(ent: &PgEnt, etab: Uuid, adm: Uuid, prof: Uuid) {
    donner(ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    donner(ent, etab, prof, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

async fn faits(ent: &PgEnt, etab: Uuid, origine: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND domaine = 'test_ia' AND origine = $2")
        .bind(etab)
        .bind(origine)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

static ETAT_B: AtomicBool = AtomicBool::new(false);

#[tokio::test]
async fn confirmation_execute_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    ETAT_B.store(false, Ordering::SeqCst);
    let cmd = Fausse {
        etat: &ETAT_B,
        echouer: false,
    };
    let id = ent
        .brouillon_creer(etab, brouillon(prof, "N2"))
        .await
        .unwrap();
    // Autrui, même administrateur : introuvable.
    assert!(ent
        .ia_brouillon_confirmer(etab, adm, "admin", id, true, &cmd)
        .await
        .is_err());
    assert_eq!(
        ent.ia_brouillon_confirmer(etab, prof, "prof", id, false, &cmd)
            .await
            .unwrap(),
        IssueConfirmation::Execute
    );
    let origine = format!("assistant:{id}");
    assert_eq!(faits(&ent, etab, &origine).await, 1);
    // Rejeu : refusé, aucun second effet.
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "prof", id, false, &cmd)
        .await
        .is_err());
    assert_eq!(faits(&ent, etab, &origine).await, 1);
    let (etat,): (String,) = sqlx::query_as("SELECT etat FROM ent_brouillon_action WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "execute");
    // Abandonner un brouillon déjà exécuté : refusé.
    assert!(ent
        .ia_brouillon_abandonner(etab, prof, "prof", id)
        .await
        .is_err());
}

#[tokio::test]
async fn etat_change_rien_execute() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    let cmd = Fausse {
        etat: &ETAT_B,
        echouer: false,
    };
    ETAT_B.store(false, Ordering::SeqCst);
    let id = ent
        .brouillon_creer(etab, brouillon(prof, "N2"))
        .await
        .unwrap();
    ETAT_B.store(true, Ordering::SeqCst);
    let r = ent
        .ia_brouillon_confirmer(etab, prof, "prof", id, false, &cmd)
        .await
        .unwrap();
    assert_eq!(
        r,
        IssueConfirmation::RefuseReverification {
            nouvel_apercu: "aperçu etat-B".into()
        }
    );
    assert_eq!(faits(&ent, etab, &format!("assistant:{id}")).await, 0);
    let (etat,): (String,) = sqlx::query_as("SELECT etat FROM ent_brouillon_action WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "refuse_reverification");
    ETAT_B.store(false, Ordering::SeqCst);
}

#[tokio::test]
async fn n3_echec_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    preparer(&ent, etab, adm, prof).await;
    ETAT_B.store(false, Ordering::SeqCst);
    let ok = Fausse {
        etat: &ETAT_B,
        echouer: false,
    };
    // N3 sans session passkey : refusé et rien d'exécuté ; avec passkey : exécuté.
    let n3 = ent
        .brouillon_creer(etab, brouillon(prof, "N3"))
        .await
        .unwrap();
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "prof", n3, false, &ok)
        .await
        .is_err());
    assert_eq!(faits(&ent, etab, &format!("assistant:{n3}")).await, 0);
    assert_eq!(
        ent.ia_brouillon_confirmer(etab, prof, "prof", n3, true, &ok)
            .await
            .unwrap(),
        IssueConfirmation::Execute
    );
    // Échec d'exécution : le fait est annulé, le brouillon passe `echec`.
    let ko = Fausse {
        etat: &ETAT_B,
        echouer: true,
    };
    let b = ent
        .brouillon_creer(etab, brouillon(prof, "N1"))
        .await
        .unwrap();
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "prof", b, false, &ko)
        .await
        .is_err());
    assert_eq!(faits(&ent, etab, &format!("assistant:{b}")).await, 0);
    let (etat,): (String,) = sqlx::query_as("SELECT etat FROM ent_brouillon_action WHERE id = $1")
        .bind(b)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "echec");
    // Assistant coupé entre l'aperçu et la confirmation : refusé.
    let c = ent
        .brouillon_creer(etab, brouillon(prof, "N1"))
        .await
        .unwrap();
    ent.ia_desactiver(etab, adm, "admin").await.unwrap();
    assert!(ent
        .ia_brouillon_confirmer(etab, prof, "prof", c, false, &ok)
        .await
        .is_err());
    // Abandon par l'auteur seul.
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(ent
        .ia_brouillon_abandonner(etab, adm, "admin", c)
        .await
        .is_err());
    ent.ia_brouillon_abandonner(etab, prof, "prof", c)
        .await
        .unwrap();
}
