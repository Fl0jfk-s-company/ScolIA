//! Socle 23, lot B3 « la séance » : règles testées contre la base locale (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | BUL-135, BUL-139 à 145, BUL-149 séance complète : ouverture, émargement, examens versionnés, clôture | `seance_de_l_ouverture_a_la_cloture` |
//! | R-B2 verrou : rien ne s'écrit hors séance (service et déclencheur), historique en ajout seul | `verrou_en_base` |
//! | BUL-137 délégués sortis tracés (CE-87) | `delegues_sortis_traces` |
//! | D-017 président effectif seulement ; événements sans texte | `droits_et_evenements_b3` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use domain_eleve::DomainError;
use ent_types::conseils::*;
use sqlx::PgPool;
use uuid::Uuid;

const DIR: &str = "direction";
const SEC: &str = "administratif";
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
    autre_eleve: Uuid,
    /// Un élève d'une autre classe.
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

fn arret(eleve: Uuid) -> ArretExamenDto {
    ArretExamenDto {
        eleve_id: eleve,
        appreciation_conseil: Some("Bon trimestre, à poursuivre.".into()),
        avis_examen: None,
        proposition_nature: Some("passage".into()),
        proposition_motif: None,
        mention_type_ids: Vec::new(),
        motif_modification: None,
    }
}

async fn mention(ent: &PgEnt, etab: Uuid, dir: Uuid) -> Uuid {
    let code = format!("m{}", &Uuid::new_v4().simple().to_string()[..8]);
    ent.creer_mention_type_a(
        etab,
        dir,
        DIR,
        &MentionTypeSaisieDto {
            code,
            libelle: "Compliments".into(),
            nature: "distinction".into(),
            imprimee: true,
            ordre: 1,
            regle_moyenne_min: None,
            regle_aucune_sous: None,
            regle_absences_nj_max: None,
        },
        t(1, 8, 0),
    )
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn seance_de_l_ouverture_a_la_cloture() {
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
    let m = mention(&ent, etab, dir).await;
    // Avant l'ouverture : aucun examen. Un professeur ne l'ouvre pas ; le secrétaire de séance, si.
    en_conflit(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &arret(c.eleve), t(10, 17, 0))
            .await,
    );
    interdit(
        ent.ouvrir_seance_a(etab, prof, PROF, c.conseil, t(10, 17, 0))
            .await,
    );
    ent.ouvrir_seance_a(etab, cpe, CPE, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    en_conflit(
        ent.ouvrir_seance_a(etab, dir, DIR, c.conseil, t(10, 17, 32))
            .await,
    );
    // Émargement : le professeur est présent ; un inconnu est introuvable ; présence inconnue refusée.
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
        t(10, 17, 33),
    )
    .await
    .unwrap();
    let (pres, emarge): (String, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT presence, emarge_le FROM cns_participant WHERE conseil_id = $1 AND user_id = $2",
    )
    .bind(c.conseil)
    .bind(prof)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((pres.as_str(), emarge), ("present", Some(t(10, 17, 33))));
    // BUL-464 : la confidentialité ne se note que pour un délégué, à sa première acceptation.
    let accepte = EmargementDto {
        user_id: prof,
        presence: "present".into(),
        confidentialite: true,
    };
    let lue = || async {
        sqlx::query_scalar::<_, Option<DateTime<Utc>>>(
            "SELECT confidentialite_le FROM cns_participant WHERE conseil_id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(c.conseil)
        .bind(prof)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    ent.emarger_a(etab, cpe, CPE, c.conseil, &accepte, t(10, 17, 33))
        .await
        .unwrap();
    assert_eq!(lue().await, None);
    let role_avant: String = sqlx::query_scalar(
        "SELECT role FROM cns_participant WHERE conseil_id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(c.conseil)
    .bind(prof)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let changer = |r: String| {
        sqlx::query("UPDATE cns_participant SET role = $3 WHERE conseil_id = $1 AND user_id = $2")
            .bind(c.conseil)
            .bind(prof)
            .bind(r)
            .execute(ent.pool_verif())
    };
    changer("delegue_parents".into()).await.unwrap();
    for instant in [t(10, 17, 33), t(10, 17, 34)] {
        ent.emarger_a(etab, cpe, CPE, c.conseil, &accepte, instant)
            .await
            .unwrap();
    }
    assert_eq!(lue().await, Some(t(10, 17, 33)));
    changer(role_avant).await.unwrap();
    invalide(
        ent.emarger_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &EmargementDto {
                confidentialite: false,
                user_id: prof,
                presence: "la_ou_pas".into(),
            },
            t(10, 17, 34),
        )
        .await,
    );
    assert!(matches!(
        ent.emarger_a(
            etab,
            cpe,
            CPE,
            c.conseil,
            &EmargementDto {
                confidentialite: false,
                user_id: Uuid::new_v4(),
                presence: "absent".into()
            },
            t(10, 17, 34)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Examen : le secrétaire n'arrête pas ; le président, si.
    interdit(
        ent.arreter_examen_a(etab, cpe, CPE, c.conseil, &arret(c.eleve), t(10, 18, 0))
            .await,
    );
    let mut a = arret(c.eleve);
    a.mention_type_ids = vec![m];
    a.avis_examen = Some("favorable".into());
    let e = ent
        .arreter_examen_a(etab, dir, DIR, c.conseil, &a, t(10, 18, 0))
        .await
        .unwrap();
    assert_eq!(
        (e.version, e.etat.as_str(), e.mention_type_ids.clone()),
        (1, "arrete", vec![m])
    );
    // Refus : redoublement sans motif, motif sans redoublement, avis inconnu, mention inconnue, élève d'une autre classe.
    let mut r = arret(c.autre_eleve);
    r.proposition_nature = Some("redoublement".into());
    invalide(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &r, t(10, 18, 1))
            .await,
    );
    r.proposition_nature = Some("passage".into());
    r.proposition_motif = Some("x".into());
    invalide(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &r, t(10, 18, 1))
            .await,
    );
    r.proposition_motif = None;
    r.avis_examen = Some("excellent".into());
    invalide(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &r, t(10, 18, 1))
            .await,
    );
    r.avis_examen = None;
    r.mention_type_ids = vec![Uuid::new_v4()];
    invalide(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &r, t(10, 18, 1))
            .await,
    );
    invalide(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &arret(c.etranger), t(10, 18, 1))
            .await,
    );
    // Modifier un examen arrêté exige un motif ; la version monte et l'historique garde les deux.
    let mut a2 = a.clone();
    a2.mention_type_ids = Vec::new();
    a2.proposition_nature = Some("redoublement".into());
    a2.proposition_motif = Some("Lacunes persistantes en mathématiques.".into());
    invalide(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &a2, t(10, 18, 5))
            .await,
    );
    a2.motif_modification = Some("Avis du conseil après discussion".into());
    let e2 = ent
        .arreter_examen_a(etab, dir, DIR, c.conseil, &a2, t(10, 18, 6))
        .await
        .unwrap();
    assert_eq!((e2.version, e2.mention_type_ids.len()), (2, 0));
    let (n, nm): (i64, i64) = sqlx::query_as(
        "SELECT count(DISTINCT h.id), count(hm.id) FROM cns_examen x JOIN cns_examen_historique h ON h.examen_id = x.id \
           LEFT JOIN cns_examen_historique_mention hm ON hm.historique_id = h.id WHERE x.conseil_id = $1 AND x.eleve_id = $2",
    )
    .bind(c.conseil)
    .bind(c.eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (n, nm),
        (2, 1),
        "deux versions, la mention de la première reste dans l'historique"
    );
    // Clôture refusée tant que des élèves ne sont pas examinés ; l'arrêt en lot les couvre.
    en_conflit(
        ent.cloturer_seance_a(etab, dir, DIR, c.conseil, t(10, 19, 0))
            .await,
    );
    let restants = ent
        .lister_non_examines_a(etab, dir, DIR, c.conseil, t(10, 19, 0))
        .await
        .unwrap();
    assert!(
        restants.contains(&c.autre_eleve)
            && !restants.contains(&c.eleve)
            && !restants.contains(&c.etranger)
    );
    let mut avec_etranger = restants.clone();
    avec_etranger.push(c.etranger);
    let k = ent
        .arreter_en_lot_a(
            etab,
            dir,
            DIR,
            c.conseil,
            &ArretEnLotDto {
                eleve_ids: avec_etranger,
            },
            t(10, 19, 1),
        )
        .await
        .unwrap();
    assert_eq!(k, restants.len(), "l'élève d'une autre classe est ignoré");
    ent.cloturer_seance_a(etab, dir, DIR, c.conseil, t(10, 19, 5))
        .await
        .unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM cns_conseil WHERE id = $1")
        .bind(c.conseil)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "tenu");
    en_conflit(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &a2, t(10, 20, 0))
            .await,
    );
    let l = ent
        .lister_examens_a(etab, cpe, CPE, c.conseil, t(10, 20, 0))
        .await
        .unwrap();
    assert!(l.len() >= 2 && l.iter().all(|x| x.etat == "arrete"));
}

#[tokio::test]
async fn verrou_en_base() {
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
    let pool = ent.pool_verif();
    // Hors séance (préparation) : insertion directe refusée par le déclencheur.
    let ins = sqlx::query(
        "INSERT INTO cns_examen (id, etablissement_id, conseil_id, eleve_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.conseil)
    .bind(c.eleve)
    .execute(pool)
    .await;
    assert_eq!(code(ins), Some("23514".into()));
    ent.ouvrir_seance_a(etab, dir, DIR, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    ent.arreter_examen_a(etab, dir, DIR, c.conseil, &arret(c.eleve), t(10, 18, 0))
        .await
        .unwrap();
    // L'historique est en ajout seul : ni modification ni suppression, même en séance.
    let up = sqlx::query("UPDATE cns_examen_historique SET motif = 'x' WHERE par_user_id = $1")
        .bind(dir)
        .execute(pool)
        .await;
    assert_eq!(code(up), Some("23514".into()));
    let del = sqlx::query("DELETE FROM cns_examen_historique WHERE par_user_id = $1")
        .bind(dir)
        .execute(pool)
        .await;
    assert_eq!(code(del), Some("23514".into()));
    // Un examen ne se supprime pas avant la clôture ; le contenu ne change qu'avec une nouvelle version.
    let del = sqlx::query("DELETE FROM cns_examen WHERE conseil_id = $1")
        .bind(c.conseil)
        .execute(pool)
        .await;
    assert_eq!(code(del), Some("23514".into()));
    let sans_version = sqlx::query("UPDATE cns_examen SET appreciation_conseil = 'autre' WHERE conseil_id = $1 AND eleve_id = $2")
        .bind(c.conseil)
        .bind(c.eleve)
        .execute(pool)
        .await;
    assert_eq!(code(sans_version), Some("23514".into()));
    let brouillon = sqlx::query("UPDATE cns_examen SET etat = 'brouillon', version = version + 1 WHERE conseil_id = $1 AND eleve_id = $2")
        .bind(c.conseil)
        .bind(c.eleve)
        .execute(pool)
        .await;
    assert!(
        brouillon.is_err(),
        "un examen arrêté ne redevient pas brouillon"
    );
    // Les mentions : arrêt avec une mention, puis second arrêt (v2) qui la retire.
    let m = mention(&ent, etab, dir).await;
    let mut a = arret(c.eleve);
    a.mention_type_ids = vec![m];
    a.motif_modification = Some("ajout d'une mention".into());
    ent.arreter_examen_a(etab, dir, DIR, c.conseil, &a, t(10, 18, 2))
        .await
        .unwrap();
    // Suppression directe d'une mention, hors de l'arrêt : refusée même en séance.
    let del = sqlx::query("DELETE FROM cns_examen_mention WHERE mention_type_id = $1")
        .bind(m)
        .execute(pool)
        .await;
    assert_eq!(code(del), Some("23514".into()));
    let mut a2 = arret(c.eleve);
    a2.motif_modification = Some("retrait de la mention".into());
    ent.arreter_examen_a(etab, dir, DIR, c.conseil, &a2, t(10, 18, 3))
        .await
        .unwrap();
    // La version ne recule pas (garde, pas le CHECK) ; une mention ne s'ajoute pas à une version ancienne.
    let recul =
        sqlx::query("UPDATE cns_examen SET version = 1 WHERE conseil_id = $1 AND eleve_id = $2")
            .bind(c.conseil)
            .bind(c.eleve)
            .execute(pool)
            .await;
    assert_eq!(code(recul), Some("23514".into()));
    let ancienne = sqlx::query(
        "INSERT INTO cns_examen_historique_mention (id, etablissement_id, historique_id, mention_type_id) \
         SELECT $1, h.etablissement_id, h.id, $2 FROM cns_examen_historique h JOIN cns_examen x ON x.id = h.examen_id \
          WHERE x.conseil_id = $3 AND x.eleve_id = $4 AND h.version = 1",
    )
    .bind(Uuid::new_v4())
    .bind(m)
    .bind(c.conseil)
    .bind(c.eleve)
    .execute(pool)
    .await;
    assert_eq!(code(ancienne), Some("23514".into()));
    let sans_motif = sqlx::query("UPDATE cns_examen SET proposition_nature = 'redoublement', version = version + 1 WHERE conseil_id = $1 AND eleve_id = $2")
        .bind(c.conseil)
        .bind(c.eleve)
        .execute(pool)
        .await;
    assert_eq!(code(sans_motif), Some("23514".into()));
    // Conseil tenu : écriture directe refusée aussi.
    sqlx::query("UPDATE cns_conseil SET etat = 'tenu', tenu_le = now(), version = version + 1 WHERE id = $1")
        .bind(c.conseil)
        .execute(pool)
        .await
        .unwrap();
    let up = sqlx::query(
        "UPDATE cns_examen SET appreciation_conseil = 'trop tard' WHERE conseil_id = $1",
    )
    .bind(c.conseil)
    .execute(pool)
    .await;
    assert_eq!(code(up), Some("23514".into()));
}

#[tokio::test]
async fn delegues_sortis_traces() {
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
    let ds = |sortis: bool| DeleguesSortisDto {
        eleve_id: c.eleve,
        sortis,
    };
    en_conflit(
        ent.delegues_sortis_a(etab, dir, DIR, c.conseil, &ds(true), t(10, 17, 40))
            .await,
    );
    ent.ouvrir_seance_a(etab, dir, DIR, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    interdit(
        ent.delegues_sortis_a(etab, cpe, CPE, c.conseil, &ds(true), t(10, 17, 40))
            .await,
    );
    invalide(
        ent.delegues_sortis_a(
            etab,
            dir,
            DIR,
            c.conseil,
            &DeleguesSortisDto {
                eleve_id: c.etranger,
                sortis: true,
            },
            t(10, 17, 40),
        )
        .await,
    );
    ent.delegues_sortis_a(etab, dir, DIR, c.conseil, &ds(true), t(10, 17, 40))
        .await
        .unwrap();
    let e = ent
        .arreter_examen_a(etab, dir, DIR, c.conseil, &arret(c.eleve), t(10, 17, 50))
        .await
        .unwrap();
    assert!(
        e.delegues_sortis,
        "l'arrêt ne remet pas les délégués dans la salle"
    );
    ent.delegues_sortis_a(etab, dir, DIR, c.conseil, &ds(false), t(10, 17, 55))
        .await
        .unwrap();
    let l: Vec<bool> = sqlx::query_scalar(
        "SELECT sortis FROM cns_delegues_sortie WHERE conseil_id = $1 AND eleve_id = $2 ORDER BY le",
    )
    .bind(c.conseil)
    .bind(c.eleve)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(l, vec![true, false]);
    let up = sqlx::query("UPDATE cns_delegues_sortie SET sortis = true WHERE conseil_id = $1")
        .bind(c.conseil)
        .execute(ent.pool_verif())
        .await;
    assert_eq!(code(up), Some("23514".into()));
}

#[tokio::test]
async fn droits_et_evenements_b3() {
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
    // Secrétariat et parent : pas l'action `conseils.tenir`.
    interdit(
        ent.ouvrir_seance_a(
            etab,
            cast.administratif.user_id,
            SEC,
            c.conseil,
            t(10, 17, 31),
        )
        .await,
    );
    interdit(
        ent.ouvrir_seance_a(
            etab,
            cast.parent_lea.user_id,
            "parent",
            c.conseil,
            t(10, 17, 31),
        )
        .await,
    );
    // Conseil inconnu.
    assert!(matches!(
        ent.ouvrir_seance_a(etab, dir, DIR, Uuid::new_v4(), t(10, 17, 31))
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    ent.ouvrir_seance_a(etab, dir, DIR, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    // La présidence déléguée au CPE : il arrête les examens, la direction non (elle ne préside plus).
    ent.deleguer_presidence_a(
        etab,
        dir,
        DIR,
        &DelegationSaisieDto {
            delegue_user_id: cpe,
            serie_id: None,
            conseil_id: Some(c.conseil),
            du: t(10, 17, 0),
            au: t(10, 21, 0),
            motif: "absence".into(),
        },
        t(10, 17, 35),
    )
    .await
    .unwrap();
    interdit(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &arret(c.eleve), t(10, 18, 0))
            .await,
    );
    let mut a = arret(c.eleve);
    a.appreciation_conseil = Some("texte secret de l'appréciation".into());
    ent.arreter_examen_a(etab, cpe, CPE, c.conseil, &a, t(10, 18, 0))
        .await
        .unwrap();
    // Événements : identifiants et version, jamais l'appréciation.
    let evs: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND aggregate_id = $2 \
            AND type IN ('conseils.seance_ouverte', 'conseils.examen_arrete') ORDER BY created_at, id",
    )
    .bind(etab)
    .bind(c.conseil)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(evs.len(), 2);
    assert!(!evs.iter().any(|e| e.to_string().contains("secret")));
    assert_eq!(evs[1]["version"], 1);
}

/// BUL-170 : un conseil tenu se rouvre avec motif, élèves désignés et délai ; passé le délai ou pour un autre élève,
/// aucune correction ; refermé, il est de nouveau verrouillé.
#[tokio::test]
async fn reouverture_d_un_conseil_tenu() {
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
    ent.ouvrir_seance_a(etab, cpe, CPE, c.conseil, t(10, 17, 31))
        .await
        .unwrap();
    ent.arreter_examen_a(etab, dir, DIR, c.conseil, &arret(c.eleve), t(10, 18, 0))
        .await
        .unwrap();
    let restants = ent
        .lister_non_examines_a(etab, dir, DIR, c.conseil, t(10, 19, 0))
        .await
        .unwrap();
    ent.arreter_en_lot_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ArretEnLotDto { eleve_ids: restants },
        t(10, 19, 1),
    )
    .await
    .unwrap();
    let demande = ReouvertureDto {
        motif: "Erreur de saisie de l'avis".into(),
        heures: Some(24),
        eleve_ids: vec![c.eleve],
    };
    en_conflit(
        ent.rouvrir_conseil_a(etab, dir, DIR, c.conseil, &demande, t(10, 19, 2))
            .await,
    );
    ent.cloturer_seance_a(etab, dir, DIR, c.conseil, t(10, 19, 5))
        .await
        .unwrap();
    interdit(
        ent.rouvrir_conseil_a(etab, cpe, CPE, c.conseil, &demande, t(11, 9, 0))
            .await,
    );
    ent.rouvrir_conseil_a(etab, dir, DIR, c.conseil, &demande, t(11, 9, 0))
        .await
        .unwrap();
    let mut corrige = arret(c.eleve);
    corrige.avis_examen = Some("favorable".into());
    corrige.motif_modification = Some("Correction après réouverture".into());
    let mut autre = arret(c.autre_eleve);
    autre.motif_modification = Some("Correction".into());
    en_conflit(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &autre, t(11, 9, 5))
            .await,
    );
    let x = ent
        .arreter_examen_a(etab, dir, DIR, c.conseil, &corrige, t(11, 9, 6))
        .await
        .unwrap();
    assert_eq!(x.version, 2);
    // Échue : plus aucune correction.
    en_conflit(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &corrige, t(13, 9, 0))
            .await,
    );
    ent.refermer_conseil_a(etab, dir, DIR, c.conseil, t(13, 9, 1))
        .await
        .unwrap();
    en_conflit(
        ent.arreter_examen_a(etab, dir, DIR, c.conseil, &corrige, t(13, 9, 2))
            .await,
    );
}
