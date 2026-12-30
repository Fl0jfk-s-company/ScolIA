//! Socle 25, lots P5a et P5b : relevés bancaires, rapprochement et file d'exceptions (PAY-175 à PAY-179). Migration 5508.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::NaiveDate;
use domain_eleve::CreerMandatSepa;
use ent_auth::Role;
use ent_types::paiements_banque::*;
use uuid::Uuid;

const IBAN: &str = "FR14 2004 1010 0505 0001 3M02 606";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_mail_dry_run();
        })
        .await,
    )
}

fn compta(c: &LaboCast) -> (Uuid, &'static str) {
    (c.compta.user_id, Role::Compta.as_str())
}

/// Montant unique par exécution (centimes) : la base de test est partagée entre les tests et les passes.
fn montant_unique() -> i64 {
    let n = Uuid::new_v4().as_u128() % 800_000;
    1_000_000 + n as i64 * 3 + 1
}

fn jour(offset: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, 10).unwrap() + chrono::Duration::days(offset)
}

pub(crate) fn camt(
    numero: &str,
    e2e: &str,
    prelev: i64,
    virement: i64,
    facture: &str,
    frais: i64,
) -> String {
    let ouvert = 100_000i64;
    let cloture = ouvert + prelev + virement - frais;
    let eur = |c: i64| format!("{}.{:02}", c / 100, c % 100);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.08"><BkToCstmrStmt><Stmt>
 <Id>S{numero}</Id><ElctrncSeqNb>{numero}</ElctrncSeqNb>
 <FrToDt><FrDtTm>2026-03-01T00:00:00</FrDtTm><ToDtTm>2026-03-31T23:59:59</ToDtTm></FrToDt>
 <Acct><Id><IBAN>{IBAN}</IBAN></Id></Acct>
 <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">{}</Amt><CdtDbtInd>CRDT</CdtDbtInd></Bal>
 <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">{}</Amt><CdtDbtInd>CRDT</CdtDbtInd></Bal>
 <Ntry><Amt Ccy="EUR">{}</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BookgDt><Dt>2026-03-10</Dt></BookgDt><ValDt><Dt>2026-03-10</Dt></ValDt>
  <NtryDtls><TxDtls><Refs><EndToEndId>{e2e}</EndToEndId></Refs><RmtInf><Ustrd>PRLV {numero}</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>
 <Ntry><Amt Ccy="EUR">{}</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BookgDt><Dt>2026-03-12</Dt></BookgDt><ValDt><Dt>2026-03-12</Dt></ValDt>
  <NtryDtls><TxDtls><Refs><EndToEndId>NOTPROVIDED</EndToEndId></Refs><RltdPties><Dbtr><Nm>Famille Rapprochement</Nm></Dbtr></RltdPties>
  <RmtInf><Ustrd>VIREMENT FACTURE {facture}</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>
 <Ntry><Amt Ccy="EUR">{}</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts>BOOK</Sts><BookgDt><Dt>2026-03-31</Dt></BookgDt>
  <BkTxCd><Domn><Cd>ACMT</Cd><Fmly><Cd>MDOP</Cd><SubFmlyCd>CHRG</SubFmlyCd></Fmly></Domn></BkTxCd><AddtlNtryInf>FRAIS DE TENUE DE COMPTE</AddtlNtryInf></Ntry>
</Stmt></BkToCstmrStmt></Document>"#,
        eur(ouvert),
        eur(cloture),
        eur(prelev),
        eur(virement),
        eur(frais)
    )
}

async fn compter(ent: &PgEnt, sql: &str, etab: Uuid) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// Facture émise ouverte pour un foyer (insertion directe : la facturation a ses propres tests).
async fn facture_emise(ent: &PgEnt, etab: Uuid, foyer: Uuid, total: i64) -> (Uuid, String) {
    let compte: Uuid = match sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap()
    {
        Some(id) => id,
        None => {
            let entite: (Uuid,) = sqlx::query_as("SELECT ent_fin_entite_par_defaut($1)")
                .bind(etab)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_fin_compte (id, etablissement_id, entite_facturation_id, type_debiteur, foyer_id, libelle_facturation, origine)
                 VALUES ($1, $2, $3, 'foyer', $4, 'Foyer de test P5', 'manuel')",
            )
            .bind(id)
            .bind(etab)
            .bind(entite.0)
            .bind(foyer)
            .execute(ent.pool_verif())
            .await
            .unwrap();
            id
        }
    };
    let id = Uuid::new_v4();
    let numero = format!("F2026-{:06}", Uuid::new_v4().as_u128() % 900_000 + 100_000);
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, type_piece, emise_at, compte_id)
         VALUES ($1, $2, $3, $4, 'Scolarité test P5', 'emise', $5, 'facture', now(), $6)",
    )
    .bind(id)
    .bind(etab)
    .bind(foyer)
    .bind(&numero)
    .bind(total)
    .bind(compte)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    (id, numero)
}

#[tokio::test]
async fn camt_idempotent_tronque_refuse_iban_jamais_stocke_et_ajout_seul() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let numero = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    let doc = camt(
        &numero,
        &format!("E2E-{numero}"),
        8000,
        12_000,
        "F2026-000001",
        1750,
    );
    let b = ImporterReleveBody {
        format: "camt".into(),
        contenu: doc.clone(),
        profil_id: None,
        compte_confirme: false,
    };
    // Droits : un parent, un professeur sont refusés ; la comptabilité importe.
    assert!(matches!(
        ent.importer_releve_for_actor(etab, c.parent_lea.user_id, "parent", &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.importer_releve_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let avant = compter(
        &ent,
        "SELECT count(*) FROM ent_fin_releve_ligne WHERE etablissement_id = $1",
        etab,
    )
    .await;
    let r1 = ent
        .importer_releve_for_actor(etab, u, r, &b)
        .await
        .expect("import");
    assert_eq!(r1.lignes_nouvelles, 3);
    assert!(!r1.releves[0].deja_importe);
    let masque = r1.releves[0].compte_masque.clone().unwrap();
    assert!(
        masque.contains("••") && !masque.replace(' ', "").contains("2004101005050001"),
        "jamais l'IBAN : {masque}"
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_releve_ligne WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant + 3
    );
    // Même relevé deux fois = 0 ligne nouvelle ; même contenu mis en forme autrement : reconnu aussi.
    let r2 = ent.importer_releve_for_actor(etab, u, r, &b).await.unwrap();
    assert_eq!(r2.lignes_nouvelles, 0);
    assert!(r2.releves[0].deja_importe && r2.releves[0].id == r1.releves[0].id);
    let autre_forme = doc.replace("><", ">\n  <");
    let r3 = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: autre_forme,
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(r3.lignes_nouvelles, 0);
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_releve_ligne WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant + 3
    );
    // Même numéro et même compte, contenu différent : conflit à arbitrer, rien n'est écrit.
    let autre = camt(
        &numero,
        &format!("E2E-X{numero}"),
        9000,
        12_000,
        "F2026-000001",
        1750,
    );
    assert!(matches!(
        ent.importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: autre,
                profil_id: None,
                compte_confirme: false
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
            | Err(EntDbError::ConflitDossierDetail(_))
            | Err(EntDbError::Refus(..))
    ));
    // Tronqué ou incohérent : refusé en entier.
    let tronque = &doc[..doc.len() * 2 / 3];
    assert!(ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: tronque.into(),
                profil_id: None,
                compte_confirme: false
            }
        )
        .await
        .is_err());
    let incoherent = camt(
        &format!("{numero}9"),
        "E2E-Z",
        8000,
        12_000,
        "F2026-000001",
        1750,
    )
    .replace("<Amt Ccy=\"EUR\">120.00", "<Amt Ccy=\"EUR\">121.00");
    assert!(ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: incoherent,
                profil_id: None,
                compte_confirme: false
            }
        )
        .await
        .is_err());
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_releve_ligne WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant + 3
    );
    // Ajout seul : ni modification ni suppression d'un relevé ou d'une ligne.
    assert!(
        sqlx::query("UPDATE ent_fin_releve SET numero = 'x' WHERE id = $1")
            .bind(r1.releves[0].id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_releve_ligne WHERE releve_id = $1")
            .bind(r1.releves[0].id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Le fichier source est conservé comme objet.
    let (cle,): (String,) = sqlx::query_as("SELECT fichier_cle FROM ent_fin_releve WHERE id = $1")
        .bind(r1.releves[0].id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(ent.lire_objet(etab, &cle).await.unwrap(), doc.as_bytes());
    // Aucun IBAN en clair en base.
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_fin_releve WHERE etablissement_id = $1 AND (compte_masque ~ '[0-9]{10}' OR compte_empreinte IS NULL)", etab).await,
        0
    );
    // Les autres lignes de la liste sont cloisonnées et lisibles par la comptabilité seulement.
    assert!(matches!(
        ent.releves_for_actor(etab, c.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let liste = ent.releves_for_actor(etab, u, r).await.unwrap();
    assert!(liste.iter().any(|x| x.id == r1.releves[0].id));
    let lignes = ent
        .lignes_releve_for_actor(etab, u, r, r1.releves[0].id, None)
        .await
        .unwrap();
    assert_eq!(lignes.len(), 3);
    assert!(lignes.iter().all(|l| l.etat == "exception"));
}

#[tokio::test]
async fn csv_avec_profil_montants_a_virgule_et_fichier_coupe_refuse() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let nom = format!("Banque {}", Uuid::new_v4().simple());
    let p = ent
        .creer_profil_import_for_actor(
            etab,
            u,
            r,
            &ProfilImportBody {
                nom: nom.clone(),
                separateur: ";".into(),
                entete: true,
                format_date: "jj/mm/aaaa".into(),
                decimal: ",".into(),
                col_date: 0,
                col_valeur: Some(1),
                col_libelle: 2,
                col_montant: Some(3),
                col_debit: None,
                col_credit: None,
                col_reference: None,
                col_e2e: Some(4),
                col_contrepartie: None,
            },
        )
        .await
        .unwrap();
    assert!(
        ent.creer_profil_import_for_actor(
            etab,
            u,
            r,
            &ProfilImportBody {
                nom,
                separateur: ";".into(),
                entete: true,
                format_date: "jj/mm/aaaa".into(),
                decimal: ",".into(),
                col_date: 0,
                col_valeur: None,
                col_libelle: 1,
                col_montant: Some(2),
                col_debit: None,
                col_credit: None,
                col_reference: None,
                col_e2e: None,
                col_contrepartie: None
            },
        )
        .await
        .is_err(),
        "nom déjà pris"
    );
    let m = montant_unique();
    let eur = format!("{},{:02}", m / 100, m % 100);
    let tag = Uuid::new_v4().simple().to_string();
    let csv = format!("Date;Valeur;Libelle;Montant;E2E\n05/03/2026;05/03/2026;VIREMENT {tag};{eur};\n06/03/2026;06/03/2026;FRAIS {tag};-17,50;\n");
    let b = ImporterReleveBody {
        format: "csv".into(),
        contenu: csv.clone(),
        profil_id: Some(p.id),
        compte_confirme: false,
    };
    let avant = compter(
        &ent,
        "SELECT count(*) FROM ent_fin_releve_ligne WHERE etablissement_id = $1",
        etab,
    )
    .await;
    let r1 = ent
        .importer_releve_for_actor(etab, u, r, &b)
        .await
        .expect("csv");
    assert_eq!(r1.lignes_nouvelles, 2);
    let lignes = ent
        .lignes_releve_for_actor(etab, u, r, r1.releves[0].id, None)
        .await
        .unwrap();
    assert_eq!(lignes[0].montant_centimes, m, "« 80,00 » est accepté");
    assert_eq!(lignes[1].montant_centimes, -1750);
    assert_eq!(
        ent.importer_releve_for_actor(etab, u, r, &b)
            .await
            .unwrap()
            .lignes_nouvelles,
        0,
        "rejeu : rien"
    );
    // Sans profil, ou coupé en pleine ligne : refusé en entier.
    assert!(ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "csv".into(),
                contenu: csv.clone(),
                profil_id: None,
                compte_confirme: false
            }
        )
        .await
        .is_err());
    let coupe = format!("{csv}07/03/2026;07/03/2026;AUTRE {tag}");
    assert!(ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "csv".into(),
                contenu: coupe,
                profil_id: Some(p.id),
                compte_confirme: false
            }
        )
        .await
        .is_err());
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_releve_ligne WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant + 2
    );
}

#[tokio::test]
async fn rapprochement_certain_seulement_exceptions_suggestions_et_rejeu_sans_effet() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let foyer = c.foyer_lea_id;
    let reste = montant_unique();
    let (facture, numero) = facture_emise(&ent, etab, foyer, reste).await;
    let virement = reste;
    // Relevé : un virement qui cite la pièce pour son montant exact, un crédit inconnu, des frais bancaires.
    let seq = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    let inconnu = montant_unique();
    let doc = camt(&seq, "NOTPROVIDED", inconnu, virement, &numero, 1750);
    let imp = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: doc,
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .expect("import");
    let releve = imp.releves[0].id;
    // Avant tout rapprochement : trois exceptions « à rapprocher ou à traiter ».
    let exc = ent
        .exceptions_for_actor(etab, u, r, Some(releve))
        .await
        .unwrap();
    assert_eq!(exc.len(), 3);
    let inconnu_exc = exc
        .iter()
        .find(|e| e.ligne.montant_centimes == inconnu)
        .unwrap();
    assert_eq!(
        inconnu_exc.raison, "credit_inconnu",
        "aucune imputation sans certitude"
    );
    // Un parent ne lance rien.
    assert!(matches!(
        ent.rapprocher_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &RapprocherBody {
                releve_id: Some(releve)
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let res = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(releve),
            },
        )
        .await
        .expect("rapprochement");
    assert_eq!(res.examinees, 3);
    assert_eq!(
        res.virements_imputes, 1,
        "virement citant la pièce pour son montant exact"
    );
    assert_eq!(
        res.frais_bancaires, 1,
        "frais bancaires : jamais sur une famille"
    );
    assert_eq!(
        res.exceptions, 1,
        "le crédit inconnu reste à la comptabilité"
    );
    // La pièce est soldée par un règlement désigné.
    let (statut,): (String,) = sqlx::query_as("SELECT statut FROM ent_fac_facture WHERE id = $1")
        .bind(facture)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(statut, "soldee");
    // Rejeu sans effet.
    let avant_reg = compter(
        &ent,
        "SELECT count(*) FROM ent_fin_reglement WHERE etablissement_id = $1",
        etab,
    )
    .await;
    let res2 = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(releve),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (res2.examinees, res2.virements_imputes, res2.frais_bancaires),
        (1, 0, 0)
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_reglement WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant_reg
    );
    // Le lien est vivant, unique et non supprimable ; un lien créé avec son règlement ne s'annule pas seul.
    let lignes = ent
        .lignes_releve_for_actor(etab, u, r, releve, Some("rapprochees"))
        .await
        .unwrap();
    assert_eq!(lignes.len(), 2);
    let lien_virement = lignes
        .iter()
        .find(|l| l.montant_centimes == virement)
        .and_then(|l| l.rapprochement.clone())
        .unwrap();
    assert_eq!(
        (lien_virement.mode.as_str(), lien_virement.regle.as_str()),
        ("auto", "reference_facture")
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_rapprochement WHERE id = $1")
            .bind(lien_virement.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(ent
        .annuler_rapprochement_for_actor(etab, u, r, lien_virement.id, "erreur de saisie")
        .await
        .is_err());
    // Événements sans montant ni IBAN.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type_name LIKE 'paiements.%' AND (payload::text ~ 'montant' OR payload::text ~ 'FR14')",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap_or((0,));
    assert_eq!(n, 0);
    // Affectation humaine du crédit inconnu : motif obligatoire, puis annulation motivée, puis nouvelle affectation.
    let ligne_inconnue = inconnu_exc.ligne.id;
    assert!(ent
        .affecter_ligne_for_actor(
            etab,
            u,
            r,
            ligne_inconnue,
            &AffecterBody {
                cible: "autre".into(),
                objet_id: None,
                motif: None
            }
        )
        .await
        .is_err());
    let lien = ent
        .affecter_ligne_for_actor(
            etab,
            u,
            r,
            ligne_inconnue,
            &AffecterBody {
                cible: "autre".into(),
                objet_id: None,
                motif: Some("subvention de la mairie".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(lien.mode, "manuel");
    assert!(
        ent.affecter_ligne_for_actor(
            etab,
            u,
            r,
            ligne_inconnue,
            &AffecterBody {
                cible: "autre".into(),
                objet_id: None,
                motif: Some("deux fois".into())
            }
        )
        .await
        .is_err(),
        "une ligne n'a qu'un lien vivant"
    );
    assert!(
        ent.annuler_rapprochement_for_actor(etab, u, r, lien.id, "x")
            .await
            .is_err(),
        "motif trop court"
    );
    let annule = ent
        .annuler_rapprochement_for_actor(etab, u, r, lien.id, "affectée par erreur")
        .await
        .unwrap();
    assert!(annule.annule_le.is_some());
    assert!(ent
        .annuler_rapprochement_for_actor(etab, u, r, lien.id, "encore")
        .await
        .is_err());
    assert_eq!(
        ent.exceptions_for_actor(etab, u, r, Some(releve))
            .await
            .unwrap()
            .len(),
        1,
        "la ligne est revenue dans la file"
    );
    // État du mois.
    let etat = ent
        .etat_rapprochement_for_actor(etab, u, r, Some("2026-03"))
        .await
        .unwrap();
    assert!(etat.lignes >= 3 && etat.rapprochees_auto >= 2);
}

#[tokio::test]
async fn deux_reglements_de_meme_montant_le_meme_jour_ne_se_rapprochent_pas_seuls() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let m = montant_unique();
    // Deux règlements (chèques) de même montant reçus le même jour pour deux foyers.
    for foyer in [c.foyer_lea_id, c.foyer_tom_id] {
        sqlx::query(
            "INSERT INTO ent_fin_reglement (id, etablissement_id, foyer_id, montant_centimes, moyen, reference, recu_le, non_impute_centimes, created_by)
             VALUES ($1, $2, $3, $4, 'cheque', NULL, $5, $4, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(foyer)
        .bind(m)
        .bind(jour(0))
        .bind(u)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let tag = Uuid::new_v4().simple().to_string();
    let eur = format!("{},{:02}", m / 100, m % 100);
    let csv = format!(
        "Date;Valeur;Libelle;Montant;E2E\n12/03/2026;12/03/2026;REMISE CHEQUE {tag};{eur};\n"
    );
    let p = ent
        .creer_profil_import_for_actor(
            etab,
            u,
            r,
            &ProfilImportBody {
                nom: format!("P {tag}"),
                separateur: ";".into(),
                entete: true,
                format_date: "jj/mm/aaaa".into(),
                decimal: ",".into(),
                col_date: 0,
                col_valeur: Some(1),
                col_libelle: 2,
                col_montant: Some(3),
                col_debit: None,
                col_credit: None,
                col_reference: None,
                col_e2e: Some(4),
                col_contrepartie: None,
            },
        )
        .await
        .unwrap();
    let imp = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "csv".into(),
                contenu: csv,
                profil_id: Some(p.id),
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    let res = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(imp.releves[0].id),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (res.reglements_lies, res.exceptions),
        (0, 1),
        "ambigu : aucun rapprochement automatique"
    );
    let exc = ent
        .exceptions_for_actor(etab, u, r, Some(imp.releves[0].id))
        .await
        .unwrap();
    assert_eq!(exc[0].raison, "ambigu");
    assert_eq!(
        exc[0].suggestions.len(),
        2,
        "les deux règlements sont proposés"
    );
    // La comptabilité choisit : le règlement du foyer de Léa. Un règlement ne s'adosse qu'à une seule ligne.
    let choix = exc[0]
        .suggestions
        .iter()
        .find(|s| s.foyer_id == Some(c.foyer_lea_id))
        .unwrap();
    let lien = ent
        .affecter_ligne_for_actor(
            etab,
            u,
            r,
            exc[0].ligne.id,
            &AffecterBody {
                cible: "reglement".into(),
                objet_id: Some(choix.objet_id),
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(lien.objet_id, Some(choix.objet_id));
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_rapprochement WHERE objet_id = $1 AND annule_le IS NULL",
    )
    .bind(choix.objet_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    // Ce lien-là (règlement saisi par ailleurs) peut se défaire.
    ent.annuler_rapprochement_for_actor(etab, u, r, lien.id, "mauvais foyer")
        .await
        .unwrap();
}

#[tokio::test]
async fn prelevement_execute_par_son_identifiant_de_bout_en_bout() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let foyer = c.foyer_lea_id;
    let m = montant_unique();
    let (facture, _numero) = facture_emise(&ent, etab, foyer, m).await;
    // Mandat historique actif (labo) et prélèvement remis à la banque.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1 AND foyer_id = $2")
        .bind(etab)
        .bind(foyer)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mandat = ent
        .creer_mandat_sepa_for_actor(
            r,
            u,
            CreerMandatSepa {
                etablissement_id: etab,
                foyer_id: foyer,
                rum: format!("RUM-{}", &Uuid::new_v4().simple().to_string()[..10]),
                iban: "FR7630006000011234567890189".into(),
                bic: None,
                titulaire: "Parent test".into(),
                signe_at: chrono::Utc::now(),
                actor_user_id: u,
            },
        )
        .await
        .unwrap();
    let e2e = format!("SDD-{}", &Uuid::new_v4().simple().to_string()[..20]);
    let prev = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut)
         VALUES ($1, $2, $3, $4, $5, $6, '2026-03-10', $7, 'exporte')",
    )
    .bind(prev)
    .bind(etab)
    .bind(mandat.id)
    .bind(facture)
    .bind(foyer)
    .bind(m)
    .bind(&e2e)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Un relevé : prélèvement crédité (bon montant) ; un second relevé : même e2e mais montant différent → exception.
    let seq = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    let doc = camt(&seq, &e2e, m, 5000, "F9999-000000", 1750);
    let imp = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: doc,
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    let res = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(imp.releves[0].id),
            },
        )
        .await
        .unwrap();
    assert_eq!(res.prelevements_executes, 1);
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fac_sepa_prelevement WHERE id = $1")
            .bind(prev)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "execute", "l'exécution est constatée par le relevé");
    // Un prélèvement exécuté ne se « défait » pas par le rapprochement (R-transaction : lot P4).
    let lignes = ent
        .lignes_releve_for_actor(etab, u, r, imp.releves[0].id, Some("rapprochees"))
        .await
        .unwrap();
    let lien = lignes
        .iter()
        .find_map(|l| {
            l.rapprochement
                .clone()
                .filter(|x| x.objet_type == "prelevement")
        })
        .unwrap();
    assert_eq!(lien.regle, "e2e");
    assert!(ent
        .annuler_rapprochement_for_actor(etab, u, r, lien.id, "pas d'accord")
        .await
        .is_err());
    // Rejeu : aucune seconde exécution.
    let res2 = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(imp.releves[0].id),
            },
        )
        .await
        .unwrap();
    assert_eq!(res2.prelevements_executes, 0);
}

/// Frais bancaires : écriture du 48 par le port `comptabiliser` (équilibrée, une seule par ligne), jamais sur une famille.
/// Sans comptabilité prête, le lien est posé sans écriture, puis l'écriture est reprise au rapprochement suivant.
#[tokio::test]
async fn frais_bancaires_vont_au_48_une_seule_ecriture_equilibree() {
    use crate::tests_paie_rh1::{donner, t, SEC};
    use ent_types::comptabilite::{CreerEntiteBody, OuvrirExerciceBody};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let seq = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    let doc = camt(&seq, "NOTPROVIDED", 8000, 12_000, "F9999-000001", 1750);
    let imp = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: doc,
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    let releve = imp.releves[0].id;
    // 1. Comptabilité pas encore prête : les frais sont rapprochés, sans écriture.
    let res = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(releve),
            },
        )
        .await
        .unwrap();
    assert_eq!(res.frais_bancaires, 1);
    let sans_ecriture = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_fin_rapprochement WHERE etablissement_id = $1 AND objet_type = 'frais_bancaires' AND ecriture_id IS NULL AND annule_le IS NULL",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    let initial = sans_ecriture().await;
    // 2. La comptabilité est ouverte (entité unique par établissement : on la crée si elle manque).
    let sec = c.administratif.user_id;
    donner(
        &ent,
        etab,
        sec,
        &[
            "comptabilite.parametrer",
            "comptabilite.saisir",
            "comptabilite.valider",
        ],
    )
    .await;
    let existe: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_cg_entite WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    if existe == 0 {
        ent.cg_creer_entite_a(
            etab,
            sec,
            SEC,
            &CreerEntiteBody {
                raison_sociale: "OGEC de test P5".into(),
                siren: Some("123456789".into()),
                regime: None,
                seuil_double_validation_centimes: Some(5_000_000),
            },
            t(9, 9),
        )
        .await
        .unwrap();
        ent.cg_ouvrir_exercice_a(
            etab,
            sec,
            SEC,
            &OuvrirExerciceBody {
                du: NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
                au: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
            },
            t(9, 9),
        )
        .await
        .unwrap();
    }
    // 3. Un nouveau relevé de frais : l'écriture est produite, équilibrée, et la reprise couvre les frais restés sans écriture.
    let seq2 = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    // Frais d'un autre montant : un relevé qui recouvre le premier avec la même ligne de frais est un rejeu (dédoublonné à l'import).
    let doc2 = camt(&seq2, "NOTPROVIDED", 8000, 12_000, "F9999-000001", 1760);
    let imp2 = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: doc2,
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    ent.rapprocher_for_actor(
        etab,
        u,
        r,
        &RapprocherBody {
            releve_id: Some(imp2.releves[0].id),
        },
    )
    .await
    .unwrap();
    let (ecr, deb, cre): (Option<Uuid>, i64, i64) = sqlx::query_as(
        "SELECT r.ecriture_id,
                coalesce((SELECT sum(l.debit_centimes) FROM ent_cg_ecriture_ligne l WHERE l.ecriture_id = r.ecriture_id), 0)::BIGINT,
                coalesce((SELECT sum(l.credit_centimes) FROM ent_cg_ecriture_ligne l WHERE l.ecriture_id = r.ecriture_id), 0)::BIGINT
           FROM ent_fin_rapprochement r JOIN ent_fin_releve_ligne x ON x.id = r.ligne_id
          WHERE r.etablissement_id = $1 AND x.releve_id = $2 AND r.objet_type = 'frais_bancaires'",
    )
    .bind(etab)
    .bind(imp2.releves[0].id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(ecr.is_some(), "écriture produite par le port comptabiliser");
    assert_eq!((deb, cre), (1760, 1760), "écriture équilibrée");
    assert!(
        sans_ecriture().await <= initial,
        "la reprise ne laisse pas de frais sans écriture quand la comptabilité est prête"
    );
    assert_eq!(sans_ecriture().await, 0);
    // Une seule écriture par fait : rejeu sans effet.
    let n1: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type = 'frais_bancaires'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    ent.rapprocher_for_actor(etab, u, r, &RapprocherBody { releve_id: None })
        .await
        .unwrap();
    let n2: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type = 'frais_bancaires'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n1, n2);
    // L'écriture ne se défait pas par un simple « défaire le rapprochement » (elle se contrepasse au 48).
    let lien: Uuid = sqlx::query_scalar("SELECT id FROM ent_fin_rapprochement WHERE etablissement_id = $1 AND objet_type = 'frais_bancaires' AND ecriture_id IS NOT NULL AND annule_le IS NULL LIMIT 1")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .annuler_rapprochement_for_actor(etab, u, r, lien, "erreur de rapprochement")
        .await
        .is_err());
}

/// Contre-revue (I1, I3) : une pièce payée au guichet avant le crédit du prélèvement part en exception et n'arrête pas les lignes
/// suivantes ; un règlement annulé n'est jamais proposé, et l'annulation d'un règlement rapproché libère sa ligne.
#[tokio::test]
async fn une_ligne_en_trop_n_arrete_pas_la_passe_et_un_reglement_annule_n_est_pas_candidat() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let foyer = c.foyer_lea_id;
    let m = montant_unique();
    let (facture, _) = facture_emise(&ent, etab, foyer, m).await;
    let (suivante, numero) = facture_emise(&ent, etab, foyer, 7_700).await;
    let mandat = Uuid::new_v4();
    let champs = crate::champs_chiffres::ChampsSensibles::depuis_env();
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1 AND foyer_id = $2").bind(etab).bind(foyer).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at) VALUES ($1,$2,$3,$4,$5,$6,'actif', now())")
        .bind(mandat)
        .bind(etab)
        .bind(foyer)
        .bind(format!("CR-{}", &mandat.simple().to_string()[..12]))
        .bind(champs.sceller("ent_fac_sepa_mandat", "iban", mandat, "DE89370400440532013000").unwrap())
        .bind(champs.sceller("ent_fac_sepa_mandat", "titulaire", mandat, "Parent test").unwrap())
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let e2e = format!("SDD-{}", &Uuid::new_v4().simple().to_string()[..20]);
    sqlx::query(
        "INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut)
         VALUES ($1, $2, $3, $4, $5, $6, '2026-03-10', $7, 'exporte')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(mandat)
    .bind(facture)
    .bind(foyer)
    .bind(m)
    .bind(&e2e)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // La famille règle la pièce au guichet avant que la banque ne crédite le prélèvement.
    let regler =
        |fid: Uuid, montant: i64, moyen: &str| ent_types::paiements_reglement::EncaisserBody {
            foyer_id: foyer,
            moyen: moyen.into(),
            montant_centimes: montant,
            recu_le: None,
            reference: None,
            payeur_libelle: None,
            imputations: Some(vec![ent_types::paiements_reglement::ImputationDemandee {
                facture_id: fid,
                montant_centimes: montant,
            }]),
            cle_idempotence: None,
        };
    ent.encaisser_for_actor(etab, u, r, &regler(facture, m, "cheque"))
        .await
        .unwrap();
    // Un virement saisi puis annulé, du même montant que la ligne suivante du relevé, dans sa fenêtre de dates.
    let saisi = ent
        .encaisser_for_actor(etab, u, r, &regler(suivante, 7_700, "virement"))
        .await
        .unwrap();
    let annuler = ent_types::paiements_reglement::AnnulerReglementBody {
        nature: "erreur_saisie".into(),
        motif: "saisi par erreur".into(),
    };
    ent.annuler_reglement_for_actor(etab, u, r, saisi.reglement_id, &annuler)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fin_reglement SET recu_le = '2026-03-11' WHERE id = $1")
        .bind(saisi.reglement_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    let seq = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    let imp = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: camt(&seq, &e2e, m, 7_700, &numero, 1_750),
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    let releve = imp.releves[0].id;
    let res = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(releve),
            },
        )
        .await
        .expect("la passe va au bout");
    assert_eq!(
        (
            res.prelevements_executes,
            res.exceptions,
            res.virements_imputes,
            res.reglements_lies
        ),
        (0, 1, 1, 0),
        "{res:?}"
    );
    let exc = ent
        .exceptions_for_actor(etab, u, r, Some(releve))
        .await
        .unwrap();
    assert_eq!(
        exc.iter().map(|x| x.raison.as_str()).collect::<Vec<_>>(),
        vec!["trop_percu"]
    );

    // Le règlement né du virement est annulé : sa ligne redevient à rapprocher, et le règlement annulé ne s'y affecte plus.
    let lignes = ent
        .lignes_releve_for_actor(etab, u, r, releve, Some("rapprochees"))
        .await
        .unwrap();
    let (ligne, lien) = lignes
        .iter()
        .find_map(|l| {
            l.rapprochement
                .clone()
                .filter(|x| x.objet_type == "reglement")
                .map(|x| (l.id, x))
        })
        .unwrap();
    let reglement = lien.objet_id.unwrap();
    ent.annuler_reglement_for_actor(etab, u, r, reglement, &annuler)
        .await
        .unwrap();
    let (vivants,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_rapprochement WHERE objet_id = $1 AND annule_le IS NULL",
    )
    .bind(reglement)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(vivants, 0);
    assert!(matches!(
        ent.affecter_ligne_for_actor(
            etab,
            u,
            r,
            ligne,
            &AffecterBody {
                cible: "reglement".into(),
                objet_id: Some(reglement),
                motif: None
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

/// Plusieurs chèques d'un bordereau crédités en une fois : la remise se rapproche seule, ses chèques ne sont plus candidats.
#[tokio::test]
async fn une_remise_groupee_de_cheques_se_rapproche_seule() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (m1, m2) = (montant_unique(), montant_unique());
    let jour = crate::finances::aujourd_hui();
    let mut ids = Vec::new();
    for (foyer, m) in [(c.foyer_lea_id, m1), (c.foyer_tom_id, m2)] {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_reglement (id, etablissement_id, foyer_id, montant_centimes, moyen, reference, recu_le, non_impute_centimes, created_by)
             VALUES ($1, $2, $3, $4, 'cheque', NULL, $5, $4, $6)",
        )
        .bind(id).bind(etab).bind(foyer).bind(m).bind(jour).bind(u)
        .execute(ent.pool_verif()).await.unwrap();
        ids.push(id);
    }
    let remise = ent
        .creer_remise_for_actor(
            etab,
            u,
            r,
            &ent_types::paiements_caisse::CreerRemiseBody {
                reglement_ids: ids.clone(),
            },
        )
        .await
        .unwrap();
    let tag = Uuid::new_v4().simple().to_string();
    let t = m1 + m2;
    let d = jour.format("%d/%m/%Y");
    let csv = format!(
        "Date;Valeur;Libelle;Montant;E2E\n{d};{d};REMISE CHEQUES {tag};{},{:02};\n",
        t / 100,
        t % 100
    );
    let p = ent
        .creer_profil_import_for_actor(
            etab,
            u,
            r,
            &ProfilImportBody {
                nom: format!("P {tag}"),
                separateur: ";".into(),
                entete: true,
                format_date: "jj/mm/aaaa".into(),
                decimal: ",".into(),
                col_date: 0,
                col_valeur: Some(1),
                col_libelle: 2,
                col_montant: Some(3),
                col_debit: None,
                col_credit: None,
                col_reference: None,
                col_e2e: Some(4),
                col_contrepartie: None,
            },
        )
        .await
        .unwrap();
    let imp = ent
        .importer_releve_for_actor(
            etab,
            u,
            r,
            &ImporterReleveBody {
                format: "csv".into(),
                contenu: csv,
                profil_id: Some(p.id),
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    let res = ent
        .rapprocher_for_actor(
            etab,
            u,
            r,
            &RapprocherBody {
                releve_id: Some(imp.releves[0].id),
            },
        )
        .await
        .unwrap();
    assert_eq!((res.reglements_lies, res.exceptions), (1, 0));
    let lignes = ent
        .lignes_releve_for_actor(etab, u, r, imp.releves[0].id, None)
        .await
        .unwrap();
    let lien = lignes[0].rapprochement.clone().unwrap();
    assert_eq!(
        (lien.objet_type.as_str(), lien.objet_id),
        ("remise", Some(remise.id))
    );
    // Le lien se défait comme un règlement : la ligne revient à rapprocher.
    ent.annuler_rapprochement_for_actor(etab, u, r, lien.id, "essai")
        .await
        .unwrap();
}
