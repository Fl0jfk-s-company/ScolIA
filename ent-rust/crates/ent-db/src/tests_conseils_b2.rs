//! Socle 23, lot B2 « préparation du conseil » : règles testées contre la base locale (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | BUL-124, BUL-125 avis et notes au président, remplacement, élève de la classe | `avis_et_notes_au_president` |
//! | R-B5 une note au président n'est lue que de son auteur et du président effectif | `notes_au_president_confidentielles` |
//! | BUL-125 préparation fermée à l'ouverture de la séance (service et déclencheur) | `preparation_fermee_apres_l_ouverture` |
//! | BUL-122, BUL-126 élèves à discuter, état de préparation | `a_discuter_et_etat_de_preparation` |
//! | D-017 droits, événements sans texte | `droits_et_evenements_b2` |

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
    classe: Uuid,
    eleve: Uuid,
    autre_eleve: Uuid,
    /// Un élève d'une autre classe.
    etranger: Uuid,
}

/// Une période propre au test, un conseil planifié (président : la direction) pour la première classe, deux élèves dans
/// cette classe et un troisième dans une autre. Le professeur du labo est convoqué comme professeur.
async fn cadre(ent: &PgEnt, etab: Uuid, dir: Uuid, prof: Uuid) -> Cadre {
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
                secretaire_user_id: None,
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
    Cadre {
        conseil: cn.id,
        classe: classes[0],
        eleve: eleves[0],
        autre_eleve: eleves[1],
        etranger: eleves[2],
    }
}

fn avis(eleve: Uuid, nature: &str, texte: &str) -> AvisSaisieDto {
    AvisSaisieDto {
        eleve_id: eleve,
        nature: nature.into(),
        texte: texte.into(),
    }
}

#[tokio::test]
async fn avis_et_notes_au_president() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab, dir, prof).await;
    let a = ent
        .deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "avis", "  Progrès net ce trimestre.  "),
            t(2, 9, 0),
        )
        .await
        .unwrap();
    assert_eq!(a.texte, "Progrès net ce trimestre.");
    // Redéposer remplace : toujours un seul avis par auteur, élève et nature.
    let b = ent
        .deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "avis", "Très bon trimestre."),
            t(2, 10, 0),
        )
        .await
        .unwrap();
    assert_eq!(a.id, b.id);
    let l = ent
        .lister_avis_a(etab, prof, PROF, c.conseil, None, t(2, 11, 0))
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].texte, "Très bon trimestre.");
    // Texte vide, trop long, nature inconnue, caractère de contrôle : refusés.
    invalide(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "avis", "   "),
            t(2, 9, 0),
        )
        .await,
    );
    invalide(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "avis", &"x".repeat(601)),
            t(2, 9, 0),
        )
        .await,
    );
    invalide(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "decision", "x"),
            t(2, 9, 0),
        )
        .await,
    );
    invalide(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "avis", "a\u{0}b"),
            t(2, 9, 0),
        )
        .await,
    );
    // Un élève d'une autre classe n'est pas concerné.
    invalide(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.etranger, "avis", "x"),
            t(2, 9, 0),
        )
        .await,
    );
    // Conseil inconnu.
    assert!(matches!(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            Uuid::new_v4(),
            &avis(c.eleve, "avis", "x"),
            t(2, 9, 0)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Retrait de son propre avis ; un second retrait est introuvable.
    ent.retirer_avis_a(etab, prof, PROF, c.conseil, c.eleve, "avis", t(2, 12, 0))
        .await
        .unwrap();
    assert!(matches!(
        ent.retirer_avis_a(etab, prof, PROF, c.conseil, c.eleve, "avis", t(2, 12, 0))
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
}

#[tokio::test]
async fn notes_au_president_confidentielles() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab, dir, prof).await;
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.eleve, "note_president", "À aborder avec délicatesse."),
        t(2, 9, 0),
    )
    .await
    .unwrap();
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.eleve, "avis", "Avis ordinaire."),
        t(2, 9, 0),
    )
    .await
    .unwrap();
    // L'auteur et le président voient la note ; un autre acteur ne voit que l'avis.
    let auteur = ent
        .lister_avis_a(etab, prof, PROF, c.conseil, None, t(2, 10, 0))
        .await
        .unwrap();
    assert_eq!(auteur.len(), 2);
    let president = ent
        .lister_avis_a(etab, dir, DIR, c.conseil, None, t(2, 10, 0))
        .await
        .unwrap();
    assert_eq!(president.len(), 2);
    // Un CPE convoqué comme professeur (autre acteur) ne lit pas la note.
    ent.ajouter_participant_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ParticipantSaisieDto {
            user_id: cast.cpe.user_id,
            role: "cpe".into(),
            eleve_cas_id: None,
        },
        t(2, 8, 0),
    )
    .await
    .unwrap();
    let autre = ent
        .lister_avis_a(etab, cast.cpe.user_id, "cpe", c.conseil, None, t(2, 10, 0))
        .await
        .unwrap();
    assert_eq!(autre.len(), 1);
    assert_eq!(autre[0].nature, "avis");
    // Le secrétariat n'a pas l'action : il ne lit rien, ni avis ni notes.
    interdit(
        ent.lister_avis_a(
            etab,
            cast.administratif.user_id,
            SEC,
            c.conseil,
            None,
            t(2, 10, 0),
        )
        .await,
    );
    // Présidence déléguée : le CPE devient président effectif et lit alors les notes.
    ent.deleguer_presidence_a(
        etab,
        dir,
        DIR,
        &DelegationSaisieDto {
            delegue_user_id: cast.cpe.user_id,
            serie_id: None,
            conseil_id: Some(c.conseil),
            du: t(1, 0, 0),
            au: t(11, 0, 0),
            motif: "absence".into(),
        },
        t(2, 11, 0),
    )
    .await
    .unwrap();
    let delegue = ent
        .lister_avis_a(etab, cast.cpe.user_id, "cpe", c.conseil, None, t(3, 10, 0))
        .await
        .unwrap();
    assert_eq!(delegue.len(), 2, "le président effectif lit les notes");
}

#[tokio::test]
async fn preparation_fermee_apres_l_ouverture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab, dir, prof).await;
    // « planifie » → « prepare » par la planification seule.
    interdit(
        ent.ouvrir_preparation_a(etab, prof, PROF, c.conseil, t(2, 8, 0))
            .await,
    );
    ent.ouvrir_preparation_a(etab, dir, DIR, c.conseil, t(2, 8, 0))
        .await
        .unwrap();
    en_conflit(
        ent.ouvrir_preparation_a(etab, dir, DIR, c.conseil, t(2, 8, 5))
            .await,
    );
    let tr = ent
        .transitions_conseil_a(etab, dir, DIR, c.conseil)
        .await
        .unwrap();
    assert_eq!(tr.last().map(|x| x.vers.as_str()), Some("prepare"));
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.eleve, "avis", "Avant la séance."),
        t(2, 9, 0),
    )
    .await
    .unwrap();
    ent.marquer_eleve_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &MarquageSaisieDto {
            eleve_id: c.eleve,
            motif_code: "progres".into(),
        },
        t(2, 9, 0),
    )
    .await
    .unwrap();
    // La séance s'ouvre (geste du lot B3 : ici, directement en base) : plus rien ne s'écrit.
    sqlx::query(
        "UPDATE cns_conseil SET etat = 'en_seance', version = version + 1 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(c.conseil)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    en_conflit(
        ent.deposer_avis_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &avis(c.eleve, "avis", "Trop tard."),
            t(10, 18, 0),
        )
        .await,
    );
    en_conflit(
        ent.retirer_avis_a(etab, prof, PROF, c.conseil, c.eleve, "avis", t(10, 18, 0))
            .await,
    );
    en_conflit(
        ent.marquer_eleve_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &MarquageSaisieDto {
                eleve_id: c.autre_eleve,
                motif_code: "autre".into(),
            },
            t(10, 18, 0),
        )
        .await,
    );
    // Le déclencheur le garantit aussi sans passer par le service (insertion, modification, suppression).
    let ecriture = sqlx::query(
        "INSERT INTO cns_avis_professeur (id, etablissement_id, conseil_id, eleve_id, auteur_user_id, nature, texte) \
         VALUES ($1,$2,$3,$4,$5,'avis','direct')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.conseil)
    .bind(c.autre_eleve)
    .bind(prof)
    .execute(ent.pool_verif())
    .await;
    assert_eq!(
        code(ecriture),
        Some("23514".into()),
        "insertion refusée en séance"
    );
    let modif =
        sqlx::query("UPDATE cns_avis_professeur SET texte = 'changé' WHERE conseil_id = $1")
            .bind(c.conseil)
            .execute(ent.pool_verif())
            .await;
    assert_eq!(
        code(modif),
        Some("23514".into()),
        "modification refusée en séance"
    );
    let suppr = sqlx::query("DELETE FROM cns_marquage WHERE conseil_id = $1")
        .bind(c.conseil)
        .execute(ent.pool_verif())
        .await;
    assert_eq!(
        code(suppr),
        Some("23514".into()),
        "suppression refusée en séance"
    );
    // Lecture toujours possible.
    let l = ent
        .lister_avis_a(etab, prof, PROF, c.conseil, None, t(10, 18, 0))
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    // Après la clôture (tenu puis clos), la purge de fin d'année peut supprimer.
    for etat in ["tenu", "clos"] {
        sqlx::query(
            "UPDATE cns_conseil SET etat = $3, tenu_le = COALESCE(tenu_le, now()), version = version + 1 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.conseil)
        .bind(etat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    sqlx::query("DELETE FROM cns_avis_professeur WHERE conseil_id = $1")
        .bind(c.conseil)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_discuter_et_etat_de_preparation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab, dir, prof).await;
    let m = |e: Uuid, motif: &str| MarquageSaisieDto {
        eleve_id: e,
        motif_code: motif.into(),
    };
    ent.marquer_eleve_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &m(c.eleve, "difficultes"),
        t(2, 9, 0),
    )
    .await
    .unwrap();
    // Idempotent ; un second marqueur (le président) sur le même élève le fait passer en tête.
    ent.marquer_eleve_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &m(c.eleve, "difficultes"),
        t(2, 9, 1),
    )
    .await
    .unwrap();
    ent.marquer_eleve_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &m(c.eleve, "famille"),
        t(2, 9, 2),
    )
    .await
    .unwrap();
    ent.marquer_eleve_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &m(c.autre_eleve, "progres"),
        t(2, 9, 3),
    )
    .await
    .unwrap();
    invalide(
        ent.marquer_eleve_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &m(c.eleve, "sanction"),
            t(2, 9, 4),
        )
        .await,
    );
    invalide(
        ent.marquer_eleve_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &m(c.etranger, "autre"),
            t(2, 9, 4),
        )
        .await,
    );
    let l = ent
        .lister_a_discuter_a(etab, dir, DIR, c.conseil, t(2, 10, 0))
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].eleve_id, c.eleve);
    assert_eq!(l[0].nb_marqueurs, 2);
    assert_eq!(l[0].motifs, vec!["difficultes", "famille"]);
    assert_eq!(l[1].nb_marqueurs, 1);
    // On ne retire que son propre marquage.
    assert!(matches!(
        ent.demarquer_eleve_a(
            etab,
            prof,
            PROF,
            c.conseil,
            &m(c.eleve, "famille"),
            t(2, 11, 0)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    ent.demarquer_eleve_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &m(c.eleve, "famille"),
        t(2, 11, 0),
    )
    .await
    .unwrap();
    // État de préparation : des nombres seulement.
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.eleve, "avis", "ok"),
        t(2, 12, 0),
    )
    .await
    .unwrap();
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.autre_eleve, "note_president", "confidentiel"),
        t(2, 12, 0),
    )
    .await
    .unwrap();
    let e = ent
        .etat_preparation_a(
            etab,
            cast.administratif.user_id,
            SEC,
            c.conseil,
            t(2, 13, 0),
        )
        .await
        .unwrap();
    assert_eq!(e.etat, "planifie");
    let attendu: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT eleve_id) FROM ent_affectation WHERE etablissement_id = $1 AND classe_id = $2 \
            AND date_debut <= '2026-12-01' AND (date_fin IS NULL OR date_fin >= '2026-12-01')",
    )
    .bind(etab)
    .bind(c.classe)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(attendu >= 2);
    assert_eq!(e.effectif, attendu, "élèves de la classe à la date d'arrêt");
    assert_eq!(e.eleves_avec_avis, 1);
    assert_eq!(e.eleves_marques, 2);
    assert_eq!(e.notes_au_president, 0);
    assert_eq!(e.professeurs_convoques, 1);
    assert_eq!(e.professeurs_sans_avis, 0);
    // Un professeur ajouté sans avis apparaît à relancer.
    ent.ajouter_participant_a(
        etab,
        dir,
        DIR,
        c.conseil,
        &ParticipantSaisieDto {
            user_id: cast.cpe.user_id,
            role: "professeur".into(),
            eleve_cas_id: None,
        },
        t(2, 13, 0),
    )
    .await
    .unwrap();
    let e = ent
        .etat_preparation_a(etab, dir, DIR, c.conseil, t(2, 13, 5))
        .await
        .unwrap();
    assert_eq!((e.professeurs_convoques, e.professeurs_sans_avis), (2, 1));
}

#[tokio::test]
async fn droits_et_evenements_b2() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab, dir, prof).await;
    // Le secrétariat, un parent et un professeur non convoqué ne déposent ni ne lisent.
    interdit(
        ent.deposer_avis_a(
            etab,
            cast.administratif.user_id,
            SEC,
            c.conseil,
            &avis(c.eleve, "avis", "x"),
            t(2, 9, 0),
        )
        .await,
    );
    interdit(
        ent.lister_a_discuter_a(
            etab,
            cast.parent_lea.user_id,
            "parent",
            c.conseil,
            t(2, 9, 0),
        )
        .await,
    );
    interdit(
        ent.etat_preparation_a(
            etab,
            cast.parent_lea.user_id,
            "parent",
            c.conseil,
            t(2, 9, 0),
        )
        .await,
    );
    // Un CPE qui n'est pas convoqué à ce conseil n'en est pas acteur.
    interdit(
        ent.deposer_avis_a(
            etab,
            cast.cpe.user_id,
            "cpe",
            c.conseil,
            &avis(c.eleve, "avis", "x"),
            t(2, 9, 0),
        )
        .await,
    );
    // Un avis publie un événement (identifiants et nature, jamais le texte) ; une note au président n'en publie aucun.
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.eleve, "note_president", "secret absolu"),
        t(2, 9, 0),
    )
    .await
    .unwrap();
    ent.deposer_avis_a(
        etab,
        prof,
        PROF,
        c.conseil,
        &avis(c.eleve, "avis", "discret mais public"),
        t(2, 9, 0),
    )
    .await
    .unwrap();
    let evs: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'conseils.avis_depose' \
            AND aggregate_id = $2 ORDER BY created_at, id",
    )
    .bind(etab)
    .bind(c.conseil)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(evs.len(), 1, "la note au président ne publie rien");
    assert_eq!(evs[0]["nature"], "avis");
    assert!(!evs[0].to_string().contains("secret") && !evs[0].to_string().contains("discret"));
    // La nature d'un avis ne se change pas en base (une note ne devient pas lisible de tous).
    let n = sqlx::query("UPDATE cns_avis_professeur SET nature = 'avis' WHERE conseil_id = $1 AND nature = 'note_president'")
        .bind(c.conseil)
        .execute(ent.pool_verif())
        .await;
    assert_eq!(code(n), Some("23514".into()));
    // On ne retire pas la note d'un autre auteur : introuvable pour le président qui n'en est pas l'auteur.
    assert!(matches!(
        ent.retirer_avis_a(
            etab,
            dir,
            DIR,
            c.conseil,
            c.eleve,
            "note_president",
            t(2, 10, 0)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Le secrétariat voit l'état de préparation sans le nombre de notes.
    let e = ent
        .etat_preparation_a(
            etab,
            cast.administratif.user_id,
            SEC,
            c.conseil,
            t(2, 10, 0),
        )
        .await
        .unwrap();
    assert_eq!(e.notes_au_president, 0);
    let e = ent
        .etat_preparation_a(etab, dir, DIR, c.conseil, t(2, 10, 0))
        .await
        .unwrap();
    assert_eq!(e.notes_au_president, 1);
}
