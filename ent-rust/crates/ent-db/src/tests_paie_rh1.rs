//! Socle 49 (paie), lot RH1a : employeur, salariés, NIR et IBAN scellés, IBAN à deux personnes, contre la base locale
//! (feature `labo`) ; sans `ENT_DATABASE_URL`, scénarios ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | D-017 / RH0 : aucun droit RH ni paie par défaut ; droits fins | `droits_fins_aucun_par_defaut` |
//! | RHP-100 employeur : SIRET, convention EPNL seule, doublon | `employeur_controles_et_doublon` |
//! | NIR contrôlé et scellé, masques seulement, matricule et agent uniques | `salarie_nir_scelle_et_masques` |
//! | RHP-247 lecture du NIR et de l'IBAN journalisée, journal en ajout seul | `lectures_journalisees_et_journal_en_ajout_seul` |
//! | R-CG47 IBAN : deux personnes, remplacement, refus motivé, une seule décision | `iban_deux_personnes` |
//! | cloisonnement : un autre établissement ne voit rien | `cloisonnement_par_etablissement` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, TimeZone, Utc};
use domain_eleve::DomainError;
use ent_types::paie_rh::*;
use uuid::Uuid;

const DIR: &str = "direction";
pub(crate) const SEC: &str = "administratif";
pub(crate) const COMPTA: &str = "compta";
const PROF: &str = "prof";

pub(crate) const NIR: &str = "2 69 05 49 588 157 80";
const IBAN: &str = "FR76 3000 6000 0112 3456 7890 189";
const IBAN2: &str = "DE89 3704 0044 0532 0130 00";

pub(crate) fn t(j: u32, h: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, j, h, 0, 0).unwrap()
}

pub(crate) fn invalide<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
}
pub(crate) fn en_conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
}
pub(crate) fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}

/// Aucun rôle ne détient ces droits par défaut (RH0) : un rôle libre les donne à un compte.
pub(crate) async fn donner(ent: &PgEnt, etab: Uuid, user: Uuid, droits: &[&str]) {
    let role = Uuid::new_v4();
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_role (id, etablissement_id, nom) VALUES ($1, $2, $3)")
        .bind(role)
        .bind(etab)
        .bind(format!("rh-{}", &role.simple().to_string()[..12]))
        .execute(pool)
        .await
        .unwrap();
    for d in droits {
        sqlx::query("INSERT INTO ent_role_droit (role_id, etablissement_id, action, portee) VALUES ($1, $2, $3, 'etablissement')")
            .bind(role)
            .bind(etab)
            .bind(*d)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO ent_role_attribution (role_id, etablissement_id, user_id, debut) VALUES ($1, $2, $3, '2026-01-01')")
        .bind(role)
        .bind(etab)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
}

pub(crate) async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(ent.pool_verif())
    .await
    .expect("agent du compte")
}

pub(crate) fn siret_neuf() -> String {
    let n = Uuid::new_v4().as_u128() % 100_000_000_000_000;
    format!("{n:014}")
}

pub(crate) fn matricule_neuf() -> String {
    format!("M{}", &Uuid::new_v4().simple().to_string()[..10])
}

pub(crate) struct Cadre {
    pub etab: Uuid,
    pub gest: Uuid,
    pub valid: Uuid,
    pub employeur: Uuid,
}

/// Le secrétariat gère les dossiers RH (`rh.parametrer`, `rh.dossier.*`) ; la comptabilité valide les IBAN.
pub(crate) async fn cadre(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Cadre {
    let etab = cast.etablissement_id;
    donner(
        ent,
        etab,
        cast.administratif.user_id,
        &["rh.parametrer", "rh.dossier.gerer", "rh.dossier.lire"],
    )
    .await;
    donner(
        ent,
        etab,
        cast.compta.user_id,
        &["paie.iban.valider", "paie.payer"],
    )
    .await;
    let e = ent
        .rh_declarer_employeur_a(
            etab,
            cast.administratif.user_id,
            SEC,
            &DeclarerEmployeurBody {
                raison_sociale: "OGEC de test".into(),
                siret: siret_neuf(),
                idcc: Some("3218".into()),
                logiciel_paie: Some("cabinet".into()),
                gestionnaire_etablissement: None,
            },
            t(7, 9),
        )
        .await
        .unwrap();
    Cadre {
        etab,
        gest: cast.administratif.user_id,
        valid: cast.compta.user_id,
        employeur: e.id,
    }
}

pub(crate) async fn salarie(ent: &PgEnt, c: &Cadre, agent: Uuid) -> SalarieDto {
    ent.rh_enroler_salarie_a(
        c.etab,
        c.gest,
        SEC,
        &EnrolerSalarieBody {
            agent_id: agent,
            employeur_id: c.employeur,
            matricule: matricule_neuf(),
            nir: NIR.into(),
        },
        t(7, 10),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn droits_fins_aucun_par_defaut() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let saisie = DeclarerEmployeurBody {
        raison_sociale: "X".into(),
        siret: siret_neuf(),
        idcc: None,
        logiciel_paie: None,
        gestionnaire_etablissement: None,
    };
    for (u, r) in [
        (cast.admin.user_id, "admin"),
        (cast.direction.user_id, DIR),
        (cast.administratif.user_id, SEC),
        (cast.compta.user_id, COMPTA),
        (cast.prof.user_id, PROF),
    ] {
        interdit(
            ent.rh_declarer_employeur_a(etab, u, r, &saisie, t(7, 9))
                .await,
        );
        interdit(ent.rh_employeurs_a(etab, u, r).await);
        interdit(ent.rh_salaries_a(etab, u, r, None).await);
        interdit(ent.rh_demandes_iban_a(etab, u, r).await);
    }
    // `rh.dossier.lire` ne donne ni l'écriture ni la lecture du NIR.
    donner(&ent, etab, cast.prof.user_id, &["rh.dossier.lire"]).await;
    assert!(ent
        .rh_salaries_a(etab, cast.prof.user_id, PROF, None)
        .await
        .is_ok());
    interdit(
        ent.rh_lire_nir_a(etab, cast.prof.user_id, PROF, Uuid::new_v4(), t(7, 9))
            .await,
    );
    // Gérer un dossier inclut le lire (RH0).
    donner(&ent, etab, cast.cpe.user_id, &["rh.dossier.gerer"]).await;
    assert!(ent
        .rh_salaries_a(etab, cast.cpe.user_id, "cpe", None)
        .await
        .is_ok());
}

#[tokio::test]
async fn employeur_controles_et_doublon() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let mk = |siret: String, idcc: Option<&str>, logiciel: Option<&str>| DeclarerEmployeurBody {
        raison_sociale: "OGEC bis".into(),
        siret,
        idcc: idcc.map(str::to_string),
        logiciel_paie: logiciel.map(str::to_string),
        gestionnaire_etablissement: Some(false),
    };
    invalide(
        ent.rh_declarer_employeur_a(c.etab, c.gest, SEC, &mk("123".into(), None, None), t(7, 9))
            .await,
    );
    invalide(
        ent.rh_declarer_employeur_a(
            c.etab,
            c.gest,
            SEC,
            &mk(siret_neuf(), Some("1234"), None),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_employeur_a(
            c.etab,
            c.gest,
            SEC,
            &mk(siret_neuf(), None, Some("excel")),
            t(7, 9),
        )
        .await,
    );
    let s = siret_neuf();
    let e = ent
        .rh_declarer_employeur_a(
            c.etab,
            c.gest,
            SEC,
            &mk(
                format!("{} {} {}", &s[..3], &s[3..6], &s[6..]),
                None,
                Some("sage"),
            ),
            t(7, 9),
        )
        .await
        .unwrap();
    assert_eq!(e.siret, s, "les espaces du SIRET sont retirés");
    assert!(!e.gestionnaire_etablissement);
    en_conflit(
        ent.rh_declarer_employeur_a(c.etab, c.gest, SEC, &mk(s, None, None), t(7, 9))
            .await,
    );
    let l = ent.rh_employeurs_a(c.etab, c.gest, SEC).await.unwrap();
    assert!(l.iter().any(|x| x.id == e.id) && l.iter().any(|x| x.id == c.employeur));
}

#[tokio::test]
async fn salarie_nir_scelle_et_masques() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let saisie = |nir: &str, matricule: String, agent: Uuid| EnrolerSalarieBody {
        agent_id: agent,
        employeur_id: c.employeur,
        matricule,
        nir: nir.into(),
    };
    // NIR : clé fausse, longueur, matricule illisible.
    invalide(
        ent.rh_enroler_salarie_a(
            c.etab,
            c.gest,
            SEC,
            &saisie("269054958815781", matricule_neuf(), agent),
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_enroler_salarie_a(
            c.etab,
            c.gest,
            SEC,
            &saisie("1234", matricule_neuf(), agent),
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_enroler_salarie_a(
            c.etab,
            c.gest,
            SEC,
            &saisie(NIR, "a b".into(), agent),
            t(7, 10),
        )
        .await,
    );
    // Agent ou employeur inconnu.
    assert!(matches!(
        ent.rh_enroler_salarie_a(
            c.etab,
            c.gest,
            SEC,
            &saisie(NIR, matricule_neuf(), Uuid::new_v4()),
            t(7, 10)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    let s = salarie(&ent, &c, agent).await;
    assert_eq!(s.nir_masque, "2 69 •• •• ••• ••• 80");
    assert!(s.iban_masque.is_none() && !s.iban_en_attente);
    // En base : scellé, jamais en clair ; aucune donnée lisible dans les DTO.
    let (scelle, masque): (String, String) =
        sqlx::query_as("SELECT nir_chiffre, nir_masque FROM ent_rh_salarie WHERE id = $1")
            .bind(s.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        scelle.starts_with("enc:v1:")
            && !scelle.contains("269054958815780")
            && !masque.contains("0549")
    );
    let json = serde_json::to_string(
        &ent.rh_salaries_a(c.etab, c.gest, SEC, Some(c.employeur))
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(
        !json.contains("269054958815780") && !json.contains("2 69 05"),
        "{json}"
    );
    // Un agent n'est salarié qu'une fois par employeur ; le matricule est unique.
    en_conflit(
        ent.rh_enroler_salarie_a(
            c.etab,
            c.gest,
            SEC,
            &saisie(NIR, matricule_neuf(), agent),
            t(7, 11),
        )
        .await,
    );
    let autre = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    en_conflit(
        ent.rh_enroler_salarie_a(
            c.etab,
            c.gest,
            SEC,
            &saisie(NIR, s.matricule.clone(), autre),
            t(7, 11),
        )
        .await,
    );
    // Lecture d'un salarié.
    let lu = ent.rh_salarie_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert_eq!(lu.id, s.id);
    assert!(matches!(
        ent.rh_salarie_a(c.etab, c.gest, SEC, Uuid::new_v4()).await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Un chiffré copié sur une autre ligne ne s'ouvre pas (AAD liée à la ligne).
    let autre_ligne = salarie(&ent, &c, autre).await;
    sqlx::query("UPDATE ent_rh_salarie SET nir_chiffre = $2 WHERE id = $1")
        .bind(autre_ligne.id)
        .bind(&scelle)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .rh_lire_nir_a(c.etab, c.gest, SEC, autre_ligne.id, t(7, 12))
        .await
        .is_err());
}

#[tokio::test]
async fn lectures_journalisees_et_journal_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let nir = ent
        .rh_lire_nir_a(c.etab, c.gest, SEC, s.id, t(7, 12))
        .await
        .unwrap();
    assert_eq!(nir.valeur, "269054958815780");
    // IBAN : demande, décision, puis lecture par la comptabilité.
    let d = ent
        .rh_demander_iban_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &DemanderIbanBody { iban: IBAN.into() },
            t(7, 13),
        )
        .await
        .unwrap();
    ent.rh_decider_iban_a(
        c.etab,
        c.valid,
        COMPTA,
        d.id,
        &DecisionIbanBody {
            accepter: true,
            motif: None,
        },
        t(7, 14),
    )
    .await
    .unwrap();
    interdit(
        ent.rh_lire_iban_a(c.etab, c.gest, SEC, s.id, t(7, 15))
            .await,
    );
    let iban = ent
        .rh_lire_iban_a(c.etab, c.valid, COMPTA, s.id, t(7, 15))
        .await
        .unwrap();
    assert_eq!(iban.valeur, "FR7630006000011234567890189");
    // Journal : des codes et des identifiants, jamais une valeur.
    let lignes: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT action, acteur_user_id FROM ent_rh_journal WHERE salarie_id = $1 ORDER BY le, action")
            .bind(s.id)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
    let actions: Vec<&str> = lignes.iter().map(|(a, _)| a.as_str()).collect();
    for a in [
        "salarie_enrole",
        "nir_lu",
        "iban_demande",
        "iban_valide",
        "iban_lu",
    ] {
        assert!(actions.contains(&a), "{a} manque : {actions:?}");
    }
    assert!(lignes.iter().any(|(a, u)| a == "iban_lu" && *u == c.valid));
    // Ajout seul.
    let r = sqlx::query("UPDATE ent_rh_journal SET action = 'nir_lu' WHERE salarie_id = $1")
        .bind(s.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "le journal est en ajout seul");
    let r = sqlx::query("DELETE FROM ent_rh_journal WHERE salarie_id = $1")
        .bind(s.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "le journal est en ajout seul");
}

#[tokio::test]
async fn iban_deux_personnes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    // Le demandeur détient aussi le droit de valider : il ne se valide jamais lui-même.
    donner(&ent, c.etab, c.gest, &["paie.iban.valider"]).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let demande = |iban: &str| DemanderIbanBody { iban: iban.into() };
    invalide(
        ent.rh_demander_iban_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &demande("FR76 3000 6000 0112 3456 7890 188"),
            t(7, 13),
        )
        .await,
    );
    assert!(matches!(
        ent.rh_demander_iban_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &demande(IBAN),
            t(7, 13)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    let d1 = ent
        .rh_demander_iban_a(c.etab, c.gest, SEC, s.id, &demande(IBAN), t(7, 13))
        .await
        .unwrap();
    assert_eq!(d1.iban_masque, "FR•• •••• •••• 0189");
    // En attente : le salarié n'a pas encore d'IBAN, la demande est visible de qui valide, en masque.
    let en_attente = ent.rh_salarie_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert!(en_attente.iban_masque.is_none() && en_attente.iban_en_attente);
    let file = ent
        .rh_demandes_iban_a(c.etab, c.valid, COMPTA)
        .await
        .unwrap();
    assert!(file.iter().any(|d| d.id == d1.id));
    // Pas de décision par le demandeur (service) ni en base (contrainte).
    interdit(
        ent.rh_decider_iban_a(
            c.etab,
            c.gest,
            SEC,
            d1.id,
            &DecisionIbanBody {
                accepter: true,
                motif: None,
            },
            t(7, 14),
        )
        .await,
    );
    let r = sqlx::query(
        "UPDATE ent_rh_salarie_iban_demande SET etat = 'valide', decide_par_user_id = demande_par_user_id, decide_le = now() WHERE id = $1",
    )
    .bind(d1.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "la base refuse une validation par le demandeur");
    // Une nouvelle demande remplace celle qui attend.
    let d2 = ent
        .rh_demander_iban_a(c.etab, c.gest, SEC, s.id, &demande(IBAN2), t(7, 14))
        .await
        .unwrap();
    en_conflit(
        ent.rh_decider_iban_a(
            c.etab,
            c.valid,
            COMPTA,
            d1.id,
            &DecisionIbanBody {
                accepter: true,
                motif: None,
            },
            t(7, 15),
        )
        .await,
    );
    // Un refus porte un motif codé.
    invalide(
        ent.rh_decider_iban_a(
            c.etab,
            c.valid,
            COMPTA,
            d2.id,
            &DecisionIbanBody {
                accepter: false,
                motif: None,
            },
            t(7, 15),
        )
        .await,
    );
    invalide(
        ent.rh_decider_iban_a(
            c.etab,
            c.valid,
            COMPTA,
            d2.id,
            &DecisionIbanBody {
                accepter: false,
                motif: Some("parce que".into()),
            },
            t(7, 15),
        )
        .await,
    );
    let refuse = ent
        .rh_decider_iban_a(
            c.etab,
            c.valid,
            COMPTA,
            d2.id,
            &DecisionIbanBody {
                accepter: false,
                motif: Some("piece_manquante".into()),
            },
            t(7, 15),
        )
        .await
        .unwrap();
    assert_eq!(refuse.etat, "refuse");
    assert!(ent
        .rh_salarie_a(c.etab, c.gest, SEC, s.id)
        .await
        .unwrap()
        .iban_masque
        .is_none());
    en_conflit(
        ent.rh_decider_iban_a(
            c.etab,
            c.valid,
            COMPTA,
            d2.id,
            &DecisionIbanBody {
                accepter: true,
                motif: None,
            },
            t(7, 16),
        )
        .await,
    );
    // Nouvelle demande, acceptée par une autre personne : l'IBAN du salarié change.
    let d3 = ent
        .rh_demander_iban_a(c.etab, c.gest, SEC, s.id, &demande(IBAN2), t(7, 17))
        .await
        .unwrap();
    let ok = ent
        .rh_decider_iban_a(
            c.etab,
            c.valid,
            COMPTA,
            d3.id,
            &DecisionIbanBody {
                accepter: true,
                motif: None,
            },
            t(7, 18),
        )
        .await
        .unwrap();
    assert_eq!(ok.etat, "valide");
    let sal = ent.rh_salarie_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert_eq!(sal.iban_masque.as_deref(), Some("DE•• •••• •••• 3000"));
    assert!(!sal.iban_en_attente);
    assert_eq!(
        ent.rh_lire_iban_a(c.etab, c.valid, COMPTA, s.id, t(7, 19))
            .await
            .unwrap()
            .valeur,
        "DE89370400440532013000"
    );
    // En base : scellés, jamais en clair.
    let (a, b): (Option<String>, String) = sqlx::query_as(
        "SELECT s.iban_chiffre, d.iban_chiffre FROM ent_rh_salarie s, ent_rh_salarie_iban_demande d WHERE s.id = $1 AND d.id = $2",
    )
    .bind(s.id)
    .bind(d3.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    for v in [a.unwrap(), b] {
        assert!(v.starts_with("enc:v1:") && !v.contains("DE89"), "{v}");
    }
}

#[tokio::test]
async fn cloisonnement_par_etablissement() {
    let Some((ent, cast_a)) = labo().await else {
        return;
    };
    let cast_b = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let c = cadre(&ent, &cast_a).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast_a.prof.user_id).await).await;
    // Le gestionnaire de A n'a aucun droit sur l'établissement B (ses droits sont ceux de A).
    interdit(
        ent.rh_salaries_a(cast_b.etablissement_id, c.gest, SEC, None)
            .await,
    );
    // Même avec le droit dans B, il ne lit pas le salarié de A.
    donner(
        &ent,
        cast_b.etablissement_id,
        cast_b.administratif.user_id,
        &["rh.dossier.lire", "rh.dossier.gerer"],
    )
    .await;
    assert!(ent
        .rh_salaries_a(
            cast_b.etablissement_id,
            cast_b.administratif.user_id,
            SEC,
            None
        )
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != s.id));
    assert!(matches!(
        ent.rh_salarie_a(
            cast_b.etablissement_id,
            cast_b.administratif.user_id,
            SEC,
            s.id
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    assert!(matches!(
        ent.rh_lire_nir_a(
            cast_b.etablissement_id,
            cast_b.administratif.user_id,
            SEC,
            s.id,
            t(7, 12)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
}
