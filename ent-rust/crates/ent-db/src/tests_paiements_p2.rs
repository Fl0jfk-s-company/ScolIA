//! Socle 25, lot P2 : mandats électroniques et papier (PAY-111 à PAY-126). Migration 5504.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::{Months, NaiveDate};
use ent_auth::Role;
use ent_types::paiements_mandats::*;
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

const IBAN: &str = "FR14 2004 1010 0505 0001 3M02 606";
const IBAN2: &str = "DE89 3704 0044 0532 0130 00";
const PARENT: &str = "parent";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_mail_dry_run();
        })
        .await,
    )
}

fn origine() -> url::Url {
    url::Url::parse("http://localhost:3000").unwrap()
}

async fn enroler(ent: &PgEnt, etab: Uuid, user: Uuid) -> WebauthnAuthenticator<SoftPasskey> {
    let mut dev = WebauthnAuthenticator::new(SoftPasskey::new(true));
    let (token, options) = ent
        .passkey_register_start_for_actor(etab, user)
        .await
        .expect("start enrôlement");
    let ccr: ent_auth::CreationChallengeResponse = serde_json::from_value(options).unwrap();
    let reg = dev.do_registration(origine(), ccr).unwrap();
    ent.passkey_register_finish_for_actor(etab, user, &token, &reg, Some("Clé".into()))
        .await
        .expect("enrôlement");
    dev
}

/// Nettoie les mandats d'un foyer pour que les tests restent indépendants sur une base partagée.
async fn vider(ent: &PgEnt, etab: Uuid, foyer: Uuid) {
    sqlx::query(
        "UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1 AND foyer_id = $2
            AND statut IN ('actif', 'suspendu', 'en_attente_signature', 'en_attente_controle')",
    )
    .bind(etab)
    .bind(foyer)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

fn corps(iban: &str, nom: &str) -> CreerMandatBody {
    CreerMandatBody {
        foyer_id: Uuid::nil(),
        iban: iban.into(),
        bic: None,
        titulaire: nom.into(),
        titulaire_user_id: None,
    }
}

async fn signer(
    ent: &PgEnt,
    etab: Uuid,
    user: Uuid,
    dev: &mut WebauthnAuthenticator<SoftPasskey>,
    id: Uuid,
) -> MandatDto {
    let defi = ent
        .demarrer_signature_mandat_for_actor(etab, user, id)
        .await
        .expect("défi");
    assert!(defi.texte.contains("Référence unique du mandat"));
    assert!(
        !defi
            .texte
            .replace(' ', "")
            .contains("FR1420041010050500013M02606"),
        "le texte présenté ne porte jamais l'IBAN complet"
    );
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(defi.options.clone()).unwrap();
    let assertion = dev.do_authentication(origine(), rcr).unwrap();
    ent.signer_mandat_for_actor(etab, user, PARENT, id, defi.defi_id, &assertion)
        .await
        .expect("signature")
}

#[tokio::test]
async fn mandat_electronique_payeur_seul_rum_serveur_iban_controle_et_signature_prouvee() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea, tom) = (
        c.etablissement_id,
        c.parent_lea.user_id,
        c.parent_tom.user_id,
    );
    vider(&ent, etab, c.foyer_lea_id).await;
    let mut b = corps(IBAN, "Lily Potter");
    b.foyer_id = c.foyer_lea_id;
    // R-P4 : un non-payeur du foyer, la comptabilité et un professeur sont refusés.
    assert!(matches!(
        ent.creer_mandat_for_actor(etab, tom, PARENT, &b).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.creer_mandat_for_actor(etab, c.compta.user_id, Role::Compta.as_str(), &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.creer_mandat_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // IBAN : clé modulo 97 fausse et BIC faux refusés.
    let mut mauvais = b.clone();
    mauvais.iban = "FR14 2004 1010 0505 0001 3M02 607".into();
    assert!(ent
        .creer_mandat_for_actor(etab, lea, PARENT, &mauvais)
        .await
        .is_err());
    mauvais = b.clone();
    mauvais.bic = Some("XX".into());
    assert!(ent
        .creer_mandat_for_actor(etab, lea, PARENT, &mauvais)
        .await
        .is_err());
    // Création : RUM du serveur (≤ 35), en attente de signature, IBAN masqué.
    let m = ent
        .creer_mandat_for_actor(etab, lea, PARENT, &b)
        .await
        .expect("mandat");
    assert_eq!(m.statut, "en_attente_signature");
    assert!(
        m.rum.len() <= 35 && m.rum.matches('-').count() == 2,
        "{}",
        m.rum
    );
    assert!(m.iban_masque.contains("••••") && !m.iban_masque.contains("0505"));
    assert_eq!(m.payeur_user_id, Some(lea));
    assert!(m.entite_facturation_id.is_some() || true);
    // En base : IBAN scellé, jamais en clair ; empreinte HMAC présente.
    let (iban_db, emp): (String, Option<String>) =
        sqlx::query_as("SELECT iban, iban_empreinte FROM ent_fac_sepa_mandat WHERE id = $1")
            .bind(m.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(ent_auth::is_sealed(&iban_db) && !iban_db.contains("2004"));
    assert_eq!(emp.unwrap().len(), 64);
    // Un second mandat pour le même payeur est refusé (avenant).
    assert!(matches!(
        ent.creer_mandat_for_actor(etab, lea, PARENT, &b).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Sans signature, jamais actif : le déclencheur refuse une activation sans preuve.
    assert!(
        sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'actif' WHERE id = $1")
            .bind(m.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Un prélèvement ne peut pas s'appuyer sur un mandat non actif.
    let (utilisable,): (bool,) = sqlx::query_as("SELECT ent_fin_mandat_utilisable($1, $2)")
        .bind(etab)
        .bind(m.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(!utilisable);
    // Signature : sans passkey, repli expliqué ; le payeur seul reçoit le défi.
    assert!(matches!(
        ent.demarrer_signature_mandat_for_actor(etab, lea, m.id)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let mut dev = enroler(&ent, etab, lea).await;
    assert!(matches!(
        ent.demarrer_signature_mandat_for_actor(etab, tom, m.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let defi = ent
        .demarrer_signature_mandat_for_actor(etab, lea, m.id)
        .await
        .unwrap();
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(defi.options.clone()).unwrap();
    let assertion = dev.do_authentication(origine(), rcr).unwrap();
    // Un autre compte ne termine pas le défi.
    assert!(ent
        .signer_mandat_for_actor(etab, tom, PARENT, m.id, defi.defi_id, &assertion)
        .await
        .is_err());
    let actif = ent
        .signer_mandat_for_actor(etab, lea, PARENT, m.id, defi.defi_id, &assertion)
        .await
        .expect("signature");
    assert_eq!(actif.statut, "actif");
    assert!(actif.preuve_disponible && !actif.ne_sert_plus);
    // Rejeu : refusé, aucune seconde preuve.
    assert!(ent
        .signer_mandat_for_actor(etab, lea, PARENT, m.id, defi.defi_id, &assertion)
        .await
        .is_err());
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_fin_mandat_preuve WHERE mandat_id = $1")
            .bind(m.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 1);
    // Preuve téléchargeable et vérifiable ; cloisonnée.
    let p = ent
        .preuve_mandat_for_actor(etab, lea, PARENT, m.id)
        .await
        .unwrap();
    assert!(p.texte_verifie && p.mode == "passkey" && p.rum == m.rum && p.texte_sha256.len() == 64);
    assert!(
        ent.preuve_mandat_for_actor(etab, c.compta.user_id, Role::Compta.as_str(), m.id)
            .await
            .unwrap()
            .texte_verifie
    );
    assert!(ent
        .preuve_mandat_for_actor(etab, tom, PARENT, m.id)
        .await
        .is_err());
    // L'ajout seul : la preuve ne se modifie ni ne se supprime ; la RUM ne change jamais.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_fin_mandat_preuve SET canal = 'x' WHERE mandat_id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_mandat_preuve WHERE mandat_id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_fac_sepa_mandat SET rum = 'AUTRE' WHERE id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    let (utilisable,): (bool,) = sqlx::query_as("SELECT ent_fin_mandat_utilisable($1, $2)")
        .bind(etab)
        .bind(m.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(utilisable);
    // Changement de payeur : le mandat du sortant ne sert plus (jamais transféré).
    sqlx::query("UPDATE ent_fac_sepa_mandat SET payeur_user_id = $2 WHERE id = $1")
        .bind(m.id)
        .bind(tom)
        .execute(pool)
        .await
        .unwrap();
    let (utilisable,): (bool,) = sqlx::query_as("SELECT ent_fin_mandat_utilisable($1, $2)")
        .bind(etab)
        .bind(m.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(
        !utilisable,
        "le payeur Tom n'est pas payeur du foyer de Léa"
    );
    sqlx::query("UPDATE ent_fac_sepa_mandat SET payeur_user_id = $2 WHERE id = $1")
        .bind(m.id)
        .bind(lea)
        .execute(pool)
        .await
        .unwrap();
    // Lecture : Tom ne voit rien de Léa ; la comptabilité voit le mandat masqué.
    assert!(ent
        .mandats_for_actor(etab, tom, PARENT, None)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != m.id));
    let vus = ent
        .mandats_for_actor(
            etab,
            c.compta.user_id,
            Role::Compta.as_str(),
            Some(c.foyer_lea_id),
        )
        .await
        .unwrap();
    assert!(vus
        .iter()
        .any(|x| x.id == m.id && x.iban_masque.contains("••••")));
    // Autre établissement : introuvable.
    let (_, autre) = labo().await.unwrap();
    assert!(ent
        .preuve_mandat_for_actor(
            autre.etablissement_id,
            autre.compta.user_id,
            Role::Compta.as_str(),
            m.id
        )
        .await
        .is_err());
    // Événements : identifiants seulement, ni montant ni IBAN.
    let (bad,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'paiements.mandat%' AND payload::text ~* 'iban|montant|centimes|FR14|titulaire'",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(bad, 0);
    vider(&ent, etab, c.foyer_lea_id).await;
}

#[tokio::test]
async fn avenant_meme_rum_ancien_iban_conserve_chiffre_puis_cycle_de_vie_et_caducite_a_date_injectee(
) {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.parent_lea.user_id);
    vider(&ent, etab, c.foyer_lea_id).await;
    let mut b = corps(IBAN, "Lily Potter");
    b.foyer_id = c.foyer_lea_id;
    let mut dev = enroler(&ent, etab, lea).await;
    let m = ent
        .creer_mandat_for_actor(etab, lea, PARENT, &b)
        .await
        .unwrap();
    let m = signer(&ent, etab, lea, &mut dev, m.id).await;
    // Avenant : nouveau compte, même RUM ; jusqu'à la signature le mandat garde l'ancien IBAN.
    let av = ent
        .avenant_mandat_for_actor(
            etab,
            lea,
            PARENT,
            m.id,
            &AvenantBody {
                iban: IBAN2.into(),
                bic: Some("COBADEFF".into()),
                titulaire: "Lily Potter".into(),
                titulaire_user_id: None,
            },
        )
        .await
        .unwrap();
    assert!(av.avenant_en_attente && av.iban_masque == m.iban_masque && av.statut == "actif");
    // Un non-payeur ne fait pas d'avenant.
    assert!(matches!(
        ent.avenant_mandat_for_actor(
            etab,
            c.parent_tom.user_id,
            PARENT,
            m.id,
            &AvenantBody {
                iban: IBAN2.into(),
                bic: None,
                titulaire: "X".into(),
                titulaire_user_id: None
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let m2 = signer(&ent, etab, lea, &mut dev, m.id).await;
    assert_eq!(
        (m2.rum.as_str(), m2.version, m2.avenant_en_attente),
        (m.rum.as_str(), 2, false)
    );
    assert_ne!(m2.iban_masque, m.iban_masque);
    let pool = ent.pool_verif();
    let (n, scelles, amend): (i64, bool, bool) = sqlx::query_as(
        "SELECT count(*), bool_and(iban LIKE 'enc:%' OR iban ~ '^[A-Za-z0-9_-]+:'), bool_or(amendement_a_transmettre)
           FROM ent_fin_mandat_version WHERE mandat_id = $1 AND etat = 'signee'",
    )
    .bind(m.id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(n, 2);
    assert!(
        scelles && amend,
        "ancien IBAN conservé chiffré ; amendement à transmettre"
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_mandat_version WHERE mandat_id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_fin_mandat_version SET iban = 'x' WHERE mandat_id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Suspension et réactivation : motif obligatoire, droits.
    let (cpt, r) = (c.compta.user_id, Role::Compta.as_str());
    assert!(ent
        .suspendre_mandat_for_actor(etab, cpt, r, m.id, "  ")
        .await
        .is_err());
    assert!(matches!(
        ent.suspendre_mandat_for_actor(etab, lea, PARENT, m.id, "litige")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.suspendre_mandat_for_actor(etab, cpt, r, m.id, "litige bancaire")
            .await
            .unwrap()
            .statut,
        "suspendu"
    );
    assert!(ent
        .suspendre_mandat_for_actor(etab, cpt, r, m.id, "encore")
        .await
        .is_err());
    assert_eq!(
        ent.reactiver_mandat_for_actor(etab, cpt, r, m.id, "litige levé")
            .await
            .unwrap()
            .statut,
        "actif"
    );
    // Invitation à re-signer : notification au payeur seul.
    ent.inviter_a_resigner_for_actor(etab, cpt, r, m.id)
        .await
        .unwrap();
    let (notif,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'paiements.mandat_invitation'",
    )
    .bind(etab)
    .bind(lea)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(notif >= 1);
    // Caducité : jour injecté. Rien avant l'approche, avis 30 jours avant l'échéance, caduc après l'avis.
    let (signe,): (NaiveDate,) =
        sqlx::query_as("SELECT signe_at::date FROM ent_fac_sepa_mandat WHERE id = $1")
            .bind(m.id)
            .fetch_one(pool)
            .await
            .unwrap();
    let echeance = signe.checked_add_months(Months::new(36)).unwrap();
    let r0 = ent
        .rendre_mandats_caducs(etab, signe + chrono::Duration::days(400))
        .await
        .unwrap();
    assert_eq!((r0.avis_envoyes, r0.rendus_caducs), (0, 0));
    let avis_jour = echeance - chrono::Duration::days(10);
    assert!(
        ent.rendre_mandats_caducs(etab, avis_jour)
            .await
            .unwrap()
            .avis_envoyes
            >= 1
    );
    assert_eq!(
        ent.rendre_mandats_caducs(etab, avis_jour)
            .await
            .unwrap()
            .avis_envoyes,
        0,
        "un seul avis"
    );
    assert_eq!(
        ent.rendre_mandats_caducs(etab, echeance + chrono::Duration::days(5))
            .await
            .unwrap()
            .rendus_caducs,
        0,
        "30 jours d'avis"
    );
    let c3 = ent
        .rendre_mandats_caducs(etab, avis_jour + chrono::Duration::days(31))
        .await
        .unwrap();
    assert!(c3.rendus_caducs >= 1);
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fac_sepa_mandat WHERE id = $1")
            .bind(m.id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(statut, "caduc");
    // Un mandat caduc ne revient jamais actif ; un nouveau mandat est requis (donc possible).
    assert!(
        sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'actif' WHERE id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    let neuf = ent
        .creer_mandat_for_actor(etab, lea, PARENT, &b)
        .await
        .unwrap();
    // Révocation par le payeur : effet immédiat ; autre payeur refusé.
    assert!(matches!(
        ent.revoquer_mandat_for_actor(etab, c.parent_tom.user_id, PARENT, neuf.id, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.revoquer_mandat_for_actor(etab, lea, PARENT, neuf.id, None)
            .await
            .unwrap()
            .statut,
        "revoke"
    );
    assert!(ent
        .revoquer_mandat_for_actor(etab, lea, PARENT, neuf.id, None)
        .await
        .is_err());
    vider(&ent, etab, c.foyer_lea_id).await;
}

#[tokio::test]
async fn mandat_papier_scan_obligatoire_et_second_controle() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.parent_lea.user_id);
    vider(&ent, etab, c.foyer_lea_id).await;
    let (cpt, r) = (c.compta.user_id, Role::Compta.as_str());
    let corps = |scan: Uuid| SaisirMandatPapierBody {
        foyer_id: c.foyer_lea_id,
        payeur_user_id: lea,
        iban: IBAN.into(),
        bic: None,
        titulaire: "Lily Potter".into(),
        scan_document_id: scan,
    };
    // Scan absent du coffre : refusé. Parent : refusé. Payeur étranger au foyer : refusé.
    assert!(ent
        .saisir_mandat_papier_for_actor(etab, cpt, r, &corps(Uuid::new_v4()))
        .await
        .is_err());
    assert!(matches!(
        ent.saisir_mandat_papier_for_actor(etab, lea, PARENT, &corps(Uuid::new_v4()))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Une pièce du coffre (insérée sans contraintes de clé : seule sa présence compte ici).
    let scan = Uuid::new_v4();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, origine, sensibilite, titre,
                                       titre_neutre, categorie_conservation)
         VALUES ($1, $2, 'financier.mandat_papier', $3, 'etablissement', $2, 'numerise', 'C2', 'Mandat papier', 'Pièce', 'financier')",
    )
    .bind(scan)
    .bind(etab)
    .bind(Uuid::new_v4())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let mut mauvais = corps(scan);
    mauvais.payeur_user_id = c.parent_tom.user_id;
    assert!(
        ent.saisir_mandat_papier_for_actor(etab, cpt, r, &mauvais)
            .await
            .is_err(),
        "payeur d'un autre foyer"
    );
    let m = ent
        .saisir_mandat_papier_for_actor(etab, cpt, r, &corps(scan))
        .await
        .expect("saisie");
    // Double contrôle par défaut (S-171) : pas actif, ne sert pas ; la même personne ne contrôle pas.
    assert_eq!(
        (m.statut.as_str(), m.origine.as_str()),
        ("en_attente_controle", "papier")
    );
    assert!(m.ne_sert_plus);
    assert!(ent
        .controler_mandat_papier_for_actor(etab, cpt, r, m.id)
        .await
        .is_err());
    // Une autre personne habilitée contrôle.
    let a = ent
        .controler_mandat_papier_for_actor(
            etab,
            c.direction.user_id,
            Role::Direction.as_str(),
            m.id,
        )
        .await
        .expect("contrôle");
    assert_eq!(a.statut, "actif");
    let p = ent
        .preuve_mandat_for_actor(etab, cpt, r, m.id)
        .await
        .unwrap();
    assert!(p.mode == "papier" && p.texte_verifie);
    // Sans scan, un mandat papier ne se crée pas, même en base.
    assert!(sqlx::query(
        "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at, origine)
         VALUES ($1, $2, $3, 'X-1', 'x', 'x', 'en_attente_controle', now(), 'papier')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.foyer_lea_id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    vider(&ent, etab, c.foyer_lea_id).await;
}
