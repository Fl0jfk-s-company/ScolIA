//! Socle 34 santé, lot S1 : niveaux d'activation, avis du DPO, cercle de soins, journal des accès, accès d'urgence et
//! majorité, éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.
//!
//! Chaque test part d'un établissement semé, revenu en N-0 après le semis.

use super::*;
use crate::droits_repo::{Droit, RoleSaisie};
use crate::sante_s1::{AjoutMembre, Attester, FiltreJournal};
use chrono::Duration;
use ent_auth::{Action, Portee, Role};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

/// Un rôle paramétré « DPO » (attester l'avis, lire le module et le journal) attribué à un compte du personnel.
async fn dpo(ent: &PgEnt, cast: &LaboCast) -> (Uuid, &'static str) {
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
                nom: format!("DPO santé {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![
                    droit(Action::SanteModuleAttester),
                    droit(Action::SanteModuleLire),
                    droit(Action::SanteJournalLire),
                ],
            },
        )
        .await
        .expect("rôle DPO");
    let compte = cast.comptas[0].user_id;
    ent.attribuer_role_for_actor(etab, cast.admin.user_id, "admin", role.id, compte, None)
        .await
        .expect("attribution");
    (compte, "compta")
}

fn avis(niveau: &str, favorable: bool, avis_le: chrono::NaiveDate) -> Attester {
    Attester {
        niveau: niveau.into(),
        avis: if favorable {
            "favorable"
        } else {
            "defavorable"
        }
        .into(),
        reference: "Avis DPO n° 2026-14".into(),
        avis_le,
        document_id: None,
    }
}

async fn compter(ent: &PgEnt, sql: &str, etab: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn s1_niveaux_avis_du_dpo_et_cercle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let inf = (cast.infirmieres[0].user_id, Role::Infirmerie.as_str());
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    assert!(
        !ent.module_sante_actif(etab).await.unwrap(),
        "N-0 par défaut"
    );

    // Lecture du module : direction, infirmerie ; ni le professeur ni la CPE.
    assert!(interdit(
        ent.sante_module_etat_for_actor(etab, cast.prof.user_id, "prof")
            .await
    ));
    assert!(interdit(
        ent.sante_module_etat_for_actor(etab, cast.cpe.user_id, "cpe")
            .await
    ));
    assert!(ent
        .sante_module_etat_for_actor(etab, inf.0, inf.1)
        .await
        .is_ok());
    let e = ent
        .sante_module_etat_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert_eq!(e.niveau, "n0");
    assert!(e.cercle_vide && !e.n2_disponible);

    // Demande : N-2 refusé (pas de cabinet HDS) ; N-1 demandé ; activation refusée sans avis du DPO.
    assert!(refus(
        ent.sante_module_demander_for_actor(etab, dir.0, dir.1, "n2")
            .await
    ));
    assert!(
        interdit(
            ent.sante_module_demander_for_actor(etab, inf.0, inf.1, "n1")
                .await
        ),
        "la direction seule"
    );
    let e = ent
        .sante_module_demander_for_actor(etab, dir.0, dir.1, "n1")
        .await
        .unwrap();
    assert_eq!(e.demande.as_deref(), Some("n1"));
    assert!(
        refus(
            ent.sante_module_activer_for_actor(etab, dir.0, dir.1, "n1")
                .await
        ),
        "sans avis du DPO"
    );
    assert!(refus(
        ent.sante_module_activer_for_actor(etab, dir.0, dir.1, "n2")
            .await
    ));

    // L'avis du DPO : personne par défaut (ni la direction), le rôle paramétré du DPO ; jamais futur ; une ligne.
    assert!(interdit(
        ent.sante_module_attester_for_actor(etab, dir.0, dir.1, avis("n1", true, jour))
            .await
    ));
    let d = dpo(&ent, &cast).await;
    assert!(refus(
        ent.sante_module_attester_for_actor(
            etab,
            d.0,
            d.1,
            avis("n1", true, jour + Duration::days(1))
        )
        .await
    ));
    let mut multi = avis("n1", true, jour);
    multi.reference = "Avis\nDPO".into();
    assert!(refus(
        ent.sante_module_attester_for_actor(etab, d.0, d.1, multi)
            .await
    ));
    ent.sante_module_attester_for_actor(etab, d.0, d.1, avis("n1", false, jour))
        .await
        .unwrap();
    assert!(
        refus(
            ent.sante_module_activer_for_actor(etab, dir.0, dir.1, "n1")
                .await
        ),
        "avis défavorable"
    );
    let favorable = ent
        .sante_module_attester_for_actor(etab, d.0, d.1, avis("n1", true, jour))
        .await
        .unwrap();
    assert!(
        refus(
            ent.sante_module_activer_for_actor(etab, dir.0, dir.1, "n1")
                .await
        ),
        "cercle vide"
    );

    // Cercle : jamais soi-même ; rôle admis par fonction ; une remplaçante a une fin ; pas de référent PAI quand une
    // infirmière est en fonction.
    let membre = |user_id, fonction: &str, au| AjoutMembre {
        user_id,
        fonction: fonction.into(),
        du: jour,
        au,
    };
    assert!(refus(
        ent.sante_cercle_ajouter_for_actor(etab, dir.0, dir.1, membre(dir.0, "referent_pai", None))
            .await
    ));
    assert!(refus(
        ent.sante_cercle_ajouter_for_actor(
            etab,
            dir.0,
            dir.1,
            membre(cast.prof.user_id, "infirmier", None)
        )
        .await
    ));
    assert!(refus(
        ent.sante_cercle_ajouter_for_actor(etab, dir.0, dir.1, membre(inf.0, "remplacant", None))
            .await
    ));
    assert!(interdit(
        ent.sante_cercle_ajouter_for_actor(etab, inf.0, inf.1, membre(inf.0, "infirmier", None))
            .await
    ));
    let m = ent
        .sante_cercle_ajouter_for_actor(etab, dir.0, dir.1, membre(inf.0, "infirmier", None))
        .await
        .unwrap();
    assert!(m.actif);
    assert!(
        refus(
            ent.sante_cercle_ajouter_for_actor(
                etab,
                dir.0,
                dir.1,
                membre(inf.0, "infirmier", None)
            )
            .await
        ),
        "déjà en fonction"
    );
    assert!(
        refus(
            ent.sante_cercle_ajouter_for_actor(
                etab,
                dir.0,
                dir.1,
                membre(cast.cpe.user_id, "referent_pai", None)
            )
            .await
        ),
        "pas de référent PAI avec une infirmière en fonction"
    );

    // Activation N-1 ; le module s'ouvre ; journal de configuration.
    let e = ent
        .sante_module_activer_for_actor(etab, dir.0, dir.1, "n1")
        .await
        .unwrap();
    assert_eq!(
        (
            e.niveau.as_str(),
            e.attestation_en_vigueur,
            e.demande.as_deref()
        ),
        ("n1", Some(favorable.id), None)
    );
    assert!(!e.cercle_vide);
    assert!(ent.module_sante_actif(etab).await.unwrap());
    let actions: Vec<&str> = e.journal.iter().map(|l| l.action.as_str()).collect();
    for a in ["demande", "attestation", "cercle_ajout", "activation"] {
        assert!(actions.contains(&a), "{a} absent du journal : {actions:?}");
    }

    // Défense en base : jamais N-2, jamais supprimé, attestation en vigueur non révocable directement, journal en
    // ajout seul, cercle jamais supprimé.
    let pv = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_san_niveau SET niveau = 'n2' WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_san_niveau WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(sqlx::query("UPDATE ent_san_attestation SET revoquee_le = now(), revoquee_par = $2, motif_revocation = 'essai direct'
                          WHERE etablissement_id = $1 AND id = $3")
        .bind(etab).bind(d.0).bind(favorable.id).execute(pv).await.is_err(), "révoquer en vigueur sans revenir en N-0");
    assert!(
        sqlx::query("UPDATE ent_san_attestation SET avis = 'defavorable' WHERE id = $1")
            .bind(favorable.id)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_san_niveau_journal WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pv)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_san_cercle_membre WHERE id = $1")
            .bind(m.id)
            .execute(pv)
            .await
            .is_err()
    );

    // L'ancienne bascule passe par les niveaux : plus d'activation par l'administrateur (R-S1).
    assert!(ent
        .definir_module_sante(etab, cast.admin.user_id, "admin", false)
        .await
        .is_err());
    assert!(ent.module_sante_actif(etab).await.unwrap());

    // Révocation par le DPO : retour en N-0 dans la même transaction, module fermé.
    assert!(refus(
        ent.sante_module_revoquer_attestation_for_actor(etab, d.0, d.1, favorable.id, "non")
            .await
    ));
    let e = ent
        .sante_module_revoquer_attestation_for_actor(
            etab,
            d.0,
            d.1,
            favorable.id,
            "Avis retiré par le DPO",
        )
        .await
        .unwrap();
    assert_eq!(e.niveau, "n0");
    assert!(!ent.module_sante_actif(etab).await.unwrap());
    assert!(e.journal.iter().any(|l| l.action == "revocation"));
    assert!(
        refus(
            ent.sante_module_activer_for_actor(etab, dir.0, dir.1, "n1")
                .await
        ),
        "l'avis révoqué ne compte plus"
    );

    // Nouvel avis, ancienne bascule (direction), puis désactivation motivée.
    ent.sante_module_attester_for_actor(etab, d.0, d.1, avis("n1", true, jour))
        .await
        .unwrap();
    assert!(ent
        .definir_module_sante(etab, dir.0, dir.1, true)
        .await
        .unwrap());
    assert!(refus(
        ent.sante_module_desactiver_for_actor(etab, dir.0, dir.1, "")
            .await
    ));
    let e = ent
        .sante_module_desactiver_for_actor(etab, dir.0, dir.1, "Fin de l'année scolaire")
        .await
        .unwrap();
    assert_eq!(e.niveau, "n0");
    assert!(
        refus(
            ent.sante_module_desactiver_for_actor(etab, dir.0, dir.1, "Encore")
                .await
        ),
        "déjà en N-0"
    );

    // Retrait du membre (une fois) : le cercle redevient vide ; le référent PAI devient possible.
    assert!(refus(
        ent.sante_cercle_retirer_for_actor(etab, dir.0, dir.1, m.id, "non")
            .await
    ));
    ent.sante_cercle_retirer_for_actor(etab, dir.0, dir.1, m.id, "Départ de l'infirmière")
        .await
        .unwrap();
    assert!(ent
        .sante_cercle_retirer_for_actor(etab, dir.0, dir.1, m.id, "Départ de l'infirmière")
        .await
        .is_err());
    ent.sante_cercle_ajouter_for_actor(
        etab,
        dir.0,
        dir.1,
        membre(cast.cpe.user_id, "referent_pai", None),
    )
    .await
    .unwrap();
    let e = ent
        .sante_module_etat_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap();
    assert!(e.cercle_vide && e.mode_sans_infirmiere);

    // SAN-305 : module rouvert sans infirmière → la direction est prévenue, une seule fois dans la semaine.
    assert!(
        !ent.sante_cercle_alerter(etab).await.unwrap(),
        "module fermé : rien"
    );
    assert!(ent
        .definir_module_sante(etab, dir.0, dir.1, true)
        .await
        .unwrap());
    assert!(ent.sante_cercle_alerter(etab).await.unwrap());
    assert!(ent.sante_cercle_alerter(etab).await.unwrap());
    let avis_dir = compter(
        &ent,
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'sante.cercle_vide'
           AND destinataire_user_id IN (SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction')",
        etab,
    )
    .await;
    assert!(avis_dir >= 1);
    ent.sante_module_desactiver_for_actor(etab, dir.0, dir.1, "Fin de l'essai")
        .await
        .unwrap();

    // Dossier d'avis du DPO : la matrice ne donne la santé à aucun profil hors du cercle ; lecture tracée.
    let dossier = ent
        .sante_dossier_dpo_for_actor(etab, d.0, d.1)
        .await
        .unwrap();
    let direction = dossier
        .matrice
        .iter()
        .find(|r| r.role == "direction")
        .unwrap();
    assert!(
        !direction.droits.contains(&"sante.lire")
            && direction.droits.contains(&"sante.module.gerer")
    );
    assert!(!dossier.donnees_indirectes.is_empty() && !dossier.jamais_en_n1.is_empty());
    assert!(interdit(
        ent.sante_dossier_dpo_for_actor(etab, cast.prof.user_id, "prof")
            .await
    ));
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = 'dossier_dpo'",
                       etab).await, 1);
}

#[tokio::test]
async fn s1_journal_des_acces_urgence_et_majorite() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let inf = (cast.infirmieres[0].user_id, Role::Infirmerie.as_str());
    let cpe = (cast.cpe.user_id, "cpe");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.activer_module_sante_test(etab).await;
    assert!(ent.module_sante_actif(etab).await.unwrap());

    // Lecture de santé : tracée dans le journal des accès santé, plus dans le journal d'audit général (R-S8).
    let fiches =
        "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = 'fiche'";
    let avant = compter(&ent, fiches, etab).await;
    ent.get_fiche_sante_for_actor(etab, inf.0, inf.1, lea)
        .await
        .unwrap();
    assert_eq!(compter(&ent, fiches, etab).await, avant + 1);
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'fiche_sante'",
                       etab).await, 0);

    // Journal : l'infirmerie du cercle seulement (ni hors cercle, ni la direction) ; sa lecture est tracée.
    assert!(
        interdit(
            ent.sante_journal_acces_for_actor(etab, inf.0, inf.1, FiltreJournal::default())
                .await
        ),
        "infirmière hors du cercle"
    );
    assert!(interdit(
        ent.sante_journal_acces_for_actor(etab, dir.0, dir.1, FiltreJournal::default())
            .await
    ));
    ent.sante_cercle_ajouter_for_actor(
        etab,
        dir.0,
        dir.1,
        AjoutMembre {
            user_id: inf.0,
            fonction: "infirmier".into(),
            du: jour,
            au: None,
        },
    )
    .await
    .unwrap();
    let j = ent
        .sante_journal_acces_for_actor(etab, inf.0, inf.1, FiltreJournal::default())
        .await
        .unwrap();
    assert!(j
        .iter()
        .any(|l| l.categorie == "fiche" && l.eleve_id == Some(lea) && l.lecteur_id == inf.0));
    assert!(compter(&ent, "SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = 'journal'",
                    etab).await >= 1);

    // Urgence (SAN-307) : vie scolaire, motif de la liste, fiche minimale, tracée et signalée ; seuil signalé, jamais
    // refusé.
    assert!(refus(
        ent.sante_urgence_ouvrir_for_actor(etab, cpe.0, cpe.1, lea, "fievre")
            .await
    ));
    assert!(interdit(
        ent.sante_urgence_ouvrir_for_actor(etab, cast.prof.user_id, "prof", lea, "malaise")
            .await
    ));
    let f = ent
        .sante_urgence_ouvrir_for_actor(etab, cpe.0, cpe.1, lea, "malaise")
        .await
        .unwrap();
    assert_eq!(f.niveau, "minimale");
    assert!(f.protocole_urgence.is_none() && f.medecin_nom.is_none());
    for _ in 0..5 {
        ent.sante_urgence_ouvrir_for_actor(etab, cpe.0, cpe.1, lea, "blessure")
            .await
            .unwrap();
    }
    let urgences = ent
        .sante_journal_acces_for_actor(
            etab,
            inf.0,
            inf.1,
            FiltreJournal {
                eleve_id: Some(lea),
                urgences_seulement: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(urgences.len(), 6);
    assert!(urgences
        .iter()
        .all(|l| l.contexte == "urgence" && l.motif_urgence.is_some()));
    assert_eq!(
        urgences.iter().filter(|l| l.seuil_depasse).count(),
        1,
        "la sixième dépasse le seuil"
    );
    let e = ent
        .sante_module_etat_for_actor(etab, inf.0, inf.1)
        .await
        .unwrap();
    assert_eq!(e.acces_urgence_non_vus, 6);
    ent.sante_urgence_accuser_for_actor(etab, inf.0, inf.1, urgences[0].id)
        .await
        .unwrap();
    assert!(
        ent.sante_urgence_accuser_for_actor(etab, inf.0, inf.1, urgences[0].id)
            .await
            .is_err(),
        "une fois"
    );
    assert!(interdit(
        ent.sante_urgence_accuser_for_actor(etab, cpe.0, cpe.1, urgences[1].id)
            .await
    ));
    let pv = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_san_acces SET categorie = 'pai' WHERE id = $1")
            .bind(urgences[1].id)
            .execute(pv)
            .await
            .is_err(),
        "ajout seul"
    );
    assert!(
        sqlx::query("DELETE FROM ent_san_acces WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pv)
            .await
            .is_err()
    );

    // Majorité (R-S13) : l'accès du titulaire se ferme ; l'élève majeur le rouvre et le révoque.
    let el = cast
        .eleves
        .iter()
        .find(|e| e.compte.is_some())
        .expect("élève avec compte");
    let compte = el.compte.as_ref().unwrap().user_id;
    let parent = el.parent.user_id;
    let autorise = || async {
        sqlx::query_scalar::<_, bool>("SELECT ent_san_famille_autorisee($1, $2, $3)")
            .bind(etab)
            .bind(parent)
            .bind(el.id)
            .fetch_one(pv)
            .await
            .unwrap()
    };
    assert!(autorise().await, "mineur : le titulaire avec autorité lit");
    assert!(
        refus(
            ent.sante_acces_majeur_ouvrir_for_actor(etab, compte, "eleve", parent)
                .await
        ),
        "avant la majorité"
    );
    sqlx::query("INSERT INTO ent_eleve_capacite (id, etablissement_id, eleve_id, nature, du, piece_document_id)
                 VALUES ($1, $2, $3, 'emancipation', ent_aujourdhui_etab($2) - 1, $4)")
        .bind(Uuid::new_v4()).bind(etab).bind(el.id).bind(Uuid::new_v4()).execute(pv).await.unwrap();
    assert!(!autorise().await, "majeur : accès fermé");
    assert!(interdit(
        ent.sante_acces_majeur_ouvrir_for_actor(etab, parent, "parent", parent)
            .await
    ));
    assert!(
        ent.sante_acces_majeur_ouvrir_for_actor(etab, compte, "eleve", cast.prof.user_id)
            .await
            .is_err(),
        "seulement un compte lié"
    );
    let a = ent
        .sante_acces_majeur_ouvrir_for_actor(etab, compte, "eleve", parent)
        .await
        .unwrap();
    assert!(autorise().await, "rouvert par l'élève");
    assert!(
        refus(
            ent.sante_acces_majeur_ouvrir_for_actor(etab, compte, "eleve", parent)
                .await
        ),
        "déjà ouvert"
    );
    assert_eq!(
        ent.sante_acces_majeur_for_actor(etab, compte, "eleve")
            .await
            .unwrap()
            .len(),
        1
    );
    ent.sante_acces_majeur_revoquer_for_actor(etab, compte, "eleve", a.id)
        .await
        .unwrap();
    assert!(!autorise().await, "révoqué");
    assert!(
        ent.sante_acces_majeur_revoquer_for_actor(etab, compte, "eleve", a.id)
            .await
            .is_err(),
        "une fois"
    );
}
