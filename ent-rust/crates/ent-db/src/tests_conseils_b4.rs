//! Socle 23, lot B4 « procès-verbal et synthèse des délégués » : règles testées contre la base locale (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | BUL-148, BUL-150, BUL-151 procès-verbal : notes, aperçu sans appréciation, validation, figé | `pv_du_brouillon_a_la_validation` |
//! | BUL-152 synthèse anonyme pour les délégués : aucun élève cité, validée puis figée | `synthese_anonyme_des_delegues` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ent_types::conseils::*;
use sqlx::PgPool;
use uuid::Uuid;

const DIR: &str = "direction";
const PROF: &str = "prof";

fn t(j: u32, h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, j, h, m, 0).unwrap()
}

fn invalide<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
}
fn en_conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
}
fn code<T: std::fmt::Debug>(r: Result<T, sqlx::Error>) -> Option<String> {
    match r {
        Err(sqlx::Error::Database(d)) => d.code().map(|c| c.to_string()),
        autre => panic!("échec de base attendu : {autre:?}"),
    }
}
fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}

struct Cadre {
    conseil: Uuid,
    eleve: Uuid,
    #[allow(dead_code)]
    autre_eleve: Uuid,
    /// Un élève d'une autre classe.
    #[allow(dead_code)]
    etranger: Uuid,
}

/// Une période propre au test, un conseil planifié (président : la direction) pour la première classe, deux élèves dans
/// cette classe et un troisième dans une autre. Le professeur du labo est convoqué comme professeur.
async fn cadre(ent: &PgEnt, etab: Uuid, dir: Uuid, prof: Uuid, secretaire: Uuid) -> Cadre {
    let pool: &PgPool = ent.pool_verif();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    let periode = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_periode (id, etablissement_id, annee_id, code, libelle, kind, date_debut, date_fin, date_arret_notes) \
         VALUES ($1,$2,$3,$4,'Trimestre test','trimestre','2026-09-01','2026-12-20','2026-12-01')",
    )
    .bind(periode)
    .bind(etab)
    .bind(annee)
    .bind(format!("B2{}", &periode.simple().to_string()[..10]))
    .execute(pool)
    .await
    .unwrap();
    let classes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY code LIMIT 2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(classes.len() >= 2, "le labo fournit au moins 2 classes");
    let mut eleves = Vec::new();
    for (i, classe) in [classes[0], classes[0], classes[1]].iter().enumerate() {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1,$2,$3,'Test','actif')",
        )
        .bind(id)
        .bind(etab)
        .bind(format!("B2eleve{i}"))
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) \
             VALUES ($1,$2,$3,$4,$5,'2026-09-01')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(id)
        .bind(classe)
        .execute(pool)
        .await
        .unwrap();
        eleves.push(id);
    }
    let cn = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &ConseilSaisieDto {
                classe_id: classes[0],
                periode_id: periode,
                serie_id: None,
                debut: t(10, 17, 30),
                fin: None,
                salle_id: None,
                president_user_id: dir,
                secretaire_user_id: Some(secretaire),
            },
            t(1, 8, 0),
        )
        .await
        .unwrap();
    ent.ajouter_participant_a(
        etab,
        dir,
        DIR,
        cn.id,
        &ParticipantSaisieDto {
            user_id: prof,
            role: "professeur".into(),
            eleve_cas_id: None,
        },
        t(1, 8, 0),
    )
    .await
    .unwrap();
    // Préparation ouverte : la séance peut s'ouvrir.
    ent.ouvrir_preparation_a(etab, dir, DIR, cn.id, t(2, 8, 0))
        .await
        .unwrap();
    Cadre {
        conseil: cn.id,
        eleve: eleves[0],
        autre_eleve: eleves[1],
        etranger: eleves[2],
    }
}

const CPE: &str = "cpe";

fn notes(synthese: Option<&str>, interventions: Option<&str>) -> PvSaisieDto {
    PvSaisieDto {
        texte_synthese: synthese.map(Into::into),
        interventions_delegues: interventions.map(Into::into),
    }
}

/// Séance ouverte, tous les élèves de la classe examinés (le premier avec une appréciation secrète), conseil clos de séance.
async fn seance_tenue(ent: &PgEnt, etab: Uuid, dir: Uuid, c: &Cadre, cpe: Uuid, prof: Uuid) {
    ent.ajouter_participant_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ParticipantSaisieDto {
            user_id: dir,
            role: "president".into(),
            eleve_cas_id: None,
        },
        t(2, 9, 0),
    )
    .await
    .unwrap();
    ent.ouvrir_seance_a(etab, cpe, CPE, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    ent.emarger_a(
        etab,
        cpe,
        CPE,
        c.conseil,
        &EmargementDto {
            confidentialite: false,
            user_id: prof,
            presence: "present".into(),
        },
        t(10, 17, 32),
    )
    .await
    .unwrap();
    ent.emarger_a(
        etab,
        cpe,
        CPE,
        c.conseil,
        &EmargementDto {
            confidentialite: false,
            user_id: dir,
            presence: "excuse".into(),
        },
        t(10, 17, 33),
    )
    .await
    .unwrap();
    ent.arreter_examen_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ArretExamenDto {
            eleve_id: c.eleve,
            appreciation_conseil: Some("appréciation secrète du conseil".into()),
            avis_examen: Some("favorable".into()),
            proposition_nature: Some("passage".into()),
            proposition_motif: None,
            mention_type_ids: Vec::new(),
            motif_modification: None,
        },
        t(10, 18, 0),
    )
    .await
    .unwrap();
    let restants = ent
        .lister_non_examines_a(etab, dir, DIR, c.conseil, t(10, 18, 1))
        .await
        .unwrap();
    ent.arreter_en_lot_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ArretEnLotDto {
            eleve_ids: restants,
        },
        t(10, 18, 2),
    )
    .await
    .unwrap();
    ent.cloturer_seance_a(etab, dir, DIR, c.conseil, t(10, 19, 0))
        .await
        .unwrap();
}

#[tokio::test]
async fn pv_du_brouillon_a_la_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.cpe.user_id,
    );
    let c = cadre(&ent, etab, dir, prof, cpe).await;
    // Avant la séance : pas de notes.
    en_conflit(
        ent.noter_pv_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &notes(Some("x"), None),
            t(10, 17, 0),
        )
        .await,
    );
    ent.ouvrir_seance_a(etab, cpe, CPE, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    // Le secrétaire note ; un professeur non secrétaire n'écrit pas ; texte vide ou absent refusé.
    interdit(
        ent.noter_pv_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &notes(Some("x"), None),
            t(10, 17, 40),
        )
        .await,
    );
    invalide(
        ent.noter_pv_a(etab, cpe, CPE, c.conseil, &notes(None, None), t(10, 17, 40))
            .await,
    );
    invalide(
        ent.noter_pv_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &notes(Some("   "), None),
            t(10, 17, 40),
        )
        .await,
    );
    invalide(
        ent.noter_pv_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &notes(Some(&"x".repeat(4001)), None),
            t(10, 17, 40),
        )
        .await,
    );
    let v1 = ent
        .noter_pv_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &notes(Some("Classe agréable."), None),
            t(10, 17, 50),
        )
        .await
        .unwrap();
    assert_eq!((v1.version, v1.etat.as_str()), (1, "brouillon"));
    let v2 = ent
        .noter_pv_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &notes(
                Some("Classe agréable et studieuse."),
                Some("Les délégués remercient l'équipe."),
            ),
            t(10, 18, 0),
        )
        .await
        .unwrap();
    assert_eq!(v2.version, 2);
    // Validation impossible avant que le conseil soit tenu.
    en_conflit(
        ent.valider_pv_a(etab, dir, DIR, c.conseil, 2, t(10, 18, 5))
            .await,
    );
    // On repart d'un second conseil propre, dont la séance est menée jusqu'à `tenu`.
    let c2 = cadre(&ent, etab, dir, prof, cpe).await;
    seance_tenue(&ent, etab, dir, &c2, cpe, prof).await;
    ent.noter_pv_a(
        etab,
        cpe,
        CPE,
        c2.conseil,
        &notes(Some("Synthèse de la classe."), None),
        t(10, 19, 5),
    )
    .await
    .unwrap();
    // Noter les seules interventions ne efface pas la synthèse déjà écrite (v2).
    let v = ent
        .noter_pv_a(
            etab,
            cpe,
            CPE,
            c2.conseil,
            &notes(None, Some("Remerciements des délégués.")),
            t(10, 19, 6),
        )
        .await
        .unwrap();
    assert_eq!(v.version, 2);
    assert_eq!(v.texte_synthese.as_deref(), Some("Synthèse de la classe."));
    // Aperçu : présents, excusés, décisions ; aucune appréciation nulle part dans la structure.
    let ap = ent
        .apercu_pv_a(etab, cpe, CPE, c2.conseil, t(10, 19, 10))
        .await
        .unwrap();
    assert_eq!(ap.president_user_id, dir);
    assert_eq!(
        (ap.presents.contains(&prof), ap.excuses.contains(&dir)),
        (true, true)
    );
    assert!(ap
        .decisions
        .iter()
        .any(|d| d.eleve_id == c2.eleve && d.avis_examen.as_deref() == Some("favorable")));
    // L'aperçu ne sélectionne jamais l'appréciation du conseil : la structure n'a aucun champ qui la porte.

    // Le secrétaire ne valide pas ; le président, si ; ensuite le procès-verbal est figé.
    interdit(
        ent.valider_pv_a(etab, cpe, CPE, c2.conseil, 2, t(10, 19, 20))
            .await,
    );
    // Le président valide ce qu'il a relu : une version plus ancienne est refusée.
    en_conflit(
        ent.valider_pv_a(etab, dir, DIR, c2.conseil, 1, t(10, 19, 25))
            .await,
    );
    let ok = ent
        .valider_pv_a(etab, dir, DIR, c2.conseil, 2, t(10, 19, 30))
        .await
        .unwrap();
    assert_eq!(
        (ok.etat.as_str(), ok.valide_par, ok.version),
        ("valide", Some(dir), 3)
    );
    en_conflit(
        ent.valider_pv_a(etab, dir, DIR, c2.conseil, 3, t(10, 19, 31))
            .await,
    );
    en_conflit(
        ent.noter_pv_a(
            etab,
            cpe,
            CPE,
            c2.conseil,
            &notes(Some("modif"), None),
            t(10, 19, 40),
        )
        .await,
    );
    let pool = ent.pool_verif();
    let up = sqlx::query("UPDATE cns_pv SET texte_synthese = 'falsifié' WHERE conseil_id = $1")
        .bind(c2.conseil)
        .execute(pool)
        .await;
    assert_eq!(code(up), Some("23514".into()));
    let upsert = sqlx::query(
        "INSERT INTO cns_pv (id, etablissement_id, conseil_id, texte_synthese, modifie_par) VALUES ($1,$2,$3,'falsifié',$4) \
         ON CONFLICT (etablissement_id, conseil_id) DO UPDATE SET texte_synthese = EXCLUDED.texte_synthese",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c2.conseil)
    .bind(dir)
    .execute(pool)
    .await;
    assert_eq!(code(upsert), Some("23514".into()));
    let del = sqlx::query("DELETE FROM cns_pv WHERE conseil_id = $1")
        .bind(c2.conseil)
        .execute(pool)
        .await;
    assert_eq!(code(del), Some("23514".into()));
    // Événement : identifiant seulement.
    let evs: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND aggregate_id = $2 AND type = 'conseils.pv_produit'",
    )
    .bind(etab)
    .bind(c2.conseil)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(evs.len(), 1);
    assert!(!evs[0].to_string().contains("Synthèse"));
    // Un procès-verbal sans synthèse (interventions seules) ne se valide pas.
    let c3 = cadre(&ent, etab, dir, prof, cpe).await;
    seance_tenue(&ent, etab, dir, &c3, cpe, prof).await;
    assert!(matches!(
        ent.valider_pv_a(etab, dir, DIR, c3.conseil, 0, t(10, 19, 50))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    ent.noter_pv_a(
        etab,
        cpe,
        CPE,
        c3.conseil,
        &notes(None, Some("Interventions seules.")),
        t(10, 19, 51),
    )
    .await
    .unwrap();
    en_conflit(
        ent.valider_pv_a(etab, dir, DIR, c3.conseil, 1, t(10, 19, 52))
            .await,
    );
}

#[tokio::test]
async fn synthese_anonyme_des_delegues() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.cpe.user_id,
    );
    let c = cadre(&ent, etab, dir, prof, cpe).await;
    let s = |t: &str| SyntheseDelegueSaisieDto { texte: t.into() };
    en_conflit(
        ent.noter_synthese_delegues_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &s("Ambiance studieuse."),
            t(10, 17, 0),
        )
        .await,
    );
    ent.ouvrir_seance_a(etab, cpe, CPE, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    // Les élèves de la classe portent le nom « B2eleve0 », « B2eleve1 » et le prénom « Test » (cadre) : aucun ne peut être cité,
    // ni avec une autre casse, ni sans accent, ni coupé par un caractère invisible.
    invalide(
        ent.noter_synthese_delegues_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &s("Test a beaucoup progressé."),
            t(10, 17, 40),
        )
        .await,
    );
    invalide(
        ent.noter_synthese_delegues_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &s("Félicitations à b2eleve1."),
            t(10, 17, 40),
        )
        .await,
    );
    invalide(
        ent.noter_synthese_delegues_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &s("Bravo à B2ele\u{200B}ve1."),
            t(10, 17, 40),
        )
        .await,
    );
    invalide(
        ent.noter_synthese_delegues_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &s("Bravo\u{00A0}ensemble."),
            t(10, 17, 40),
        )
        .await,
    );
    invalide(
        ent.noter_synthese_delegues_a(etab, cpe, CPE, c.conseil, &s("   "), t(10, 17, 40))
            .await,
    );
    interdit(
        ent.noter_synthese_delegues_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &s("Ambiance studieuse."),
            t(10, 17, 40),
        )
        .await,
    );
    ent.noter_synthese_delegues_a(
        etab,
        cpe,
        CPE,
        c.conseil,
        &s("Ambiance studieuse."),
        t(10, 17, 41),
    )
    .await
    .unwrap();
    let r = ent
        .noter_synthese_delegues_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &s("Ambiance studieuse, projets de classe en cours."),
            t(10, 17, 42),
        )
        .await
        .unwrap();
    assert!(r.valide_le.is_none());
    // Pas de validation tant que le conseil n'est pas tenu : on termine la séance.
    en_conflit(
        ent.valider_synthese_delegues_a(etab, dir, DIR, c.conseil, r.modifie_le, t(10, 17, 45))
            .await,
    );
    let restants = ent
        .lister_non_examines_a(etab, dir, DIR, c.conseil, t(10, 17, 46))
        .await
        .unwrap();
    ent.arreter_en_lot_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ArretEnLotDto {
            eleve_ids: restants,
        },
        t(10, 17, 47),
    )
    .await
    .unwrap();
    ent.cloturer_seance_a(etab, dir, DIR, c.conseil, t(10, 17, 48))
        .await
        .unwrap();
    interdit(
        ent.valider_synthese_delegues_a(etab, cpe, CPE, c.conseil, r.modifie_le, t(10, 17, 50))
            .await,
    );
    // Le président valide ce qu'il a relu : un texte relu plus ancien est refusé.
    en_conflit(
        ent.valider_synthese_delegues_a(etab, dir, DIR, c.conseil, t(10, 17, 41), t(10, 17, 50))
            .await,
    );
    let v = ent
        .valider_synthese_delegues_a(etab, dir, DIR, c.conseil, r.modifie_le, t(10, 17, 51))
        .await
        .unwrap();
    assert_eq!(v.valide_par, Some(dir));
    en_conflit(
        ent.valider_synthese_delegues_a(etab, dir, DIR, c.conseil, r.modifie_le, t(10, 17, 52))
            .await,
    );
    en_conflit(
        ent.noter_synthese_delegues_a(etab, cpe, CPE, c.conseil, &s("Autre texte."), t(10, 17, 53))
            .await,
    );
    // Clore le conseil : le procès-verbal doit d'abord être validé ; le secrétaire ou le CPE ne clôt pas.
    en_conflit(ent.clore_conseil_a(etab, dir, DIR, c.conseil, t(10, 17, 53)).await);
    let pv = ent
        .noter_pv_a(
            etab,
            dir,
            DIR,
            c.conseil,
            &ent_types::conseils::PvSaisieDto {
                texte_synthese: Some("Classe sérieuse.".into()),
                interventions_delegues: None,
            },
            t(10, 17, 53),
        )
        .await
        .unwrap();
    ent.valider_pv_a(etab, dir, DIR, c.conseil, pv.version, t(10, 17, 53)).await.unwrap();
    interdit(ent.clore_conseil_a(etab, cpe, CPE, c.conseil, t(10, 17, 53)).await);
    ent.clore_conseil_a(etab, dir, DIR, c.conseil, t(10, 17, 53)).await.unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM cns_conseil WHERE id = $1")
        .bind(c.conseil)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "clos");
    let lue = ent
        .lire_synthese_delegues_a(etab, cpe, CPE, c.conseil, t(10, 17, 54))
        .await
        .unwrap();
    assert_eq!(lue.texte, "Ambiance studieuse, projets de classe en cours.");
    let pool = ent.pool_verif();
    let up = sqlx::query("UPDATE cns_synthese_delegues SET texte = 'x' WHERE conseil_id = $1")
        .bind(c.conseil)
        .execute(pool)
        .await;
    assert_eq!(code(up), Some("23514".into()));
    let upsert = sqlx::query(
        "INSERT INTO cns_synthese_delegues (id, etablissement_id, conseil_id, texte, modifie_par) VALUES ($1,$2,$3,'x',$4) \
         ON CONFLICT (etablissement_id, conseil_id) DO UPDATE SET texte = EXCLUDED.texte",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.conseil)
    .bind(dir)
    .execute(pool)
    .await;
    assert_eq!(code(upsert), Some("23514".into()));
    let evs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND aggregate_id = $2 AND type = 'conseils.synthese_validee'",
    )
    .bind(etab)
    .bind(c.conseil)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(evs, 1);
}

struct CachetPv;

impl crate::documents::CachetEtablissement for CachetPv {
    fn sceller(&self, _: Uuid, pdf: &[u8]) -> Result<crate::documents::Scelle, crate::documents::ErreurCachet> {
        Ok(crate::documents::Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test-1".into(),
        })
    }
}

#[tokio::test]
async fn pv_valide_verse_une_fois_et_lu_par_la_direction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, cpe, parent) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let c = cadre(&ent, etab, dir, prof, cpe).await;
    seance_tenue(&ent, etab, dir, &c, cpe, prof).await;
    let moteur = crate::documents_repo::Moteur {
        rendu: &crate::documents_pdf::RenduPdfDocuments,
        cachet: &CachetPv,
        url_verification: "https://test.scolia.fr/verifier",
    };
    let acteur = |user_id, role| crate::Acteur {
        etablissement_id: etab,
        user_id,
        role,
    };
    // Rien avant la validation.
    assert!(ent.pv_document_pdf_a(&acteur(dir, DIR), c.conseil, &moteur).await.is_err());
    let pv = ent
        .noter_pv_a(etab, dir, DIR, c.conseil, &notes(Some("Classe sérieuse."), None), t(10, 18, 0))
        .await
        .unwrap();
    ent.valider_pv_a(etab, dir, DIR, c.conseil, pv.version, t(10, 18, 5))
        .await
        .unwrap();
    let pdf = ent
        .pv_document_pdf_a(&acteur(dir, DIR), c.conseil, &moteur)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(
        ent.pv_document_pdf_a(&acteur(dir, DIR), c.conseil, &moteur)
            .await
            .unwrap(),
        pdf
    );
    let verses: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_doc_document WHERE etablissement_id = $1 AND nature_code = 'conseils.proces_verbal' AND source_id = $2",
    )
    .bind(etab)
    .bind(c.conseil)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(verses, 1);
    assert!(ent.pv_document_pdf_a(&acteur(parent, "parent"), c.conseil, &moteur).await.is_err());
}
