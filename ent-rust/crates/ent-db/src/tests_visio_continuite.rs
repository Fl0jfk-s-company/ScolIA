//! Socle 33, lots VI6, VI7, VI8, VI12, contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`, ignorés en local.
//! Chaque test a son établissement (cast semé au 2031-09-15) : aucune heure réelle n'entre dans les scénarios.
//!
//! | Règle | Test |
//! |---|---|
//! | R-VI26 plan reconduit et validé par le chef d'établissement | `plan_reconduit_et_valide` |
//! | R-VI27 à R-VI29, R-VI39, CVI-54, VIS-216 à VIS-226 | `activation_suivi_et_bilan` |
//! | R-VI22 à R-VI24, CVI-22, CVI-25 | `enregistrement_accords_publication_retrait` |
//! | R-VI41 purge du détail à 30 jours | `purge_du_detail_des_connexions` |

use super::*;
use crate::tests_accords_fo1::saisie;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use ent_auth::Role;
use ent_visio::Contexte;
use ent_visio::RoleSalle;
use uuid::Uuid;

fn jour(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}
fn inst(a: i32, m: u32, j: u32, h: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(a, m, j, h, 0, 0).unwrap()
}

struct Banc {
    ent: PgEnt,
    cast: LaboCast,
    etab: Uuid,
    classe: Uuid,
}

impl Banc {
    async fn neuf() -> Option<Banc> {
        let (ent, _) = labo().await?;
        let cast = PgEnt::from_pool(ent.pool_verif().clone())
            .seed_labo_cast_au(jour(2031, 9, 15))
            .await
            .expect("semis 2031");
        let etab = cast.etablissement_id;
        // Le semis daté n'amorce les classes que pour l'année courante : Léa et Tom sont inscrits en 4B de 2031-2032.
        let classe: Uuid = sqlx::query_scalar(
            "SELECT c.id FROM ent_classe c JOIN ent_annee_scolaire a ON a.id = c.annee_id \
              WHERE c.etablissement_id = $1 AND c.code = '4B' AND a.date_debut <= DATE '2031-09-15' AND a.date_fin >= DATE '2031-09-15'",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .expect("4B de 2031-2032");
        for eleve in [cast.eleve_lea_id, cast.eleve_tom_id] {
            sqlx::query(
                "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut, source) \
                 SELECT $1, $2, c.annee_id, $3, c.id, DATE '2031-09-01', 'saisie' FROM ent_classe c WHERE c.id = $4",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(classe)
            .execute(ent.pool_verif())
            .await
            .expect("inscription en 4B");
        }
        Some(Banc {
            ent,
            cast,
            etab,
            classe,
        })
    }

    fn dir(&self) -> (Uuid, &'static str) {
        (self.cast.direction.user_id, Role::Direction.as_str())
    }

    async fn seance(&self, le: NaiveDate) -> Uuid {
        let creneau = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_edt_creneau (id, etablissement_id, classe, matiere_libelle, prof_user_id, jour_semaine, heure_debut, heure_fin) \
             VALUES ($1,$2,'VI-TEST','Maths',$3,3,$4,$5)",
        )
        .bind(creneau)
        .bind(self.etab)
        .bind(self.cast.prof.user_id)
        .bind(NaiveTime::from_hms_opt(8, 0, 0).unwrap())
        .bind(NaiveTime::from_hms_opt(9, 0, 0).unwrap())
        .execute(self.ent.pool_verif())
        .await
        .unwrap();
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe, prof_user_id, matiere_libelle, heure_debut, heure_fin) \
             SELECT $1,$2,c.annee_id,$3,$4,c.id,c.libelle,$5,'Maths',$6,$7 FROM ent_classe c WHERE c.etablissement_id = $2 AND c.id = $8",
        )
        .bind(id)
        .bind(self.etab)
        .bind(creneau)
        .bind(le)
        .bind(self.cast.prof.user_id)
        .bind(NaiveTime::from_hms_opt(8, 0, 0).unwrap())
        .bind(NaiveTime::from_hms_opt(9, 0, 0).unwrap())
        .bind(self.classe)
        .execute(self.ent.pool_verif())
        .await
        .unwrap();
        id
    }
}

fn demande(scenario: &str) -> DemandeActivation {
    DemandeActivation {
        scenario: scenario.into(),
        motif: "intemperies".into(),
        debut: jour(2032, 1, 14),
        fin: Some(jour(2032, 1, 23)),
        perimetres: vec![Perimetre {
            type_perimetre: "etablissement".into(),
            cible_id: None,
        }],
    }
}

#[tokio::test]
async fn plan_reconduit_et_valide() {
    let Some(b) = Banc::neuf().await else { return };
    let (dir, dr) = b.dir();
    let t = inst(2031, 9, 16, 8);
    assert!(matches!(
        b.ent
            .continuite_preparer_a(b.etab, b.cast.prof.user_id, "prof", t)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let p = b
        .ent
        .continuite_preparer_a(b.etab, dir, dr, t)
        .await
        .unwrap();
    assert_eq!((p.plan.version, p.plan.etat.as_str()), (1, "brouillon"));
    assert_eq!(p.scenarios.len(), 3);
    assert_eq!(
        b.ent
            .continuite_preparer_a(b.etab, dir, dr, t)
            .await
            .unwrap()
            .plan
            .id,
        p.plan.id
    );
    // Un personnel ne voit pas le brouillon.
    assert!(b
        .ent
        .continuite_plan_a(b.etab, b.cast.prof.user_id, "prof", t)
        .await
        .unwrap()
        .is_none());
    // L'administrateur prépare mais ne valide pas : c'est le chef d'établissement.
    assert!(b
        .ent
        .continuite_valider_a(b.etab, b.cast.admin.user_id, "admin", p.plan.id, t)
        .await
        .is_err());
    b.ent
        .continuite_valider_a(b.etab, dir, dr, p.plan.id, t)
        .await
        .unwrap();
    assert!(
        b.ent
            .continuite_section_a(b.etab, dir, dr, p.plan.id, "outils", "autre")
            .await
            .is_err(),
        "plan figé"
    );
    b.ent
        .continuite_publier_a(b.etab, dir, dr, p.plan.id, Some("Résumé"), t)
        .await
        .unwrap();
    assert!(b
        .ent
        .continuite_plan_a(b.etab, b.cast.prof.user_id, "prof", t)
        .await
        .unwrap()
        .is_some());
    let v2 = b
        .ent
        .continuite_preparer_a(b.etab, dir, dr, t)
        .await
        .unwrap();
    assert_eq!(
        (v2.plan.version, v2.scenarios.len(), v2.sections.len()),
        (2, 3, p.sections.len())
    );
    let c = b
        .ent
        .continuite_controles_a(b.etab, dir, dr, t)
        .await
        .unwrap();
    assert!(c.plan_valide);
}

#[tokio::test]
async fn activation_suivi_et_bilan() {
    let Some(b) = Banc::neuf().await else { return };
    let (dir, dr) = b.dir();
    let cpe = b.cast.cpe.user_id;
    let lea = b.cast.eleve_lea_id;
    let t = inst(2032, 1, 14, 6);
    b.seance(jour(2032, 1, 14)).await;
    let d = demande("distance_totale");
    let ap = b
        .ent
        .continuite_apercu_a(b.etab, dir, dr, &d, t)
        .await
        .unwrap();
    assert!(!ap.plan_valide && ap.eleves >= 2 && ap.seances_proposees >= 1);
    // R-VI27 : pas sans confirmation, ni par un autre que la direction.
    assert!(b
        .ent
        .continuite_activer_a(b.etab, dir, dr, &d, false, t)
        .await
        .is_err());
    assert!(matches!(
        b.ent
            .continuite_activer_a(b.etab, cpe, "cpe", &d, true, t)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // CVI-54 : activation possible sans plan validé.
    let a = b
        .ent
        .continuite_activer_a(b.etab, dir, dr, &d, true, t)
        .await
        .unwrap();
    assert!(!b
        .ent
        .continuite_seances_a(b.etab, dir, dr, a)
        .await
        .unwrap()
        .is_empty());
    assert!(!b
        .ent
        .continuite_mes_seances_a(b.etab, b.cast.prof.user_id, "prof", t)
        .await
        .unwrap()
        .is_empty());
    assert!(b
        .ent
        .continuite_annonce_a(b.etab, dir, dr, a)
        .await
        .unwrap()
        .contains("14/01/2032"));

    let effectif: i64 = b
        .ent
        .continuite_tableau_a(b.etab, cpe, "cpe", a, t)
        .await
        .unwrap()
        .iter()
        .map(|l| l.effectif)
        .sum();
    let avant = b
        .ent
        .continuite_non_joints_a(b.etab, cpe, "cpe", a, t)
        .await
        .unwrap()
        .len();
    b.ent
        .continuite_contact_a(b.etab, cpe, "cpe", a, lea, "telephone", t)
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .continuite_non_joints_a(b.etab, cpe, "cpe", a, t)
            .await
            .unwrap()
            .len(),
        avant - 1
    );
    let tableau = b
        .ent
        .continuite_tableau_a(b.etab, cpe, "cpe", a, t)
        .await
        .unwrap();
    assert_eq!(tableau.iter().map(|l| l.effectif).sum::<i64>(), effectif);
    assert_eq!(tableau.iter().map(|l| l.contactes).sum::<i64>(), 1);
    // La semaine suivante, le contact ne compte plus.
    let s2 = inst(2032, 1, 20, 8);
    assert_eq!(
        b.ent
            .continuite_non_joints_a(b.etab, cpe, "cpe", a, s2)
            .await
            .unwrap()
            .len(),
        avant
    );
    // Un parent ne suit pas.
    assert!(matches!(
        b.ent
            .continuite_contact_a(
                b.etab,
                b.cast.parent_lea.user_id,
                "parent",
                a,
                lea,
                "message",
                t
            )
            .await,
        Err(EntDbError::Forbidden)
    ));

    // R-VI28 : liste prioritaire sans motif, réservée à la portée « établissement ».
    b.ent
        .continuite_prioritaire_a(b.etab, cpe, "cpe", lea, true, t)
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .continuite_prioritaires_a(b.etab, cpe, "cpe")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(b
        .ent
        .continuite_prioritaires_a(b.etab, b.cast.prof.user_id, "prof")
        .await
        .is_err());
    let colonnes: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns WHERE table_name = 'ent_continuite_prioritaire' ORDER BY 1",
    )
    .fetch_all(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        colonnes,
        [
            "created_at",
            "debut",
            "eleve_id",
            "etablissement_id",
            "fin",
            "id",
            "inscrit_par",
            "updated_at"
        ]
    );

    // Famille : équipement et « aujourd'hui » pour son enfant seulement.
    let parent = b.cast.parent_lea.user_id;
    b.ent
        .continuite_sans_equipement_a(b.etab, parent, "parent", lea, true)
        .await
        .unwrap();
    assert!(b
        .ent
        .continuite_sans_equipement_a(b.etab, parent, "parent", b.cast.eleve_tom_id, true)
        .await
        .is_err());
    assert_eq!(
        b.ent
            .continuite_accueil_a(b.etab, dir, dr, a)
            .await
            .unwrap()
            .len(),
        1
    );
    let vu = b
        .ent
        .continuite_aujourdhui_a(b.etab, parent, "parent", t)
        .await
        .unwrap();
    assert!(
        vu.iter().all(|j| j.eleve_id == lea) && vu.len() == 1 && vu[0].dernier_contact.is_some()
    );

    // Demi-groupes : seulement pour un scénario hybride.
    assert!(b
        .ent
        .continuite_demi_groupes_a(b.etab, dir, dr, a)
        .await
        .is_err());
    let h = b
        .ent
        .continuite_activer_a(b.etab, dir, dr, &demande("hybride_demi_groupes"), true, t)
        .await
        .unwrap();
    assert!(
        b.ent
            .continuite_demi_groupes_a(b.etab, dir, dr, h)
            .await
            .unwrap()
            >= 2
    );
    b.ent
        .continuite_demi_groupe_deplacer_a(b.etab, dir, dr, h, lea, "B")
        .await
        .unwrap();

    b.ent
        .visio_capacite_reserver_a(b.etab, dir, dr, a, 500)
        .await
        .unwrap();
    assert_eq!(
        b.ent.visio_capacite_a(b.etab, dir, dr).await.unwrap(),
        vec![(a, 500)]
    );

    // Bilan après désactivation seulement.
    assert!(b
        .ent
        .continuite_bilan_a(b.etab, dir, dr, a, "Bilan", t)
        .await
        .is_err());
    b.ent
        .continuite_desactiver_a(b.etab, dir, dr, a, s2)
        .await
        .unwrap();
    assert!(b
        .ent
        .continuite_desactiver_a(b.etab, dir, dr, a, s2)
        .await
        .is_err());
    let (non_joints, _) = b
        .ent
        .continuite_bilan_a(b.etab, dir, dr, a, "Bilan", s2)
        .await
        .unwrap();
    // Tous les élèves du périmètre comptent au bilan, y compris ceux que le semis daté n'a mis dans aucune classe.
    assert_eq!(i64::from(non_joints), i64::try_from(avant).unwrap() - 1);

    // R-VI39 : fermeture en un geste.
    let f = b
        .ent
        .continuite_fermeture_a(
            b.etab,
            dir,
            dr,
            jour(2032, 2, 2),
            "epidemie",
            true,
            inst(2032, 2, 1, 19),
        )
        .await
        .unwrap();
    assert!(b
        .ent
        .continuite_activations_a(b.etab, "prof", inst(2032, 2, 2, 7))
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == f && x.scenario_type == "distance_totale"));

    // Cloisonnement : la direction d'un autre établissement ne voit pas l'activation.
    let Some(autre) = Banc::neuf().await else {
        return;
    };
    let (d2, r2) = autre.dir();
    assert!(autre
        .ent
        .continuite_tableau_a(autre.etab, d2, r2, a, t)
        .await
        .is_err());
    // Journal en ajout seul.
    assert!(
        sqlx::query("DELETE FROM ent_continuite_journal WHERE etablissement_id = $1")
            .bind(b.etab)
            .execute(b.ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn enregistrement_accords_publication_retrait() {
    let Some(b) = Banc::neuf().await else { return };
    let (dir, dr) = b.dir();
    let (prof, lea, tom) = (
        b.cast.prof.user_id,
        b.cast.eleve_lea_id,
        b.cast.eleve_tom_id,
    );
    let t = inst(2031, 10, 8, 8);
    // Léa mineure à la date du scénario ; comptes élèves pour Léa et Tom, Tom dans la classe de Léa.
    for eleve in [lea, tom] {
        crate::tests_formulaires_fo0::poser_naissance(
            &b.ent,
            b.etab,
            eleve,
            Some(jour(2018, 1, 1)),
            Some("connue"),
        )
        .await;
    }
    let compte = |e: Uuid| {
        let ent = &b.ent;
        let etab = b.etab;
        async move {
            let existant: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
                .bind(etab)
                .bind(e)
                .fetch_optional(ent.pool_verif())
                .await
                .unwrap();
            if let Some(u) = existant {
                return u;
            }
            let u = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_user (id, email, password_hash) VALUES ($1, $1::text || '@vi.test', 'x')")
                .bind(u)
                .execute(ent.pool_verif())
                .await
                .unwrap();
            sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)")
                .bind(etab)
                .bind(e)
                .bind(u)
                .execute(ent.pool_verif())
                .await
                .unwrap();
            u
        }
    };
    let (u_lea, u_tom) = (compte(lea).await, compte(tom).await);

    let seance = b.seance(jour(2031, 10, 8)).await;
    let salle = b
        .ent
        .visio_salle_pour_a(b.etab, Contexte::Seance, seance, Some(prof), t)
        .await
        .unwrap();
    let session = b
        .ent
        .visio_ouvrir_session_a(b.etab, salle.id, prof, t, inst(2031, 10, 8, 9), t)
        .await
        .unwrap();
    for (u, r) in [
        (prof, RoleSalle::Hote),
        (u_lea, RoleSalle::Participant),
        (u_tom, RoleSalle::Participant),
    ] {
        b.ent
            .visio_entrer_a(b.etab, session, u, r, Some(prof), t)
            .await
            .unwrap();
    }
    let service = EnregistrementSimule::default();

    // R-VI22 : désactivé par défaut.
    assert!(b
        .ent
        .visio_enregistrement_demarrer_a(b.etab, prof, "prof", session, false, true, &service, t)
        .await
        .is_err());
    assert!(matches!(
        b.ent
            .visio_enregistrement_autoriser_a(b.etab, prof, "prof", true, t)
            .await,
        Err(EntDbError::Forbidden)
    ));
    b.ent
        .visio_enregistrement_autoriser_a(b.etab, dir, dr, true, t)
        .await
        .unwrap();
    // Sans annonce : refus.
    assert!(b
        .ent
        .visio_enregistrement_demarrer_a(b.etab, prof, "prof", session, false, false, &service, t)
        .await
        .is_err());

    // Sans aucun accord, « salle entière » ne capte que l'hôte (CVI-22).
    let id = b
        .ent
        .visio_enregistrement_demarrer_a(b.etab, prof, "prof", session, true, true, &service, t)
        .await
        .unwrap();
    assert_eq!(
        service
            .demandes
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .identites_captees,
        vec![prof]
    );
    let statuts: Vec<String> = sqlx::query_scalar(
        "SELECT statut FROM ent_visio_enregistrement_eleve WHERE enregistrement_id = $1",
    )
    .bind(id)
    .fetch_all(b.ent.pool_verif())
    .await
    .unwrap();
    assert!(!statuts.is_empty() && statuts.iter().all(|s| s == "sans_accord"));
    assert!(
        b.ent
            .visio_enregistrement_demarrer_a(
                b.etab, prof, "prof", session, false, true, &service, t
            )
            .await
            .is_err(),
        "déjà en cours"
    );
    b.ent
        .visio_enregistrement_arreter_a(b.etab, prof, "prof", id, &service, inst(2031, 10, 8, 9))
        .await
        .unwrap();

    // Accord donné pour Léa : captée. L'objet du catalogue est rendu valable loin dans le temps.
    b.ent
        .accords_activer_objet(b.etab, dir, "direction", "enregistrement_visio")
        .await
        .unwrap();
    b.ent
        .accords_publier_version(b.etab, dir, "direction", "enregistrement_visio", None)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_acc_objet SET validite = 'jusqu_a', valide_jusqu_au = DATE '2040-01-01' WHERE etablissement_id = $1 AND code = 'enregistrement_visio'")
        .bind(b.etab)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    let parent = b.cast.parent_lea.user_id;
    // Règle « tous les titulaires » (catalogue du socle 18) : chaque parent relié donne son accord.
    let titulaires: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL",
    )
    .bind(b.etab)
    .bind(lea)
    .fetch_all(b.ent.pool_verif())
    .await
    .unwrap();
    for t in titulaires {
        // Un lien sans autorité parentale est refusé par le socle 18 : ce n'est pas un titulaire.
        let _ = b
            .ent
            .accords_decider(
                b.etab,
                t,
                saisie(
                    "enregistrement_visio",
                    lea,
                    &["cours_enregistre_classe"],
                    true,
                ),
            )
            .await;
    }
    let accords = b
        .ent
        .visio_enregistrement_accords_a(b.etab, prof, "prof", session, t)
        .await
        .unwrap();
    assert!(
        accords.iter().any(|a| a.eleve_id == lea && a.accord),
        "{accords:?}"
    );
    let id2 = b
        .ent
        .visio_enregistrement_demarrer_a(b.etab, prof, "prof", session, true, true, &service, t)
        .await
        .unwrap();
    assert_eq!(
        service
            .demandes
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .identites_captees,
        vec![prof, u_lea]
    );
    // La salle ferme alors que la captation tourne encore : la purge l'arrête, sans rien effacer.
    b.ent
        .visio_fermer_session_a(
            b.etab,
            session,
            ent_visio::CauseFermeture::Horaire,
            None,
            inst(2031, 10, 8, 9),
        )
        .await
        .unwrap();
    b.ent
        .visio_purger_a(b.etab, Some(&service), inst(2031, 10, 8, 9))
        .await
        .unwrap();
    let (fin, cle): (Option<DateTime<Utc>>, Option<String>) =
        sqlx::query_as("SELECT fin, cle_objet FROM ent_visio_enregistrement WHERE id = $1")
            .bind(id2)
            .fetch_one(b.ent.pool_verif())
            .await
            .unwrap();
    assert!(fin.is_some() && cle.is_some());

    // Non publié : le public du cours ne voit rien ; publié : oui ; un étranger : jamais.
    assert!(b
        .ent
        .visio_enregistrement_voir_a(b.etab, u_tom, id2, t)
        .await
        .is_err());
    b.ent
        .visio_enregistrement_publier_a(b.etab, prof, "prof", id2, t)
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .visio_enregistrement_voir_a(b.etab, u_tom, id2, t)
            .await
            .unwrap()
            .id,
        id2
    );
    assert!(b
        .ent
        .visio_enregistrement_voir_a(b.etab, b.cast.compta.user_id, id2, t)
        .await
        .is_err());
    // CVI-25 : l'accord retiré masque aussitôt.
    b.ent
        .accords_decider(
            b.etab,
            parent,
            saisie(
                "enregistrement_visio",
                lea,
                &["cours_enregistre_classe"],
                false,
            ),
        )
        .await
        .unwrap();
    assert!(b
        .ent
        .visio_enregistrement_voir_a(b.etab, u_tom, id2, t)
        .await
        .is_err());
    assert!(b
        .ent
        .visio_enregistrement_voir_a(b.etab, prof, id2, t)
        .await
        .is_ok());
    // VIS-175 : retiré et effacé.
    b.ent
        .visio_enregistrement_retirer_a(b.etab, dir, dr, id2, "retrait_accord", &service, t)
        .await
        .unwrap();
    assert!(b
        .ent
        .visio_enregistrement_voir_a(b.etab, prof, id2, t)
        .await
        .is_err());
    // Deux effacements : la captation refusée « déjà en cours » (rien ne reste chez le service), puis l'objet retiré.
    let effaces = service.effaces.lock().unwrap().clone();
    assert_eq!(effaces.len(), 2);
    assert!(effaces[1].contains(
        &service
            .demandes
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .enregistrement_id
            .to_string()
    ));
    // R-VI24 : après la fin de la période, la purge efface l'autre ; sans service, il reste compté.
    let apres = inst(2033, 9, 1, 8);
    assert_eq!(
        b.ent
            .visio_purger_a(b.etab, None, apres)
            .await
            .unwrap()
            .enregistrements_restants,
        1
    );
    assert_eq!(
        b.ent
            .visio_purger_a(b.etab, Some(&service), apres)
            .await
            .unwrap()
            .enregistrements_effaces,
        1
    );
    assert!(b
        .ent
        .visio_journal_a(b.etab, dir, dr)
        .await
        .unwrap()
        .iter()
        .any(|l| l.action_code == "enregistrement_effacement"));
    assert!(b.ent.visio_journal_a(b.etab, prof, "prof").await.is_err());
}

#[tokio::test]
async fn purge_du_detail_des_connexions() {
    let Some(b) = Banc::neuf().await else { return };
    let (dir, dr) = b.dir();
    let t = inst(2020, 1, 6, 8);
    let salle = b
        .ent
        .visio_salle_pour_a(b.etab, Contexte::Seance, Uuid::new_v4(), None, t)
        .await
        .unwrap();
    let prof = b.cast.prof.user_id;
    let session = b
        .ent
        .visio_ouvrir_session_a(b.etab, salle.id, prof, t, inst(2020, 1, 6, 9), t)
        .await
        .unwrap();
    let eleve_user = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash) VALUES ($1, $1::text || '@vi.test', 'x')",
    )
    .bind(eleve_user)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(b.etab)
        .bind(b.cast.eleve_tom_id)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(b.etab)
    .bind(b.cast.eleve_tom_id)
    .bind(eleve_user)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    b.ent
        .visio_entrer_a(b.etab, session, prof, RoleSalle::Hote, None, t)
        .await
        .unwrap();
    b.ent
        .visio_entrer_a(
            b.etab,
            session,
            eleve_user,
            RoleSalle::Participant,
            Some(prof),
            t,
        )
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .visio_mes_connexions_a(b.etab, eleve_user)
            .await
            .unwrap()
            .len(),
        1
    );
    // 29 jours après : rien.
    assert_eq!(
        b.ent
            .visio_purger_a(b.etab, None, inst(2020, 2, 4, 8))
            .await
            .unwrap()
            .participations,
        0
    );
    // 31 jours après : le détail de l'élève seulement ; l'adulte est gardé un an.
    let p = b
        .ent
        .visio_purger_a(b.etab, None, inst(2020, 2, 7, 8))
        .await
        .unwrap();
    assert_eq!(p.participations, 1);
    assert!(p.journal >= 1);
    assert_eq!(
        b.ent
            .visio_mes_connexions_a(b.etab, eleve_user)
            .await
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        b.ent
            .visio_mes_connexions_a(b.etab, prof)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        b.ent
            .visio_purger_a(b.etab, None, inst(2021, 3, 1, 8))
            .await
            .unwrap()
            .participations,
        1
    );
    // La base refuse toujours de supprimer un événement récent.
    sqlx::query(
        "INSERT INTO ent_visio_journal (etablissement_id, action_code) VALUES ($1, 'entree')",
    )
    .bind(b.etab)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    assert!(
        sqlx::query("DELETE FROM ent_visio_journal WHERE etablissement_id = $1")
            .bind(b.etab)
            .execute(b.ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        b.ent
            .visio_usage_a(b.etab, dir, dr, jour(2020, 1, 1))
            .await
            .unwrap()
            .sessions
            >= 1
    );
    assert!(matches!(
        b.ent
            .visio_purger_pour_acteur_a(b.etab, prof, "prof", None, t)
            .await,
        Err(EntDbError::Refus(..))
    ));
}

#[test]
fn simulation_fermee_hors_environnement_de_labo() {
    for env in [
        None,
        Some("production"),
        Some("prod"),
        Some("preprod"),
        Some(""),
    ] {
        assert!(!simulation_permise(env, Some("simule")), "{env:?}");
    }
    assert!(!simulation_permise(Some("lab"), None));
    assert!(!simulation_permise(Some("lab"), Some("oui")));
    assert!(simulation_permise(Some(" Lab "), Some("simule")));
}
