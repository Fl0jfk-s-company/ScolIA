//! Socle 17 (annonces), lot AN1a : parcours et attaques des publications contre la base locale (feature `labo`).
//! Cycle brouillon → aperçu → publication → fil → lecture → retrait ; empreinte périmée ; brouillons privés (PD-04) ;
//! portée de l'auteur (PD-05) ; interdiction de communication (PD-03) ; compte élève ; refus de forme.

use super::*;
use crate::publications::{ConfirmationPublication, ModifierPublication};
use crate::tests_evaluations::labo;
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
use ent_auth::Role;
use uuid::Uuid;

fn cmd(public: &str, criteres: Vec<CritereAudience>) -> CreerPublication {
    CreerPublication {
        etablissement_id: Uuid::nil(),
        auteur_user_id: Uuid::nil(),
        nature: "annonce".into(),
        rubrique_code: None,
        titre: "Sortie à la bibliothèque".into(),
        chapeau: Some("Jeudi matin".into()),
        corps: "Prévoir une carte de lecteur.".into(),
        public_vise: public.into(),
        importance: "normale".into(),
        justification_importance: None,
        criteres,
    }
}

fn classe(id: Uuid) -> CritereAudience {
    CritereAudience {
        sens: SensCritere::Inclure,
        type_: TypeCritere::Classe,
        cible_id: Some(id),
    }
}

async fn classe_de(ent: &PgEnt, etab: Uuid, libelle: &str) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT c.id FROM ent_classe c
          WHERE c.etablissement_id = $1 AND lower(btrim(c.libelle)) = lower($2)
            AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id)
          ORDER BY c.id LIMIT 1",
    )
    .bind(etab)
    .bind(libelle)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    id
}

async fn solder(ent: &PgEnt, etab: Uuid) {
    sqlx::query("UPDATE ent_notification_envoi SET statut = 'annule' WHERE etablissement_id = $1 AND statut = 'en_attente'")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn cycle_complet_publication_fil_lecture_retrait() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let rd = Role::Direction.as_str();
    let c4b = classe_de(&ent, etab, "4B").await;
    let (lily, tom) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let rp = Role::Parent.as_str();

    let v = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("responsables", vec![classe(c4b)]))
        .await
        .unwrap();
    assert_eq!((v.statut.as_str(), v.version), ("brouillon", 1));
    // PD-04 : un autre membre du personnel ne voit pas le brouillon.
    let adm = cast.administratif.user_id;
    let r = ent
        .pub_lire_une_for_actor(etab, adm, Role::Administratif.as_str(), v.id)
        .await;
    assert!(r.is_err(), "PD-04 : brouillon visible d'un tiers");
    // Modification : nouvelle version, l'ancienne reste.
    let v2 = ent
        .pub_modifier_for_actor(
            etab,
            dir,
            rd,
            v.id,
            ModifierPublication {
                titre: "Sortie à la médiathèque".into(),
                chapeau: None,
                corps: "Prévoir une carte.".into(),
                criteres: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(v2.version, 2);
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_pub_version WHERE publication_id = $1")
            .bind(v.id)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(n, 2, "les versions s'ajoutent, aucune n'est réécrite");
    // Aperçu puis publication ; une empreinte fausse est refusée.
    let ap = ent.pub_apercu_for_actor(etab, dir, rd, v.id).await.unwrap();
    assert!(ap.nb_eleves > 0 && ap.nb_destinataires > 0);
    let r = ent
        .pub_publier_for_actor(
            etab,
            dir,
            rd,
            v.id,
            ConfirmationPublication {
                empreinte: "0".repeat(64),
                nb_destinataires: ap.nb_destinataires,
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    // Un autre que l'auteur ne publie pas le brouillon.
    let r = ent
        .pub_publier_for_actor(
            etab,
            cast.directions.get(1).map(|p| p.user_id).unwrap_or(adm),
            rd,
            v.id,
            ConfirmationPublication {
                empreinte: ap.empreinte.clone(),
                nb_destinataires: ap.nb_destinataires,
            },
        )
        .await;
    assert!(r.is_err());
    let pubd = ent
        .pub_publier_for_actor(
            etab,
            dir,
            rd,
            v.id,
            ConfirmationPublication {
                empreinte: ap.empreinte.clone(),
                nb_destinataires: ap.nb_destinataires,
            },
        )
        .await
        .unwrap();
    assert_eq!(pubd.statut, "publiee");
    assert_eq!(
        pubd.nb_destinataires as usize,
        ap.nb_destinataires.max(pubd.nb_destinataires as usize)
    );
    // Deux publications du même brouillon : refus.
    assert!(ent
        .pub_publier_for_actor(
            etab,
            dir,
            rd,
            v.id,
            ConfirmationPublication {
                empreinte: ap.empreinte.clone(),
                nb_destinataires: ap.nb_destinataires
            }
        )
        .await
        .is_err());
    // Fil : le parent de la 4B lit ; le parent d'une autre classe non.
    let fil = ent.pub_fil_for_actor(etab, lily, rp).await.unwrap();
    let ligne = fil
        .iter()
        .find(|f| f.id == v.id)
        .expect("Lily reçoit la publication");
    assert_eq!(ligne.titre, "Sortie à la médiathèque");
    assert!(!ligne.lue);
    assert!(ent
        .pub_fil_for_actor(etab, tom, rp)
        .await
        .unwrap()
        .iter()
        .all(|f| f.id != v.id));
    // Lecture : un jour ; refusée pour qui n'est pas destinataire.
    assert!(ent
        .pub_marquer_lue_for_actor(etab, tom, rp, v.id)
        .await
        .is_err());
    ent.pub_marquer_lue_for_actor(etab, lily, rp, v.id)
        .await
        .unwrap();
    ent.pub_marquer_lue_for_actor(etab, lily, rp, v.id)
        .await
        .unwrap();
    assert!(
        ent.pub_fil_for_actor(etab, lily, rp)
            .await
            .unwrap()
            .iter()
            .find(|f| f.id == v.id)
            .unwrap()
            .lue
    );
    // Retrait : motif obligatoire, une seule fois, le fil se vide, ce qui n'est pas parti est annulé.
    assert!(ent
        .pub_retirer_for_actor(etab, dir, rd, v.id, "  ")
        .await
        .is_err());
    let r = ent
        .pub_retirer_for_actor(etab, dir, rd, v.id, "date erronée")
        .await
        .unwrap();
    assert_eq!(r.statut, "retiree");
    assert!(ent
        .pub_retirer_for_actor(etab, dir, rd, v.id, "encore")
        .await
        .is_err());
    assert!(ent
        .pub_fil_for_actor(etab, lily, rp)
        .await
        .unwrap()
        .iter()
        .all(|f| f.id != v.id));
    let (att,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_notification_envoi WHERE source_type = 'systeme' AND source_id = $1 AND statut = 'en_attente'",
    )
    .bind(v.id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(att, 0);
    // Journal : créée, modifiée, aperçu, publiée, retirée.
    let (j,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT acte) FROM ent_pub_journal WHERE publication_id = $1",
    )
    .bind(v.id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(j, 5);
    // Ajout seul : ni version ni journal ne se réécrivent.
    assert!(
        sqlx::query("UPDATE ent_pub_version SET titre = 'x' WHERE publication_id = $1")
            .bind(v.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_pub_journal WHERE publication_id = $1")
            .bind(v.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    solder(&ent, etab).await;
}

#[tokio::test]
async fn refus_de_forme_et_de_cible() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let rd = Role::Direction.as_str();
    let c4b = classe_de(&ent, etab, "4B").await;
    let refuse =
        |r: Result<crate::publications::PublicationVue, EntDbError>| assert!(r.is_err(), "{r:?}");
    // Cible d'un autre établissement ou inconnue.
    refuse(
        ent.pub_creer_for_actor(
            etab,
            dir,
            rd,
            cmd("responsables", vec![classe(Uuid::new_v4())]),
        )
        .await,
    );
    // Sans inclusion.
    refuse(
        ent.pub_creer_for_actor(
            etab,
            dir,
            rd,
            cmd(
                "responsables",
                vec![CritereAudience {
                    sens: SensCritere::Exclure,
                    type_: TypeCritere::Classe,
                    cible_id: Some(c4b),
                }],
            ),
        )
        .await,
    );
    // Public « personnels » : pas dans ce lot.
    refuse(
        ent.pub_creer_for_actor(etab, dir, rd, cmd("personnels", vec![classe(c4b)]))
            .await,
    );
    // Nature non ouverte.
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.nature = "note_service".into();
    refuse(ent.pub_creer_for_actor(etab, dir, rd, c).await);
    // Importante sans justification ; balisage HTML ; titre trop long.
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.importance = "importante".into();
    refuse(ent.pub_creer_for_actor(etab, dir, rd, c).await);
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.corps = "<script>alert(1)</script>".into();
    refuse(ent.pub_creer_for_actor(etab, dir, rd, c).await);
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.titre = "é".repeat(121);
    refuse(ent.pub_creer_for_actor(etab, dir, rd, c).await);
    // Une publication importante, justifiée, est acceptée.
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.importance = "importante".into();
    c.justification_importance = Some("Changement d'horaire demain".into());
    let v = ent.pub_creer_for_actor(etab, dir, rd, c).await.unwrap();
    assert_eq!(v.importance, "importante");
    // Une classe qui n'a aucun élève n'atteint personne : l'aperçu refuse.
    let (vide,): (Uuid,) = sqlx::query_as(
        "SELECT c.id FROM ent_classe c WHERE c.etablissement_id = $1
            AND NOT EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id)
          LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap_or((Uuid::nil(),));
    if !vide.is_nil() {
        let v = ent
            .pub_creer_for_actor(etab, dir, rd, cmd("responsables", vec![classe(vide)]))
            .await
            .unwrap();
        assert!(ent.pub_apercu_for_actor(etab, dir, rd, v.id).await.is_err());
    }
    // Rubriques : liste courte, code valide, réservé à l'établissement entier.
    assert!(ent
        .pub_rubrique_creer_for_actor(etab, dir, rd, "Code Invalide", "X", 0)
        .await
        .is_err());
    let r = ent
        .pub_rubrique_creer_for_actor(etab, dir, rd, "vie_scolaire", "Vie scolaire", 1)
        .await
        .unwrap();
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.rubrique_code = Some("vie_scolaire".into());
    let v = ent.pub_creer_for_actor(etab, dir, rd, c).await.unwrap();
    assert_eq!(v.rubrique.as_deref(), Some("vie_scolaire"));
    let _ = r;
    let mut c = cmd("responsables", vec![classe(c4b)]);
    c.rubrique_code = Some("inconnue".into());
    refuse(ent.pub_creer_for_actor(etab, dir, rd, c).await);
}

#[tokio::test]
async fn portee_de_l_auteur_limite_a_ses_classes() {
    use crate::delegation::{DelegationSaisie, DroitDelegue};
    use crate::ref_commun::Acteur;
    use ent_auth::{Action, Portee};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, prof) = (cast.etablissement_id, cast.prof.user_id);
    let rp = Role::Prof.as_str();
    let d = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    };
    let _ = ent
        .delegation_accorder(
            &d,
            &DelegationSaisie {
                delegue_user_id: prof,
                droits: vec![DroitDelegue {
                    action: Action::AnnoncesPublier.code().into(),
                    portee: Portee::MesClasses.code().into(),
                    cibles: vec![],
                }],
                debut: None,
                fin: domain_eleve::horloge::jour_paris() + chrono::Duration::days(5),
                motif: "Annonces de classe".into(),
            },
        )
        .await;
    let c4b = classe_de(&ent, etab, "4B").await;
    let c5a = classe_de(&ent, etab, "5A").await;
    // Jamais à tout l'établissement.
    let tout = CritereAudience {
        sens: SensCritere::Inclure,
        type_: TypeCritere::Etablissement,
        cible_id: None,
    };
    assert!(matches!(
        ent.pub_creer_for_actor(etab, prof, rp, cmd("responsables", vec![tout]))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // À sa classe : oui, et il publie.
    let v = ent
        .pub_creer_for_actor(etab, prof, rp, cmd("responsables", vec![classe(c4b)]))
        .await
        .unwrap();
    let ap = ent
        .pub_apercu_for_actor(etab, prof, rp, v.id)
        .await
        .unwrap();
    ent.pub_publier_for_actor(
        etab,
        prof,
        rp,
        v.id,
        ConfirmationPublication {
            empreinte: ap.empreinte,
            nb_destinataires: ap.nb_destinataires,
        },
    )
    .await
    .unwrap();
    // À une classe qui n'est pas la sienne : refus, jamais réduit en silence.
    let v5 = ent
        .pub_creer_for_actor(etab, prof, rp, cmd("responsables", vec![classe(c5a)]))
        .await
        .unwrap();
    assert!(matches!(
        ent.pub_apercu_for_actor(etab, prof, rp, v5.id).await,
        Err(EntDbError::Forbidden)
    ));
    // Il ne retire pas la publication d'un autre ; la direction, si.
    let rd = Role::Direction.as_str();
    let vd = ent
        .pub_creer_for_actor(
            etab,
            cast.direction.user_id,
            rd,
            cmd("responsables", vec![classe(c4b)]),
        )
        .await
        .unwrap();
    assert!(ent
        .pub_retirer_for_actor(etab, prof, rp, vd.id, "essai")
        .await
        .is_err());
    // Sa liste ne montre que les siennes.
    let mes = ent
        .pub_mes_publications_for_actor(etab, prof, rp)
        .await
        .unwrap();
    assert!(mes.iter().all(|p| p.auteur_user_id == prof));
    // Pas de rubrique créée par un auteur limité.
    assert!(matches!(
        ent.pub_rubrique_creer_for_actor(etab, prof, rp, "perso", "Perso", 0)
            .await,
        Err(EntDbError::Forbidden)
    ));
    solder(&ent, etab).await;
}

#[tokio::test]
async fn parent_interdit_de_communication_ne_lit_plus_et_compte_eleve_lit_ce_qui_le_vise() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let rd = Role::Direction.as_str();
    let (harry, lily) = (cast.eleve_lea_id, cast.parent_lea.user_id);
    let c4b = classe_de(&ent, etab, "4B").await;
    let publier = |public: &'static str| {
        let (ent, c4b) = (&ent, c4b);
        async move {
            let v = ent
                .pub_creer_for_actor(etab, dir, rd, cmd(public, vec![classe(c4b)]))
                .await
                .unwrap();
            let ap = ent.pub_apercu_for_actor(etab, dir, rd, v.id).await.unwrap();
            ent.pub_publier_for_actor(
                etab,
                dir,
                rd,
                v.id,
                ConfirmationPublication {
                    empreinte: ap.empreinte,
                    nb_destinataires: ap.nb_destinataires,
                },
            )
            .await
            .unwrap()
        }
    };
    let aux_parents = publier("responsables").await;
    let aux_eleves = publier("eleves").await;
    // Compte élève : lit « élèves », pas « responsables ».
    if let Some(c) = cast
        .eleves
        .iter()
        .find(|e| e.id == harry)
        .and_then(|e| e.compte.clone())
    {
        let fil = ent
            .pub_fil_for_actor(etab, c.user_id, Role::Eleve.as_str())
            .await
            .unwrap();
        assert!(
            fil.iter().any(|f| f.id == aux_eleves.id),
            "l'élève ne lit pas ce qui le vise"
        );
        assert!(
            fil.iter().all(|f| f.id != aux_parents.id),
            "l'élève lit ce qui vise ses responsables"
        );
    }
    // Le parent lit celle des responsables, pas celle des élèves.
    let fil = ent
        .pub_fil_for_actor(etab, lily, Role::Parent.as_str())
        .await
        .unwrap();
    assert!(fil.iter().any(|f| f.id == aux_parents.id));
    assert!(fil.iter().all(|f| f.id != aux_eleves.id));
    // PD-03 : une interdiction de communication visant ce parent ferme son fil, même pour du déjà publié.
    let (pid,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 LIMIT 1",
    )
    .bind(etab)
    .bind(lily)
    .bind(harry)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction
            (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4, ARRAY['communication'], 'decision_justice', 'ne pas communiquer',
                 ent_aujourdhui_etab($2) - 1, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(harry)
    .bind(pid)
    .bind(dir)
    .execute(ent.pool())
    .await
    .unwrap();
    let fil = ent
        .pub_fil_for_actor(etab, lily, Role::Parent.as_str())
        .await
        .unwrap();
    assert!(
        fil.iter().all(|f| f.id != aux_parents.id),
        "PD-03 : parent interdit de communication lit encore"
    );
    assert!(ent
        .pub_marquer_lue_for_actor(etab, lily, Role::Parent.as_str(), aux_parents.id)
        .await
        .is_err());
    sqlx::query("DELETE FROM ent_eleve_interdiction WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(harry)
        .execute(ent.pool())
        .await
        .ok();
    solder(&ent, etab).await;
}
