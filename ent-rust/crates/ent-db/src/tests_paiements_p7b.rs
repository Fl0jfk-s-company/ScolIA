//! Socle 25, lot P7b : IBAN de remboursement saisi et signé par passkey, lot de virements sortants (migration 5518).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::tests_paie_rh1::donner;
use crate::tests_paiements_p3::{annee_alea, compta, d, famille, labo, PARENT};
use crate::tests_paiements_p6a_p7::{credit_prepare, exporteurs};
use ent_types::paiements_recouvrement::DemanderRemboursementBody;
use ent_types::paiements_virements::*;
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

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

/// IBAN français valide (clé modulo 97) tiré au hasard : la base de labo est partagée entre les tests.
fn iban_alea() -> String {
    let bban: String = Uuid::new_v4()
        .as_u128()
        .to_string()
        .chars()
        .cycle()
        .take(23)
        .collect();
    let mut reste = 0_u32;
    for c in format!("{bban}152700").chars() {
        reste = (reste * 10 + c.to_digit(10).unwrap()) % 97;
    }
    format!("FR{:02}{bban}", 98 - reste)
}

fn declarer(foyer: Uuid, iban: &str) -> DeclarerIbanBody {
    DeclarerIbanBody {
        foyer_id: foyer,
        iban: iban.into(),
        bic: None,
        titulaire: "Lily Potter".into(),
    }
}

#[tokio::test]
async fn iban_saisi_declare_et_signe_par_le_payeur_seul_jamais_celui_d_un_autre_foyer() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (lea, tom) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let (f, credit) = credit_prepare(&ent, &c, 6_000).await;
    let autre = famille(&ent, &c, lea, &[(1, 1_000, d(annee_alea(), 4, 5))]).await;
    let iban = iban_alea();

    // Ni un payeur d'un autre foyer ni la comptabilité ne déclarent un compte pour ce foyer ; IBAN invalide refusé.
    assert!(matches!(
        ent.declarer_iban_for_actor(etab, tom, PARENT, &declarer(f.foyer, &iban))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.declarer_iban_for_actor(etab, gu, gr, &declarer(f.foyer, &iban))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.declarer_iban_for_actor(
            etab,
            lea,
            PARENT,
            &declarer(f.foyer, "FR14 2004 1010 0505 0001 3M02 607")
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let i = ent
        .declarer_iban_for_actor(etab, lea, PARENT, &declarer(f.foyer, &iban))
        .await
        .expect("déclaration");
    assert!(!i.signe && !i.iban_masque.replace(' ', "").contains(&iban[4..14]));
    // En base : scellé, jamais en clair ; empreinte HMAC.
    let (stocke, emp): (String, String) =
        sqlx::query_as("SELECT iban, iban_empreinte FROM ent_pay_iban_saisi WHERE id = $1")
            .bind(i.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(ent_auth::is_sealed(&stocke) && !stocke.contains(&iban[4..14]) && emp.len() == 64);
    // Un IBAN seulement déclaré ne prive personne de son compte : l'autre foyer le déclare aussi, seule la signature tranche.
    let concurrent = ent
        .declarer_iban_for_actor(etab, lea, PARENT, &declarer(autre.foyer, &iban))
        .await
        .expect("déclaration non signée, sans effet sur les autres");

    // Non signé : aucun virement n'y part.
    let corps = DemanderRemboursementIbanBody {
        iban_saisi_id: i.id,
        montant_centimes: Some(4_000),
    };
    assert!(matches!(
        ent.demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Signature : sans passkey, repli expliqué ; seul le payeur reçoit le défi ; rejeu refusé ; preuve en ajout seul.
    assert!(matches!(
        ent.demarrer_signature_iban_for_actor(etab, lea, i.id).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let mut dev = enroler(&ent, etab, lea).await;
    assert!(ent
        .demarrer_signature_iban_for_actor(etab, tom, i.id)
        .await
        .is_err());
    let defi = ent
        .demarrer_signature_iban_for_actor(etab, lea, i.id)
        .await
        .expect("défi");
    assert!(
        defi.texte.contains("Compte à créditer")
            && !defi.texte.replace(' ', "").contains(&iban[4..14])
    );
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(defi.options.clone()).unwrap();
    let assertion = dev.do_authentication(origine(), rcr).unwrap();
    let corps_sig = SignerBody {
        defi_id: defi.defi_id,
        credential: serde_json::to_value(&assertion).unwrap(),
    };
    assert!(ent
        .signer_iban_for_actor(etab, tom, PARENT, i.id, &corps_sig, &assertion)
        .await
        .is_err());
    let signe = ent
        .signer_iban_for_actor(etab, lea, PARENT, i.id, &corps_sig, &assertion)
        .await
        .expect("signature");
    assert!(signe.signe && signe.signe_le.is_some());
    assert!(ent
        .signer_iban_for_actor(etab, lea, PARENT, i.id, &corps_sig, &assertion)
        .await
        .is_err());
    // Signé par un foyer, l'IBAN est refusé à l'autre : à la signature comme à une nouvelle déclaration.
    assert!(matches!(
        signer(&ent, etab, &mut dev, lea, concurrent.id).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.declarer_iban_for_actor(etab, lea, PARENT, &declarer(autre.foyer, &iban))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_pay_signature_preuve WHERE objet_id = $1")
            .bind(i.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 1);
    assert!(
        sqlx::query("UPDATE ent_pay_signature_preuve SET nonce = 'x' WHERE objet_id = $1")
            .bind(i.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_pay_iban_saisi SET titulaire = 'x' WHERE id = $1")
            .bind(i.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Désormais, le payeur demande le virement sur ce compte ; un autre payeur ne le peut pas ; un crédit d'un autre foyer non plus.
    assert!(ent
        .demander_remboursement_iban_famille(etab, tom, PARENT, credit, &corps)
        .await
        .is_err());
    let dem = ent
        .demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps)
        .await
        .expect("demande");
    assert_eq!(
        (dem.statut.as_str(), dem.mode.as_str()),
        ("a_valider", "virement")
    );
    let credits = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), false)
        .await
        .unwrap();
    let r = &credits[0].remboursements[0];
    assert_eq!(r.iban_masque.as_deref(), Some(signe.iban_masque.as_str()));
    // Le valideur lit le nom du titulaire, jamais le champ scellé.
    assert_eq!(r.titulaire_mandat.as_deref(), Some("Lily Potter"));
    let (mandat, saisi): (Option<Uuid>, Option<Uuid>) =
        sqlx::query_as("SELECT mandat_id, iban_saisi_id FROM ent_pay_remboursement WHERE id = $1")
            .bind(r.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!((mandat, saisi), (None, Some(i.id)));
    // Le compte d'un autre foyer est refusé par le service comme par la base.
    let autre_iban = ent
        .declarer_iban_for_actor(etab, lea, PARENT, &declarer(autre.foyer, &iban_alea()))
        .await
        .unwrap();
    let corps2 = DemanderRemboursementIbanBody {
        iban_saisi_id: autre_iban.id,
        montant_centimes: Some(1_000),
    };
    assert!(ent
        .demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps2)
        .await
        .is_err());

    // La validation reste celle de P7 (N3) ; un compte signé à l'instant demande une seconde personne (R-P28).
    let ex = exporteurs(&ent, &c).await;
    let (vu, vr) = ex[0];
    let v = ent
        .valider_remboursement_for_actor(etab, vu, vr, r.id)
        .await
        .expect("validation");
    assert_eq!(v.statut, "attente_seconde_validation");
    assert_eq!(v.second_regard_motif.as_deref(), Some("iban_recent"));
    assert!(!v.en_lot);
    let _ = aujourd_hui();

    // Tant que la signataire est payeuse du foyer, le virement part ; si elle ne l'est plus, l'IBAN qu'elle a signé est refusé
    // (demander un nouvel IBAN ou mandat au payeur actuel).
    payeur_actuel(&ent, etab, r.id)
        .await
        .expect("payeuse actuelle");
    sqlx::query("UPDATE ent_eleve_lien SET est_payeur = false WHERE etablissement_id = $1 AND user_id = $2 AND foyer_id = $3")
        .bind(etab)
        .bind(lea)
        .bind(f.foyer)
        .execute(ent.pool_verif())
        .await
        .expect("retrait du lien payeur");
    assert!(matches!(
        payeur_actuel(&ent, etab, r.id).await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

async fn signer(
    ent: &PgEnt,
    etab: Uuid,
    dev: &mut WebauthnAuthenticator<SoftPasskey>,
    user: Uuid,
    iban: Uuid,
) -> Result<IbanSaisiDto, EntDbError> {
    let defi = ent
        .demarrer_signature_iban_for_actor(etab, user, iban)
        .await?;
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(defi.options.clone()).unwrap();
    let assertion = dev.do_authentication(origine(), rcr).unwrap();
    let corps = SignerBody {
        defi_id: defi.defi_id,
        credential: serde_json::to_value(&assertion).unwrap(),
    };
    ent.signer_iban_for_actor(etab, user, PARENT, iban, &corps, &assertion)
        .await
}

/// R-P28 vaut pour un IBAN saisi : deux personnes, 48 heures, avis au payeur ; l'âge compte depuis la signature, pas la
/// déclaration ; un compte retiré ne reçoit plus rien.
#[tokio::test]
async fn iban_saisi_recent_deux_personnes_48_heures_puis_retrait() {
    use crate::tests_paiements_securite_643::{avis, gerants_valideurs};
    use ent_types::paiements_recouvrement::RemettreRemboursementBody;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (lea, tom) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let (f, credit) = credit_prepare(&ent, &c, 6_000).await;
    let gv = gerants_valideurs(&ent, &c).await;
    assert!(gv.len() >= 2, "comptabilité et direction");
    let i = ent
        .declarer_iban_for_actor(etab, lea, PARENT, &declarer(f.foyer, &iban_alea()))
        .await
        .unwrap();
    sqlx::query("UPDATE ent_pay_iban_saisi SET cree_le = now() - interval '40 days' WHERE id = $1")
        .bind(i.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut dev = enroler(&ent, etab, lea).await;
    signer(&ent, etab, &mut dev, lea, i.id)
        .await
        .expect("signature");
    let corps = |iban: Uuid| DemanderRemboursementIbanBody {
        iban_saisi_id: iban,
        montant_centimes: Some(1_000),
    };
    let dem = ent
        .demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps(i.id))
        .await
        .expect("demande");
    let titre = "Remboursement vers un nouveau compte bancaire";
    let avant = avis(&ent, etab, lea, titre).await;
    let v = ent
        .valider_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id)
        .await
        .unwrap();
    assert_eq!(
        v.statut, "attente_seconde_validation",
        "déclaré il y a 40 jours, signé à l'instant"
    );
    assert_eq!(avis(&ent, etab, lea, titre).await, avant + 1);
    let v = ent
        .valider_remboursement_for_actor(etab, gv[1].0, gv[1].1, dem.id)
        .await
        .unwrap();
    assert_eq!(v.statut, "valide");
    let remise = RemettreRemboursementBody {
        reference: "VIR 1".into(),
    };
    let remettre = || ent.remettre_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id, &remise);
    assert!(
        matches!(remettre().await, Err(EntDbError::ConflitDossier(_))),
        "avant 48 heures"
    );
    // La base le garantit aussi, sans passer par le service.
    assert!(
        sqlx::query("UPDATE ent_pay_remboursement SET statut = 'remis' WHERE id = $1")
            .bind(dem.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    sqlx::query("UPDATE ent_pay_remboursement SET remise_possible_le = now() - interval '1 minute' WHERE id = $1")
        .bind(dem.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // Retrait par le seul payeur : le virement déjà validé ne part plus, le compte disparaît et ne ressert pas.
    assert!(ent
        .retirer_iban_for_actor(etab, tom, PARENT, i.id)
        .await
        .is_err());
    ent.retirer_iban_for_actor(etab, lea, PARENT, i.id)
        .await
        .expect("retrait");
    assert!(
        matches!(remettre().await, Err(EntDbError::ConflitDossier(_))),
        "compte retiré"
    );
    let restants = ent
        .ibans_famille_for_actor(etab, lea, PARENT)
        .await
        .unwrap();
    assert!(restants.iter().all(|x| x.id != i.id));
    assert!(ent
        .demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps(i.id))
        .await
        .is_err());

    // Un compte signé depuis plus de 30 jours suit la règle ordinaire.
    let ancien = ent
        .declarer_iban_for_actor(etab, lea, PARENT, &declarer(f.foyer, &iban_alea()))
        .await
        .unwrap();
    sqlx::query("UPDATE ent_pay_iban_saisi SET preuve_id = $2, signe_le = now() - interval '40 days' WHERE id = $1")
        .bind(ancien.id)
        .bind(Uuid::new_v4())
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let dem = ent
        .demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps(ancien.id))
        .await
        .expect("demande");
    let v = ent
        .valider_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id)
        .await
        .unwrap();
    assert_eq!((v.statut.as_str(), v.remise_possible_le), ("valide", None));

    // Le valideur est ce payeur, sous un second compte relié : il ne valide pas un virement vers son propre compte.
    let dem = ent
        .demander_remboursement_iban_famille(etab, lea, PARENT, credit, &corps(ancien.id))
        .await
        .expect("demande");
    let (sec, _) = crate::tests_individu::compte(&ent, etab, "administratif").await;
    let fiche_payeur = crate::tests_individu::fiche_du_compte(&ent, etab, lea).await;
    let fiche_valideur = crate::tests_individu::fiche_du_compte(&ent, etab, gv[0].0).await;
    ent.individu_relier_for_actor(
        etab,
        sec,
        "administratif",
        fiche_payeur,
        fiche_valideur,
        "deux_comptes",
        false,
    )
    .await
    .expect("relier");
    assert!(matches!(
        ent.valider_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.valider_remboursement_for_actor(etab, gv[1].0, gv[1].1, dem.id)
        .await
        .expect("une autre personne valide");
}

#[tokio::test]
async fn lot_de_virements_droits_et_refus_des_remboursements_non_valides() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let (f, credit) = credit_prepare(&ent, &c, 3_000).await;
    let dem = ent
        .demander_remboursement_famille(
            etab,
            lea,
            PARENT,
            credit,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: Some(1_000),
            },
        )
        .await
        .unwrap();
    let jour = crate::comptabilite_paiements::jour_ouvre(aujourd_hui() + chrono::Duration::days(3));
    let b = PreparerLotRemboursementBody {
        remboursement_ids: vec![dem.id],
        date_execution: jour,
    };
    // La famille ne prépare ni ne lit les lots ; lot vide, doublon et remboursement inconnu refusés.
    assert!(matches!(
        ent.preparer_lot_remboursements_for_actor(etab, lea, PARENT, &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.lots_remboursement_for_actor(etab, lea, PARENT).await,
        Err(EntDbError::Forbidden)
    ));
    let vide = PreparerLotRemboursementBody {
        remboursement_ids: vec![],
        date_execution: jour,
    };
    assert!(matches!(
        ent.preparer_lot_remboursements_for_actor(etab, gu, gr, &vide)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let doublon = PreparerLotRemboursementBody {
        remboursement_ids: vec![dem.id, dem.id],
        date_execution: jour,
    };
    assert!(matches!(
        ent.preparer_lot_remboursements_for_actor(etab, gu, gr, &doublon)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Un chèque, ou un remboursement non validé, n'entre pas dans un lot (le compte émetteur manquant refuse aussi).
    assert!(ent
        .preparer_lot_remboursements_for_actor(etab, gu, gr, &b)
        .await
        .is_err());
    assert!(ent.lots_remboursement_for_actor(etab, gu, gr).await.is_ok());
    // La base garde : un remboursement non validé ne reçoit pas de lot.
    assert!(
        sqlx::query("UPDATE ent_pay_remboursement SET lot_id = $2 WHERE id = $1")
            .bind(dem.id)
            .bind(Uuid::new_v4())
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    let _ = f;
}

/// PA-07 : un lot dont le fichier a été produit ne s'annule que sur déclaration « fichier non déposé » ; la base le garde
/// (sinon les remboursements repartiraient dans un second lot et la famille serait payée deux fois).
#[tokio::test]
async fn lot_au_fichier_produit_exige_la_declaration_fichier_non_depose_pour_etre_annule() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lot = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_pay_lot_remboursement (id, etablissement_id, numero, etat, date_execution, total_centimes, nb_paiements,
         emetteur_id, prepare_par_user_id, prepare_le, genere_le) VALUES ($1, $2, 'PA07', 'genere', $5, 100, 1, $3, $4, now(), now())",
    )
    .bind(lot)
    .bind(etab)
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(aujourd_hui())
    .execute(ent.pool_verif())
    .await
    .expect("lot de test");
    // Sans le droit de valider et déposer (PaiementsFournisseursValider), nul ne peut annuler un lot au fichier produit.
    let b0 = AnnulerLotRemboursementsBody {
        motif: Some("fichier jamais déposé".into()),
        fichier_non_depose: Some(true),
    };
    assert!(matches!(
        ent.annuler_lot_remboursements_for_actor(etab, gu, gr, lot, &b0)
            .await,
        Err(EntDbError::Forbidden)
    ));
    donner(&ent, etab, gu, &["paiements_fournisseurs.valider"]).await;
    // Sans déclaration (ou déclaration fausse) : refus, le lot reste « genere ».
    for declaration in [None, Some(false)] {
        let b = AnnulerLotRemboursementsBody {
            motif: Some("erreur de saisie".into()),
            fichier_non_depose: declaration,
        };
        assert!(matches!(
            ent.annuler_lot_remboursements_for_actor(etab, gu, gr, lot, &b)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ));
    }
    // La base garde aussi, hors de l'API.
    assert!(sqlx::query(
        "UPDATE ent_pay_lot_remboursement SET etat = 'annule', annule_motif = 'x' WHERE id = $1"
    )
    .bind(lot)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Déclaration explicite et motivée : le lot s'annule, la déclaration est conservée.
    let b = AnnulerLotRemboursementsBody {
        motif: Some("fichier jamais déposé".into()),
        fichier_non_depose: Some(true),
    };
    let d = ent
        .annuler_lot_remboursements_for_actor(etab, gu, gr, lot, &b)
        .await
        .expect("annulation déclarée");
    assert_eq!(d.etat, "annule");
    let (decl,): (bool,) = sqlx::query_as(
        "SELECT annule_fichier_non_depose FROM ent_pay_lot_remboursement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(lot)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(decl);
}

/// B3 (argent qui sort) : un remboursement par virement déjà dans un lot validé ne s'annule pas par un chèque impayé : le constat
/// est refusé, la base refuse aussi, et le virement ne part jamais sans crédit. Le lot annulé, l'impayé passe et le crédit est repris.
/// (La production du fichier refuse un lot dont une ligne n'est plus validée : gardée par le code, non rejouée ici faute de
/// compte émetteur dans ce jeu.)
#[tokio::test]
async fn un_cheque_impaye_ne_retire_pas_un_virement_d_un_lot_valide() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (du, dr) = crate::tests_paiements_p3::direction(&c);
    let (f, cheque, credit) =
        crate::tests_paiements_contre_revue::cheque_et_prelevement(&ent, &c).await;
    ent.creer_remise_for_actor(
        etab,
        gu,
        gr,
        &ent_types::paiements_caisse::CreerRemiseBody {
            reglement_ids: vec![cheque],
        },
    )
    .await
    .unwrap();
    let dem = ent
        .demander_remboursement_for_actor(
            etab,
            gu,
            gr,
            credit.id,
            &DemanderRemboursementBody {
                mode: "virement".into(),
                montant_centimes: None,
            },
        )
        .await
        .expect("demande");
    let v = ent
        .valider_remboursement_for_actor(etab, du, dr, dem.id)
        .await
        .expect("validation");
    assert_eq!(v.statut, "valide");
    // Le lot validé (posé en base : le compte émetteur et les deux validations ne sont pas l'objet de ce test).
    let lot = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_pay_lot_remboursement (id, etablissement_id, numero, etat, date_execution, total_centimes, nb_paiements,
         emetteur_id, prepare_par_user_id, prepare_le) VALUES ($1, $2, 'B3', 'valide', $5, $6, 1, $3, $4, now())",
    )
    .bind(lot)
    .bind(etab)
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(aujourd_hui())
    .bind(v.montant_centimes)
    .execute(ent.pool_verif())
    .await
    .expect("lot de test");
    sqlx::query("UPDATE ent_pay_remboursement SET lot_id = $2, end_to_end_id = 'B3-001', iban_fige_empreinte = repeat('a', 64) WHERE id = $1")
        .bind(dem.id)
        .bind(lot)
        .execute(ent.pool_verif())
        .await
        .expect("remboursement au lot");

    // Le constat d'impayé demande d'abord de traiter le lot ; rien n'a bougé.
    assert!(crate::tests_paiements_contre_revue::est_conflit(
        ent.annuler_reglement_for_actor(
            etab,
            gu,
            gr,
            cheque,
            &crate::tests_paiements_contre_revue::cheque_impaye()
        )
        .await
    ));
    assert_eq!(statut_remb(&ent, dem.id).await, "valide");
    // La base refuse aussi, hors du service.
    assert!(
        sqlx::query("UPDATE ent_pay_remboursement SET statut = 'annule' WHERE id = $1")
            .bind(dem.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Lot annulé (droit de valider et déposer requis), remboursement libre : l'impayé passe, le remboursement est annulé.
    donner(&ent, etab, gu, &["paiements_fournisseurs.valider"]).await;
    ent.annuler_lot_remboursements_for_actor(
        etab,
        gu,
        gr,
        lot,
        &AnnulerLotRemboursementsBody {
            motif: Some("impayé constaté".into()),
            fichier_non_depose: None,
        },
    )
    .await
    .expect("lot annulé");
    ent.annuler_reglement_for_actor(
        etab,
        gu,
        gr,
        cheque,
        &crate::tests_paiements_contre_revue::cheque_impaye(),
    )
    .await
    .expect("impayé constaté");
    assert_eq!(statut_remb(&ent, dem.id).await, "annule");
    let _ = f;
}

async fn statut_remb(ent: &PgEnt, id: Uuid) -> String {
    let (s,): (String,) = sqlx::query_as("SELECT statut FROM ent_pay_remboursement WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    s
}

async fn payeur_actuel(ent: &PgEnt, etab: Uuid, remboursement: Uuid) -> Result<(), EntDbError> {
    let mut tx = ent.fin_tx(etab).await?;
    crate::paiements_virements::exiger_payeur_iban_actuel(&mut tx, etab, remboursement).await
}

/// Le chemin entier d'un lot : un IBAN de mandat changé depuis la validation n'entre pas au lot ; le préparateur ne valide pas ;
/// le fichier est relu à l'identique ; la remise solde les remboursements et ne se rejoue pas.
#[tokio::test]
async fn lot_complet_de_la_preparation_a_la_remise() {
    use ent_types::comptabilite_achats::{DefinirEmetteurBody, RemettreLotBody, ValiderLotBody};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (du, dr) = crate::tests_paiements_p3::direction(&c);
    let (f, credit) = credit_prepare(&ent, &c, 4_000).await;
    sqlx::query(
        "INSERT INTO ent_cg_entite (id, etablissement_id, raison_sociale, cree_par_user_id)
         SELECT $1, $2, 'OGEC', $3 WHERE NOT EXISTS (SELECT 1 FROM ent_cg_entite WHERE etablissement_id = $2)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(gu)
    .execute(ent.pool_verif())
    .await
    .expect("entité comptable");
    donner(&ent, etab, gu, &["comptabilite.parametrer"]).await;
    donner(&ent, etab, du, &["paiements_fournisseurs.valider"]).await;
    let emetteur = DefinirEmetteurBody {
        libelle: "Compte courant".into(),
        iban: iban_alea(),
        bic: None,
        titulaire: "Ecole".into(),
    };
    ent.cg_definir_emetteur_a(etab, gu, gr, &emetteur, chrono::Utc::now())
        .await
        .expect("compte émetteur");
    let corps = DemanderRemboursementBody {
        mode: "virement".into(),
        montant_centimes: None,
    };
    let dem = ent
        .demander_remboursement_for_actor(etab, gu, gr, credit, &corps)
        .await
        .expect("demande");
    ent.valider_remboursement_for_actor(etab, du, dr, dem.id)
        .await
        .expect("validation");
    let b = PreparerLotRemboursementBody {
        remboursement_ids: vec![dem.id],
        date_execution: crate::comptabilite_paiements::jour_ouvre(
            aujourd_hui() + chrono::Duration::days(3),
        ),
    };
    // Mandat renouvelé sur un autre compte entre la validation et le lot : refus.
    let versions = |pas: i32| {
        sqlx::query("UPDATE ent_fac_sepa_mandat SET version = version + $2 WHERE id = $1")
            .bind(f.mandat)
            .bind(pas)
            .execute(ent.pool_verif())
    };
    versions(1).await.unwrap();
    assert!(matches!(
        ent.preparer_lot_remboursements_for_actor(etab, gu, gr, &b)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    versions(-1).await.unwrap();
    // Compte récent : pas de lot avant le délai de 48 heures (R-P28).
    let delai = |quand: Option<chrono::DateTime<chrono::Utc>>| {
        sqlx::query("UPDATE ent_pay_remboursement SET remise_possible_le = $2 WHERE id = $1")
            .bind(dem.id)
            .bind(quand)
            .execute(ent.pool_verif())
    };
    delai(Some(chrono::Utc::now() + chrono::Duration::hours(1)))
        .await
        .unwrap();
    assert!(matches!(
        ent.preparer_lot_remboursements_for_actor(etab, gu, gr, &b)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    delai(None).await.unwrap();
    let lot = ent
        .preparer_lot_remboursements_for_actor(etab, gu, gr, &b)
        .await
        .expect("lot");
    assert_eq!((lot.nb_paiements, lot.total_centimes), (1, 4_000));
    // Un remboursement n'entre que dans un lot, et ne se remet plus seul.
    assert!(ent
        .preparer_lot_remboursements_for_actor(etab, gu, gr, &b)
        .await
        .is_err());
    ent.soumettre_lot_remboursements_for_actor(etab, gu, gr, lot.id)
        .await
        .expect("soumission");
    donner(&ent, etab, gu, &["paiements_fournisseurs.valider"]).await;
    let mdp = ValiderLotBody {
        mot_de_passe: crate::seed::LABO_PASSWORD.into(),
    };
    assert!(ent
        .valider_lot_remboursements_for_actor(etab, gu, gr, lot.id, &mdp)
        .await
        .is_err());
    assert!(ent
        .fichier_lot_remboursements_for_actor(etab, du, dr, lot.id)
        .await
        .is_err());
    let v = ent
        .valider_lot_remboursements_for_actor(etab, du, dr, lot.id, &mdp)
        .await
        .expect("validation du lot");
    assert_eq!(v.etat, "valide");
    let un = ent
        .fichier_lot_remboursements_for_actor(etab, du, dr, lot.id)
        .await
        .expect("fichier");
    let deux = ent
        .fichier_lot_remboursements_for_actor(etab, du, dr, lot.id)
        .await
        .expect("fichier relu");
    assert_eq!((&un.contenu, &un.sha256), (&deux.contenu, &deux.sha256));
    assert!(un.contenu.contains("40.00") && un.contenu.contains(&emetteur.iban));
    let r = RemettreLotBody::default();
    let remis = ent
        .remettre_lot_remboursements_for_actor(etab, du, dr, lot.id, &r)
        .await
        .expect("remise");
    assert_eq!(remis.etat, "remis");
    assert_eq!(statut_remb(&ent, dem.id).await, "remis");
    assert!(ent
        .remettre_lot_remboursements_for_actor(etab, du, dr, lot.id, &r)
        .await
        .is_err());
}
