//! Socle 25, lots P3a et P3b : créancier versionné, pré-notification prouvée, lots de prélèvements (migrations 5505, 5506).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! Chaque scénario crée son propre foyer, son élève, son mandat et sa facture, dans une année **lointaine** tirée au hasard
//! (les lots sont uniques par mois) ; les instants (`jour`, `maintenant`) sont injectés.

use super::*;
use crate::champs_chiffres::ChampsSensibles;
use crate::paiements_pain008::valider_pain008;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use ent_auth::{Action, Role};
use ent_types::paiements_prelevements::*;
use uuid::Uuid;

const IBAN_CRED_A: &str = "FR14 2004 1010 0505 0001 3M02 606";
const IBAN_CRED_B: &str = "FR76 3000 6000 0112 3456 7890 189";
const IBAN_DEBITEUR: &str = "DE89 3704 0044 0532 0130 00";
pub(crate) const PARENT: &str = "parent";

pub(crate) async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_mail_dry_run();
        })
        .await,
    )
}

pub(crate) fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

pub(crate) fn midi(jour: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&jour.and_hms_opt(10, 0, 0).unwrap())
}

/// Année lointaine tirée au hasard : un lot est unique par mois et les bases de test sont réutilisées.
pub(crate) fn annee_alea() -> i32 {
    2100 + (Uuid::new_v4().as_u128() % 800) as i32
}

fn adresse() -> AdresseCreancierDto {
    AdresseCreancierDto {
        rue: "Rue de l'École".into(),
        numero: Some("12".into()),
        code_postal: "76000".into(),
        ville: "Rouen".into(),
        pays: None,
    }
}

fn corps_creancier(iban: &str, nom: &str) -> ProposerCreancierBody {
    ProposerCreancierBody {
        serie: None,
        nom: nom.into(),
        ics: "FR12ZZZ123456".into(),
        iban: iban.into(),
        bic: Some("PSSTFRPPXXX".into()),
        adresse: adresse(),
    }
}

pub(crate) fn compta(c: &LaboCast) -> (Uuid, &'static str) {
    (c.compta.user_id, Role::Compta.as_str())
}

pub(crate) fn direction(c: &LaboCast) -> (Uuid, &'static str) {
    (c.direction.user_id, Role::Direction.as_str())
}

/// Qui propose (`facturation.parametrer`) et qui valide en second (`facturation.exporter`, autre personne) : on cherche, parmi la
/// direction et la comptabilité du jeu de labo, un couple (proposant, validateur) qui a les droits.
pub(crate) async fn couple_n3(
    ent: &PgEnt,
    c: &LaboCast,
) -> ((Uuid, &'static str), (Uuid, &'static str)) {
    let etab = c.etablissement_id;
    let mut param = Vec::new();
    let mut export = Vec::new();
    for p in [compta(c), direction(c)] {
        if ent
            .a_action_etablissement(etab, p.0, p.1, Action::FacturationParametrer)
            .await
            .unwrap()
        {
            param.push(p);
        }
        if ent
            .a_action_etablissement(etab, p.0, p.1, Action::FacturationExporter)
            .await
            .unwrap()
        {
            export.push(p);
        }
    }
    for p in &param {
        for v in &export {
            if p.0 != v.0 {
                return (*p, *v);
            }
        }
    }
    panic!("aucun couple proposant/validateur dans le jeu de labo : parametrer={param:?} exporter={export:?}");
}

/// Un créancier actif et utilisable (rend le délai de 24 h échu pour les scénarios qui ne le testent pas).
pub(crate) async fn creancier_pret(ent: &PgEnt, c: &LaboCast, iban: &str) {
    let etab = c.etablissement_id;
    let ((pu, pr), (vu, vr)) = couple_n3(ent, c).await;
    if let Some(att) = ent
        .creanciers_for_actor(etab, pu, pr)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.etat == "en_attente_second")
    {
        ent.refuser_creancier_for_actor(etab, vu, vr, att.id, "nettoyage de test")
            .await
            .unwrap();
    }
    let p = ent
        .proposer_creancier_for_actor(etab, pu, pr, &corps_creancier(iban, "OGEC de test"))
        .await
        .unwrap();
    ent.valider_creancier_for_actor(etab, vu, vr, p.id)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_pay_creancier SET utilisable_des = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(p.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

pub(crate) struct Famille {
    pub(crate) foyer: Uuid,
    pub(crate) mandat: Uuid,
    pub(crate) facture: Uuid,
    pub(crate) echeances: Vec<Uuid>,
}

/// Foyer neuf dont `parent` est payeur, mandat historique actif (IBAN scellé), facture émise et ses échéances (rang, montant, date).
pub(crate) async fn famille(
    ent: &PgEnt,
    c: &LaboCast,
    parent: Uuid,
    echeances: &[(i32, i64, NaiveDate)],
) -> Famille {
    let etab = c.etablissement_id;
    let pool = ent.pool_verif();
    let foyer = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, $3)")
        .bind(foyer)
        .bind(etab)
        .bind(format!("Foyer P3 {}", &foyer.simple().to_string()[..6]))
        .execute(pool)
        .await
        .unwrap();
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance) VALUES ($1, $2, 'Testp3', 'Eleve', 'actif', 'externe', '2015-01-01')")
        .bind(eleve)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur, part_paiement) VALUES ($1, $2, $3, $4, $5, 'mere', true, 100)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(parent)
        .bind(foyer)
        .execute(pool)
        .await
        .unwrap();
    let mandat = Uuid::new_v4();
    let champs = ChampsSensibles::depuis_env();
    let iban = domain_eleve::normalize_iban(IBAN_DEBITEUR).unwrap();
    sqlx::query("INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, bic, titulaire, statut, signe_at, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,'actif', now() - interval '60 days', now() - interval '60 days')")
        .bind(mandat)
        .bind(etab)
        .bind(foyer)
        .bind(format!("P3-{}", &mandat.simple().to_string()[..12]))
        .bind(champs.sceller("ent_fac_sepa_mandat", "iban", mandat, &iban).unwrap())
        .bind(champs.sceller_opt("ent_fac_sepa_mandat", "bic", mandat, Some("COBADEFFXXX")).unwrap())
        .bind(champs.sceller("ent_fac_sepa_mandat", "titulaire", mandat, "Élodie Dupont").unwrap())
        .execute(pool)
        .await
        .unwrap();
    let facture = Uuid::new_v4();
    let total: i64 = echeances.iter().map(|e| e.1).sum();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Scolarité','emise',$5, now())")
        .bind(facture)
        .bind(etab)
        .bind(foyer)
        .bind(format!("F3-{}", &facture.simple().to_string()[..10]))
        .bind(total)
        .execute(pool)
        .await
        .unwrap();
    let mut ids = Vec::new();
    for (rang, montant, date) in echeances {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fac_echeance (id, etablissement_id, facture_id, rang, libelle, montant_centimes, date_echeance) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(etab)
            .bind(facture)
            .bind(rang)
            .bind(format!("Échéance {rang}"))
            .bind(montant)
            .bind(date)
            .execute(pool)
            .await
            .unwrap();
        ids.push(id);
    }
    Famille {
        foyer,
        mandat,
        facture,
        echeances: ids,
    }
}

fn xmllint_valide(xml: &str) {
    let xsd = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/sepa/pain.008.001.08.xsd"
    );
    let fichier = std::env::temp_dir().join(format!("p3-{}.xml", Uuid::new_v4()));
    std::fs::write(&fichier, xml).unwrap();
    let sortie = std::process::Command::new("xmllint")
        .args(["--noout", "--schema", xsd])
        .arg(&fichier)
        .output();
    let _ = std::fs::remove_file(&fichier);
    match sortie {
        Ok(o) => assert!(
            o.status.success(),
            "le schéma officiel refuse le fichier : {}",
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(_) if std::env::var("CI").is_ok() => {
            panic!("xmllint est requis en CI pour confronter le fichier au schéma officiel")
        }
        Err(_) => eprintln!("xmllint absent : confrontation au schéma officiel ignorée en local"),
    }
}

pub(crate) async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn creancier_second_validateur_alerte_et_delai_de_24_heures() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ((pu, pr), (vu, vr)) = couple_n3(&ent, &c).await;
    let parent = c.parent_lea.user_id;
    if let Some(att) = ent
        .creanciers_for_actor(etab, pu, pr)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.etat == "en_attente_second")
    {
        ent.refuser_creancier_for_actor(etab, vu, vr, att.id, "nettoyage")
            .await
            .unwrap();
    }
    // Une famille ou un professeur ne propose, ne valide ni ne lit le créancier.
    assert!(matches!(
        ent.proposer_creancier_for_actor(etab, parent, PARENT, &corps_creancier(IBAN_CRED_A, "X"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.proposer_creancier_for_actor(
            etab,
            c.prof.user_id,
            Role::Prof.as_str(),
            &corps_creancier(IBAN_CRED_A, "X")
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.creanciers_for_actor(etab, parent, PARENT).await,
        Err(EntDbError::Forbidden)
    ));
    // Saisies invalides : IBAN (clé 97), ICS, adresse.
    assert!(ent
        .proposer_creancier_for_actor(
            etab,
            pu,
            pr,
            &corps_creancier("FR14 2004 1010 0505 0001 3M02 607", "X")
        )
        .await
        .is_err());
    let mut mauvais = corps_creancier(IBAN_CRED_A, "X");
    mauvais.ics = "ABC".into();
    assert!(ent
        .proposer_creancier_for_actor(etab, pu, pr, &mauvais)
        .await
        .is_err());
    mauvais = corps_creancier(IBAN_CRED_A, "X");
    mauvais.adresse.ville = " ".into();
    assert!(ent
        .proposer_creancier_for_actor(etab, pu, pr, &mauvais)
        .await
        .is_err());
    // Proposition A, puis validation par une autre personne.
    let maintenant = {
        use chrono::SubsecRound;
        Utc::now().trunc_subsecs(6)
    };
    let a = ent
        .proposer_creancier(
            etab,
            pu,
            pr,
            &corps_creancier(IBAN_CRED_A, "OGEC A"),
            maintenant,
        )
        .await
        .unwrap();
    assert_eq!(a.etat, "en_attente_second");
    assert!(a.iban_masque.contains("••••") && !a.iban_masque.contains("0505"));
    let (iban_db,): (String,) = sqlx::query_as("SELECT iban FROM ent_pay_creancier WHERE id = $1")
        .bind(a.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent_auth::is_sealed(&iban_db),
        "IBAN du créancier scellé en base"
    );
    // Une seule proposition à la fois ; le proposant ne valide pas sa propre proposition ; une famille non plus.
    assert!(matches!(
        ent.proposer_creancier(
            etab,
            pu,
            pr,
            &corps_creancier(IBAN_CRED_B, "OGEC B"),
            maintenant
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(ent
        .valider_creancier(etab, pu, pr, a.id, maintenant)
        .await
        .is_err());
    assert!(matches!(
        ent.valider_creancier(etab, parent, PARENT, a.id, maintenant)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Alerte : tous les comptables sont prévenus de la demande.
    assert!(compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'paiements.creancier_a_valider'", vu).await >= 1);
    let a = ent
        .valider_creancier(etab, vu, vr, a.id, maintenant)
        .await
        .unwrap();
    assert_eq!(a.etat, "actif");
    // Une version ne se modifie jamais ni ne se supprime ; le même validateur n'a pas pu être le proposant (contrainte).
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_pay_creancier SET nom = 'Autre' WHERE id = $1")
            .bind(a.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_pay_creancier WHERE id = $1")
        .bind(a.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_pay_creancier SET valide_par = propose_par WHERE id = $1")
            .bind(a.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Changement de compte : le nouveau créancier n'est utilisable que 24 h après sa validation (R-P2).
    let b = ent
        .proposer_creancier(
            etab,
            pu,
            pr,
            &corps_creancier(IBAN_CRED_B, "OGEC B"),
            maintenant,
        )
        .await
        .unwrap();
    let b = ent
        .valider_creancier(etab, vu, vr, b.id, maintenant)
        .await
        .unwrap();
    assert!(!b.utilisable && b.utilisable_des == Some(maintenant + Duration::hours(24)));
    let vieux: (String,) = sqlx::query_as("SELECT etat FROM ent_pay_creancier WHERE id = $1")
        .bind(a.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(vieux.0, "remplace");
    let jour = d(annee_alea(), 1, 10);
    let lot = PreparerLotBody {
        mois: format!("{}-03", jour.format("%Y")),
        serie: None,
        exclure_foyers: vec![],
    };
    let ecart = ent
        .preparer_lot(
            etab,
            c.compta.user_id,
            Role::Compta.as_str(),
            &lot,
            jour,
            maintenant + Duration::hours(23),
        )
        .await;
    assert!(
        matches!(ecart, Err(EntDbError::ConflitDossier(_))),
        "premier lot avant 24 h refusé : {ecart:?}"
    );
    // Même compte, autre nom : aucun délai.
    let b2 = ent
        .proposer_creancier(
            etab,
            pu,
            pr,
            &corps_creancier(IBAN_CRED_B, "OGEC B bis"),
            maintenant,
        )
        .await
        .unwrap();
    let b2 = ent
        .valider_creancier(etab, vu, vr, b2.id, maintenant)
        .await
        .unwrap();
    assert!(b2.utilisable, "même compte : utilisable tout de suite");
    // Refus motivé.
    let r = ent
        .proposer_creancier(
            etab,
            pu,
            pr,
            &corps_creancier(IBAN_CRED_A, "OGEC C"),
            maintenant,
        )
        .await
        .unwrap();
    assert!(ent
        .refuser_creancier_for_actor(etab, vu, vr, r.id, " ")
        .await
        .is_err());
    assert_eq!(
        ent.refuser_creancier_for_actor(etab, pu, pr, r.id, "erreur de saisie")
            .await
            .unwrap()
            .etat,
        "refuse"
    );
    // Événements : identifiants seulement.
    let (bad,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'paiements.creancier%' AND payload::text ~* 'iban|FR14|FR76|montant|centimes'")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(bad, 0);
}

#[tokio::test]
async fn prenotification_prouvee_lot_fichier_remise_et_execution() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ((pu, pr), (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let (lea, tom) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    let maintenant = midi(jour);
    let pool = ent.pool_verif();
    creancier_pret(&ent, &c, IBAN_CRED_A).await;
    let f = famille(
        &ent,
        &c,
        lea,
        &[
            (1, 10_000, d(an, 3, 5)),
            (2, 25_000, d(an, 4, 5)),
            (3, 5_000, d(an, 5, 5)),
            (4, 3_000, d(an, 2, 15)),
        ],
    )
    .await;
    let lot_mars = PreparerLotBody {
        mois: format!("{an}-03"),
        serie: None,
        exclure_foyers: vec![],
    };

    // 1. Sans pré-notification, aucune ligne : les échéances sont écartées avec leur explication.
    let vide = ent
        .preparer_lot(etab, gu, gr, &lot_mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(vide.lot.nb_lignes, 0);
    assert!(
        vide.ecartes
            .iter()
            .any(|e| e.foyer_id == f.foyer && e.code == "sans_prenotification"),
        "{:?}",
        vide.ecartes
    );
    assert!(
        matches!(
            ent.valider_lot(etab, vu, vr, vide.lot.id, maintenant).await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "lot vide non validable"
    );
    ent.annuler_lot_for_actor(etab, vu, vr, vide.lot.id, "refaire après pré-notification")
        .await
        .unwrap();

    // 2. Pré-notifications : réservées à la comptabilité ; la famille ne les prépare pas.
    assert!(matches!(
        ent.preparer_prenotifications(etab, lea, PARENT, Some(f.foyer), jour, maintenant)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let rap = ent
        .preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, maintenant)
        .await
        .unwrap();
    assert_eq!(
        rap.creees, 1,
        "une annuelle pour les trois échéances à venir : {rap:?}"
    );
    assert!(
        rap.ecartes
            .iter()
            .any(|e| e.motif.contains("délai de pré-notification")),
        "échéance du 15 février trop proche : {rap:?}"
    );
    let liste = ent
        .prenotifications_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].nature, "annuelle");
    assert_eq!(liste[0].echeances.len(), 3);
    assert!(liste[0].delai_jours >= 2);
    assert!(liste[0].remise_in_app_le.is_some(), "remise in-app tracée");
    // Rejouer ne recrée rien (déjà annoncé, même jour, même montant).
    assert_eq!(
        ent.preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, maintenant)
            .await
            .unwrap()
            .creees,
        0
    );
    // Preuve : in-app ET e-mail (labo : enregistrement à blanc) ; sinon, par courrier attesté.
    let mut p = ent
        .prenotifications_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap()
        .remove(0);
    if p.remise_prouvee_le.is_none() {
        assert_eq!(p.statut, "a_remettre");
        assert!(
            ent.remise_courrier(
                etab,
                gu,
                gr,
                p.id,
                &RemiseCourrierBody {
                    jour: jour + Duration::days(1),
                    reference: "LRAR 1".into()
                },
                jour
            )
            .await
            .is_err(),
            "courrier daté du futur refusé"
        );
        assert!(
            ent.remise_courrier(
                etab,
                gu,
                gr,
                p.id,
                &RemiseCourrierBody {
                    jour,
                    reference: " ".into()
                },
                jour
            )
            .await
            .is_err(),
            "référence obligatoire"
        );
        p = ent
            .remise_courrier(
                etab,
                gu,
                gr,
                p.id,
                &RemiseCourrierBody {
                    jour,
                    reference: "LRAR 1".into(),
                },
                jour,
            )
            .await
            .unwrap();
    }
    assert_eq!(p.statut, "remise_prouvee");
    // Cloisonnement : l'autre parent ne voit pas ce foyer ; le payeur le voit ; l'élève/prof non.
    assert!(ent
        .prenotifications_for_actor(etab, tom, PARENT, None)
        .await
        .unwrap()
        .iter()
        .all(|x| x.foyer_id != f.foyer));
    assert!(ent
        .prenotifications_for_actor(etab, lea, PARENT, None)
        .await
        .unwrap()
        .iter()
        .any(|x| x.foyer_id == f.foyer));
    assert!(matches!(
        ent.prenotifications_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Ajout seul : l'annonce faite au payeur ne se modifie pas ; une preuve ne s'efface pas.
    assert!(sqlx::query("UPDATE ent_pay_prenotification_echeance SET montant_centimes = 1 WHERE prenotification_id = $1").bind(p.id).execute(pool).await.is_err());
    assert!(sqlx::query(
        "DELETE FROM ent_pay_prenotification_echeance WHERE prenotification_id = $1"
    )
    .bind(p.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "UPDATE ent_pay_prenotification SET remise_prouvee_le = NULL WHERE id = $1"
    )
    .bind(p.id)
    .execute(pool)
    .await
    .is_err());
    // R-P6 en base : la fonction couvre le bon jour et un montant au plus égal à l'annonce, rien d'autre.
    let couvre = |ech: Uuid, date: NaiveDate, montant: i64| {
        let q = sqlx::query_as::<_, (Option<Uuid>,)>(
            "SELECT ent_pay_echeance_prenotifiee($1, $2, $3, $4)",
        )
        .bind(etab)
        .bind(ech)
        .bind(date)
        .bind(montant);
        async move { q.fetch_one(pool).await.unwrap().0.is_some() }
    };
    let jour_mars = crate::paiements_pain008::jour_ouvre_suivant_ou_egal(d(an, 3, 5));
    assert!(couvre(f.echeances[0], jour_mars, 10_000).await);
    assert!(
        couvre(f.echeances[0], jour_mars, 6_000).await,
        "moins que l'annonce : permis"
    );
    assert!(
        !couvre(f.echeances[0], jour_mars, 10_001).await,
        "plus que l'annonce : refusé"
    );
    assert!(
        !couvre(f.echeances[0], jour_mars + Duration::days(1), 10_000).await,
        "autre jour : refusé"
    );

    // 3. Le lot de mars : une ligne, l'échéance d'avril et de mai ne sont pas du mois.
    // PAY-216, PAY-217 (R-P26) : la famille prévient avant le prélèvement ; rien ne part tant que la comptabilité n'a pas
    // répondu, et un refus remet l'échéance dans le lot.
    let demande = |echeance_id| ent_types::paiements_demandes::DemanderBody {
        echeance_id,
        nature: "prevenance".into(),
        date_souhaitee: None,
        message: "fin de mois difficile".into(),
    };
    assert!(matches!(
        ent.demander_paiement_famille(etab, gu, gr, &demande(f.echeances[0]))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let mes = ent
        .demander_paiement_famille(etab, lea, PARENT, &demande(f.echeances[0]))
        .await
        .unwrap();
    assert!(mes
        .echeances
        .iter()
        .all(|e| e.echeance_id != f.echeances[0]));
    let id_demande = mes
        .demandes
        .iter()
        .find(|x| x.statut == "en_attente")
        .unwrap()
        .id;
    assert!(
        ent.demander_paiement_famille(etab, lea, PARENT, &demande(f.echeances[0]))
            .await
            .is_err(),
        "une seule demande vivante par échéance"
    );
    let retenu = ent
        .preparer_lot(etab, gu, gr, &lot_mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(retenu.lot.nb_lignes, 0, "{:?}", retenu.lignes);
    assert!(
        retenu.ecartes.iter().any(|e| e.code == "demande_famille"),
        "{:?}",
        retenu.ecartes
    );
    ent.annuler_lot_for_actor(etab, vu, vr, retenu.lot.id, "essai de prévenance")
        .await
        .unwrap();
    let refus = ent_types::paiements_demandes::DeciderBody {
        accepter: false,
        reponse: String::new(),
        date_retenue: None,
    };
    assert!(
        ent.decider_demande_paiement_for_actor(etab, gu, gr, id_demande, &refus)
            .await
            .is_err(),
        "un refus s'explique"
    );
    let refus = ent_types::paiements_demandes::DeciderBody {
        accepter: false,
        reponse: "échéancier possible".into(),
        date_retenue: None,
    };
    ent.decider_demande_paiement_for_actor(etab, gu, gr, id_demande, &refus)
        .await
        .unwrap();

    ent.reglage_demandes_paiement_for_actor(
        etab,
        gu,
        gr,
        Some(&ent_types::paiements_demandes::ReglageDemandesDto {
            reports_par_an: 2,
            report_jours_max: 60,
        }),
    )
    .await
    .unwrap();
    // Un autre foyer ne peut rien demander sur cette échéance.
    assert!(ent
        .demander_paiement_famille(etab, tom, PARENT, &demande(f.echeances[0]))
        .await
        .is_err());

    // Difficulté acceptée puis levée : l'échéance est retenue, puis revient dans le lot.
    let mes = ent
        .demander_paiement_famille(etab, lea, PARENT, &demande(f.echeances[0]))
        .await
        .unwrap();
    let id2 = mes
        .demandes
        .iter()
        .find(|x| x.statut == "en_attente")
        .unwrap()
        .id;
    let oui = |date| ent_types::paiements_demandes::DeciderBody {
        accepter: true,
        reponse: String::new(),
        date_retenue: date,
    };
    ent.decider_demande_paiement_for_actor(etab, gu, gr, id2, &oui(None))
        .await
        .unwrap();
    let retenu = ent
        .preparer_lot(etab, gu, gr, &lot_mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(retenu.lot.nb_lignes, 0, "{:?}", retenu.lignes);
    ent.annuler_lot_for_actor(etab, vu, vr, retenu.lot.id, "essai")
        .await
        .unwrap();
    let levee = ent_types::paiements_demandes::LeverBody {
        motif: "accord au téléphone".into(),
    };
    let liste = ent
        .lever_demande_paiement_for_actor(etab, gu, gr, id2, &levee)
        .await
        .unwrap();
    assert!(liste.iter().any(|x| x.id == id2 && x.statut == "levee"));

    // Report accepté : l'échéance sort du lot de mars et entre dans celui du mois de la nouvelle date.
    let report_avril = ent_types::paiements_demandes::DemanderBody {
        echeance_id: f.echeances[0],
        nature: "report".into(),
        date_souhaitee: Some(d(an, 4, 2)),
        message: String::new(),
    };
    let mes = ent
        .demander_paiement_famille(etab, lea, PARENT, &report_avril)
        .await
        .unwrap();
    let id3 = mes
        .demandes
        .iter()
        .find(|x| x.statut == "en_attente")
        .unwrap()
        .id;
    ent.decider_demande_paiement_for_actor(etab, gu, gr, id3, &oui(None))
        .await
        .unwrap();
    let mars = ent
        .preparer_lot(etab, gu, gr, &lot_mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(mars.lot.nb_lignes, 0);
    assert!(
        mars.ecartes.iter().all(|e| !e.motif.contains("report")),
        "{:?}",
        mars.ecartes
    );
    ent.annuler_lot_for_actor(etab, vu, vr, mars.lot.id, "essai")
        .await
        .unwrap();
    let avril = PreparerLotBody {
        mois: format!("{an}-04"),
        serie: None,
        exclure_foyers: vec![],
    };
    let apr = ent
        .preparer_lot(etab, gu, gr, &avril, jour, maintenant)
        .await
        .unwrap();
    // Sans annonce pour la nouvelle date, l'échéance est traitée en avril (écartée pour l'annonce), pas avant.
    assert!(
        apr.ecartes
            .iter()
            .any(|e| e.code == "sans_prenotification" || e.code == "prenotification_inadaptee")
            || !apr.lignes.is_empty(),
        "{:?} {:?}",
        apr.lignes,
        apr.ecartes
    );
    ent.annuler_lot_for_actor(etab, vu, vr, apr.lot.id, "essai")
        .await
        .unwrap();
    ent.lever_demande_paiement_for_actor(etab, gu, gr, id3, &levee)
        .await
        .unwrap();

    // PAY-132 : retirer la famille à la main l'écarte avec l'explication ; le lot se refait sans elle.
    let sans_elle = PreparerLotBody {
        mois: lot_mars.mois.clone(),
        serie: None,
        exclure_foyers: vec![f.foyer],
    };
    let retire = ent
        .preparer_lot(etab, gu, gr, &sans_elle, jour, maintenant)
        .await
        .unwrap();
    assert!(retire.lignes.iter().all(|l| l.foyer_id != f.foyer));
    assert!(
        retire
            .ecartes
            .iter()
            .any(|e| e.foyer_id == f.foyer && e.code == "retire_a_la_main"),
        "{:?}",
        retire.ecartes
    );
    ent.annuler_lot_for_actor(etab, vu, vr, retire.lot.id, "essai de retrait")
        .await
        .unwrap();
    let lot = ent
        .preparer_lot(etab, gu, gr, &lot_mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(lot.lot.nb_lignes, 1, "{:?}", lot.ecartes);
    assert_eq!(lot.lot.total_centimes, 10_000);
    assert_eq!(lot.lignes[0].sequence, "RCUR");
    assert_eq!(lot.lignes[0].date_execution, jour_mars);
    assert!(
        lot.lignes[0].iban_masque.contains("••••") && !lot.lignes[0].iban_masque.contains("0440")
    );
    assert!(
        matches!(
            ent.preparer_lot(etab, gu, gr, &lot_mars, jour, maintenant)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "un seul lot vivant par mois"
    );
    assert!(matches!(
        ent.preparer_lot(etab, lea, PARENT, &lot_mars, jour, maintenant)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Base : un prélèvement de lot qui ne tombe pas le jour annoncé est refusé par le déclencheur (R-P6).
    let jour_avril = crate::paiements_pain008::jour_ouvre_suivant_ou_egal(d(an, 4, 5));
    let intrus = sqlx::query(
        "INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut, echeance_id, lot_id, prenotification_id)
         VALUES ($1,$2,$3,$4,$5,25000,$6,$7,'prevu',$8,$9,$10)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(f.mandat)
    .bind(f.facture)
    .bind(f.foyer)
    .bind(jour_avril + Duration::days(1))
    .bind(format!("INTRUS-{}", &Uuid::new_v4().simple().to_string()[..8]))
    .bind(f.echeances[1])
    .bind(lot.lot.id)
    .bind(p.id)
    .execute(pool)
    .await;
    assert!(intrus.is_err(), "mauvais jour : refusé par la base");

    // 4. Validation : N3 ; seconde validation par une autre personne au-delà du seuil (S-173).
    assert!(matches!(
        ent.valider_lot(etab, lea, PARENT, lot.lot.id, maintenant)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        matches!(
            ent.fichier_lot(etab, vu, vr, lot.lot.id, maintenant).await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "pas de fichier avant validation"
    );
    let valide = ent
        .valider_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    assert_eq!(valide.statut, "valide");
    assert!(!valide.seconde_validation_requise);
    assert!(
        sqlx::query("UPDATE ent_pay_lot SET total_centimes = 1 WHERE id = $1")
            .bind(lot.lot.id)
            .execute(pool)
            .await
            .is_err(),
        "un lot validé ne se modifie pas"
    );
    assert!(sqlx::query("DELETE FROM ent_pay_lot WHERE id = $1")
        .bind(lot.lot.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_pay_lot SET statut = 'prepare' WHERE id = $1")
            .bind(lot.lot.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_pay_lot_ligne WHERE lot_id = $1")
            .bind(lot.lot.id)
            .execute(pool)
            .await
            .is_err()
    );

    // 5. Fichier : contrôlé, confronté au schéma officiel, régénéré à l'identique, et il ne pose jamais `remis`.
    let (xml, nom, r1) = ent
        .fichier_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    let xml = String::from_utf8(xml).unwrap();
    assert!(valider_pain008(&xml).is_ok());
    xmllint_valide(&xml);
    assert!(
        xml.contains("pain.008.001.08")
            && xml.contains("FR12ZZZ123456")
            && xml.contains("<SeqTp>RCUR</SeqTp>")
            && xml.contains(&format!("<ReqdColltnDt>{jour_mars}</ReqdColltnDt>"))
    );
    assert!(
        xml.contains("DE89370400440532013000")
            && xml.contains("<StrtNm>Rue de l&apos;Ecole</StrtNm>")
            && xml.contains("Elodie Dupont")
    );
    assert!(nom.starts_with("SDD_FR12ZZZ123456_") && nom.ends_with(".xml"));
    assert_eq!(r1.schema_version, "pain.008.001.08");
    let (xml2, _, r2) = ent
        .fichier_lot(etab, vu, vr, lot.lot.id, maintenant + Duration::hours(3))
        .await
        .unwrap();
    assert_eq!(
        String::from_utf8(xml2).unwrap(),
        xml,
        "même fichier à l'identique"
    );
    assert_eq!(r1.sha256, r2.sha256);
    let (statut_lot,): (String,) = sqlx::query_as("SELECT statut FROM ent_pay_lot WHERE id = $1")
        .bind(lot.lot.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(statut_lot, "valide", "généré n'est pas remis");
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE lot_id = $1 AND statut = 'prevu'",
            lot.lot.id
        )
        .await,
        1,
        "généré n'est pas payé"
    );
    // Le chemin historique n'exporte pas les prélèvements d'un lot.
    assert!(ent
        .exporter_prelevements_for_actor(
            etab,
            vu,
            vr,
            &ent_types::finances::ExportPrelevementsBody {
                date_execution: jour_mars,
                format: None
            }
        )
        .await
        .is_err());
    // IBAN complet : jamais dans la base ni dans les événements ; seulement dans le fichier.
    let (fuite,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'paiements.%' AND payload::text ~* 'iban|DE89|FR14|centimes|montant'")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(fuite, 0);

    // 6. Remise : le geste seul pose `remis` ; EBICS non activé ; dates dépassées refusées.
    assert!(matches!(
        ent.remettre_lot(
            etab,
            vu,
            vr,
            lot.lot.id,
            &RemettreLotBody {
                mode: Some("ebics".into()),
                reference: None,
                depose_le: None,
            },
            jour,
            maintenant
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        matches!(
            ent.remettre_lot(
                etab,
                vu,
                vr,
                lot.lot.id,
                &RemettreLotBody {
                    mode: None,
                    reference: None,
                    depose_le: None,
                },
                jour_mars,
                maintenant
            )
            .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "date d'exécution dépassée pour la banque"
    );
    let remis = ent
        .remettre_lot(
            etab,
            vu,
            vr,
            lot.lot.id,
            &RemettreLotBody {
                mode: None,
                reference: Some("dépôt portail 1".into()),
                depose_le: None,
            },
            jour,
            maintenant + Duration::hours(4),
        )
        .await
        .unwrap();
    assert_eq!(remis.statut, "remis");
    assert!(remis
        .fichier
        .as_ref()
        .is_some_and(|f| f.remis_le.is_some() && f.mode.as_deref() == Some("portail")));
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE lot_id = $1 AND statut = 'exporte'", lot.lot.id).await, 1);
    assert!(matches!(
        ent.remettre_lot(
            etab,
            vu,
            vr,
            lot.lot.id,
            &RemettreLotBody {
                mode: None,
                reference: None,
                depose_le: None,
            },
            jour,
            maintenant
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        matches!(
            ent.annuler_lot_for_actor(etab, vu, vr, lot.lot.id, "trop tard")
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "un lot remis ne s'annule pas ici"
    );
    assert!(
        sqlx::query("UPDATE ent_pay_remise SET sha256 = repeat('a', 64) WHERE lot_id = $1")
            .bind(lot.lot.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Le fichier remis reste téléchargeable à l'identique.
    assert_eq!(
        String::from_utf8(
            ent.fichier_lot(etab, vu, vr, lot.lot.id, maintenant + Duration::days(1))
                .await
                .unwrap()
                .0
        )
        .unwrap(),
        xml
    );

    // 7. Exécution constatée sans relevé : pas avant J+5 ouvrés.
    assert!(matches!(
        ent.constater_lot(etab, vu, vr, lot.lot.id, jour_mars + Duration::days(3))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let rap = ent
        .constater_lot(etab, vu, vr, lot.lot.id, jour_mars + Duration::days(9))
        .await
        .unwrap();
    assert!(rap.sans_releve && rap.executes == 1 && rap.montant_centimes == 10_000);
    let (derniere, statut_lot): (Option<NaiveDate>, String) = sqlx::query_as("SELECT m.derniere_collecte_le, l.statut FROM ent_fac_sepa_mandat m, ent_pay_lot l WHERE m.id = $1 AND l.id = $2")
        .bind(f.mandat)
        .bind(lot.lot.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(derniere, Some(jour_mars));
    assert_eq!(statut_lot, "execute");
    assert_eq!(compter(&ent, "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fac_encaissement WHERE facture_id = $1", f.facture).await, 10_000);
    assert!(compter(&ent, "SELECT count(*) FROM ent_fin_journal WHERE objet_id = $1 AND detail ILIKE '%sans relevé%'", lot.lot.id).await >= 1, "mention portée au journal");

    // 8. Montant changé : l'annonce ne couvre plus ; une pré-notification spécifique la remplace.
    {
        // Les pièces sont figées : le montant ne change ici que par la voie de test (triggers suspendus le temps de la transaction).
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_fac_echeance SET montant_centimes = 40000 WHERE id = $1")
            .bind(f.echeances[1])
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE ent_fac_facture SET total_centimes = total_centimes + 15000 WHERE id = $1",
        )
        .bind(f.facture)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
    assert!(!couvre(f.echeances[1], jour_avril, 40_000).await);
    let lot_avril = PreparerLotBody {
        mois: format!("{an}-04"),
        serie: None,
        exclure_foyers: vec![],
    };
    let sans = ent
        .preparer_lot(etab, gu, gr, &lot_avril, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(sans.lot.nb_lignes, 0);
    assert!(
        sans.ecartes
            .iter()
            .any(|e| e.code == "prenotification_inadaptee"),
        "{:?}",
        sans.ecartes
    );
    ent.annuler_lot_for_actor(etab, vu, vr, sans.lot.id, "montant changé")
        .await
        .unwrap();
    let spec = ent
        .preparer_prenotifications(
            etab,
            gu,
            gr,
            Some(f.foyer),
            jour,
            maintenant + Duration::hours(1),
        )
        .await
        .unwrap();
    assert_eq!(spec.creees, 1);
    let mut toutes = ent
        .prenotifications_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap();
    let mut specifique = toutes
        .iter()
        .find(|x| x.nature == "specifique")
        .cloned()
        .expect("spécifique");
    assert_eq!(specifique.echeances.len(), 1);
    assert_eq!(specifique.echeances[0].montant_centimes, 40_000);
    if specifique.remise_prouvee_le.is_none() {
        assert!(
            !couvre(f.echeances[1], jour_avril, 40_000).await,
            "spécifique non prouvée : l'échéance n'est pas couverte (et l'annuelle ne suffit plus)"
        );
        specifique = ent
            .remise_courrier(
                etab,
                gu,
                gr,
                specifique.id,
                &RemiseCourrierBody {
                    jour,
                    reference: "LRAR 2".into(),
                },
                jour,
            )
            .await
            .unwrap();
    }
    let dbg: Vec<(Option<NaiveDate>, i64, Option<DateTime<Utc>>, i16, Option<DateTime<Utc>>)> = sqlx::query_as("SELECT l.date_prevue, l.montant_centimes, p.remise_prouvee_le, p.delai_jours, p.annulee_le FROM ent_pay_prenotification_echeance l JOIN ent_pay_prenotification p ON p.id = l.prenotification_id WHERE l.echeance_id = $1 ORDER BY p.cree_le").bind(f.echeances[1]).fetch_all(pool).await.unwrap();
    assert!(
        couvre(f.echeances[1], jour_avril, 40_000).await,
        "jour_avril={jour_avril} lignes={dbg:?}"
    );
    toutes.clear();
    // Annulation motivée de la spécifique : l'annonce précédente (5 000 €... 25 000 €) redevient la dernière, et ne couvre plus 40 000 €.
    ent.annuler_prenotification_for_actor(etab, gu, gr, specifique.id, "erreur")
        .await
        .unwrap();
    assert!(!couvre(f.echeances[1], jour_avril, 40_000).await);

    // 9. Un mandat suspendu écarte le foyer avec son explication ; un lot validé puis périmé se refait.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'suspendu' WHERE id = $1")
        .bind(f.mandat)
        .execute(pool)
        .await
        .unwrap();
    let lot_mai = PreparerLotBody {
        mois: format!("{an}-05"),
        serie: None,
        exclure_foyers: vec![],
    };
    let susp = ent
        .preparer_lot(etab, gu, gr, &lot_mai, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(susp.lot.nb_lignes, 0);
    assert!(
        susp.ecartes
            .iter()
            .any(|e| e.foyer_id == f.foyer && e.code == "mandat_suspendu"),
        "{:?}",
        susp.ecartes
    );
    ent.annuler_lot_for_actor(etab, vu, vr, susp.lot.id, "mandat suspendu")
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'actif' WHERE id = $1")
        .bind(f.mandat)
        .execute(pool)
        .await
        .unwrap();
    let mai = ent
        .preparer_lot(etab, gu, gr, &lot_mai, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(mai.lot.nb_lignes, 1, "{:?}", mai.ecartes);
    ent.valider_lot(etab, vu, vr, mai.lot.id, maintenant)
        .await
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        matches!(
            ent.remettre_lot(
                etab,
                vu,
                vr,
                mai.lot.id,
                &RemettreLotBody {
                    mode: None,
                    reference: None,
                    depose_le: None,
                },
                jour,
                maintenant
            )
            .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "remise sans fichier refusée"
    );
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'suspendu' WHERE id = $1")
        .bind(f.mandat)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        matches!(
            ent.fichier_lot(etab, vu, vr, mai.lot.id, maintenant).await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "mandat suspendu depuis la validation : lot périmé"
    );
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'actif' WHERE id = $1")
        .bind(f.mandat)
        .execute(pool)
        .await
        .unwrap();
    ent.annuler_lot_for_actor(etab, vu, vr, mai.lot.id, "refaire")
        .await
        .unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE lot_id = $1 AND statut = 'annule'",
            mai.lot.id
        )
        .await,
        1,
        "l'annulation libère l'échéance"
    );
    let _ = (pu, pr, tom);
    // PAY-216 : report accepté, une seule fois par an, dans la limite de jours réglée.
    let mes = ent.mes_demandes_paiement(etab, lea, PARENT).await.unwrap();
    let cible = mes.echeances.last().expect("une échéance à venir").clone();
    let report = |date| ent_types::paiements_demandes::DemanderBody {
        echeance_id: cible.echeance_id,
        nature: "report".into(),
        date_souhaitee: Some(date),
        message: String::new(),
    };
    assert!(
        ent.demander_paiement_famille(
            etab,
            lea,
            PARENT,
            &report(cible.date_echeance + Duration::days(90))
        )
        .await
        .is_err(),
        "au-delà de la limite"
    );
    let apres = ent
        .demander_paiement_famille(
            etab,
            lea,
            PARENT,
            &report(cible.date_echeance + Duration::days(10)),
        )
        .await
        .unwrap();
    assert_eq!(apres.reports_restants, 0);
    let d = apres
        .demandes
        .iter()
        .find(|x| x.statut == "en_attente")
        .unwrap()
        .id;
    let oui = ent_types::paiements_demandes::DeciderBody {
        accepter: true,
        reponse: String::new(),
        date_retenue: None,
    };
    let liste = ent
        .decider_demande_paiement_for_actor(etab, gu, gr, d, &oui)
        .await
        .unwrap();
    assert!(liste.iter().any(|x| x.id == d && x.statut == "acceptee"));
}

#[tokio::test]
async fn seconde_validation_au_dela_du_seuil() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ((pu, _), (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    let maintenant = midi(jour);
    let pool = ent.pool_verif();
    creancier_pret(&ent, &c, IBAN_CRED_A).await;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 90_000, d(an, 3, 5))]).await;
    ent.preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, maintenant)
        .await
        .unwrap();
    let p = ent
        .prenotifications_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap()
        .remove(0);
    if p.remise_prouvee_le.is_none() {
        ent.remise_courrier(
            etab,
            gu,
            gr,
            p.id,
            &RemiseCourrierBody {
                jour,
                reference: "LRAR".into(),
            },
            jour,
        )
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO ent_fin_parametres (etablissement_id, lot_seuil_seconde_validation_centimes) VALUES ($1, 50000) ON CONFLICT (etablissement_id) DO UPDATE SET lot_seuil_seconde_validation_centimes = 50000")
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    let lot = ent
        .preparer_lot(
            etab,
            gu,
            gr,
            &PreparerLotBody {
                mois: format!("{an}-03"),
                serie: None,
                exclure_foyers: vec![],
            },
            jour,
            maintenant,
        )
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fin_parametres SET lot_seuil_seconde_validation_centimes = 5000000 WHERE etablissement_id = $1").bind(etab).execute(pool).await.unwrap();
    assert!(lot.lot.seconde_validation_requise && lot.lot.total_centimes == 90_000);
    let premier = ent
        .valider_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    assert_eq!(premier.statut, "attente_seconde_validation");
    // Même personne : refusé ; sans seconde validation, aucun fichier ; base : jamais valide sans elle.
    assert!(matches!(
        ent.valider_lot(etab, vu, vr, lot.lot.id, maintenant).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.fichier_lot(etab, vu, vr, lot.lot.id, maintenant).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        sqlx::query("UPDATE ent_pay_lot SET statut = 'valide' WHERE id = $1")
            .bind(lot.lot.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Une seconde personne habilitée valide.
    let autre = [compta(&c), direction(&c)]
        .into_iter()
        .find(|p| p.0 != vu)
        .unwrap();
    let valide = ent
        .valider_lot(etab, autre.0, autre.1, lot.lot.id, maintenant)
        .await;
    match valide {
        Ok(l) => {
            assert_eq!(l.statut, "valide");
            assert_eq!(l.valide_2_par, Some(autre.0));
        }
        Err(EntDbError::Forbidden) => {
            eprintln!("le jeu de labo n'a qu'un titulaire N3 : seconde validation non rejouée")
        }
        Err(e) => panic!("{e:?}"),
    }
    let _ = pu;
    ent.annuler_lot_for_actor(etab, vu, vr, lot.lot.id, "fin de test")
        .await
        .unwrap();
}

/// Ancien chemin d'export : un IBAN de paramètres différent du créancier validé est refusé ; le même passe la garde.
#[tokio::test]
async fn ancien_export_refuse_un_iban_different_du_creancier_valide() {
    let Some((ent, c)) = labo().await else {
        return;
    };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let poser = |iban: &'static str| {
        let ent = &ent;
        async move {
            ent.modifier_parametres_finances_for_actor(
                etab,
                ud,
                rd,
                &ent_types::finances::ParametresFinancesBody {
                    crediteur_nom: Some("Lycée de test".into()),
                    crediteur_iban: Some(iban.into()),
                    crediteur_bic: Some("PSSTFRPPXXX".into()),
                    crediteur_ics: Some("FR12ZZZ123456".into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
    };
    let export = ent_types::finances::ExportPrelevementsBody {
        date_execution: d(annee_alea(), 3, 5),
        format: Some("pain008".into()),
    };
    creancier_pret(&ent, &c, IBAN_CRED_A).await;
    let refus_creancier = |e: &EntDbError| format!("{e:?}").contains("créancier validé");
    poser(IBAN_CRED_B).await;
    let e = ent
        .exporter_prelevements_for_actor(etab, u, r, &export)
        .await
        .unwrap_err();
    assert!(refus_creancier(&e), "{e:?}");
    let jour = d(2027, 1, 1);
    let e = ent
        .export_sepa_for_actor(etab, r, jour, jour, u, "pain008")
        .await
        .unwrap_err();
    assert!(refus_creancier(&e), "{e:?}");
    // Même IBAN que le créancier validé : la garde passe (il n'y a ensuite rien à exporter).
    poser(IBAN_CRED_A).await;
    let e = ent
        .exporter_prelevements_for_actor(etab, u, r, &export)
        .await
        .unwrap_err();
    assert!(!refus_creancier(&e), "{e:?}");
}

/// 7290 : l'arrêt au départ d'un élève tient d'un lot à l'autre, se lève, et ne touche pas un lot dont le fichier est produit.
#[tokio::test]
async fn l_arret_au_depart_tient_d_un_lot_a_l_autre_et_epargne_un_fichier_produit() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    let maintenant = midi(jour);
    let pool = ent.pool_verif();
    creancier_pret(&ent, &c, IBAN_CRED_A).await;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 4_000, d(an, 3, 5))]).await;
    let eleve: Uuid = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_lien WHERE foyer_id = $1")
        .bind(f.foyer)
        .fetch_one(pool)
        .await
        .unwrap();
    // Une facture du seul élève : mars et avril.
    let facture = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes) VALUES ($1,$2,$3,$4,'Cantine','brouillon',20000)")
        .bind(facture)
        .bind(etab)
        .bind(f.foyer)
        .bind(format!("F3-{}", &facture.simple().to_string()[..10]))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, libelle, quantite, montant_unitaire_centimes, eleve_id) VALUES ($1,$2,$3,'Cantine',1,20000,$4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(eleve)
        .execute(pool)
        .await
        .unwrap();
    for (rang, mois) in [(1, 3), (2, 4)] {
        sqlx::query("INSERT INTO ent_fac_echeance (id, etablissement_id, facture_id, rang, libelle, montant_centimes, date_echeance) VALUES ($1,$2,$3,$4,'Cantine',10000,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(facture)
            .bind(rang)
            .bind(d(an, mois, 5))
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
        .bind(facture)
        .execute(pool)
        .await
        .unwrap();
    ent.preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, maintenant)
        .await
        .unwrap();
    for p in ent
        .prenotifications_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap()
    {
        if p.remise_prouvee_le.is_none() {
            let b = RemiseCourrierBody {
                jour,
                reference: "LRAR 7290".into(),
            };
            ent.remise_courrier(etab, gu, gr, p.id, &b, jour)
                .await
                .unwrap();
        }
    }
    let mars = PreparerLotBody {
        mois: format!("{an}-03"),
        serie: None,
        exclure_foyers: vec![],
    };
    let depart = d(an, 3, 1);
    let lot = ent
        .preparer_lot(etab, gu, gr, &mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(lot.lot.nb_lignes, 2, "{:?}", lot.ecartes);

    // Le lot préparé porte la ligne : elle est annulée, et le lot est signalé à refaire.
    let avant = ent
        .apercu_sortie_for_actor(etab, gu, gr, eleve, depart)
        .await
        .unwrap();
    assert_eq!(
        (
            avant.prelevements_a_venir,
            avant.echeances_a_venir,
            avant.echeances_arretees
        ),
        (1, 1, 0),
        "{avant:?}"
    );
    let r = ent
        .arreter_prelevements_depart_for_actor(etab, gu, gr, eleve, depart)
        .await
        .unwrap();
    assert_eq!(
        (r.annules, r.factures, r.lots_a_refaire, r.remis),
        (1, 1, 1, 0),
        "{r:?}"
    );
    assert!(matches!(
        ent.valider_lot(etab, vu, vr, lot.lot.id, maintenant).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.annuler_lot_for_actor(etab, vu, vr, lot.lot.id, "départ d'un élève")
        .await
        .unwrap();

    // Le lot refait ne reprend pas l'échéance et dit pourquoi ; la facture de la famille part.
    let lot = ent
        .preparer_lot(etab, gu, gr, &mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(lot.lot.nb_lignes, 1, "{:?}", lot.ecartes);
    assert!(
        lot.ecartes
            .iter()
            .any(|e| e.motif.contains("départ de l'élève")),
        "{:?}",
        lot.ecartes
    );
    let pendant = ent
        .apercu_sortie_for_actor(etab, gu, gr, eleve, depart)
        .await
        .unwrap();
    assert_eq!(
        (
            pendant.prelevements_a_venir,
            pendant.echeances_a_venir,
            pendant.echeances_arretees
        ),
        (0, 0, 2),
        "{pendant:?}"
    );
    ent.annuler_lot_for_actor(etab, vu, vr, lot.lot.id, "départ annulé")
        .await
        .unwrap();

    // Levé (réservé à la gestion) : le lot reprend tout.
    let prof = (c.prof.user_id, Role::Prof.as_str());
    assert!(matches!(
        ent.reprendre_prelevements_depart_for_actor(etab, prof.0, prof.1, eleve)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.reprendre_prelevements_depart_for_actor(etab, gu, gr, eleve)
        .await
        .unwrap();
    let lot = ent
        .preparer_lot(etab, gu, gr, &mars, jour, maintenant)
        .await
        .unwrap();
    assert_eq!(lot.lot.nb_lignes, 2, "{:?}", lot.ecartes);

    // Fichier produit : il a pu être déposé, la ligne n'est plus touchée.
    ent.valider_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    ent.fichier_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    let r = ent
        .arreter_prelevements_depart_for_actor(etab, gu, gr, eleve, depart)
        .await
        .unwrap();
    assert_eq!((r.annules, r.remis, r.lots_a_refaire), (0, 1, 0), "{r:?}");
}
