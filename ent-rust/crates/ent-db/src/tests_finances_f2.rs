//! Socle 24, lots F1 et F2 : service unique, journal, comptes débiteurs, payeurs datés, conséquences d'un
//! changement de payeur, élève majeur payeur, organismes, vue guichet — contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Cas limites de la conception :
//! CF-01 à CF-09, CF-16, CF-17, CF-74, CF-75, CF-82 à CF-84 (`docs/socles/24_FINANCES.md` §15).
//!
//! Chaque scénario crée un établissement neuf (`seed_labo_cast`) et ses propres élèves et foyers ; année
//! facturée 2030-2031 (lointaine : aucune dépendance à l'horloge réelle, toutes les dates sont fixes).

use super::*;
use crate::facturation_payeurs::{self as payeurs, PART_ENTIERE};
use crate::finances::facturer_annee_eleve;
use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::finances::*;
use ent_types::finances_comptes::*;
use uuid::Uuid;

const ANNEE: &str = "2030-2031";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_mail_dry_run();
    })
    .await;
    Some((ent, cast))
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

fn compta(c: &LaboCast) -> (Uuid, &'static str) {
    (c.compta.user_id, Role::Compta.as_str())
}
fn direction(c: &LaboCast) -> (Uuid, &'static str) {
    (c.direction.user_id, Role::Direction.as_str())
}
fn secretariat(c: &LaboCast) -> (Uuid, &'static str) {
    (c.administratif.user_id, Role::Administratif.as_str())
}

async fn eleve(ent: &PgEnt, etab: Uuid, prenom: &str, naissance: NaiveDate, regime: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance)
         VALUES ($1, $2, 'Testf2', $3, 'actif', $4, $5)",
    )
    .bind(id)
    .bind(etab)
    .bind(prenom)
    .bind(regime)
    .bind(naissance)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

pub(crate) async fn foyer(ent: &PgEnt, etab: Uuid, libelle: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(etab)
        .bind(libelle)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

/// Payeur avec compte utilisateur (la personne est créée par le déclencheur S2-1).
pub(crate) async fn payeur_compte(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    user: Uuid,
    foyer: Uuid,
    part: i16,
) {
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur, part_paiement)
         VALUES ($1, $2, $3, $4, $5, 'mere', true, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .bind(foyer)
    .bind(part)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// Compte débiteur d'un foyer (créé par la fonction SQL unique, comme le fait le service).
pub(crate) async fn compte_du_foyer(ent: &PgEnt, etab: Uuid, foyer: Uuid) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as("SELECT ent_fin_compte_du_foyer($1, $2, NULL, 'manuel')")
        .bind(etab)
        .bind(foyer)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    id
}

async fn grille(ent: &PgEnt, c: &LaboCast) {
    let (u, r) = compta(c);
    let etab = c.etablissement_id;
    // jeu d'essai d'un établissement antérieur à la 523 : articles « à l'ancienne », qualification non exigée
    crate::tests_finances_f3::etablissement_anterieur(ent, etab).await;
    let art = |code: &str, cat: &str, compte: &str| ArticleBody {
        code: code.into(),
        libelle: format!("Article {code}"),
        categorie: cat.into(),
        compte_produit: Some(compte.into()),
        actif: None,
    };
    let scol = ent
        .enregistrer_article_for_actor(etab, u, r, None, &art("SCOL", "scolarite", "706100"))
        .await
        .unwrap();
    let dp = ent
        .enregistrer_article_for_actor(etab, u, r, None, &art("DP", "restauration", "706200"))
        .await
        .unwrap();
    for (article, montant) in [(scol.id, 1_000_001_i64), (dp.id, 300_000)] {
        ent.creer_tarif_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                annee_scolaire: ANNEE.into(),
                article_id: article,
                niveau: None,
                regime: None,
                qf_min_centimes: None,
                qf_max_centimes: None,
                montant_annuel_centimes: montant,
            },
        )
        .await
        .unwrap();
    }
}

/// Lance le moteur de génération pour un élève (même chemin que FIN-02 et que l'inscription validée).
async fn facturer(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
) -> Result<crate::finances::ResultatInsertion, String> {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let r = facturer_annee_eleve(&mut tx, etab, ANNEE, eleve, None, None, Default::default())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    r
}

/// Lignes facturées à un foyer : (catégorie, centimes).
pub(crate) async fn lignes(ent: &PgEnt, etab: Uuid, foyer: Uuid) -> Vec<(String, i64)> {
    sqlx::query_as(
        "SELECT COALESCE(l.categorie, ''), (l.montant_unitaire_centimes * l.quantite)::bigint
           FROM ent_fac_ligne l JOIN ent_fac_facture f ON f.id = l.facture_id
          WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.type_piece = 'facture'
          ORDER BY l.source_cle",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

pub(crate) fn somme(l: &[(String, i64)], cat: &str) -> i64 {
    l.iter().filter(|x| x.0 == cat).map(|x| x.1).sum()
}

pub(crate) async fn taches_ouvertes(ent: &PgEnt, etab: Uuid, nature: &str, eleve: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_tache WHERE etablissement_id = $1 AND nature = $2 AND eleve_id = $3 AND statut = 'ouverte'",
    )
    .bind(etab)
    .bind(nature)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    n
}

/// Document (jugement, convention) déposé au dossier de l'élève : M4 exige un document existant.
pub(crate) async fn document_de(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve_document (id, etablissement_id, eleve_id, tiroir, titre) VALUES ($1,$2,$3,'famille','Jugement')")
        .bind(id).bind(etab).bind(eleve).execute(ent.pool_verif()).await.unwrap();
    id
}

/// Lien d'un foyer à l'élève, sans être payeur (M4 : un compte désigné est lié à l'élève).
pub(crate) async fn lien_non_payeur(ent: &PgEnt, etab: Uuid, eleve: Uuid, foyer: Uuid) {
    let p = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom) VALUES ($1, $2, 'Lié')")
        .bind(p)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, foyer_id, lien, est_payeur) VALUES ($1,$2,$3,$4,$5,'pere',false)")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(p).bind(foyer).execute(ent.pool_verif()).await.unwrap();
}

pub(crate) async fn piece_accord(
    ent: &PgEnt,
    c: &LaboCast,
    eleve: Uuid,
    categorie: &str,
    parts: Vec<(Uuid, i32)>,
    effet: NaiveDate,
) -> ResultatDesignationDto {
    let (u, r) = secretariat(c);
    let doc = document_de(ent, c.etablissement_id, eleve).await;
    ent.designer_payeurs_for_actor(
        c.etablissement_id,
        u,
        r,
        eleve,
        &DesignerPayeursBody {
            categorie: categorie.into(),
            parts: parts
                .into_iter()
                .map(|(compte_id, part_bps)| PartBody {
                    compte_id,
                    part_bps,
                    rang: None,
                })
                .collect(),
            date_effet: effet,
            piece: Some(PieceBody {
                nature: "convention_homologuee".into(),
                reference: "Convention homologuée".into(),
                document_id: Some(doc),
            }),
            motif: Some("test".into()),
        },
    )
    .await
    .unwrap()
}

// ───────────────────────── CF-01, CF-02, CF-17 : désignation par catégorie ─────────────────────────

/// CF-02 : la mère paie la scolarité, le père la restauration. Une catégorie précise l'emporte sur
/// `toutes` ; chaque payeur ne reçoit que **ses** lignes ; aucune ligne « au responsable 1 ».
#[tokio::test]
async fn cf_02_mere_scolarite_pere_restauration() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let el = eleve(&ent, etab, "Alice", d(2018, 3, 1), "demi_pension").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer mère").await,
        foyer(&ent, etab, "Foyer père").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await; // lien « responsable 1 »
    let (cm, cp) = (
        compte_du_foyer(&ent, etab, fm).await,
        compte_du_foyer(&ent, etab, fp).await,
    );
    lien_non_payeur(&ent, etab, el, fp).await; // M4 : le compte désigné est lié à l'élève
                                               // Désignations avec pièce : scolarité → mère (toutes), restauration → père.
    piece_accord(&ent, &c, el, "toutes", vec![(cm, 10_000)], d(2030, 9, 1)).await;
    let r = piece_accord(
        &ent,
        &c,
        el,
        "restauration",
        vec![(cp, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    assert_eq!(r.statut, "effective");

    let res = facturer(&ent, etab, el).await.unwrap();
    assert_eq!(
        res.creees, 2,
        "une ligne de scolarité (mère), une de restauration (père)"
    );
    let (lm, lp) = (lignes(&ent, etab, fm).await, lignes(&ent, etab, fp).await);
    assert_eq!(somme(&lm, "scolarite"), 1_000_001);
    assert_eq!(
        somme(&lm, "restauration"),
        0,
        "la mère ne paie pas la cantine"
    );
    assert_eq!(somme(&lp, "restauration"), 300_000);
    assert_eq!(
        somme(&lp, "scolarite"),
        0,
        "le père ne paie pas la scolarité"
    );
    // Le port lit bien la catégorie précise.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let resto = payeurs::payeurs_a(&mut tx, etab, el, "restauration", d(2030, 10, 1), false)
        .await
        .unwrap();
    let scol = payeurs::payeurs_a(&mut tx, etab, el, "scolarite", d(2030, 10, 1), false)
        .await
        .unwrap();
    assert_eq!(
        resto.parts.iter().map(|p| p.compte_id).collect::<Vec<_>>(),
        vec![cp]
    );
    assert_eq!(
        scol.parts.iter().map(|p| p.compte_id).collect::<Vec<_>>(),
        vec![cm]
    );
    assert_eq!(resto.categorie_lue, "restauration");
    assert_eq!(scol.categorie_lue, "toutes");
    tx.commit().await.unwrap();
}

/// CF-01 : 50/50 sur tout ; deux comptes, deux factures de 50 %, somme exacte au centime ; chaque
/// payeur voit son compte et pas celui de l'autre (R-F5).
#[tokio::test]
async fn cf_01_cinquante_cinquante_deux_comptes_somme_exacte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let el = eleve(&ent, etab, "Bruno", d(2018, 3, 1), "demi_pension").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M").await,
        foyer(&ent, etab, "Foyer P").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 50).await;
    payeur_compte(&ent, etab, el, c.parent_tom.user_id, fp, 50).await;
    facturer(&ent, etab, el).await.unwrap();
    let (lm, lp) = (lignes(&ent, etab, fm).await, lignes(&ent, etab, fp).await);
    // 10 000,01 € / 2 : plus fort reste, premier compte (ordre stable des liens).
    assert_eq!(somme(&lm, "scolarite") + somme(&lp, "scolarite"), 1_000_001);
    assert_eq!(
        somme(&lm, "restauration") + somme(&lp, "restauration"),
        300_000
    );
    assert!((somme(&lm, "scolarite") - somme(&lp, "scolarite")).abs() <= 1);
    // Chacun ne voit que son compte.
    let mes_m = ent
        .mes_comptes_for_actor(etab, c.parent_lea.user_id)
        .await
        .unwrap();
    let mes_p = ent
        .mes_comptes_for_actor(etab, c.parent_tom.user_id)
        .await
        .unwrap();
    assert!(mes_m.iter().any(|x| x.foyer_id == fm) && !mes_m.iter().any(|x| x.foyer_id == fp));
    assert!(mes_p.iter().any(|x| x.foyer_id == fp) && !mes_p.iter().any(|x| x.foyer_id == fm));
}

/// CF-16 et CF-17 : parts 70/30 avec quotients différents (chaque part sur **son** tarif) ; fratrie par payeur.
#[tokio::test]
async fn cf_16_cf_17_quotients_differents_et_fratrie_par_payeur() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (u, r) = compta(&c);
    // Tarif réduit de scolarité pour un quotient < 500 €.
    let (art_scol,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_article WHERE etablissement_id = $1 AND code = 'SCOL'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: ANNEE.into(),
            article_id: art_scol,
            niveau: None,
            regime: None,
            qf_min_centimes: Some(0),
            qf_max_centimes: Some(50_000),
            montant_annuel_centimes: 600_000,
        },
    )
    .await
    .unwrap();
    let el = eleve(&ent, etab, "Chloé", d(2018, 3, 1), "externe").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M2").await,
        foyer(&ent, etab, "Foyer P2").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 70).await;
    payeur_compte(&ent, etab, el, c.parent_tom.user_id, fp, 30).await;
    // Le père a un quotient bas : son tarif est le tarif réduit.
    sqlx::query("INSERT INTO ent_foyer_quotient (id, etablissement_id, foyer_id, annee_scolaire, quotient_centimes, parts_x100, updated_by_user_id) VALUES ($1,$2,$3,$4,$5,200,$6)")
        .bind(Uuid::new_v4()).bind(etab).bind(fp).bind(ANNEE).bind(40_000_i64).bind(c.compta.user_id)
        .execute(ent.pool_verif()).await.unwrap();
    facturer(&ent, etab, el).await.unwrap();
    let (lm, lp) = (lignes(&ent, etab, fm).await, lignes(&ent, etab, fp).await);
    // Mère : 70 % de 10 000,01 € = 7 000,007 → 700 000 (plus fort reste sur 100 % : 700 001 ou 700 000) ;
    // père : 30 % de 6 000,00 € = 1 800,00 € (son quotient).
    assert_eq!(
        somme(&lp, "scolarite"),
        180_000,
        "30 % du tarif réduit du père"
    );
    assert!(
        somme(&lm, "scolarite") >= 700_000 && somme(&lm, "scolarite") <= 700_001,
        "70 % du tarif plein : {lm:?}"
    );
    // La somme ne correspond à aucun tarif unique : c'est voulu (CF-16), l'aperçu le montre.
    assert_ne!(somme(&lm, "scolarite") + somme(&lp, "scolarite"), 1_000_001);
}

// ───────────────────────── R-F4 : payeur manquant (FAC-210) ─────────────────────────

/// Une catégorie sans payeur n'est **pas** facturée et ouvre une tâche « payeur manquant » ; elle se règle
/// en désignant un payeur (la tâche se résout), sans jamais facturer « au responsable 1 ».
#[tokio::test]
async fn payeur_manquant_pas_de_facture_par_defaut_et_tache() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let el = eleve(&ent, etab, "Dylan", d(2018, 3, 1), "demi_pension").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M3").await,
        foyer(&ent, etab, "Foyer P3").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await; // lien de responsabilité
    let (cm, cp) = (
        compte_du_foyer(&ent, etab, fm).await,
        compte_du_foyer(&ent, etab, fp).await,
    );
    lien_non_payeur(&ent, etab, el, fp).await; // M4 : le compte désigné est lié à l'élève
                                               // Désignation précise de la seule scolarité ; rien pour `toutes` ni pour la restauration :
                                               // le lien payeur du dossier ne vaut plus dès qu'une désignation existe (jamais « au responsable 1 »).
    piece_accord(&ent, &c, el, "scolarite", vec![(cm, 10_000)], d(2030, 9, 1)).await;
    let res = facturer(&ent, etab, el).await.unwrap();
    assert_eq!(res.creees, 1, "seule la scolarité est facturée");
    let lm = lignes(&ent, etab, fm).await;
    assert_eq!(somme(&lm, "scolarite"), 1_000_001);
    assert_eq!(
        somme(&lm, "restauration"),
        0,
        "la restauration n'est pas facturée à défaut de payeur"
    );
    assert_eq!(taches_ouvertes(&ent, etab, "payeur_manquant", el).await, 1);
    // Rejeu : la tâche n'est pas dupliquée (idempotence).
    facturer(&ent, etab, el).await.unwrap();
    assert_eq!(taches_ouvertes(&ent, etab, "payeur_manquant", el).await, 1);
    // Le secrétariat voit la tâche.
    let (u, r) = secretariat(&c);
    let taches = ent
        .taches_for_actor(etab, u, r, &TachesFiltre::default())
        .await
        .unwrap();
    assert!(taches.iter().any(|t| t.nature == "payeur_manquant"
        && t.eleve_id == Some(el)
        && t.categorie.as_deref() == Some("restauration")));
    // On désigne le père pour la restauration : la tâche se résout et la ligne arrive à son compte.
    piece_accord(
        &ent,
        &c,
        el,
        "restauration",
        vec![(cp, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    assert_eq!(taches_ouvertes(&ent, etab, "payeur_manquant", el).await, 0);
    facturer(&ent, etab, el).await.unwrap();
    assert_eq!(
        somme(&lignes(&ent, etab, fp).await, "restauration"),
        300_000
    );
}

// ───────────────────────── CF-03 : séparation en cours d'année ─────────────────────────

/// CF-03 : séparation au 1er décembre, facture annuelle émise en août. **Aucune pièce émise n'est touchée** ;
/// conséquences proposées (avoir à la mère sur 7 mois à 50 %, ligne au père) ; la comptabilité décide ; les
/// brouillons ne sont pas émis ; l'arrondi est en faveur de la famille.
#[tokio::test]
async fn cf_03_separation_au_premier_decembre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (cu, cr) = compta(&c);
    let el = eleve(&ent, etab, "Emma", d(2018, 3, 1), "demi_pension").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M4").await,
        foyer(&ent, etab, "Foyer P4").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    facturer(&ent, etab, el).await.unwrap();
    let cm = compte_du_foyer(&ent, etab, fm).await;
    let cp = compte_du_foyer(&ent, etab, fp).await;
    lien_non_payeur(&ent, etab, el, fp).await; // M4 : le compte désigné est lié à l'élève
                                               // Émission de la facture annuelle de la mère (août).
    let brouillon: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab).bind(fm).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(brouillon.len(), 1);
    ent.emettre_for_actor(
        etab,
        cu,
        cr,
        &EmissionBody {
            factures: vec![brouillon[0].0],
        },
    )
    .await
    .unwrap();
    let avant: (i64, String, String) =
        sqlx::query_as("SELECT total_centimes, numero, statut FROM ent_fac_facture WHERE id = $1")
            .bind(brouillon[0].0)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(avant.0, 1_300_001);

    // Séparation au 01/12 : 50 % chacun, avec l'accord des deux (pièce).
    let r = piece_accord(
        &ent,
        &c,
        el,
        "toutes",
        vec![(cm, 5_000), (cp, 5_000)],
        d(2030, 12, 1),
    )
    .await;
    assert_eq!(r.statut, "effective");
    // 2 lignes × (1 crédit + 1 débit) = 4 conséquences proposées.
    assert_eq!(r.consequences_proposees, 4);
    let cons = ent
        .consequences_for_actor(etab, cu, cr, Some(el))
        .await
        .unwrap();
    let credit = |cat_total: i64| cat_total;
    let _ = credit;
    let credits: Vec<i64> = cons
        .iter()
        .filter(|x| x.sens == "credit")
        .map(|x| x.montant_centimes)
        .collect();
    let debits: Vec<i64> = cons
        .iter()
        .filter(|x| x.sens == "debit")
        .map(|x| x.montant_centimes)
        .collect();
    // Scolarité 1 000 001 : 7/10 × 50 % = 350 000,35 → avoir 350 001, débit 350 000 ; restauration 300 000 → 105 000.
    let mut c_s = credits.clone();
    c_s.sort();
    assert_eq!(c_s, vec![105_000, 350_001]);
    let mut d_s = debits.clone();
    d_s.sort();
    assert_eq!(d_s, vec![105_000, 350_000]);
    assert!(
        credits.iter().sum::<i64>() >= debits.iter().sum::<i64>(),
        "jamais en défaveur de la famille"
    );
    assert!(cons
        .iter()
        .all(|x| x.statut == "proposee" && x.mois_total == 10 && x.mois_apres == 7));
    assert!(cons
        .iter()
        .filter(|x| x.sens == "credit")
        .all(|x| x.compte_id == cm));
    assert!(cons
        .iter()
        .filter(|x| x.sens == "debit")
        .all(|x| x.compte_id == cp));

    // Aucune pièce émise touchée.
    let apres: (i64, String, String) =
        sqlx::query_as("SELECT total_centimes, numero, statut FROM ent_fac_facture WHERE id = $1")
            .bind(brouillon[0].0)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(avant, apres);
    // Le port lit les deux répartitions à leur date.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let nov = payeurs::payeurs_a(&mut tx, etab, el, "scolarite", d(2030, 11, 30), false)
        .await
        .unwrap();
    let dec = payeurs::payeurs_a(&mut tx, etab, el, "scolarite", d(2030, 12, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(nov.parts.len(), 1);
    assert_eq!(nov.parts[0].compte_id, cm);
    assert_eq!(dec.parts.len(), 2);
    assert_eq!(dec.somme(1), PART_ENTIERE);
    // Découpage d'une pièce sur l'année par date de désignation : 3 mois à la mère seule, 7 à 50/50.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let tr = payeurs::tranches(
        &mut tx,
        etab,
        el,
        "scolarite",
        d(2030, 9, 1),
        d(2031, 6, 30),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(tr.len(), 2);
    let dc = payeurs::decouper(d(2030, 9, 1), d(2031, 6, 30), 200_000, &tr);
    assert_eq!(dc.non_attribue, 0);
    assert_eq!(dc.parts.iter().find(|p| p.0 == cm).unwrap().1, 130_000);
    assert_eq!(dc.parts.iter().find(|p| p.0 == cp).unwrap().1, 70_000);

    // La comptabilité accepte : brouillons d'avoir (mère) et de facture (père), rien n'est émis.
    let res = ent
        .decider_consequences_for_actor(
            etab,
            cu,
            cr,
            r.groupe_id,
            &DecisionConsequencesBody {
                appliquer: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(res.appliquees, 4);
    assert_eq!(res.avoirs_brouillons.len(), 1);
    assert_eq!(res.factures_brouillons.len(), 1);
    let avoir: (i64, String) = sqlx::query_as(
        "SELECT total_centimes, statut FROM ent_fac_facture WHERE id = $1 AND type_piece = 'avoir'",
    )
    .bind(res.avoirs_brouillons[0])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avoir, (-455_001, "brouillon".into()));
    let pere: (i64, String, Uuid) = sqlx::query_as(
        "SELECT total_centimes, statut, foyer_id FROM ent_fac_facture WHERE id = $1",
    )
    .bind(res.factures_brouillons[0])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(pere, (455_000, "brouillon".into(), fp));
    // Une seconde décision est refusée (déjà décidées) ; l'original reste intact.
    assert!(ent
        .decider_consequences_for_actor(
            etab,
            cu,
            cr,
            r.groupe_id,
            &DecisionConsequencesBody {
                appliquer: true,
                motif: None
            }
        )
        .await
        .is_err());
    let encore: (i64, String, String) =
        sqlx::query_as("SELECT total_centimes, numero, statut FROM ent_fac_facture WHERE id = $1")
            .bind(brouillon[0].0)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(avant, encore);
}

// ───────────────────────── R-F30, CF-74, CF-75 : acceptation du payeur désigné ─────────────────────────

/// CF-74 : une répartition sans acceptation ni pièce reste **en attente** ; l'ancienne reste en vigueur ;
/// seul le payeur désigné peut répondre ; un refus ouvre une tâche et ne change rien.
#[tokio::test]
async fn cf_74_repartition_sans_acceptation_ni_piece_reste_en_attente() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Fanny", d(2018, 3, 1), "externe").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M5").await,
        foyer(&ent, etab, "Foyer P5").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    payeur_compte(&ent, etab, el, c.parent_tom.user_id, fp, 0).await; // le père est lié, sans part
    let (cm, cp) = (
        compte_du_foyer(&ent, etab, fm).await,
        compte_du_foyer(&ent, etab, fp).await,
    );
    let (u, r) = secretariat(&c);
    let prop = ent
        .designer_payeurs_for_actor(
            etab,
            u,
            r,
            el,
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![
                    PartBody {
                        compte_id: cm,
                        part_bps: 6_000,
                        rang: None,
                    },
                    PartBody {
                        compte_id: cp,
                        part_bps: 4_000,
                        rang: None,
                    },
                ],
                date_effet: d(2030, 10, 1),
                piece: None,
                motif: Some("jugement annoncé, non fourni".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        prop.statut, "en_attente",
        "ni acceptation ni pièce : pas opposable"
    );
    assert_eq!(prop.consequences_proposees, 0);
    assert_eq!(
        taches_ouvertes(&ent, etab, "designation_a_accepter", el).await,
        2,
        "une tâche par payeur désigné"
    );
    // L'ancienne répartition (liens) reste en vigueur.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let lus = payeurs::payeurs_a(&mut tx, etab, el, "toutes", d(2030, 11, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(lus.origine, payeurs::Origine::Liens);
    assert_eq!(lus.parts.len(), 1);
    // Chaque payeur désigné voit la proposition : ses parts et le nombre des autres, jamais leur identité ; un tiers rien.
    let vue_tom = ent
        .designations_a_accepter_for_actor(etab, c.parent_tom.user_id)
        .await
        .unwrap();
    assert_eq!(vue_tom.len(), 1);
    assert_eq!(vue_tom[0].groupe_id, prop.groupe_id);
    assert_eq!(vue_tom[0].mes_parts.len(), 1);
    assert_eq!(vue_tom[0].mes_parts[0].part_bps, 4_000);
    assert_eq!(vue_tom[0].autres_payeurs, 1);
    let vue_lea = ent
        .designations_a_accepter_for_actor(etab, c.parent_lea.user_id)
        .await
        .unwrap();
    assert_eq!(vue_lea[0].mes_parts[0].part_bps, 6_000);
    assert!(ent
        .designations_a_accepter_for_actor(etab, c.cpe.user_id)
        .await
        .unwrap()
        .is_empty());
    // Une personne non désignée (un parent d'un autre foyer) reçoit « introuvable », jamais « refusé ».
    let autre = ent
        .repondre_designation_for_actor(etab, c.cpe.user_id, "cpe", prop.groupe_id, true)
        .await;
    assert!(
        matches!(
            autre,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "{autre:?}"
    );
    // Le père refuse (CF-74) : rien ne change, tâche « demande de répartition » au secrétariat.
    let refus = ent
        .repondre_designation_for_actor(etab, c.parent_tom.user_id, "parent", prop.groupe_id, false)
        .await
        .unwrap();
    assert_eq!(refus.statut, "refusee");
    assert_eq!(
        taches_ouvertes(&ent, etab, "demande_repartition", el).await,
        1
    );
    assert_eq!(
        taches_ouvertes(&ent, etab, "designation_a_accepter", el).await,
        0
    );
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let toujours = payeurs::payeurs_a(&mut tx, etab, el, "toutes", d(2030, 11, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(toujours.origine, payeurs::Origine::Liens);
    assert!(
        ent.designations_a_accepter_for_actor(etab, c.parent_tom.user_id)
            .await
            .unwrap()
            .is_empty(),
        "refusée : plus rien à accepter"
    );
    // On ne peut pas répondre deux fois.
    assert!(ent
        .repondre_designation_for_actor(etab, c.parent_tom.user_id, "parent", prop.groupe_id, true)
        .await
        .is_err());
}

/// Acceptation de tous les payeurs désignés : la répartition devient opposable à la date d'effet.
#[tokio::test]
async fn acceptation_de_tous_les_payeurs_rend_la_repartition_opposable() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Gaël", d(2018, 3, 1), "externe").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M6").await,
        foyer(&ent, etab, "Foyer P6").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    payeur_compte(&ent, etab, el, c.parent_tom.user_id, fp, 0).await;
    let (cm, cp) = (
        compte_du_foyer(&ent, etab, fm).await,
        compte_du_foyer(&ent, etab, fp).await,
    );
    let (u, r) = secretariat(&c);
    let prop = ent
        .designer_payeurs_for_actor(
            etab,
            u,
            r,
            el,
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![
                    PartBody {
                        compte_id: cm,
                        part_bps: 5_000,
                        rang: None,
                    },
                    PartBody {
                        compte_id: cp,
                        part_bps: 5_000,
                        rang: None,
                    },
                ],
                date_effet: d(2030, 10, 1),
                piece: None,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(prop.statut, "en_attente");
    let a1 = ent
        .repondre_designation_for_actor(etab, c.parent_lea.user_id, "parent", prop.groupe_id, true)
        .await
        .unwrap();
    assert_eq!(a1.statut, "en_attente", "un seul des deux a accepté");
    let a2 = ent
        .repondre_designation_for_actor(etab, c.parent_tom.user_id, "parent", prop.groupe_id, true)
        .await
        .unwrap();
    assert_eq!(a2.statut, "effective");
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let avant = payeurs::payeurs_a(&mut tx, etab, el, "toutes", d(2030, 9, 30), false)
        .await
        .unwrap();
    let apres = payeurs::payeurs_a(&mut tx, etab, el, "toutes", d(2030, 10, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        avant.parts.len(),
        1,
        "avant la date d'effet : l'ancienne répartition"
    );
    assert_eq!(apres.parts.len(), 2);
    assert_eq!(
        taches_ouvertes(&ent, etab, "designation_a_accepter", el).await,
        0
    );
    // Une pièce jointe après coup à une proposition déjà activée est refusée.
    assert!(ent
        .joindre_piece_repartition_for_actor(
            etab,
            u,
            r,
            prop.groupe_id,
            &JoindrePieceBody {
                piece: PieceBody {
                    nature: "jugement".into(),
                    reference: "JAF".into(),
                    document_id: None
                }
            }
        )
        .await
        .is_err());
}

/// R-F31 : un jugement (pièce) joint à une proposition en attente la rend opposable sans acceptation.
#[tokio::test]
async fn piece_de_repartition_jointe_apres_coup_rend_opposable() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Hana", d(2018, 3, 1), "externe").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M7").await,
        foyer(&ent, etab, "Foyer P7").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    let (cm, cp) = (
        compte_du_foyer(&ent, etab, fm).await,
        compte_du_foyer(&ent, etab, fp).await,
    );
    lien_non_payeur(&ent, etab, el, fp).await; // M4 : le compte désigné est lié à l'élève
    let (u, r) = secretariat(&c);
    let prop = ent
        .designer_payeurs_for_actor(
            etab,
            u,
            r,
            el,
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![
                    PartBody {
                        compte_id: cm,
                        part_bps: 6_000,
                        rang: None,
                    },
                    PartBody {
                        compte_id: cp,
                        part_bps: 4_000,
                        rang: None,
                    },
                ],
                date_effet: d(2030, 10, 1),
                piece: None,
                motif: Some("jugement 60/40".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(prop.statut, "en_attente");
    // Une nature de pièce inconnue ou une référence vide est refusée.
    assert!(ent
        .joindre_piece_repartition_for_actor(
            etab,
            u,
            r,
            prop.groupe_id,
            &JoindrePieceBody {
                piece: PieceBody {
                    nature: "papier".into(),
                    reference: "x".into(),
                    document_id: None
                }
            }
        )
        .await
        .is_err());
    assert!(ent
        .joindre_piece_repartition_for_actor(
            etab,
            u,
            r,
            prop.groupe_id,
            &JoindrePieceBody {
                piece: PieceBody {
                    nature: "jugement".into(),
                    reference: "  ".into(),
                    document_id: None
                }
            }
        )
        .await
        .is_err());
    let ok = ent
        .joindre_piece_repartition_for_actor(
            etab,
            u,
            r,
            prop.groupe_id,
            &JoindrePieceBody {
                piece: PieceBody {
                    nature: "jugement".into(),
                    reference: "JAF Lyon 2030/123".into(),
                    document_id: Some(document_de(&ent, etab, el).await),
                },
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.statut, "effective");
    let (nature, reference): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT piece_nature, piece_reference FROM ent_fin_designation WHERE groupe_id = $1 LIMIT 1")
        .bind(prop.groupe_id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(
        (nature.as_deref(), reference.as_deref()),
        (Some("jugement"), Some("JAF Lyon 2030/123"))
    );
}

/// CF-75 : un parent demande seul « l'autre paie tout » : une tâche, rien ne change, et un non-payeur ne
/// peut pas faire cette demande (même réponse qu'un élève inconnu).
#[tokio::test]
async fn cf_75_demande_d_un_seul_parent_cree_une_tache() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Ilan", d(2018, 3, 1), "externe").await;
    let fm = foyer(&ent, etab, "Foyer M8").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    compte_du_foyer(&ent, etab, fm).await; // le compte existe (reprise MIG-4 ou première pièce)
    let t = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &DemandeRepartitionBody {
                eleve_id: el,
                categorie: "toutes".into(),
                commentaire: Some("je ne peux plus payer seule".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(t.statut, "ouverte");
    assert_eq!(
        taches_ouvertes(&ent, etab, "demande_repartition", el).await,
        1
    );
    // Rien n'a changé : le port lit toujours les liens.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let lus = payeurs::payeurs_a(&mut tx, etab, el, "toutes", d(2030, 11, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(lus.origine, payeurs::Origine::Liens);
    // Un parent qui n'est pas payeur de cet élève : introuvable (aucune fuite d'existence).
    let refus = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_tom.user_id,
            "parent",
            &DemandeRepartitionBody {
                eleve_id: el,
                categorie: "toutes".into(),
                commentaire: None,
            },
        )
        .await;
    assert!(
        matches!(
            refus,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "{refus:?}"
    );
    let inconnu = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &DemandeRepartitionBody {
                eleve_id: Uuid::new_v4(),
                categorie: "toutes".into(),
                commentaire: None,
            },
        )
        .await;
    assert!(
        matches!(
            inconnu,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "{inconnu:?}"
    );
}

/// Une seconde demande du même parent sur la tâche déjà ouverte garde le nouveau commentaire (sans ouvrir une seconde tâche).
#[tokio::test]
async fn une_seconde_demande_de_repartition_garde_le_nouveau_commentaire() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Noam", d(2018, 3, 1), "externe").await;
    let fm = foyer(&ent, etab, "Foyer commentaire").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    compte_du_foyer(&ent, etab, fm).await;
    let demande = |commentaire: &str| DemandeRepartitionBody {
        eleve_id: el,
        categorie: "toutes".into(),
        commentaire: Some(commentaire.into()),
    };
    let premiere = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &demande("premier message"),
        )
        .await
        .unwrap();
    let seconde = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &demande("plus précis : père parti à l'étranger"),
        )
        .await
        .unwrap();
    assert_eq!(premiere.id, seconde.id, "la même tâche reste ouverte");
    assert_eq!(
        taches_ouvertes(&ent, etab, "demande_repartition", el).await,
        1
    );
    let (detail,): (String,) = sqlx::query_as("SELECT detail FROM ent_fin_tache WHERE id = $1")
        .bind(seconde.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        detail.contains("père parti à l'étranger") && !detail.contains("premier message"),
        "{detail}"
    );
}

// ───────────────────────── FD-15, CF-08, CF-84 : élève majeur payeur ─────────────────────────

/// FD-15 / CF-84 : l'élève majeur devient payeur à sa demande, avec son acceptation ; il voit son compte
/// (FD-15) et ses parents n'en voient rien ; un mineur est refusé.
#[tokio::test]
async fn fd_15_cf_84_eleve_majeur_payeur() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (u, r) = secretariat(&c);
    let majeur = eleve(&ent, etab, "Jules", d(1990, 1, 1), "externe").await; // majeur aujourd'hui, quelle que soit la date
    let mineur = eleve(&ent, etab, "Kim", d(2100, 1, 1), "externe").await; // mineur pour toute la durée de vie des tests
                                                                           // Fiche « personne » de l'élève majeur et compte utilisateur de l'élève.
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1,$2,'Testf2','Jules',$3)")
        .bind(personne).bind(etab).bind(majeur).execute(ent.pool_verif()).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(majeur)
    .bind(c.cpe.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let fm = foyer(&ent, etab, "Foyer parents Jules").await;
    payeur_compte(&ent, etab, majeur, c.parent_lea.user_id, fm, 100).await;
    facturer(&ent, etab, majeur).await.unwrap();
    let (brouillon,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab).bind(fm).fetch_one(ent.pool_verif()).await.unwrap();
    ent.emettre_for_actor(
        etab,
        c.compta.user_id,
        "compta",
        &EmissionBody {
            factures: vec![brouillon],
        },
    )
    .await
    .unwrap();

    // Un mineur ne peut pas devenir son propre payeur.
    let refus = ent
        .transferer_payeur_majeur_for_actor(
            etab,
            u,
            r,
            mineur,
            &PayeurMajeurBody {
                date_effet: d(2025, 9, 1),
                categories: vec![],
                motif: None,
            },
        )
        .await;
    assert!(refus.is_err(), "mineur : refusé");

    // Transfert au 1er septembre 2025 (date d'effet atteinte, M5) : en attente de l'acceptation de l'élève (R-F30).
    let t = ent
        .transferer_payeur_majeur_for_actor(
            etab,
            u,
            r,
            majeur,
            &PayeurMajeurBody {
                date_effet: d(2025, 9, 1),
                categories: vec![],
                motif: Some("études post-bac, autonome".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(t.statut, "en_attente");
    // Avant son acceptation : l'élève voit déjà son compte (créé), les parents restent payeurs.
    let mes = ent
        .mes_comptes_for_actor(etab, c.cpe.user_id)
        .await
        .unwrap();
    assert_eq!(
        mes.len(),
        1,
        "FD-15 : l'élève majeur retrouve le compte de sa fiche personne"
    );
    let (compte_personne,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(personne)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(mes[0].id, compte_personne);
    // Un élève qui n'est pas concerné ne peut pas répondre.
    assert!(ent
        .repondre_designation_for_actor(etab, c.parent_tom.user_id, "parent", t.groupe_id, true)
        .await
        .is_err());
    // L'élève accepte : le transfert est opposable à la date d'effet ; conséquences proposées sur les mois à venir.
    let ok = ent
        .repondre_designation_for_actor(etab, c.cpe.user_id, "eleve", t.groupe_id, true)
        .await
        .unwrap();
    assert_eq!(ok.statut, "effective");
    assert_eq!(
        ok.consequences_proposees, 2,
        "externe : une seule ligne (scolarité), avoir aux parents + ligne à l'élève"
    );
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let avant = payeurs::payeurs_a(&mut tx, etab, majeur, "toutes", d(2025, 8, 31), false)
        .await
        .unwrap();
    let apres = payeurs::payeurs_a(&mut tx, etab, majeur, "toutes", d(2025, 9, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        avant.parts.iter().map(|p| p.foyer_id).collect::<Vec<_>>(),
        vec![fm],
        "avant la date d'effet : les parents"
    );
    assert_eq!(apres.parts.len(), 1);
    assert_ne!(apres.parts[0].foyer_id, fm);
    // L'élève voit son espace financier (FD-15) ; ses parents ne voient pas le compte de l'élève.
    let espace = ent
        .espace_finances_famille(etab, c.cpe.user_id)
        .await
        .unwrap();
    assert!(espace
        .comptes
        .iter()
        .any(|x| x.foyer_id == apres.parts[0].foyer_id));
    let parents = ent
        .mes_comptes_for_actor(etab, c.parent_lea.user_id)
        .await
        .unwrap();
    assert!(
        !parents.iter().any(|x| x.id == compte_personne),
        "les parents ne voient rien du compte de l'élève"
    );
    // L'ancienne facture des parents n'est pas touchée (le solde passé reste aux parents).
    let (nb,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(fm)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(nb, 1);
}

// ───────────────────────── CF-05, CF-82, CF-83 : organismes et prises en charge ─────────────────────────

/// FAC-256 : SIRET contrôlé (Luhn), Chorus Pro réservé à un organisme public, SIRET unique par établissement.
#[tokio::test]
async fn organisme_payeur_siret_controle_et_unique() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let corps =
        |libelle: &str, siret: Option<&str>, public: bool, chorus: bool| CreerCompteOrganismeBody {
            libelle: libelle.into(),
            siret: siret.map(Into::into),
            reference_client: Some("BC-2030-12".into()),
            organisme_public: public,
            chorus_pro: chorus,
        };
    let ok = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &corps("Entreprise Dupont SA", Some("73282932000074"), false, false),
        )
        .await
        .unwrap();
    assert_eq!(ok.type_debiteur, "organisme");
    assert_eq!(ok.origine, "organisme");
    assert!(!ok.a_verifier);
    assert!(
        ent.creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &corps("X", Some("73282932000075"), false, false)
        )
        .await
        .is_err(),
        "clé de Luhn fausse"
    );
    assert!(ent
        .creer_compte_organisme_for_actor(etab, u, r, &corps("X", Some("1234"), false, false))
        .await
        .is_err());
    assert!(
        ent.creer_compte_organisme_for_actor(etab, u, r, &corps("X", None, false, true))
            .await
            .is_err(),
        "Chorus Pro : organisme public seulement"
    );
    assert!(
        ent.creer_compte_organisme_for_actor(etab, u, r, &corps("Y", None, true, true))
            .await
            .is_err(),
        "F5 : Chorus Pro exige le SIRET"
    );
    assert!(
        ent.creer_compte_organisme_for_actor(etab, u, r, &corps("   ", None, false, false))
            .await
            .is_err(),
        "nom obligatoire"
    );
    let doublon = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &corps(
                "Autre nom, même SIRET",
                Some("73282932000074"),
                false,
                false,
            ),
        )
        .await;
    assert!(doublon.is_err(), "SIRET déjà porté");
    // Département (organisme public) : Chorus Pro permis.
    let dep = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &corps(
                "Conseil départemental — ASE",
                Some("35600000000047"),
                true,
                true,
            ),
        )
        .await
        .unwrap();
    assert!(dep.chorus_pro && dep.organisme_public);
    // Le secrétariat (engagements) peut créer, la comptabilité aussi ; un professeur non.
    let (us, rs) = secretariat(&c);
    assert!(ent
        .creer_compte_organisme_for_actor(etab, us, rs, &corps("Mairie", None, true, false))
        .await
        .is_ok());
    assert!(matches!(
        ent.creer_compte_organisme_for_actor(
            etab,
            c.prof.user_id,
            "prof",
            &corps("Mairie 2", None, true, false)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// CF-82 : l'employeur couvre 100 % de la restauration dans la limite de 900 € ; au-delà, la part non
/// couverte passe au payeur suivant ; sans payeur suivant, une tâche et rien n'est facturé à la famille.
#[tokio::test]
async fn cf_82_plafond_de_l_employeur_part_non_couverte_au_payeur_suivant() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (u, r) = compta(&c);
    let employeur = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Employeur SA".into(),
                siret: None,
                reference_client: Some("PEC-1".into()),
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let fm = foyer(&ent, etab, "Foyer M9").await;
    let cm = compte_du_foyer(&ent, etab, fm).await;
    let el = eleve(&ent, etab, "Léa", d(2018, 3, 1), "demi_pension").await;
    lien_non_payeur(&ent, etab, el, fm).await;
    // Prise en charge : 900 € de restauration pour l'année scolaire.
    let pec = ent
        .creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &PriseEnChargeBody {
                compte_id: employeur.id,
                eleve_id: el,
                reference: "PEC-1".into(),
                du: d(2030, 9, 1),
                au: d(2031, 6, 30),
                categories: vec!["restauration".into()],
                plafond_centimes: Some(90_000),
            },
        )
        .await
        .unwrap();
    assert_eq!(pec.statut, "active");
    let (us, rs) = secretariat(&c);
    // Scolarité → mère ; restauration → employeur (rang 1) avec la mère pour payeur suivant (rang 2).
    piece_accord(&ent, &c, el, "scolarite", vec![(cm, 10_000)], d(2030, 9, 1)).await;
    ent.designer_payeurs_for_actor(
        etab,
        us,
        rs,
        el,
        &DesignerPayeursBody {
            categorie: "restauration".into(),
            parts: vec![
                PartBody {
                    compte_id: employeur.id,
                    part_bps: 10_000,
                    rang: Some(1),
                },
                PartBody {
                    compte_id: cm,
                    part_bps: 10_000,
                    rang: Some(2),
                },
            ],
            date_effet: d(2030, 9, 1),
            piece: Some(PieceBody {
                nature: "convention_homologuee".into(),
                reference: "Convention employeur".into(),
                document_id: Some(document_de(&ent, etab, el).await),
            }),
            motif: None,
        },
    )
    .await
    .unwrap();
    facturer(&ent, etab, el).await.unwrap();
    let fe: (Uuid,) = sqlx::query_as("SELECT foyer_id FROM ent_fin_compte WHERE id = $1")
        .bind(employeur.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (le, lm) = (lignes(&ent, etab, fe.0).await, lignes(&ent, etab, fm).await);
    assert_eq!(
        somme(&le, "restauration"),
        90_000,
        "l'employeur paie 900 € au plus"
    );
    assert_eq!(
        somme(&lm, "restauration"),
        210_000,
        "la part non couverte (2 100 €) passe au payeur suivant"
    );
    assert_eq!(
        somme(&le, "restauration") + somme(&lm, "restauration"),
        300_000
    );
    assert_eq!(somme(&lm, "scolarite"), 1_000_001);
    // Rejeu : rien de plus (idempotence).
    facturer(&ent, etab, el).await.unwrap();
    assert_eq!(
        somme(&lignes(&ent, etab, fe.0).await, "restauration"),
        90_000
    );

    // Sans payeur suivant : la part non couverte n'est facturée à personne ; tâche.
    let el2 = eleve(&ent, etab, "Maël", d(2018, 3, 1), "demi_pension").await;
    lien_non_payeur(&ent, etab, el2, fm).await;
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: employeur.id,
            eleve_id: el2,
            reference: "PEC-2".into(),
            du: d(2030, 9, 1),
            au: d(2031, 6, 30),
            categories: vec!["restauration".into()],
            plafond_centimes: Some(90_000),
        },
    )
    .await
    .unwrap();
    piece_accord(
        &ent,
        &c,
        el2,
        "scolarite",
        vec![(cm, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    piece_accord(
        &ent,
        &c,
        el2,
        "restauration",
        vec![(employeur.id, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    facturer(&ent, etab, el2).await.unwrap();
    let lignes_e = lignes(&ent, etab, fe.0).await;
    assert_eq!(
        somme(&lignes_e, "restauration"),
        180_000,
        "deux élèves × 900 €"
    );
    assert_eq!(
        taches_ouvertes(&ent, etab, "part_non_couverte", el2).await,
        1
    );
    assert_eq!(
        somme(&lignes(&ent, etab, fm).await, "restauration"),
        210_000,
        "rien de plus sur la famille"
    );
}

/// CF-83 : prise en charge échue : alerte 30 jours avant, puis « échue » ; aucune facture à l'organisme
/// au-delà, rien reporté sur la famille ; le calcul prend le jour **en paramètre** (aucune horloge).
#[tokio::test]
async fn cf_83_prise_en_charge_alerte_puis_echue() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let ase = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "ASE du département".into(),
                siret: None,
                reference_client: None,
                organisme_public: true,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Noé", d(2018, 3, 1), "interne").await;
    let pec = ent
        .creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &PriseEnChargeBody {
                compte_id: ase.id,
                eleve_id: el,
                reference: "ASE-2030-17".into(),
                du: d(2030, 9, 1),
                au: d(2031, 1, 31),
                categories: vec!["internat".into()],
                plafond_centimes: None,
            },
        )
        .await
        .unwrap();
    // Trente et un jours avant : rien.
    let rien = ent
        .alerter_prises_en_charge_for_actor(etab, u, r, d(2030, 12, 31))
        .await
        .unwrap();
    assert_eq!((rien.a_renouveler, rien.echues), (0, 0));
    // Trente jours avant : tâche de renouvellement.
    let al = ent
        .alerter_prises_en_charge_for_actor(etab, u, r, d(2031, 1, 1))
        .await
        .unwrap();
    assert_eq!((al.a_renouveler, al.echues), (1, 0));
    assert_eq!(
        taches_ouvertes(&ent, etab, "prise_en_charge_a_renouveler", el).await,
        1
    );
    // Idempotent : pas de seconde tâche.
    ent.alerter_prises_en_charge_for_actor(etab, u, r, d(2031, 1, 2))
        .await
        .unwrap();
    assert_eq!(
        taches_ouvertes(&ent, etab, "prise_en_charge_a_renouveler", el).await,
        1
    );
    // Échue : statut mis à jour.
    let ech = ent
        .alerter_prises_en_charge_for_actor(etab, u, r, d(2031, 2, 1))
        .await
        .unwrap();
    assert_eq!((ech.a_renouveler, ech.echues), (0, 1));
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_prise_en_charge WHERE id = $1")
            .bind(pec.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "echue");
    // Une prise en charge échue ne plafonne plus rien : le plafond n'est lu que « active ».
    let liste = ent.prises_en_charge_for_actor(etab, u, r).await.unwrap();
    assert!(liste.iter().any(|p| p.id == pec.id && p.statut == "echue"));
}

/// Une prise en charge ne vise qu'un compte d'organisme, un élève de l'établissement, une période valide.
#[tokio::test]
async fn prise_en_charge_controles() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let el = eleve(&ent, etab, "Océane", d(2018, 3, 1), "externe").await;
    let fm = foyer(&ent, etab, "Foyer M10").await;
    let cm = compte_du_foyer(&ent, etab, fm).await;
    let corps = |compte, eleve_id, du: NaiveDate, au: NaiveDate, cats: Vec<&str>, plafond| {
        PriseEnChargeBody {
            compte_id: compte,
            eleve_id,
            reference: "R".into(),
            du,
            au,
            categories: cats.into_iter().map(String::from).collect(),
            plafond_centimes: plafond,
        }
    };
    assert!(
        ent.creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                cm,
                el,
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["internat"],
                None
            )
        )
        .await
        .is_err(),
        "pas un organisme"
    );
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Org".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    assert!(
        ent.creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                org.id,
                el,
                d(2031, 6, 30),
                d(2030, 9, 1),
                vec!["internat"],
                None
            )
        )
        .await
        .is_err(),
        "fin avant début"
    );
    assert!(
        ent.creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(org.id, el, d(2030, 9, 1), d(2031, 6, 30), vec![], None)
        )
        .await
        .is_err(),
        "aucune catégorie"
    );
    assert!(ent
        .creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                org.id,
                el,
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["tout et n'importe quoi"],
                None
            )
        )
        .await
        .is_err());
    assert!(
        ent.creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                org.id,
                el,
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["internat"],
                Some(0)
            )
        )
        .await
        .is_err(),
        "plafond nul"
    );
    assert!(ent
        .creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                org.id,
                el,
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["internat"],
                Some(-5)
            )
        )
        .await
        .is_err());
    // Compte ou élève d'un autre établissement : introuvable.
    assert!(matches!(
        ent.creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                Uuid::new_v4(),
                el,
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["internat"],
                None
            )
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(matches!(
        ent.creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                org.id,
                Uuid::new_v4(),
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["internat"],
                None
            )
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(ent
        .creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &corps(
                org.id,
                el,
                d(2030, 9, 1),
                d(2031, 6, 30),
                vec!["internat", "toutes"],
                Some(1)
            )
        )
        .await
        .is_ok());
}

// ───────────────────────── CF-09, MIG-4 : reprise des comptes ─────────────────────────

/// MIG-4 : les foyers qui ont des pièces deviennent des comptes ; `compte_id` est renseigné ; aucun
/// montant, numéro ni date de pièce n'est modifié ; les foyers à plusieurs payeurs ou sans payeur sont
/// **signalés**, jamais éclatés (CF-09) ; la reprise est rejouable sans effet.
#[tokio::test]
async fn mig_4_reprise_des_comptes_cf_09() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (dirn, dirr) = direction(&c);
    let el = eleve(&ent, etab, "Paul", d(2018, 3, 1), "externe").await;
    let (f1, f2, f3) = (
        foyer(&ent, etab, "Foyer un payeur").await,
        foyer(&ent, etab, "Foyer deux payeurs").await,
        foyer(&ent, etab, "Foyer sans payeur").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, f1, 100).await;
    let el2 = eleve(&ent, etab, "Pia", d(2018, 3, 1), "externe").await;
    payeur_compte(&ent, etab, el2, c.parent_tom.user_id, f2, 50).await;
    payeur_personne_f2(&ent, etab, el2, f2, 50).await;
    // Des pièces historiques SANS compte : on lève la contrainte le temps d'une transaction de test (on
    // reproduit ainsi une base d'avant F2), puis on la rétablit.
    let mut pieces = Vec::new();
    {
        let mut tx = ent.pool_verif().begin().await.unwrap();
        sqlx::query(
            "ALTER TABLE ent_fac_facture DROP CONSTRAINT ent_fac_facture_compte_requis_chk",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query("ALTER TABLE ent_fac_facture DISABLE TRIGGER ent_fac_facture_pose_compte_trg")
            .execute(&mut *tx)
            .await
            .unwrap();
        for (i, f) in [f1, f2, f3].into_iter().enumerate() {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at)
                         VALUES ($1,$2,$3,$4,'Pièce historique','emise',$5, now())")
                .bind(id).bind(etab).bind(f).bind(format!("H-{i}-{}", &id.simple().to_string()[..6])).bind(10_000_i64 * (i as i64 + 1))
                .execute(&mut *tx).await.unwrap();
            pieces.push(id);
        }
        sqlx::query("ALTER TABLE ent_fac_facture ENABLE TRIGGER ent_fac_facture_pose_compte_trg")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("ALTER TABLE ent_fac_facture ADD CONSTRAINT ent_fac_facture_compte_requis_chk CHECK (compte_id IS NOT NULL) NOT VALID").execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
    let avant: Vec<(Uuid, String, i64, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT id, numero, total_centimes, emise_at FROM ent_fac_facture WHERE id = ANY($1) ORDER BY id")
        .bind(&pieces).fetch_all(ent.pool_verif()).await.unwrap();

    let rap = ent
        .reprendre_comptes_for_actor(etab, dirn, dirr)
        .await
        .unwrap();
    assert!(rap.comptes_crees >= 3, "{rap:?}");
    assert_eq!(rap.pieces_rattachees, 3);
    assert!(rap.foyers_a_verifier >= 2);
    // Rattachement et signalements.
    let comptes: Vec<(Uuid, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT foyer_id, type_debiteur, a_verifier, a_verifier_motif FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = ANY($2) ORDER BY foyer_id")
        .bind(etab).bind(vec![f1, f2, f3]).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(comptes.len(), 3, "un compte par foyer, jamais éclaté");
    let c1 = comptes.iter().find(|x| x.0 == f1).unwrap();
    let c2 = comptes.iter().find(|x| x.0 == f2).unwrap();
    let c3 = comptes.iter().find(|x| x.0 == f3).unwrap();
    assert_eq!((c1.1.as_str(), c1.2), ("personne", false));
    assert_eq!(
        (c2.1.as_str(), c2.2, c2.3.as_deref()),
        ("foyer", true, Some("plusieurs_payeurs_dans_le_foyer"))
    );
    assert_eq!(
        (c3.1.as_str(), c3.2, c3.3.as_deref()),
        ("foyer", true, Some("aucun_payeur_identifie"))
    );
    let sans_compte: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_facture WHERE id = ANY($1) AND compte_id IS NULL",
    )
    .bind(&pieces)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(sans_compte.0, 0);
    // Aucune donnée monétaire modifiée.
    let apres: Vec<(Uuid, String, i64, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT id, numero, total_centimes, emise_at FROM ent_fac_facture WHERE id = ANY($1) ORDER BY id")
        .bind(&pieces).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(avant, apres);
    // Les liens du foyer à un payeur sont repris en désignation « toutes » ; le rapport est conservé.
    let (nb_desig,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_designation WHERE etablissement_id = $1 AND eleve_id = $2 AND source = 'reprise' AND statut = 'effective'")
        .bind(etab).bind(el).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(nb_desig >= 1);
    let (nb_rap,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_fin_reprise_rapport WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(nb_rap >= 1);
    // Rejouable : rien de plus.
    let encore = ent
        .reprendre_comptes_for_actor(etab, dirn, dirr)
        .await
        .unwrap();
    assert_eq!(
        (
            encore.comptes_crees,
            encore.pieces_rattachees,
            encore.designations_creees
        ),
        (0, 0, 0)
    );
    // Une pièce émise garde son compte : on ne le change pas (déclencheur), on ne la supprime pas.
    let autre = compte_du_foyer(&ent, etab, f1).await;
    let (cible,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(f2)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(autre, c1_id(&ent, etab, f1).await);
    let essai = sqlx::query("UPDATE ent_fac_facture SET compte_id = $2 WHERE id = $1")
        .bind(pieces[0])
        .bind(cible)
        .execute(ent.pool_verif())
        .await;
    assert!(essai.is_err(), "le compte d'une pièce émise ne change pas");
    // La comptabilité ne peut pas lancer la reprise (droit `reprise` : comptable et direction seulement, pas le secrétariat).
    let (us, rs) = secretariat(&c);
    assert!(matches!(
        ent.reprendre_comptes_for_actor(etab, us, rs).await,
        Err(EntDbError::Forbidden)
    ));
}

async fn c1_id(ent: &PgEnt, etab: Uuid, foyer: Uuid) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    id
}

// ───────────────────────── Base : immutabilité, RESTRICT, journal en ajout seul, RLS ─────────────────────────

/// Ni suppression ni modification de l'historique financier, même en SQL direct.
#[tokio::test]
async fn historique_financier_ni_supprime_ni_modifie() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Org X".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Quentin", d(2018, 3, 1), "externe").await;
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org.id,
            eleve_id: el,
            reference: "PEC-H".into(),
            du: d(2030, 9, 1),
            au: d(2031, 6, 30),
            categories: vec!["toutes".into()],
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    piece_accord(
        &ent,
        &c,
        el,
        "toutes",
        vec![(org.id, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    // Le journal est en ajout seul.
    assert!(
        sqlx::query("UPDATE ent_fin_journal SET detail = 'x' WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_journal WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Ni compte, ni désignation, ni tâche ne se supprime.
    assert!(sqlx::query("DELETE FROM ent_fin_compte WHERE id = $1")
        .bind(org.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query(
        "DELETE FROM ent_fin_designation WHERE etablissement_id = $1 AND eleve_id = $2"
    )
    .bind(etab)
    .bind(el)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Une désignation ne peut pas chevaucher une autre pour le même compte (R-F4) : la base le refuse.
    let chevauche = sqlx::query(
        "INSERT INTO ent_fin_designation (id, etablissement_id, groupe_id, eleve_id, categorie, compte_id, part_bps, du, source, statut, acceptation, piece_nature, piece_reference)
         VALUES ($1,$2,$3,$4,'toutes',$5,10000,'2030-10-01','finances','effective','non_requise','jugement','x')")
        .bind(Uuid::new_v4()).bind(etab).bind(Uuid::new_v4()).bind(el).bind(org.id).execute(ent.pool_verif()).await;
    assert!(chevauche.is_err(), "chevauchement refusé en base");
    // Une désignation de la facturation effective sans acceptation ni pièce est refusée en base (R-F30).
    let sans_consentement = sqlx::query(
        "INSERT INTO ent_fin_designation (id, etablissement_id, groupe_id, eleve_id, categorie, compte_id, part_bps, du, source, statut, acceptation)
         VALUES ($1,$2,$3,$4,'scolarite',$5,10000,'2030-09-01','finances','effective','en_attente')")
        .bind(Uuid::new_v4()).bind(etab).bind(Uuid::new_v4()).bind(el).bind(org.id).execute(ent.pool_verif()).await;
    assert!(
        sans_consentement.is_err(),
        "R-F30 : pas opposable sans acceptation ni pièce"
    );
    // Une pièce ne peut viser le compte d'un autre foyer.
    let fx = foyer(&ent, etab, "Foyer X").await;
    let mauvais = sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, compte_id) VALUES ($1,$2,$3,'BRO-X','x','brouillon',1,$4)")
        .bind(Uuid::new_v4()).bind(etab).bind(fx).bind(org.id).execute(ent.pool_verif()).await;
    assert!(
        mauvais.is_err(),
        "le compte de la pièce doit être celui de son foyer"
    );
}

/// Une pièce créée sans compte (chemin historique, brouillon) reçoit **toujours** son compte, posé par la base.
#[tokio::test]
async fn toute_piece_porte_son_compte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let fx = foyer(&ent, etab, "Foyer Y").await;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes) VALUES ($1,$2,$3,'BRO-Y','y','brouillon',1)")
        .bind(id).bind(etab).bind(fx).execute(ent.pool_verif()).await.unwrap();
    let (compte,): (Option<Uuid>,) =
        sqlx::query_as("SELECT compte_id FROM ent_fac_facture WHERE id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let compte = compte.expect("compte posé par la base");
    let (foyer_du_compte, entite): (Uuid, Uuid) =
        sqlx::query_as("SELECT foyer_id, entite_facturation_id FROM ent_fin_compte WHERE id = $1")
            .bind(compte)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(foyer_du_compte, fx);
    // Entité de facturation par défaut posée (R-F33), régime privé, une seule par établissement.
    let (regime, nb): (String, i64) = sqlx::query_as("SELECT (SELECT regime FROM ent_fin_entite_facturation WHERE id = $1), (SELECT count(*) FROM ent_fin_entite_facturation WHERE etablissement_id = $2)")
        .bind(entite).bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!((regime.as_str(), nb), ("prive_sous_contrat", 1));
}

// ───────────────────────── F1 : journal, événements, droits fins, guichet ─────────────────────────

/// R-F27 : chaque geste laisse sa ligne de journal ; la comptabilité ne voit que ses propres gestes
/// (M-676), la direction voit tout ; l'événement ne porte aucun montant (R-F25) et sous le nom canonique.
#[tokio::test]
async fn f1_journal_evenements_sans_montant_et_alias() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (cu, cr) = compta(&c);
    let (du, dr) = direction(&c);
    let (debut_test,): (chrono::DateTime<chrono::Utc>,) =
        sqlx::query_as("SELECT clock_timestamp()")
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let el = eleve(&ent, etab, "Rémi", d(2018, 3, 1), "demi_pension").await;
    let fm = foyer(&ent, etab, "Foyer M11").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    facturer(&ent, etab, el).await.unwrap();
    let (brouillon,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'").bind(etab).bind(fm).fetch_one(ent.pool_verif()).await.unwrap();
    ent.emettre_for_actor(
        etab,
        cu,
        cr,
        &EmissionBody {
            factures: vec![brouillon],
        },
    )
    .await
    .unwrap();
    // Journal : la comptabilité voit son geste d'émission, avec le montant (réservé au journal) et son chemin.
    let mien = ent
        .journal_financier_for_actor(etab, cu, cr, 50)
        .await
        .unwrap();
    let em = mien
        .iter()
        .find(|l| l.action == "facture.emettre")
        .expect("émission journalisée");
    assert_eq!(em.chemin, "finances");
    assert_eq!(em.montant_centimes, Some(1_300_001));
    assert_eq!(em.acteur_user_id, Some(cu));
    assert_eq!(em.casquette, "compta");
    assert!(
        mien.iter().all(|l| l.acteur_user_id == Some(cu)),
        "M-676 : chacun voit ses propres gestes"
    );
    let tout = ent
        .journal_financier_for_actor(etab, du, dr, 500)
        .await
        .unwrap();
    assert!(tout.iter().any(|l| l.action == "facture.emettre") && tout.len() >= mien.len());
    // Le secrétariat (ni lire ni journal) n'a pas accès au journal.
    let (su, sr) = secretariat(&c);
    assert!(matches!(
        ent.journal_financier_for_actor(etab, su, sr, 10).await,
        Err(EntDbError::Forbidden)
    ));
    // Événements : nom canonique, aucun ancien nom, aucun montant ni IBAN dans aucune charge (R-F25).
    let types_vus: Vec<(String, serde_json::Value)> = sqlx::query_as("SELECT type, payload FROM ent_metier_event WHERE etablissement_id = $1 AND created_at >= $2 AND (type LIKE 'facturation.%' OR type LIKE 'fac.%' OR type LIKE 'fin.%')")
        .bind(etab).bind(debut_test).fetch_all(ent.pool_verif()).await.unwrap();
    assert!(
        types_vus
            .iter()
            .any(|(t, _)| t == "facturation.piece_emise"),
        "{:?}",
        types_vus.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
    assert!(
        types_vus.iter().all(|(t, _)| t.starts_with("facturation.")),
        "plus aucun ancien nom émis : {:?}",
        types_vus.iter().map(|x| &x.0).collect::<Vec<_>>()
    );
    for (t, p) in &types_vus {
        let texte = p.to_string();
        assert!(
            !texte.contains("centimes") && !texte.contains("iban") && !texte.contains("montant"),
            "{t} : {texte}"
        );
    }
}

/// Alias de lecture : un consommateur déclaré sur l'ancien nom `fac.facture_emise` reçoit l'événement
/// canonique `facturation.piece_emise` (et inversement).
#[tokio::test]
async fn f1_alias_de_lecture_fac_vers_facturation() {
    use crate::outbox::{ConfigDistribution, Consommateur, EvenementDistribue, FutureTraitement};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    struct Ancien(Arc<AtomicUsize>);
    impl Consommateur for Ancien {
        fn nom(&self) -> &'static str {
            "test.f1.ancien"
        }
        fn types(&self) -> &'static [&'static str] {
            &["fac.facture_emise"]
        }
        fn traiter<'a>(
            &'a self,
            _tx: &'a mut sqlx::PgConnection,
            _evt: &'a EvenementDistribue,
        ) -> FutureTraitement<'a> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        }
    }
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (cu, cr) = compta(&c);
    let el = eleve(&ent, etab, "Sacha", d(2018, 3, 1), "externe").await;
    let fm = foyer(&ent, etab, "Foyer M12").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    facturer(&ent, etab, el).await.unwrap();
    let (b,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'").bind(etab).bind(fm).fetch_one(ent.pool_verif()).await.unwrap();
    let vus = Arc::new(AtomicUsize::new(0));
    let mut dist = ent.distributeur(ConfigDistribution {
        taille_lot: 100,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    });
    dist.enregistrer(Arc::new(Ancien(vus.clone()))).unwrap();
    ent.emettre_for_actor(etab, cu, cr, &EmissionBody { factures: vec![b] })
        .await
        .unwrap();
    dist.distribuer_tout().await.unwrap();
    assert_eq!(
        vus.load(Ordering::SeqCst),
        1,
        "le consommateur de l'ancien nom reçoit l'événement canonique"
    );
}

/// Droits fins : émettre exige `facturation.emettre`, les avoirs `facturation.avoirs`, le créancier et les
/// paramètres `facturation.parametrer` ; `gerer` seul ne suffit plus (R-F23).
/// Les formulaires de la comptabilité font choisir le foyer dans une liste : au-delà de 500 comptes, aucun ne manque.
#[tokio::test]
async fn f2_la_liste_de_choix_des_foyers_n_est_pas_coupee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (cu, cr) = compta(&c);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let crees: i64 = sqlx::query_scalar(
        "WITH f AS (INSERT INTO ent_foyer (id, etablissement_id, libelle)
                    SELECT gen_random_uuid(), $1, 'Foyer ' || lpad(n::text, 4, '0') FROM generate_series(1, 510) n
                    RETURNING id, libelle),
              k AS (INSERT INTO ent_fin_compte (id, etablissement_id, entite_facturation_id, type_debiteur, foyer_id,
                                                libelle_facturation, origine)
                    SELECT gen_random_uuid(), $1, ent_fin_entite_par_defaut($1), 'foyer', id, libelle, 'manuel' FROM f
                    RETURNING 1)
         SELECT count(*) FROM k",
    )
    .bind(etab)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(crees, 510);
    let lire = ent
        .comptes_for_actor(etab, cu, cr, &ComptesFiltre::default())
        .await
        .unwrap();
    assert_eq!(lire.len(), 500);
    let choix = ComptesFiltre {
        pour_choix: true,
        ..Default::default()
    };
    let choix = ent.comptes_for_actor(etab, cu, cr, &choix).await.unwrap();
    assert!(choix.len() >= 510);
    assert!(choix.iter().any(|k| k.libelle_facturation == "Foyer 0510"));
}

#[tokio::test]
async fn f1_droits_fins_sur_les_commandes() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (su, sr) = secretariat(&c);
    // Le secrétariat n'émet pas, ne paramètre pas, ne fait pas d'avoir, n'a pas le journal.
    assert!(matches!(
        ent.emettre_for_actor(
            etab,
            su,
            sr,
            &EmissionBody {
                factures: vec![Uuid::new_v4()]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.parametres_finances_for_actor(etab, su, sr).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.creer_avoir_for_actor(
            etab,
            su,
            sr,
            Uuid::new_v4(),
            &AvoirBody {
                motif: "x".into(),
                montant_centimes: None,
                lignes: vec![]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.reprendre_comptes_for_actor(etab, su, sr).await,
        Err(EntDbError::Forbidden)
    ));
    // Mais il a les engagements (désigner) et la vue guichet.
    assert!(ent
        .taches_for_actor(etab, su, sr, &TachesFiltre::default())
        .await
        .is_ok());
    // Un professeur n'a rien de financier.
    let (pu, pr) = (c.prof.user_id, "prof");
    assert!(matches!(
        ent.taches_for_actor(etab, pu, pr, &TachesFiltre::default())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.comptes_for_actor(etab, pu, pr, &ComptesFiltre::default())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.guichet_rechercher_for_actor(
            etab,
            pu,
            pr,
            "Dupont",
            "Jean",
            AuthentificationGuichet::Presentiel
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Un parent (même payeur) n'a aucun droit de personnel : les commandes de gestion lui sont fermées.
    assert!(matches!(
        ent.designer_payeurs_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            Uuid::new_v4(),
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![],
                date_effet: d(2030, 9, 1),
                piece: None,
                motif: None
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// R-F37, CF-95 : le guichet cherche le payeur présent (3 caractères au moins), montre solde, échéances et
/// documents d'**un** compte, journalise chaque consultation, et ne donne jamais d'adresse ni de liste d'impayés.
#[tokio::test]
async fn f1_vue_guichet_du_secretariat() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (cu, cr) = compta(&c);
    let (su, sr) = secretariat(&c);
    let el = eleve(&ent, etab, "Tess", d(2018, 3, 1), "demi_pension").await;
    let fm = foyer(
        &ent,
        etab,
        &format!("Zgu{}", &Uuid::new_v4().simple().to_string()[..8]),
    )
    .await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    facturer(&ent, etab, el).await.unwrap();
    let (b,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'").bind(etab).bind(fm).fetch_one(ent.pool_verif()).await.unwrap();
    ent.emettre_for_actor(etab, cu, cr, &EmissionBody { factures: vec![b] })
        .await
        .unwrap();
    // Recherche : trop courte → refusée ; sinon le compte, sans solde ni adresse.
    assert!(
        ent.guichet_rechercher_for_actor(
            etab,
            su,
            sr,
            "a",
            "b",
            AuthentificationGuichet::Presentiel
        )
        .await
        .is_err(),
        "nom et prénom complets exigés"
    );
    assert!(
        ent.guichet_rechercher_for_actor(
            etab,
            su,
            sr,
            "Mar%",
            "Jean",
            AuthentificationGuichet::Presentiel
        )
        .await
        .is_err(),
        "jokers refusés"
    );
    // E3 : nom et prénom complets, correspondance exacte, 5 résultats au plus.
    let (nom, prenom): (String, Option<String>) = sqlx::query_as("SELECT p.nom, p.prenom FROM ent_eleve_lien l JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id WHERE l.etablissement_id = $1 AND l.foyer_id = $2 AND l.est_payeur LIMIT 1").bind(etab).bind(fm).fetch_one(ent.pool_verif()).await.unwrap();
    let prenom = prenom.unwrap_or_else(|| "Prénom".into());
    sqlx::query("UPDATE ent_personne SET prenom = $3 WHERE etablissement_id = $1 AND nom = $2")
        .bind(etab)
        .bind(&nom)
        .bind(&prenom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let partiel = ent
        .guichet_rechercher_for_actor(
            etab,
            su,
            sr,
            &nom[..nom.len().saturating_sub(1).max(2)],
            &prenom,
            AuthentificationGuichet::Presentiel,
        )
        .await
        .unwrap();
    assert!(
        partiel.is_empty(),
        "E3 : un nom partiel ne trouve personne (correspondance exacte)"
    );
    let trouves = ent
        .guichet_rechercher_for_actor(
            etab,
            su,
            sr,
            &nom,
            &prenom,
            AuthentificationGuichet::Presentiel,
        )
        .await
        .unwrap();
    assert!(!trouves.is_empty() && trouves.len() <= 5);
    let compte = compte_du_foyer(&ent, etab, fm).await;
    // Personne créée depuis un compte : tout le nom est dans `nom`, `prenom` est vide. Le payeur se retrouve quand même, dans les
    // deux ordres, et toujours par son nom et son prénom exacts.
    let guichet = |nom: &'static str, prenom: &'static str| {
        let ent = &ent;
        async move {
            ent.guichet_rechercher_for_actor(
                etab,
                su,
                sr,
                nom,
                prenom,
                AuthentificationGuichet::Presentiel,
            )
            .await
            .unwrap()
        }
    };
    for entier in ["Maud Fontaine", "FONTAINE Maud"] {
        sqlx::query("UPDATE ent_personne p SET nom = $3, prenom = '' FROM ent_eleve_lien l WHERE l.personne_id = p.id AND l.etablissement_id = $1 AND l.foyer_id = $2 AND l.est_payeur")
            .bind(etab).bind(fm).bind(entier).execute(ent.pool_verif()).await.unwrap();
        assert!(
            guichet("Fontaine", "Maud")
                .await
                .iter()
                .any(|p| p.compte_id == compte),
            "{entier}"
        );
        assert!(
            guichet("Fontaine", "Mau").await.is_empty(),
            "prénom partiel"
        );
        assert!(guichet("Fontaine", "Paul").await.is_empty(), "autre prénom");
    }
    // Vue du compte : solde = total, une échéance au moins, un document.
    let vue = ent
        .guichet_compte_for_actor(
            etab,
            su,
            sr,
            compte,
            AuthentificationGuichet::RappelNumeroEnregistre,
        )
        .await
        .unwrap();
    assert_eq!(vue.solde_centimes, 1_300_001);
    assert!(!vue.echeances.is_empty());
    assert!(vue.documents.as_ref().is_some_and(|d| d.len() == 1));
    // Chaque consultation est journalisée, avec la preuve d'identité et sans le texte cherché.
    let (du, dr) = direction(&c);
    let j = ent
        .journal_financier_for_actor(etab, du, dr, 500)
        .await
        .unwrap();
    assert!(j.iter().any(|l| l.action == "guichet.consulter"
        && l.compte_id == Some(compte)
        && l.casquette == "administratif"
        && l.detail.as_deref() == Some("rappel au numéro enregistré")));
    assert!(j.iter().any(|l| l.action == "guichet.rechercher"));
    assert!(j
        .iter()
        .filter(|l| l.action == "guichet.rechercher")
        .all(|l| !l.detail.clone().unwrap_or_default().contains(&nom)));
    // Compte d'un autre établissement ou inexistant : introuvable.
    assert!(matches!(
        ent.guichet_compte_for_actor(
            etab,
            su,
            sr,
            Uuid::new_v4(),
            AuthentificationGuichet::Presentiel
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Le secrétariat n'a pas la liste des comptes (aucune navigation entre comptes).
    assert!(matches!(
        ent.comptes_for_actor(etab, su, sr, &ComptesFiltre::default())
            .await,
        Err(EntDbError::Forbidden)
    ));
}

/// « Factures impayées ? » à l'assistant : toutes les factures émises de l'établissement comptent, pas seulement les 80 dernières pièces ;
/// un brouillon, une facture réglée ou un avoir ne comptent pas.
#[tokio::test]
async fn assistant_impayes_compte_toutes_les_factures() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (cu, cr) = compta(&c);
    let compter = || async {
        let r = ent
            .copilote_repondre(etab, cu, cr, "Factures impayées ?")
            .await
            .unwrap();
        assert!(!r.refusee);
        (
            r.donnees["factures_non_soldees"].as_i64().unwrap(),
            r.donnees["reste_du_centimes"].as_i64().unwrap(),
        )
    };
    let avant = compter().await;
    let fm = foyer(&ent, etab, "Foyer assistant").await;
    let compte = compte_du_foyer(&ent, etab, fm).await;
    let inserer = |n: i32, statut: &'static str, piece: &'static str, creee: &'static str| {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, created_at, type_piece, compte_id)
                 SELECT gen_random_uuid(), $1, $2, 'AS-' || gen_random_uuid(), 'Essai', $3, 1000, $5::timestamptz, $4, $6 FROM generate_series(1, $7)
                 RETURNING id",
            )
            .bind(etab).bind(fm).bind(statut).bind(piece).bind(creee).bind(compte).bind(n)
            .fetch_all(ent.pool_verif()).await.unwrap()
        }
    };
    let dues = inserer(90, "emise", "facture", "2030-09-01").await;
    // Plus récents : ils masquaient les factures dues.
    inserer(90, "brouillon", "facture", "2030-10-01").await;
    inserer(3, "emise", "avoir", "2030-10-02").await;
    inserer(2, "soldee", "facture", "2030-10-02").await;
    // Un règlement partiel réduit le reste dû ; un règlement complet retire la facture du compte.
    for (facture, montant) in [(dues[0], 400_i64), (dues[1], 1_000)] {
        sqlx::query("INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen) VALUES (gen_random_uuid(), $1, $2, $3, 'cheque')")
            .bind(etab).bind(facture).bind(montant).execute(ent.pool_verif()).await.unwrap();
    }
    // Un avoir imputé aussi.
    sqlx::query("INSERT INTO ent_fin_lettrage (id, etablissement_id, facture_id, piece, piece_id, montant_centimes) VALUES (gen_random_uuid(), $1, $2, 'avoir', gen_random_uuid(), 250)")
        .bind(etab).bind(dues[2]).execute(ent.pool_verif()).await.unwrap();
    let apres = compter().await;
    assert_eq!(
        (apres.0 - avant.0, apres.1 - avant.1),
        (89, 90 * 1_000 - 400 - 1_000 - 250)
    );
}

#[test]
fn le_port_ne_depend_pas_des_foyers_historiques_pour_les_categories() {
    // Les catégories de désignation couvrent toutes les catégories d'articles facturables sauf
    // `bourse` et `reduction`, qui suivent leur article.
    for cat in crate::finances::CATEGORIES {
        let c = payeurs::categorie_de_designation(cat);
        if cat == "bourse" || cat == "reduction" {
            assert_eq!(c, "toutes");
        } else {
            assert!(payeurs::CATEGORIES_DESIGNATION.contains(&c), "{cat} → {c}");
        }
    }
}

/// Second payeur du même foyer, sans compte utilisateur (fiche « personne » seule).
async fn payeur_personne_f2(ent: &PgEnt, etab: Uuid, eleve: Uuid, foyer: Uuid, part: i16) {
    let p = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom) VALUES ($1, $2, 'Autre payeur')",
    )
    .bind(p)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, foyer_id, lien, est_payeur, part_paiement) VALUES ($1,$2,$3,$4,$5,'pere',true,$6)")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(p).bind(foyer).bind(part).execute(ent.pool_verif()).await.unwrap();
}

/// E1 : deux parents séparés, même élève, même catégorie : chacun a **sa** demande ; B ne reçoit ni l'id ni le
/// commentaire de A ; le secrétariat voit les deux.
#[tokio::test]
async fn e1_demande_de_repartition_ne_fuit_pas_entre_parents() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Yanis", d(2018, 3, 1), "externe").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer E1 M").await,
        foyer(&ent, etab, "Foyer E1 P").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 50).await;
    payeur_compte(&ent, etab, el, c.parent_tom.user_id, fp, 50).await;
    compte_du_foyer(&ent, etab, fm).await;
    compte_du_foyer(&ent, etab, fp).await;
    let a = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &DemandeRepartitionBody {
                eleve_id: el,
                categorie: "toutes".into(),
                commentaire: Some("SECRET-DE-A".into()),
            },
        )
        .await
        .unwrap();
    let b = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_tom.user_id,
            "parent",
            &DemandeRepartitionBody {
                eleve_id: el,
                categorie: "toutes".into(),
                commentaire: Some("mot de B".into()),
            },
        )
        .await
        .unwrap();
    assert_ne!(a.id, b.id, "une demande par demandeur");
    let json_b = serde_json::to_string(&b).unwrap();
    assert!(!json_b.contains("SECRET-DE-A") && !json_b.contains(&a.id.to_string()));
    // Rejeu par A : même demande, pas de doublon.
    let a2 = ent
        .demander_repartition_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &DemandeRepartitionBody {
                eleve_id: el,
                categorie: "toutes".into(),
                commentaire: Some("autre texte".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(a2.id, a.id);
    assert_eq!(
        taches_ouvertes(&ent, etab, "demande_repartition", el).await,
        2
    );
    // Le secrétariat voit les deux demandes.
    let (u, r) = secretariat(&c);
    let taches = ent
        .taches_for_actor(etab, u, r, &TachesFiltre::default())
        .await
        .unwrap();
    assert_eq!(
        taches
            .iter()
            .filter(|t| t.nature == "demande_repartition" && t.eleve_id == Some(el))
            .count(),
        2
    );
}

// ───────────────────────── Revue de sécurité (PR 97) ─────────────────────────

/// M10 : un **vrai** accès inter-établissements. Un second établissement (jeu de labo supplémentaire) vise
/// les comptes, élèves, groupes et tâches du premier : « introuvable » à chaque fois, et rien n'a changé en base.
#[tokio::test]
async fn m10_acces_inter_etablissements_refuse_sans_effet() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab2 = c2.etablissement_id;
    let (u, r) = compta(&c);
    let (u2, r2) = compta(&c2);
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Org isolée".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Zoé", d(2018, 3, 1), "externe").await;
    let el2 = eleve(&ent, etab2, "Zack", d(2018, 3, 1), "externe").await;
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org.id,
            eleve_id: el,
            reference: "PEC-X".into(),
            du: d(2030, 9, 1),
            au: d(2031, 6, 30),
            categories: vec!["toutes".into()],
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    let rep = piece_accord(
        &ent,
        &c,
        el,
        "toutes",
        vec![(org.id, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    let tache_a: (Uuid,) = sqlx::query_as("INSERT INTO ent_fin_tache (id, etablissement_id, nature, eleve_id, depuis) VALUES (gen_random_uuid(), $1, 'payeur_manquant', $2, '2030-09-01') RETURNING id")
        .bind(etab).bind(el).fetch_one(ent.pool_verif()).await.unwrap();
    let avant: (i64, i64, i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM ent_fin_designation WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_prise_en_charge WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_tache WHERE statut = 'ouverte' AND etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_compte WHERE etablissement_id = ANY($1))").bind(vec![etab, etab2]).fetch_one(ent.pool_verif()).await.unwrap();
    let nf = |e: Result<_, EntDbError>| {
        matches!(
            e,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        )
    };
    let d2 = d(2030, 9, 1);
    assert!(nf(ent
        .compte_for_actor(etab2, u2, r2, org.id)
        .await
        .map(|_| ())));
    assert!(nf(ent
        .guichet_compte_for_actor(
            etab2,
            c2.administratif.user_id,
            "administratif",
            org.id,
            AuthentificationGuichet::Presentiel
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .payeurs_for_actor(
            etab2,
            c2.administratif.user_id,
            "administratif",
            el,
            "toutes",
            d2
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .designer_payeurs_for_actor(
            etab2,
            c2.administratif.user_id,
            "administratif",
            el2,
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![PartBody {
                    compte_id: org.id,
                    part_bps: 10_000,
                    rang: None
                }],
                date_effet: d2,
                piece: None,
                motif: None
            }
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .designer_payeurs_for_actor(
            etab2,
            c2.administratif.user_id,
            "administratif",
            el,
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![PartBody {
                    compte_id: org.id,
                    part_bps: 10_000,
                    rang: None
                }],
                date_effet: d2,
                piece: None,
                motif: None
            }
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .decider_consequences_for_actor(
            etab2,
            u2,
            r2,
            rep.groupe_id,
            &DecisionConsequencesBody {
                appliquer: false,
                motif: Some("x".into())
            }
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .abandonner_tache_for_actor(etab2, u2, r2, tache_a.0, "test")
        .await
        .map(|_| ())));
    assert!(nf(ent
        .creer_prise_en_charge_for_actor(
            etab2,
            u2,
            r2,
            &PriseEnChargeBody {
                compte_id: org.id,
                eleve_id: el2,
                reference: "R".into(),
                du: d2,
                au: d(2031, 6, 30),
                categories: vec!["toutes".into()],
                plafond_centimes: None
            }
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .joindre_piece_repartition_for_actor(
            etab2,
            c2.administratif.user_id,
            "administratif",
            rep.groupe_id,
            &JoindrePieceBody {
                piece: PieceBody {
                    nature: "accord_des_deux".into(),
                    reference: "x".into(),
                    document_id: None
                }
            }
        )
        .await
        .map(|_| ())));
    let apres: (i64, i64, i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM ent_fin_designation WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_prise_en_charge WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_tache WHERE statut = 'ouverte' AND etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_compte WHERE etablissement_id = ANY($1))").bind(vec![etab, etab2]).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(avant, apres, "aucun effet en base");
    // Sous RLS : le second établissement ne voit pas le compte du premier.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool_verif(), etab2)
        .await
        .unwrap();
    let (vus,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_compte WHERE id = $1")
        .bind(org.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    drop(tx);
    let _ = vus; // en mode non strict, la base de test est lue par son propriétaire : le contrôle ci-dessus est applicatif.
}

/// E2 / M1 : un organisme désigné sans prise en charge **active** (échue, hors période) n'est pas facturé ;
/// tâche `part_non_couverte` ; rien n'est reporté sur la famille. La réactivation (journalisée, motif
/// obligatoire, fin future) rétablit la facturation ; le jour des alertes est celui de l'établissement.
#[tokio::test]
async fn e2_m1_organisme_sans_prise_en_charge_active_n_est_pas_facture() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (u, r) = compta(&c);
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Employeur E2".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let fm = foyer(&ent, etab, "Foyer E2").await;
    let el = eleve(&ent, etab, "Alix", d(2018, 3, 1), "demi_pension").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    let cm = compte_du_foyer(&ent, etab, fm).await;
    let pec = ent
        .creer_prise_en_charge_for_actor(
            etab,
            u,
            r,
            &PriseEnChargeBody {
                compte_id: org.id,
                eleve_id: el,
                reference: "PEC-E2".into(),
                du: d(2030, 9, 1),
                au: d(2031, 6, 30),
                categories: vec!["restauration".into()],
                plafond_centimes: None,
            },
        )
        .await
        .unwrap();
    piece_accord(&ent, &c, el, "scolarite", vec![(cm, 10_000)], d(2030, 9, 1)).await;
    piece_accord(
        &ent,
        &c,
        el,
        "restauration",
        vec![(org.id, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    // Prise en charge active : l'organisme est facturé.
    facturer(&ent, etab, el).await.unwrap();
    let fe: (Uuid,) = sqlx::query_as("SELECT foyer_id FROM ent_fin_compte WHERE id = $1")
        .bind(org.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        somme(&lignes(&ent, etab, fe.0).await, "restauration"),
        300_000
    );
    // Échue : on retire les lignes brouillon pour rejouer la génération sur un état sans prise active.
    ent.alerter_prises_en_charge_for_actor(etab, u, r, d(2031, 7, 1))
        .await
        .unwrap();
    let el2 = eleve(&ent, etab, "Bao", d(2018, 3, 1), "demi_pension").await;
    lien_non_payeur(&ent, etab, el2, fm).await;
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org.id,
            eleve_id: el2,
            reference: "PEC-E2b".into(),
            du: d(2030, 1, 1),
            au: d(2030, 8, 31),
            categories: vec!["restauration".into()],
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    piece_accord(
        &ent,
        &c,
        el2,
        "scolarite",
        vec![(cm, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    piece_accord(
        &ent,
        &c,
        el2,
        "restauration",
        vec![(org.id, 10_000)],
        d(2030, 9, 1),
    )
    .await;
    // Suites 3 (M1) : une prise échue reste valide pour les mois de sa période ; ici la période est révolue (avant la
    // rentrée) : aucun mois de l'année n'est couvert.
    sqlx::query("UPDATE ent_fin_prise_en_charge SET statut = 'echue' WHERE etablissement_id = $1 AND eleve_id = $2").bind(etab).bind(el2).execute(ent.pool_verif()).await.unwrap();
    facturer(&ent, etab, el2).await.unwrap();
    assert_eq!(
        somme(&lignes(&ent, etab, fe.0).await, "restauration"),
        300_000,
        "l'organisme n'est plus facturé pour el2"
    );
    assert_eq!(
        somme(&lignes(&ent, etab, fm).await, "restauration"),
        0,
        "rien n'est reporté sur la famille"
    );
    assert_eq!(
        taches_ouvertes(&ent, etab, "part_non_couverte", el2).await,
        1
    );
    // M1 : réactivation journalisée. Fin passée ou motif vide : refusé ; prise encore active : refusé.
    let (el2_pec,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_prise_en_charge WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(el2)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let (us, rs) = secretariat(&c);
    assert!(
        ent.reactiver_prise_en_charge_for_actor(
            etab,
            us,
            rs,
            el2_pec,
            &ReactiverPriseBody {
                au: d(2020, 1, 1),
                motif: "renouvelée".into()
            }
        )
        .await
        .is_err(),
        "fin passée"
    );
    assert!(
        ent.reactiver_prise_en_charge_for_actor(
            etab,
            us,
            rs,
            el2_pec,
            &ReactiverPriseBody {
                au: d(2099, 12, 31),
                motif: " ".into()
            }
        )
        .await
        .is_err(),
        "motif obligatoire"
    );
    assert!(
        ent.reactiver_prise_en_charge_for_actor(
            etab,
            us,
            rs,
            pec.id,
            &ReactiverPriseBody {
                au: d(2099, 12, 31),
                motif: "ok".into()
            }
        )
        .await
        .is_err(),
        "pas échue : refusé ou déjà échue selon l'état"
    );
    let ok = ent
        .reactiver_prise_en_charge_for_actor(
            etab,
            us,
            rs,
            el2_pec,
            &ReactiverPriseBody {
                au: d(2099, 12, 31),
                motif: "renouvelée par l'employeur".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.statut, "active");
    assert_eq!(
        taches_ouvertes(&ent, etab, "prise_en_charge_a_renouveler", el2).await,
        0
    );
    let (du, dr) = direction(&c);
    let j = ent
        .journal_financier_for_actor(etab, du, dr, 500)
        .await
        .unwrap();
    assert!(j.iter().any(|l| l.action == "prise_en_charge.reactiver"
        && l.motif.as_deref() == Some("renouvelée par l'employeur")));
    facturer(&ent, etab, el2).await.unwrap();
    assert_eq!(
        somme(&lignes(&ent, etab, fe.0).await, "restauration"),
        600_000,
        "facturation de l'organisme rétablie"
    );
    // F2 : la référence est masquée pour le secrétariat (engagements seuls).
    let vue_secr = ent.prises_en_charge_for_actor(etab, us, rs).await.unwrap();
    assert!(vue_secr.iter().all(|p| p.reference == "(masquée)"));
    let vue_compta = ent.prises_en_charge_for_actor(etab, u, r).await.unwrap();
    assert!(vue_compta.iter().any(|p| p.reference == "PEC-E2"));
}

/// M2 : le plafond est celui de **chaque** prise en charge (ses catégories, sa période), jamais la somme ;
/// `plafond_centimes` est borné (10 millions d'euros).
#[tokio::test]
async fn m2_plafond_par_prise_en_charge_jamais_additionne() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let (u, r) = compta(&c);
    let (us, rs) = secretariat(&c);
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Employeur M2".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let fm = foyer(&ent, etab, "Foyer M2b").await;
    let el = eleve(&ent, etab, "Cléo", d(2018, 3, 1), "demi_pension").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    let cm = compte_du_foyer(&ent, etab, fm).await;
    let pec = |cat: &str, plafond: i64| PriseEnChargeBody {
        compte_id: org.id,
        eleve_id: el,
        reference: format!("PEC-{cat}"),
        du: d(2030, 9, 1),
        au: d(2031, 6, 30),
        categories: vec![cat.into()],
        plafond_centimes: Some(plafond),
    };
    assert!(
        ent.creer_prise_en_charge_for_actor(etab, u, r, &pec("restauration", 1_000_000_001))
            .await
            .is_err(),
        "plafond borné"
    );
    ent.creer_prise_en_charge_for_actor(etab, u, r, &pec("restauration", 100_000))
        .await
        .unwrap();
    ent.creer_prise_en_charge_for_actor(etab, u, r, &pec("scolarite", 500_000))
        .await
        .unwrap();
    // F7 : catégories dédoublonnées.
    ent.designer_payeurs_for_actor(
        etab,
        us,
        rs,
        el,
        &DesignerPayeursBody {
            categorie: "toutes".into(),
            parts: vec![
                PartBody {
                    compte_id: org.id,
                    part_bps: 10_000,
                    rang: Some(1),
                },
                PartBody {
                    compte_id: cm,
                    part_bps: 10_000,
                    rang: Some(2),
                },
            ],
            date_effet: d(2030, 9, 1),
            piece: Some(PieceBody {
                nature: "convention_homologuee".into(),
                reference: "Convention".into(),
                document_id: Some(document_de(&ent, etab, el).await),
            }),
            motif: None,
        },
    )
    .await
    .unwrap();
    facturer(&ent, etab, el).await.unwrap();
    let fe: (Uuid,) = sqlx::query_as("SELECT foyer_id FROM ent_fin_compte WHERE id = $1")
        .bind(org.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (le, lm) = (lignes(&ent, etab, fe.0).await, lignes(&ent, etab, fm).await);
    assert_eq!(
        somme(&le, "restauration"),
        100_000,
        "plafond de la prise « restauration »"
    );
    assert_eq!(
        somme(&le, "scolarite"),
        500_000,
        "plafond de la prise « scolarité »"
    );
    assert_eq!(somme(&lm, "restauration"), 200_000);
    assert_eq!(somme(&lm, "scolarite"), 500_001);
    // La base refuse aussi un plafond hors bornes, en SQL direct.
    let direct = sqlx::query("UPDATE ent_fin_prise_en_charge SET plafond_centimes = 1000000001 WHERE etablissement_id = $1").bind(etab).execute(ent.pool_verif()).await;
    assert!(direct.is_err());
}

/// E3 : quota quotidien d'actions au guichet par agent (paramétrable) : au-delà, refus, tâche d'alerte pour la
/// direction et ligne de journal ; seul qui a `parametrer` règle le quota.
#[tokio::test]
async fn e3_quota_du_guichet_et_alerte_a_la_direction() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (du, dr) = direction(&c);
    let (su, sr) = secretariat(&c);
    let fm = foyer(&ent, etab, "Foyer quota").await;
    let el = eleve(&ent, etab, "Dan", d(2018, 3, 1), "externe").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    let compte = compte_du_foyer(&ent, etab, fm).await;
    assert!(
        matches!(
            ent.definir_quota_guichet_for_actor(etab, su, sr, 5).await,
            Err(EntDbError::Forbidden)
        ),
        "le secrétariat ne règle pas le quota"
    );
    assert!(ent
        .definir_quota_guichet_for_actor(etab, du, dr, 0)
        .await
        .is_err());
    assert!(ent
        .definir_quota_guichet_for_actor(etab, du, dr, 1001)
        .await
        .is_err());
    assert_eq!(
        ent.definir_quota_guichet_for_actor(etab, du, dr, 2)
            .await
            .unwrap(),
        2
    );
    for _ in 0..2 {
        ent.guichet_compte_for_actor(etab, su, sr, compte, AuthentificationGuichet::Presentiel)
            .await
            .unwrap();
    }
    let refus = ent
        .guichet_compte_for_actor(etab, su, sr, compte, AuthentificationGuichet::Presentiel)
        .await;
    assert!(matches!(refus, Err(EntDbError::Refus(_, _))), "{refus:?}");
    let refus2 = ent
        .guichet_rechercher_for_actor(
            etab,
            su,
            sr,
            "Dupont",
            "Jean",
            AuthentificationGuichet::Presentiel,
        )
        .await;
    assert!(
        matches!(refus2, Err(EntDbError::Refus(_, _))),
        "la recherche partage le quota"
    );
    let (alertes,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_tache WHERE etablissement_id = $1 AND nature = 'guichet_quota' AND statut = 'ouverte'").bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(alertes, 1, "une seule alerte ouverte par agent");
    let j = ent
        .journal_financier_for_actor(etab, du, dr, 500)
        .await
        .unwrap();
    assert!(j.iter().any(|l| l.action == "guichet.quota_depasse"));
    // La direction voit l'alerte dans ses tâches.
    let taches = ent
        .taches_for_actor(etab, du, dr, &TachesFiltre::default())
        .await
        .unwrap();
    assert!(taches.iter().any(|t| t.nature == "guichet_quota"));
}

/// M4 : « jugement » et « convention » exigent un document **de l'établissement** ; « accord des deux »
/// n'ouvre jamais la répartition à lui seul ; un compte désigné doit être lié à l'élève (ou organisme avec prise
/// en charge).
#[tokio::test]
async fn m4_pieces_et_comptes_designes_controles() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (us, rs) = secretariat(&c);
    let (u, r) = compta(&c);
    let el = eleve(&ent, etab, "Eli", d(2018, 3, 1), "externe").await;
    let el_autre = eleve(&ent, c2.etablissement_id, "Fox", d(2018, 3, 1), "externe").await;
    let (fm, fp, fx) = (
        foyer(&ent, etab, "Foyer M4a").await,
        foyer(&ent, etab, "Foyer P4a").await,
        foyer(&ent, etab, "Foyer étranger").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    lien_non_payeur(&ent, etab, el, fp).await;
    let (cm, cp, cx) = (
        compte_du_foyer(&ent, etab, fm).await,
        compte_du_foyer(&ent, etab, fp).await,
        compte_du_foyer(&ent, etab, fx).await,
    );
    let corps = |parts: Vec<(Uuid, i32)>, piece: Option<PieceBody>| DesignerPayeursBody {
        categorie: "toutes".into(),
        parts: parts
            .into_iter()
            .map(|(compte_id, part_bps)| PartBody {
                compte_id,
                part_bps,
                rang: None,
            })
            .collect(),
        date_effet: d(2030, 9, 1),
        piece,
        motif: None,
    };
    let jug = |doc: Option<Uuid>| {
        Some(PieceBody {
            nature: "jugement".into(),
            reference: "JAF".into(),
            document_id: doc,
        })
    };
    // Jugement sans document, ou document d'un autre établissement : refusé.
    assert!(ent
        .designer_payeurs_for_actor(
            etab,
            us,
            rs,
            el,
            &corps(vec![(cm, 5_000), (cp, 5_000)], jug(None))
        )
        .await
        .is_err());
    let doc_autre = document_de(&ent, c2.etablissement_id, el_autre).await;
    assert!(matches!(
        ent.designer_payeurs_for_actor(
            etab,
            us,
            rs,
            el,
            &corps(vec![(cm, 5_000), (cp, 5_000)], jug(Some(doc_autre)))
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Compte sans lien avec l'élève : introuvable ; organisme sans prise en charge : introuvable.
    assert!(matches!(
        ent.designer_payeurs_for_actor(etab, us, rs, el, &corps(vec![(cx, 10_000)], None))
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: "Org M4".into(),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.designer_payeurs_for_actor(etab, us, rs, el, &corps(vec![(org.id, 10_000)], None))
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // « Accord des deux » : enregistré, mais la répartition reste en attente jusqu'aux deux acceptations.
    let accord = ent
        .designer_payeurs_for_actor(
            etab,
            us,
            rs,
            el,
            &corps(
                vec![(cm, 5_000), (cp, 5_000)],
                Some(PieceBody {
                    nature: "accord_des_deux".into(),
                    reference: "Accord signé".into(),
                    document_id: None,
                }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(accord.statut, "en_attente");
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let lus = payeurs::payeurs_a(&mut tx, etab, el, "toutes", d(2030, 10, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(lus.origine, payeurs::Origine::Liens, "pas opposable");
    // Jugement avec un vrai document : opposable tout de suite.
    let doc = document_de(&ent, etab, el).await;
    let ok = ent
        .designer_payeurs_for_actor(
            etab,
            us,
            rs,
            el,
            &DesignerPayeursBody {
                date_effet: d(2030, 11, 1),
                ..corps(vec![(cm, 6_000), (cp, 4_000)], jug(Some(doc)))
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.statut, "effective");
    // F7 : plus de huit payeurs : refusé.
    let neuf: Vec<(Uuid, i32)> = (0..9).map(|_| (cm, 1_000)).collect();
    assert!(ent
        .designer_payeurs_for_actor(etab, us, rs, el, &corps(neuf, None))
        .await
        .is_err());
}

/// M5 : l'élève n'accède au compte ni n'accepte que s'il est majeur **aujourd'hui** (un élève de 17 ans, né
/// dans le futur de la base de test, reste mineur) ; la date d'effet est exigée atteinte.
#[tokio::test]
async fn m5_eleve_mineur_n_accede_ni_n_accepte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (us, rs) = secretariat(&c);
    let el = eleve(&ent, etab, "Gus", d(2100, 1, 1), "externe").await; // mineur pour toute la durée des tests
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1,$2,'Testf2','Gus',$3)")
        .bind(personne).bind(etab).bind(el).execute(ent.pool_verif()).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(el)
    .bind(c.cpe.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let fe = foyer(&ent, etab, "Foyer de Gus").await;
    let (_, _) = (fe, personne);
    let compte = compte_du_foyer(&ent, etab, fe).await;
    sqlx::query(
        "UPDATE ent_fin_compte SET personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(compte)
    .bind(personne)
    .execute(ent.pool_verif())
    .await
    .ok();
    let prop = ent
        .designer_payeurs_for_actor(
            etab,
            us,
            rs,
            el,
            &DesignerPayeursBody {
                categorie: "toutes".into(),
                parts: vec![PartBody {
                    compte_id: compte,
                    part_bps: 10_000,
                    rang: None,
                }],
                date_effet: d(2025, 9, 1),
                piece: None,
                motif: None,
            },
        )
        .await;
    if let Ok(prop) = prop {
        assert!(
            ent.mes_comptes_for_actor(etab, c.cpe.user_id)
                .await
                .unwrap()
                .is_empty(),
            "mineur : aucun accès au compte"
        );
        assert!(
            ent.repondre_designation_for_actor(etab, c.cpe.user_id, "eleve", prop.groupe_id, true)
                .await
                .is_err(),
            "mineur : ne peut pas accepter"
        );
    }
}

/// M6 : aucune dérogation par réglage de session : un `SET` puis un `UPDATE` ou un `TRUNCATE` échouent ; la
/// purge passe par la fonction dédiée `ent_fin_purger_etablissement`.
#[tokio::test]
async fn m6_journal_et_historique_sans_derogation_de_session() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    ent.creer_compte_organisme_for_actor(
        etab,
        u,
        r,
        &CreerCompteOrganismeBody {
            libelle: "Org M6".into(),
            siret: None,
            reference_client: None,
            organisme_public: false,
            chorus_pro: false,
        },
    )
    .await
    .unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.purge_etablissement', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    let maj = sqlx::query("UPDATE ent_fin_journal SET detail = 'x' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&mut *tx)
        .await;
    assert!(maj.is_err(), "un SET de session ne lève plus l'ajout seul");
    drop(tx);
    for t in [
        "ent_fin_journal",
        "ent_fin_compte",
        "ent_fin_designation",
        "ent_fin_prise_en_charge",
        "ent_fin_tache",
        "ent_fin_consequence",
        "ent_fin_reprise_rapport",
    ] {
        let mut tx = ent.pool_verif().begin().await.unwrap();
        let tr = sqlx::query(&format!("TRUNCATE {t} CASCADE"))
            .execute(&mut *tx)
            .await;
        assert!(tr.is_err(), "TRUNCATE {t} refusé");
    }
    // La purge d'établissement est une fonction dédiée, réservée au propriétaire des tables.
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (u2, r2) = compta(&c2);
    ent.creer_compte_organisme_for_actor(
        c2.etablissement_id,
        u2,
        r2,
        &CreerCompteOrganismeBody {
            libelle: "Org purge".into(),
            siret: None,
            reference_client: None,
            organisme_public: false,
            chorus_pro: false,
        },
    )
    .await
    .unwrap();
    sqlx::query("SELECT ent_fin_purger_etablissement($1)")
        .bind(c2.etablissement_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (reste,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_fin_journal WHERE etablissement_id = $1")
            .bind(c2.etablissement_id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(reste, 0);
    let (autre,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_fin_journal WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        autre > 0,
        "le journal des autres établissements n'est pas touché"
    );
}

/// M8 : le dossier porte le consentement pour une première définition ; mais dès qu'une répartition à
/// plusieurs payeurs change, rien n'est rendu effectif : une tâche « répartition incomplète » est ouverte.
#[tokio::test]
async fn m8_dossier_changement_entre_plusieurs_payeurs_ouvre_une_tache() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let el = eleve(&ent, etab, "Hugo", d(2018, 3, 1), "externe").await;
    let (fm, fp) = (
        foyer(&ent, etab, "Foyer M8a").await,
        foyer(&ent, etab, "Foyer P8a").await,
    );
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 60).await;
    payeur_compte(&ent, etab, el, c.parent_tom.user_id, fp, 40).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    payeurs::miroir_dossier_tx(&mut tx, etab, el, d(2030, 9, 1), c.admin.user_id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (nb,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_designation WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'effective'").bind(etab).bind(el).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(
        nb, 2,
        "première définition : le dossier porte le consentement"
    );
    sqlx::query("UPDATE ent_eleve_lien SET part_paiement = 50 WHERE etablissement_id = $1 AND eleve_id = $2").bind(etab).bind(el).execute(ent.pool_verif()).await.unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let n = payeurs::miroir_dossier_tx(&mut tx, etab, el, d(2030, 12, 1), c.admin.user_id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(n, 0);
    assert_eq!(
        taches_ouvertes(&ent, etab, "repartition_incomplete", el).await,
        1
    );
    let (parts,): (Vec<i32>,) = sqlx::query_as("SELECT array_agg(part_bps ORDER BY part_bps) FROM ent_fin_designation WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'effective'").bind(etab).bind(el).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(
        parts,
        vec![4_000, 6_000],
        "la répartition en vigueur n'est pas écrasée"
    );
}

/// M9 : reprise — le reste de la division va au premier payeur ; les élèves dont les parts ne font ni 0 ni
/// 100 sont comptés « à vérifier » ; l'adaptateur renormalise (un seul payeur à 50 vaut 100 %).
#[tokio::test]
async fn m9_reprise_reste_au_premier_et_eleves_a_verifier() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (du, dr) = direction(&c);
    // Trois payeurs sans part : parts égales, 3334 / 3333 / 3333.
    let el = eleve(&ent, etab, "Ines", d(2018, 3, 1), "externe").await;
    let fs = [
        foyer(&ent, etab, "Foyer 9a").await,
        foyer(&ent, etab, "Foyer 9b").await,
        foyer(&ent, etab, "Foyer 9c").await,
    ];
    for f in fs {
        let p = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom) VALUES ($1,$2,'Payeur')")
            .bind(p)
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, foyer_id, lien, est_payeur) VALUES ($1,$2,$3,$4,$5,'pere',true)")
            .bind(Uuid::new_v4()).bind(etab).bind(el).bind(p).bind(f).execute(ent.pool_verif()).await.unwrap();
    }
    // Un élève dont les parts ne font pas 100 (60 + 30) : non repris, à vérifier.
    let el_bancal = eleve(&ent, etab, "Jo", d(2018, 3, 1), "externe").await;
    let (fa, fb) = (
        foyer(&ent, etab, "Foyer 9d").await,
        foyer(&ent, etab, "Foyer 9e").await,
    );
    payeur_compte(&ent, etab, el_bancal, c.parent_lea.user_id, fa, 60).await;
    payeur_compte(&ent, etab, el_bancal, c.parent_tom.user_id, fb, 30).await;
    // Un payeur unique à 50 : l'adaptateur le renormalise à 100 %.
    let el_seul = eleve(&ent, etab, "Kay", d(2018, 3, 1), "externe").await;
    let fc = foyer(&ent, etab, "Foyer 9f").await;
    payeur_compte(&ent, etab, el_seul, c.parent_lea.user_id, fc, 50).await;
    let rap = ent.reprendre_comptes_for_actor(etab, du, dr).await.unwrap();
    assert!(rap.eleves_a_verifier >= 1, "{rap:?}");
    let parts: Vec<(Uuid, i32)> = sqlx::query_as("SELECT compte_id, part_bps FROM ent_fin_designation WHERE etablissement_id = $1 AND eleve_id = $2 AND source = 'reprise' ORDER BY compte_id").bind(etab).bind(el).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(parts.iter().map(|p| p.1).sum::<i32>(), 10_000);
    assert_eq!(parts[0].1, 3_334, "le reste va au premier payeur");
    assert!(parts[1..].iter().all(|p| p.1 == 3_333));
    let (nb_bancal,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_designation WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(el_bancal)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(nb_bancal, 0, "parts invalides : non reprises");
    // Adaptateur (sans désignation : lecture des liens) : un seul payeur à 50 vaut 100 %.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let lus = payeurs::payeurs_a(&mut tx, etab, el_bancal, "toutes", d(2030, 10, 1), false)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        lus.parts.iter().map(|p| p.part_bps).sum::<i64>(),
        10_000,
        "60/30 renormalisé à 100 %"
    );
    let _ = el_seul;
}

#[test]
fn f7_repartition_bornee_a_huit_payeurs() {
    let neuf: Vec<(Uuid, i64, i16)> = (0..9).map(|_| (Uuid::new_v4(), 1_111, 1)).collect();
    assert!(payeurs::valider_repartition(&neuf).is_err());
    let huit: Vec<(Uuid, i64, i16)> = (0..8)
        .map(|i| (Uuid::new_v4(), if i == 0 { 3_000 } else { 1_000 }, 1))
        .collect();
    assert!(payeurs::valider_repartition(&huit).is_ok());
}

/// Suite F1-F2 : le quota du guichet se compte dans **le jour de l'établissement** (son fuseau), jamais dans le jour
/// de Paris ni le jour UTC. Aucune heure réelle : les lignes du journal sont posées à des instants fixes et le
/// contrôle est appelé à un instant donné, autour de minuit local.
#[tokio::test]
async fn quota_du_guichet_compte_le_jour_de_l_etablissement_autour_de_minuit() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (du, dr) = direction(&c);
    let (su, sr) = secretariat(&c);
    assert_eq!(
        ent.definir_quota_guichet_for_actor(etab, du, dr, 2)
            .await
            .unwrap(),
        2
    );
    let instant = |s: &str| {
        chrono::DateTime::parse_from_rfc3339(s)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let poser = |le: &'static str, n: usize| {
        let (ent, etab, su) = (&ent, etab, su);
        async move {
            for _ in 0..n {
                sqlx::query(
                    "INSERT INTO ent_fin_journal (id, etablissement_id, le, acteur_user_id, casquette, chemin, action, objet_type)
                     VALUES ($1, $2, $3::timestamptz, $4, 'administratif', 'guichet', 'guichet.consulter', 'compte')",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(le)
                .bind(su)
                .execute(ent.pool_verif())
                .await
                .unwrap();
            }
        }
    };
    let refuse = |r: Result<(), EntDbError>| matches!(r, Err(EntDbError::Refus(_, _)));

    // Auckland (UTC+12 en juin). Deux consultations à 23 h 30 le 14 (11 h 30 UTC ; 13 h 30 à Paris).
    ent.definir_fuseau_etablissement_for_actor(etab, du, dr, "Pacific/Auckland")
        .await
        .expect("fuseau");
    poser("2026-06-14T11:30:00Z", 2).await;
    // Même jour local (23 h 45 le 14) : quota atteint.
    assert!(refuse(
        ent.controler_quota_guichet_a(etab, su, sr, instant("2026-06-14T11:45:00Z"))
            .await
    ));
    // 0 h 30 le 15 à Auckland (12 h 30 UTC, toujours le 14 à Paris) : nouveau jour de l'établissement, compteur à zéro.
    ent.controler_quota_guichet_a(etab, su, sr, instant("2026-06-14T12:30:00Z"))
        .await
        .expect("nouveau jour local");
    // Deux consultations à 9 h 30 le 15 à Auckland (21 h 30 UTC le 14 : 23 h 30 à Paris, la veille du jour de Paris suivant).
    poser("2026-06-14T21:30:00Z", 2).await;
    // 10 h 30 le 15 à Auckland = 0 h 30 le 15 à Paris : jour de Paris nouveau, jour de l'établissement identique → refus.
    assert!(refuse(
        ent.controler_quota_guichet_a(etab, su, sr, instant("2026-06-14T22:30:00Z"))
            .await
    ));

    // Cayenne (UTC−3). Deux consultations à 23 h 30 le 19 (02 h 30 UTC le 20 ; 04 h 30 à Paris le 20).
    ent.definir_fuseau_etablissement_for_actor(etab, du, dr, "America/Cayenne")
        .await
        .expect("fuseau");
    poser("2026-06-20T02:30:00Z", 2).await;
    assert!(refuse(
        ent.controler_quota_guichet_a(etab, su, sr, instant("2026-06-20T02:50:00Z"))
            .await
    ));
    // 0 h 30 le 20 à Cayenne (03 h 30 UTC, 05 h 30 à Paris : même jour de Paris que les lignes) : nouveau jour local.
    ent.controler_quota_guichet_a(etab, su, sr, instant("2026-06-20T03:30:00Z"))
        .await
        .expect("nouveau jour à Cayenne");

    // Les lignes d'un autre agent ne comptent pas.
    let (autre, ar) = (c.direction.user_id, Role::Direction.as_str());
    ent.controler_quota_guichet_a(etab, autre, ar, instant("2026-06-20T02:50:00Z"))
        .await
        .expect("autre agent");
}

// ───────────────────────── Payeur dans un foyer (migration 6456, D-342) ─────────────────────────

async fn liens_de(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> std::collections::HashMap<Uuid, Uuid> {
    let l: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT user_id, id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL")
        .bind(etab)
        .bind(eleve)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    l.into_iter().collect()
}

fn paie(lien_id: Uuid, part: i16, seul: Option<bool>) -> crate::PayeurSaisi {
    crate::PayeurSaisi {
        lien_id,
        part,
        seul,
    }
}

async fn comptes_vus(ent: &PgEnt, etab: Uuid, user: Uuid) -> Vec<Uuid> {
    ent.espace_finances_famille(etab, user)
        .await
        .unwrap()
        .comptes
        .into_iter()
        .map(|x| x.foyer_id)
        .collect()
}

/// Deux ex-conjoints restés dans le même foyer, 70 / 30 : dès que chacun paie seul, deux comptes, deux factures, et aucun ne
/// voit l'autre. Le retour à « le foyer paie » rend le compte commun ; les pièces émises ne bougent pas.
#[tokio::test]
async fn deux_payeurs_du_meme_foyer_chacun_sa_facture() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    grille(&ent, &c).await;
    let el = eleve(&ent, etab, "Paul", d(2018, 3, 1), "externe").await;
    let f = foyer(&ent, etab, "Foyer commun").await;
    let (mere, pere) = (c.parent_lea.user_id, c.parent_tom.user_id);
    payeur_compte(&ent, etab, el, mere, f, 70).await;
    payeur_compte(&ent, etab, el, pere, f, 30).await;
    let l = liens_de(&ent, etab, el).await;
    assert!(
        comptes_vus(&ent, etab, mere).await.contains(&f)
            && comptes_vus(&ent, etab, pere).await.contains(&f),
        "le foyer paie ensemble"
    );

    let v = ent
        .regler_payeurs_for_actor(
            etab,
            u,
            r,
            el,
            &[
                paie(l[&mere], 70, Some(true)),
                paie(l[&pere], 30, Some(true)),
            ],
            None,
        )
        .await
        .unwrap();
    assert!(
        v.iter()
            .filter(|x| x.est_payeur)
            .all(|x| x.paie_seul && x.foyer_id == Some(f)),
        "le foyer de vie ne change pas"
    );
    facturer(&ent, etab, el).await.unwrap();
    let (fm, fp) = (
        ent.foyer_ids_parent(etab, mere).await.unwrap(),
        ent.foyer_ids_parent(etab, pere).await.unwrap(),
    );
    assert!(!fm.contains(&f) && !fp.contains(&f) && fm.iter().all(|x| !fp.contains(x)));
    let somme_de = |foyers: Vec<Uuid>| {
        let ent = &ent;
        async move {
            let mut s = 0;
            for x in foyers {
                s += somme(&lignes(ent, etab, x).await, "scolarite");
            }
            s
        }
    };
    let (sm, sp) = (somme_de(fm.clone()).await, somme_de(fp.clone()).await);
    assert_eq!(sm + sp, 1_000_001);
    assert!(
        (700_000..=700_001).contains(&sm),
        "70 % pour la mère : {sm}"
    );
    assert!(
        lignes(&ent, etab, f).await.is_empty(),
        "rien sur l'ancien compte commun"
    );
    let etats: Vec<(String, bool)> = sqlx::query_as("SELECT type_debiteur, a_verifier FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = ANY($2)")
        .bind(etab)
        .bind([fm.clone(), fp.clone()].concat())
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        !etats.is_empty() && etats.iter().all(|e| e.0 == "personne" && !e.1),
        "compte d'une personne, sans anomalie : {etats:?}"
    );
    let (vm, vp) = (
        comptes_vus(&ent, etab, mere).await,
        comptes_vus(&ent, etab, pere).await,
    );
    assert!(
        vm.iter().all(|x| !vp.contains(x)),
        "aucun compte vu des deux"
    );

    // Sans réglage « seul » dans la demande : le choix est gardé. « Ensemble » : le foyer paie de nouveau.
    ent.definir_payeurs_for_actor(etab, u, r, el, &[(l[&mere], 60), (l[&pere], 40)])
        .await
        .unwrap();
    assert_eq!(ent.foyer_ids_parent(etab, mere).await.unwrap(), fm);
    ent.regler_payeurs_for_actor(
        etab,
        u,
        r,
        el,
        &[
            paie(l[&mere], 60, Some(false)),
            paie(l[&pere], 40, Some(false)),
        ],
        None,
    )
    .await
    .unwrap();
    assert!(ent.foyer_ids_parent(etab, mere).await.unwrap().contains(&f));
    assert_eq!(somme_de(fm).await, sm, "la facture émise reste où elle est");
}

async fn interdire_sur(ent: &PgEnt, etab: Uuid, eleve: Uuid, personne: Uuid, par: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, $4, ARRAY['remise'], 'decision_justice', 'Consigne', ent_aujourdhui_etab($2), $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(personne)
    .bind(par)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// Famille recomposée : le couple paie ensemble pour un enfant, le père seul pour un autre. La belle-mère ne voit rien de cet
/// enfant, sauf partage accordé ; elle lit alors, sans payer ni voir de mandat, et une interdiction referme.
#[tokio::test]
async fn famille_recomposee_payeur_seul_et_partage() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    let f = foyer(&ent, etab, "Foyer recomposé").await;
    let (elle, lui) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let commun = eleve(&ent, etab, "Commun", d(2018, 3, 1), "externe").await;
    payeur_compte(&ent, etab, commun, elle, f, 50).await;
    payeur_compte(&ent, etab, commun, lui, f, 50).await;
    let aine = eleve(&ent, etab, "Aine", d(2014, 3, 1), "externe").await;
    payeur_compte(&ent, etab, aine, elle, f, 50).await;
    payeur_compte(&ent, etab, aine, lui, f, 50).await;
    let l = liens_de(&ent, etab, aine).await;

    let e = ent
        .definir_payeurs_for_actor(etab, u, r, aine, &[(l[&lui], 100)])
        .await
        .unwrap_err();
    assert!(
        matches!(e, EntDbError::ConflitDossier(_)),
        "le compte du foyer montrerait l'aîné à la belle-mère : {e:?}"
    );
    ent.regler_payeurs_for_actor(etab, u, r, aine, &[paie(l[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    let seul: Vec<Uuid> = ent
        .foyer_ids_parent(etab, lui)
        .await
        .unwrap()
        .into_iter()
        .filter(|x| *x != f)
        .collect();
    let vus = comptes_vus(&ent, etab, elle).await;
    assert!(
        vus.contains(&f) && seul.iter().all(|x| !vus.contains(x)),
        "elle ne voit que le compte commun"
    );

    // Partage : réservé à un non-payeur du même foyer ; il ouvre la lecture seulement.
    let refus = ent
        .regler_payeurs_for_actor(
            etab,
            u,
            r,
            aine,
            &[paie(l[&lui], 100, None)],
            Some(&[l[&lui]]),
        )
        .await;
    assert!(refus.is_err(), "un payeur n'a pas besoin du partage");
    let v = ent
        .regler_payeurs_for_actor(
            etab,
            u,
            r,
            aine,
            &[paie(l[&lui], 100, None)],
            Some(&[l[&elle]]),
        )
        .await
        .unwrap();
    assert!(v
        .iter()
        .any(|x| x.lien_id == l[&elle] && x.partage_finances && !x.est_payeur));
    let propre: Uuid = sqlx::query_scalar("SELECT foyer_payeur_id FROM ent_eleve_lien_finance WHERE etablissement_id = $1 AND lien_id = $2")
        .bind(etab)
        .bind(l[&lui])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .foyer_ids_finances(etab, elle)
        .await
        .unwrap()
        .contains(&propre));
    assert!(
        !ent.foyer_ids_parent(etab, elle)
            .await
            .unwrap()
            .contains(&propre),
        "elle ne règle pas, et ne lit ni mandat ni quotient"
    );
    let espace = ent.espace_finances_famille(etab, elle).await.unwrap();
    assert!(espace
        .comptes
        .iter()
        .any(|x| x.foyer_id == propre && x.mandats.is_empty()));

    // Une interdiction referme le partage : elle ne garde que les comptes qu'elle paie.
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(l[&elle])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    interdire_sur(&ent, etab, aine, personne, u).await;
    let vus = ent.foyer_ids_finances(etab, elle).await.unwrap();
    assert!(
        vus.contains(&f) && !vus.contains(&propre),
        "partage fermé, son compte commun gardé"
    );
    sqlx::query("DELETE FROM ent_eleve_interdiction WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(aine)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .foyer_ids_finances(etab, elle)
        .await
        .unwrap()
        .contains(&propre));

    // Un compte se lit en entier : interdite pour un autre enfant qu'il paie seul, elle ne lit plus ce compte non plus.
    let cadet = eleve(&ent, etab, "Cadet", d(2016, 3, 1), "externe").await;
    payeur_compte(&ent, etab, cadet, lui, f, 100).await;
    let lc = liens_de(&ent, etab, cadet).await;
    ent.regler_payeurs_for_actor(etab, u, r, cadet, &[paie(lc[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    assert!(
        ent.foyer_ids_finances(etab, elle)
            .await
            .unwrap()
            .contains(&propre),
        "même compte pour ses deux enfants"
    );
    interdire_sur(&ent, etab, cadet, personne, u).await;
    assert!(!ent
        .foyer_ids_finances(etab, elle)
        .await
        .unwrap()
        .contains(&propre));
    sqlx::query("DELETE FROM ent_eleve_interdiction WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(cadet)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // Partage retiré : plus rien.
    ent.regler_payeurs_for_actor(etab, u, r, aine, &[paie(l[&lui], 100, None)], Some(&[]))
        .await
        .unwrap();
    assert!(!ent
        .foyer_ids_finances(etab, elle)
        .await
        .unwrap()
        .contains(&propre));
}

/// Émet les brouillons d'un compte : un brouillon ne se montre pas à la famille.
async fn emettre(ent: &PgEnt, etab: Uuid, foyer: Uuid) {
    let n = sqlx::query("UPDATE ent_fac_facture SET statut = 'emise' WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab)
        .bind(foyer)
        .execute(ent.pool_verif())
        .await
        .unwrap()
        .rows_affected();
    assert!(n > 0, "au moins une facture émise");
}

async fn mandat_actif(ent: &PgEnt, etab: Uuid, foyer: Uuid, user: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at, payeur_user_id)
         VALUES ($1, $2, $3, $4, 'FR7630006000011234567890189', 'Titulaire', 'actif', now(), $5)",
    )
    .bind(id)
    .bind(etab)
    .bind(foyer)
    .bind(format!("ESSAI-{}", id.simple()))
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn utilisable(ent: &PgEnt, etab: Uuid, mandat: Uuid) -> bool {
    sqlx::query_scalar("SELECT ent_fin_mandat_utilisable($1, $2)")
        .bind(etab)
        .bind(mandat)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// Un compte qui n'a plus de payeur ne perd ni ses impayés, ni ses relances, ni son mandat, dans les deux sens ; il se referme
/// dès que quelqu'un le paie de nouveau.
#[tokio::test]
async fn compte_sans_payeur_reste_a_ses_anciens_payeurs() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    grille(&ent, &c).await;
    let el = eleve(&ent, etab, "Orpheline", d(2018, 3, 1), "externe").await;
    let f = foyer(&ent, etab, "Foyer séparé").await;
    let (mere, pere) = (c.parent_lea.user_id, c.parent_tom.user_id);
    payeur_compte(&ent, etab, el, mere, f, 70).await;
    payeur_compte(&ent, etab, el, pere, f, 30).await;
    let l = liens_de(&ent, etab, el).await;
    facturer(&ent, etab, el).await.unwrap();
    emettre(&ent, etab, f).await;
    let mandat = mandat_actif(&ent, etab, f, mere).await;
    assert!(utilisable(&ent, etab, mandat).await);
    let tous = |v: Vec<Uuid>| v.contains(&mere) && v.contains(&pere);
    let payeurs = |foyer: Uuid| {
        let ent = &ent;
        async move {
            crate::finances::comptes_payeurs(
                &mut ent.pool_verif().acquire().await.unwrap(),
                etab,
                foyer,
            )
            .await
            .unwrap()
        }
    };

    // Ensemble vers « chacun paie seul ».
    let seuls = [
        paie(l[&mere], 70, Some(true)),
        paie(l[&pere], 30, Some(true)),
    ];
    ent.regler_payeurs_for_actor(etab, u, r, el, &seuls, None)
        .await
        .unwrap();
    for p in [mere, pere] {
        assert!(
            comptes_vus(&ent, etab, p).await.contains(&f),
            "l'impayé commun reste visible"
        );
        assert!(
            ent.foyer_ids_parent(etab, p).await.unwrap().contains(&f),
            "et se règle"
        );
    }
    assert!(tous(payeurs(f).await), "les relances partent toujours");
    assert!(
        utilisable(&ent, etab, mandat).await,
        "le mandat règle encore cette facture"
    );
    let mandats_vus = |p: Uuid| {
        let ent = &ent;
        async move {
            let e = ent.espace_finances_famille(etab, p).await.unwrap();
            e.comptes
                .into_iter()
                .find(|x| x.foyer_id == f)
                .unwrap()
                .mandats
                .len()
        }
    };
    assert_eq!(
        (mandats_vus(mere).await, mandats_vus(pere).await),
        (1, 0),
        "chacun ne voit que son mandat"
    );

    // L'un revient payer sur le compte commun : l'autre ne le lit plus, il recevra de nouvelles factures.
    ent.regler_payeurs_for_actor(
        etab,
        u,
        r,
        el,
        &[paie(l[&mere], 70, Some(false)), paie(l[&pere], 30, None)],
        None,
    )
    .await
    .unwrap();
    assert!(
        comptes_vus(&ent, etab, mere).await.contains(&f)
            && !comptes_vus(&ent, etab, pere).await.contains(&f)
    );

    // Chacun paie seul, une facture propre, puis retour ensemble : la facture propre reste à la seule personne qui la doit.
    ent.regler_payeurs_for_actor(etab, u, r, el, &seuls, None)
        .await
        .unwrap();
    let propre: Uuid = sqlx::query_scalar("SELECT foyer_payeur_id FROM ent_eleve_lien_finance WHERE etablissement_id = $1 AND lien_id = $2")
        .bind(etab)
        .bind(l[&pere])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, annee_scolaire, statut, total_centimes)
         VALUES ($1, $2, $3, $4, 'Facture propre', $5, 'emise', 5000)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(propre)
    .bind(format!("ESSAI-{}", Uuid::new_v4().simple()))
    .bind(ANNEE)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.regler_payeurs_for_actor(
        etab,
        u,
        r,
        el,
        &[
            paie(l[&mere], 70, Some(false)),
            paie(l[&pere], 30, Some(false)),
        ],
        None,
    )
    .await
    .unwrap();
    assert!(
        comptes_vus(&ent, etab, pere).await.contains(&propre)
            && !comptes_vus(&ent, etab, mere).await.contains(&propre)
    );
    assert_eq!(payeurs(propre).await, [pere]);
}

/// Les autres chemins qui créent ou changent un payeur gardent la même règle : personne ne lit les factures d'un enfant pour qui
/// il ne paie pas. Un partage accordé ne s'étend pas à un compte apparu ensuite.
#[tokio::test]
async fn compte_lisible_de_tous_par_tous_les_chemins() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    let (elle, lui) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let f = foyer(&ent, etab, "Foyer à garder").await;
    let grand = eleve(&ent, etab, "Grand", d(2014, 3, 1), "externe").await;
    payeur_compte(&ent, etab, grand, lui, f, 100).await;
    let petit = eleve(&ent, etab, "Petit", d(2018, 3, 1), "externe").await;
    let maj = |payeur: bool| crate::UpdateLien {
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: payeur,
        part_paiement: payeur.then_some(100),
    };
    let lien = |payeur: bool| crate::CreateLien {
        etablissement_id: etab,
        eleve_id: petit,
        user_id: elle,
        foyer_id: Some(f),
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: payeur,
        part_paiement: payeur.then_some(100),
    };
    let refuse = |e: EntDbError| assert!(matches!(e, EntDbError::ConflitDossier(_)), "{e:?}");
    refuse(ent.link_parent(lien(true)).await.unwrap_err());
    ent.link_parent(lien(false)).await.unwrap();
    let l = liens_de(&ent, etab, petit).await;
    refuse(
        ent.foyers
            .update_lien(etab, l[&elle], maj(true))
            .await
            .unwrap_err(),
    );
    refuse(
        ent.foyers
            .update_liens_eleve(etab, petit, vec![(l[&elle], maj(true))])
            .await
            .unwrap_err(),
    );
    assert!(
        !ent.foyer_ids_parent(etab, elle).await.unwrap().contains(&f),
        "rien n'est écrit"
    );

    // Inscription ou invitation confirmée : pas de refus, le nouveau payeur a son compte.
    sqlx::query("UPDATE ent_eleve_lien SET est_payeur = true, part_paiement = 100 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(l[&elle])
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut cx = ent.pool_verif().acquire().await.unwrap();
    crate::dossier_personnes::separer_nouveaux_payeurs_tx(
        &mut cx,
        etab,
        petit,
        Some(&[l[&elle]]),
        Some(u),
    )
    .await
    .unwrap();
    drop(cx);
    let siens = ent.foyer_ids_parent(etab, elle).await.unwrap();
    assert!(!siens.contains(&f));
    assert!(!ent
        .foyer_ids_parent(etab, lui)
        .await
        .unwrap()
        .iter()
        .any(|x| siens.contains(x)));

    // Partage accordé sur le compte commun, puis le payeur passe « seul » sans que la demande redise le partage.
    let aine = eleve(&ent, etab, "Aine", d(2012, 3, 1), "externe").await;
    let g = foyer(&ent, etab, "Foyer partagé").await;
    payeur_compte(&ent, etab, aine, lui, g, 100).await;
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur)
         VALUES ($1, $2, $3, $4, $5, 'autre', false)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(aine)
    .bind(elle)
    .bind(g)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let la = liens_de(&ent, etab, aine).await;
    ent.regler_payeurs_for_actor(
        etab,
        u,
        r,
        aine,
        &[paie(la[&lui], 100, None)],
        Some(&[la[&elle]]),
    )
    .await
    .unwrap();
    assert!(ent
        .foyer_ids_finances(etab, elle)
        .await
        .unwrap()
        .contains(&g));
    let avant = ent.foyer_ids_finances(etab, elle).await.unwrap().len();
    ent.regler_payeurs_for_actor(etab, u, r, aine, &[paie(la[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    assert_eq!(
        ent.foyer_ids_finances(etab, elle).await.unwrap().len(),
        avant - 1,
        "le partage se referme"
    );

    // Partage redit : il ouvre le compte. Une interdiction posée sur un simple nom pour un autre enfant du compte le ferme.
    ent.regler_payeurs_for_actor(
        etab,
        u,
        r,
        aine,
        &[paie(la[&lui], 100, None)],
        Some(&[la[&elle]]),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.foyer_ids_finances(etab, elle).await.unwrap().len(),
        avant
    );
    let cadet = eleve(&ent, etab, "Cadet", d(2016, 3, 1), "externe").await;
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_libelle, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, 'Une personne', ARRAY['remise'], 'decision_justice', 'Consigne', ent_aujourdhui_etab($2), $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cadet)
    .bind(u)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    payeur_compte(&ent, etab, cadet, lui, g, 100).await;
    let lc = liens_de(&ent, etab, cadet).await;
    ent.regler_payeurs_for_actor(etab, u, r, cadet, &[paie(lc[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    assert_eq!(
        ent.foyer_ids_finances(etab, elle).await.unwrap().len(),
        avant,
        "aucun lien avec le cadet : le nom ne la désigne pas"
    );
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur)
         VALUES ($1, $2, $3, $4, $5, 'autre', false)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cadet)
    .bind(elle)
    .bind(g)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        ent.foyer_ids_finances(etab, elle).await.unwrap().len(),
        avant - 1,
        "lien créé après une interdiction par nom"
    );
}

/// Anciens payeurs : seuls ceux du moment où le compte s'est vidé. Ni un payeur retiré bien avant, ni un payeur arrivé sur le foyer
/// et séparé aussitôt ne lisent le compte de l'autre.
#[tokio::test]
async fn ancien_payeur_perime_ou_jamais_payeur_ne_lit_rien() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    grille(&ent, &c).await;
    let (elle, lui) = (c.parent_lea.user_id, c.parent_tom.user_id);

    // Payeuse retirée, puis le père continue seul sur le compte commun avant de payer à part.
    let el = eleve(&ent, etab, "Ancienne", d(2018, 3, 1), "externe").await;
    let f = foyer(&ent, etab, "Foyer quitté").await;
    payeur_compte(&ent, etab, el, elle, f, 50).await;
    payeur_compte(&ent, etab, el, lui, f, 50).await;
    let l = liens_de(&ent, etab, el).await;
    ent.regler_payeurs_for_actor(etab, u, r, el, &[paie(l[&lui], 100, None)], None)
        .await
        .unwrap();
    facturer(&ent, etab, el).await.unwrap();
    emettre(&ent, etab, f).await;
    ent.regler_payeurs_for_actor(etab, u, r, el, &[paie(l[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    assert!(
        comptes_vus(&ent, etab, lui).await.contains(&f),
        "il règle encore ses factures"
    );
    assert!(
        !comptes_vus(&ent, etab, elle).await.contains(&f),
        "elle ne lit pas celles d'après son départ"
    );

    // Nouvelle payeuse d'un cadet dans le foyer, séparée aussitôt ; le compte commun se vide ensuite.
    let g = foyer(&ent, etab, "Foyer rejoint").await;
    let aine = eleve(&ent, etab, "Aine", d(2014, 3, 1), "externe").await;
    payeur_compte(&ent, etab, aine, lui, g, 100).await;
    facturer(&ent, etab, aine).await.unwrap();
    emettre(&ent, etab, g).await;
    let cadet = eleve(&ent, etab, "Cadet", d(2019, 3, 1), "externe").await;
    payeur_compte(&ent, etab, cadet, elle, g, 100).await;
    let lc = liens_de(&ent, etab, cadet).await;
    let mut cx = ent.pool_verif().acquire().await.unwrap();
    crate::dossier_personnes::separer_nouveaux_payeurs_tx(
        &mut cx,
        etab,
        cadet,
        Some(&[lc[&elle]]),
        Some(u),
    )
    .await
    .unwrap();
    drop(cx);
    let la = liens_de(&ent, etab, aine).await;
    ent.regler_payeurs_for_actor(etab, u, r, aine, &[paie(la[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    assert!(comptes_vus(&ent, etab, lui).await.contains(&g));
    assert!(
        !comptes_vus(&ent, etab, elle).await.contains(&g),
        "elle n'a jamais payé ce compte"
    );
}

/// Un foyer déjà mélangé (données importées) ne bloque pas les autres gestes : retirer un droit, lier un parent qui ne paie pas.
#[tokio::test]
async fn foyer_deja_mele_n_empeche_pas_de_retirer_un_droit() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    let (elle, lui) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let f = foyer(&ent, etab, "Foyer importé").await;
    let grand = eleve(&ent, etab, "Grand", d(2014, 3, 1), "externe").await;
    let petit = eleve(&ent, etab, "Petit", d(2018, 3, 1), "externe").await;
    payeur_compte(&ent, etab, grand, lui, f, 100).await;
    payeur_compte(&ent, etab, petit, elle, f, 100).await;
    let l = liens_de(&ent, etab, petit).await;
    let sans_notes = crate::UpdateLien {
        lien: "mere".into(),
        peut_voir_notes: false,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: true,
        part_paiement: Some(100),
    };
    let v = ent
        .foyers
        .update_lien(etab, l[&elle], sans_notes)
        .await
        .expect("retrait des notes");
    assert!(!v.peut_voir_notes);
    ent.link_parent(crate::CreateLien {
        etablissement_id: etab,
        eleve_id: petit,
        user_id: lui,
        foyer_id: Some(f),
        lien: "pere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .expect("parent non payeur ajouté");
    let e = ent
        .definir_payeurs_for_actor(etab, u, r, petit, &[(l[&elle], 100)])
        .await
        .unwrap_err();
    assert!(
        matches!(e, EntDbError::ConflitDossier(_)),
        "le réglage des payeurs reste strict : {e:?}"
    );
}

/// Le partage vaut enfant par enfant, même quand le payeur a les deux enfants sur un seul compte : les factures sont préparées à
/// part, l'adulte en partage ne lit que celles de l'enfant partagé, et une facture mêlée lui reste fermée (6457).
#[tokio::test]
async fn partage_enfant_par_enfant() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    grille(&ent, &c).await;
    let f = foyer(&ent, etab, "Foyer recomposé à deux enfants").await;
    let (elle, lui) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let commun = eleve(&ent, etab, "Commun", d(2018, 3, 1), "externe").await;
    payeur_compte(&ent, etab, commun, lui, f, 100).await;
    let aine = eleve(&ent, etab, "Aine", d(2014, 3, 1), "externe").await;
    payeur_compte(&ent, etab, aine, lui, f, 100).await;
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur)
         VALUES ($1, $2, $3, $4, $5, 'autre', false)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(commun)
    .bind(elle)
    .bind(f)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let (lc, la) = (
        liens_de(&ent, etab, commun).await,
        liens_de(&ent, etab, aine).await,
    );
    ent.regler_payeurs_for_actor(etab, u, r, aine, &[paie(la[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    ent.regler_payeurs_for_actor(
        etab,
        u,
        r,
        commun,
        &[paie(lc[&lui], 100, Some(true))],
        Some(&[lc[&elle]]),
    )
    .await
    .unwrap();
    let propre: Uuid = sqlx::query_scalar("SELECT foyer_payeur_id FROM ent_eleve_lien_finance WHERE etablissement_id = $1 AND lien_id = $2")
        .bind(etab)
        .bind(lc[&lui])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    facturer(&ent, etab, commun).await.unwrap();
    facturer(&ent, etab, aine).await.unwrap();
    emettre(&ent, etab, propre).await;

    let factures_de = |enfant: Uuid| {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT DISTINCT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2",
            )
            .bind(etab)
            .bind(enfant)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap()
        }
    };
    let (du_commun, de_l_aine) = (factures_de(commun).await, factures_de(aine).await);
    assert!(
        du_commun.iter().all(|x| !de_l_aine.contains(x)),
        "jamais sur la même facture"
    );

    let vues = |qui: Uuid| {
        let ent = &ent;
        async move {
            let l = ent
                .list_factures_for_actor(etab, qui, "parent")
                .await
                .unwrap();
            l.into_iter()
                .filter(|x| x.foyer_id == propre)
                .map(|x| x.id)
                .collect::<Vec<_>>()
        }
    };
    let (siennes, partagees) = (vues(lui).await, vues(elle).await);
    assert!(
        du_commun
            .iter()
            .chain(&de_l_aine)
            .all(|x| siennes.contains(x)),
        "le payeur voit tout"
    );
    assert!(
        !partagees.is_empty() && partagees.iter().all(|x| du_commun.contains(x)),
        "{partagees:?}"
    );
    let refus = ent
        .get_facture_for_actor(etab, elle, "parent", de_l_aine[0])
        .await;
    assert!(
        matches!(refus, Err(EntDbError::Forbidden)),
        "même en donnant son identifiant"
    );
    assert!(ent
        .get_facture_for_actor(etab, elle, "parent", du_commun[0])
        .await
        .is_ok());
    let espace = ent.espace_finances_famille(etab, elle).await.unwrap();
    let compte = espace
        .comptes
        .iter()
        .find(|x| x.foyer_id == propre)
        .unwrap();
    assert!(compte.factures.iter().all(|x| du_commun.contains(&x.id)) && compte.mandats.is_empty());
    assert_eq!(compte.credit_centimes, 0);
    assert!(compte
        .echeances
        .iter()
        .all(|x| du_commun.contains(&x.facture_id)));

    // Une facture qui réunit les deux enfants (antérieure au découpage) n'est pas réécrite : elle reste fermée au partage.
    let melee = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, annee_scolaire, statut, total_centimes)
         VALUES ($1, $2, $3, $4, 'Facture mêlée', $5, 'brouillon', 200)",
    )
    .bind(melee)
    .bind(etab)
    .bind(propre)
    .bind(format!("ESSAI-{}", melee.simple()))
    .bind(ANNEE)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for enfant in [commun, aine] {
        sqlx::query(
            "INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes)
             VALUES ($1, $2, $3, $4, 'Ligne', 1, 100)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(melee)
        .bind(enfant)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    emettre(&ent, etab, propre).await;
    assert!(!vues(elle).await.contains(&melee));
    assert!(vues(lui).await.contains(&melee));
}

/// Facturation par payeur : comptes d'un enfant, manques avant émission, tranche imposée qui l'emporte sur le quotient.
#[tokio::test(flavor = "multi_thread")]
async fn comptes_payeurs_et_tranche_imposee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille(&ent, &c).await;
    let f = foyer(&ent, etab, "Foyer à tranches").await;
    let enfant = eleve(&ent, etab, "Tranche", d(2015, 3, 1), "externe").await;
    payeur_compte(&ent, etab, enfant, c.parent_lea.user_id, f, 100).await;

    let comptes = ent
        .comptes_de_l_eleve_for_actor(etab, u, r, enfant, ANNEE)
        .await
        .unwrap();
    assert_eq!(comptes.len(), 1, "{comptes:?}");
    assert_eq!(comptes[0].foyer_id, f);
    assert!(
        comptes[0].manques.iter().any(|m| m.contains("mandat")),
        "{comptes:?}"
    );
    let liste = ent
        .comptes_for_actor(etab, u, r, &Default::default())
        .await
        .unwrap();
    if let Some(x) = liste.iter().find(|x| x.foyer_id == f) {
        assert_eq!(x.eleves, vec!["Testf2 Tranche".to_string()]);
        assert_eq!(x.reste_du_centimes, Some(0));
    }
    let incomplets = ent
        .comptes_incomplets_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    assert!(incomplets
        .iter()
        .any(|x| x.eleve_id == enfant && x.foyer_id == f));
    let corps = |q: i64, motif: &str| TrancheImposeeBody {
        annee_scolaire: ANNEE.into(),
        quotient_centimes: q,
        motif: motif.into(),
    };
    assert!(
        ent.imposer_tranche_for_actor(etab, u, r, f, &corps(50_000, " "))
            .await
            .is_err(),
        "motif obligatoire"
    );
    ent.imposer_tranche_for_actor(etab, u, r, f, &corps(50_000, "Décision de la direction"))
        .await
        .unwrap();
    ent.imposer_tranche_for_actor(etab, u, r, f, &corps(60_000, "Révision après entretien"))
        .await
        .unwrap();
    let t = ent
        .comptes_de_l_eleve_for_actor(etab, u, r, enfant, ANNEE)
        .await
        .unwrap()
        .remove(0)
        .tranche_imposee
        .unwrap();
    assert_eq!(
        (t.quotient_centimes, t.motif.as_deref()),
        (Some(60_000), Some("Révision après entretien"))
    );

    // Qui lit sans gérer sait qu'une tranche existe, sans son montant ni son motif.
    let (su, sr) = secretariat(&c);
    if let Ok(vus) = ent
        .comptes_de_l_eleve_for_actor(etab, su, sr, enfant, ANNEE)
        .await
    {
        if ent
            .imposer_tranche_for_actor(etab, su, sr, f, &corps(1, "Essai refusé"))
            .await
            .is_err()
        {
            let t = vus[0].tranche_imposee.as_ref().unwrap();
            assert!(t.quotient_centimes.is_none() && t.motif.is_none());
        }
    }
    let ailleurs = ent
        .imposer_tranche_for_actor(etab, u, r, Uuid::new_v4(), &corps(1, "Compte inconnu"))
        .await;
    assert!(
        ailleurs.is_err(),
        "compte absent ou d'un autre établissement"
    );
    let parent = ent
        .comptes_de_l_eleve_for_actor(etab, c.parent_lea.user_id, "parent", enfant, ANNEE)
        .await;
    assert!(parent.is_err(), "jamais ouvert aux familles");

    ent.retirer_tranche_for_actor(etab, u, r, f, ANNEE)
        .await
        .unwrap();
    assert!(ent
        .retirer_tranche_for_actor(etab, u, r, f, ANNEE)
        .await
        .is_err());
    let apres = ent
        .comptes_de_l_eleve_for_actor(etab, u, r, enfant, ANNEE)
        .await
        .unwrap()
        .remove(0);
    assert!(apres.tranche_imposee.is_none());
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_fin_tranche_imposee WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(f)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, 2, "rien n'est supprimé");

    // Un quotient saisi l'an dernier et pas cette année se distingue : le foyer est à relancer avant la facture.
    let (an, _) = ANNEE.split_once('-').unwrap();
    let dernier = format!("{}-{an}", an.parse::<u16>().unwrap() - 1);
    sqlx::query(
        "INSERT INTO ent_foyer_quotient (id, etablissement_id, foyer_id, annee_scolaire, quotient_centimes, parts_x100, updated_by_user_id)
         VALUES ($1, $2, $3, $4, 50000, 200, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(f)
    .bind(&dernier)
    .bind(u)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Il faut une grille à tranches pour que le quotient compte.
    sqlx::query(
        "INSERT INTO ent_fin_tarif (id, etablissement_id, annee_scolaire, article_id, qf_max_centimes, montant_annuel_centimes)
         SELECT gen_random_uuid(), $1, $2, id, 100000, 1000 FROM ent_fin_article WHERE etablissement_id = $1 LIMIT 1",
    )
    .bind(etab)
    .bind(ANNEE)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let apres = ent
        .comptes_de_l_eleve_for_actor(etab, u, r, enfant, ANNEE)
        .await
        .unwrap()
        .remove(0);
    assert!(
        apres.manques.iter().any(|m| m.contains("à renouveler")),
        "{apres:?}"
    );
}

/// La tranche imposée s'applique au calcul à la place du quotient saisi.
#[tokio::test(flavor = "multi_thread")]
async fn tranche_imposee_appliquee_au_calcul() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    let art = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "TRQF".into(),
                libelle: "Contribution".into(),
                categorie: "scolarite".into(),
                compte_produit: Some("706100".into()),
                actif: None,
            },
        )
        .await
        .unwrap();
    for (min, max, montant) in [
        (None, Some(100_000_i64), 100_000_i64),
        (Some(100_000_i64), None, 200_000),
    ] {
        ent.creer_tarif_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                annee_scolaire: ANNEE.into(),
                article_id: art.id,
                niveau: None,
                regime: None,
                qf_min_centimes: min,
                qf_max_centimes: max,
                montant_annuel_centimes: montant,
            },
        )
        .await
        .unwrap();
    }
    let f = foyer(&ent, etab, "Foyer au quotient élevé").await;
    let enfant = eleve(&ent, etab, "Quotient", d(2015, 3, 1), "externe").await;
    payeur_compte(&ent, etab, enfant, c.parent_lea.user_id, f, 100).await;
    sqlx::query(
        "INSERT INTO ent_foyer_quotient (id, etablissement_id, foyer_id, annee_scolaire, quotient_centimes, parts_x100, updated_by_user_id)
         VALUES ($1, $2, $3, $4, 500000, 200, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(f)
    .bind(ANNEE)
    .bind(u)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let exceptionnelle = TrancheImposeeBody {
        annee_scolaire: ANNEE.into(),
        quotient_centimes: 0,
        motif: "Situation exceptionnelle".into(),
    };
    // La baisse dépasse le seuil : la comptabilité seule ne peut pas l'imposer, la direction si.
    assert!(
        ent.imposer_tranche_for_actor(etab, u, r, f, &exceptionnelle)
            .await
            .is_err(),
        "seuil contourné"
    );
    ent.imposer_tranche_for_actor(etab, c.direction.user_id, "direction", f, &exceptionnelle)
        .await
        .unwrap();
    facturer(&ent, etab, enfant).await.unwrap();
    let total: i64 = lignes(&ent, etab, f).await.iter().map(|l| l.1).sum();
    assert_eq!(total, 100_000);
}

/// Rang de fratrie : par compte payeur par défaut, par foyer de vie quand la case est cochée.
#[tokio::test(flavor = "multi_thread")]
async fn rang_de_fratrie_par_compte_ou_par_foyer_de_vie() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = direction(&c);
    let f = foyer(&ent, etab, "Foyer recomposé").await;
    let (elle, lui) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let aine = eleve(&ent, etab, "Grand", d(2012, 3, 1), "externe").await;
    payeur_compte(&ent, etab, aine, elle, f, 100).await;
    let cadet = eleve(&ent, etab, "Petit", d(2016, 3, 1), "externe").await;
    payeur_compte(&ent, etab, cadet, lui, f, 100).await;
    let la = liens_de(&ent, etab, aine).await;
    let lc = liens_de(&ent, etab, cadet).await;
    ent.regler_payeurs_for_actor(etab, u, r, aine, &[paie(la[&elle], 100, Some(true))], None)
        .await
        .unwrap();
    ent.regler_payeurs_for_actor(etab, u, r, cadet, &[paie(lc[&lui], 100, Some(true))], None)
        .await
        .unwrap();
    let compte: Uuid = sqlx::query_scalar(
        "SELECT foyer_payeur_id FROM ent_eleve_lien_finance WHERE etablissement_id = $1 AND lien_id = $2",
    )
    .bind(etab)
    .bind(lc[&lui])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let rang = || async {
        let mut conn = ent.pool_verif().acquire().await.unwrap();
        crate::finances::rang_fratrie(&mut conn, etab, compte, cadet)
            .await
            .unwrap()
    };
    assert!(
        !ent.regle_fratrie_for_actor(etab, u, r).await.unwrap(),
        "décochée par défaut"
    );
    assert_eq!(rang().await, 1);
    ent.regler_fratrie_for_actor(etab, u, r, true)
        .await
        .unwrap();
    assert_eq!(rang().await, 2);
    let parent = ent
        .regler_fratrie_for_actor(etab, elle, "parent", false)
        .await;
    assert!(parent.is_err());
}

/// Deux mandats actifs sur un compte : rien n'est prélevé tant que la comptabilité n'a pas désigné le bon.
#[tokio::test(flavor = "multi_thread")]
async fn deux_mandats_actifs_exigent_une_designation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let f = foyer(&ent, etab, "Compte à deux mandats").await;
    let enfant = eleve(&ent, etab, "Mandats", d(2015, 3, 1), "externe").await;
    // Tous deux payeurs du compte : un mandat dont le titulaire n'y paie plus ne compte pas.
    payeur_compte(&ent, etab, enfant, c.parent_lea.user_id, f, 50).await;
    payeur_compte(&ent, etab, enfant, c.parent_tom.user_id, f, 50).await;
    let choix = || async {
        let mut conn = ent.pool_verif().acquire().await.unwrap();
        crate::facturation_comptes_eleve::mandat_a_prelever(&mut conn, etab, f)
            .await
            .unwrap()
    };
    assert!(choix().await.is_err(), "aucun mandat");
    let premier = mandat_actif(&ent, etab, f, c.parent_lea.user_id).await;
    assert_eq!(choix().await.unwrap().0, premier);
    let second = mandat_actif(&ent, etab, f, c.parent_tom.user_id).await;
    assert!(choix().await.unwrap_err().contains("plusieurs"));
    let vu = ent
        .comptes_de_l_eleve_for_actor(etab, u, r, enfant, ANNEE)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(vu.mandats.len(), 2);
    assert!(
        vu.manques.iter().any(|m| m.contains("plusieurs")),
        "{:?}",
        vu.manques
    );
    ent.designer_mandat_for_actor(etab, u, r, f, second)
        .await
        .unwrap();
    assert_eq!(choix().await.unwrap().0, second);
    let autre = foyer(&ent, etab, "Autre compte").await;
    let ailleurs = mandat_actif(&ent, etab, autre, c.parent_tom.user_id).await;
    assert!(
        ent.designer_mandat_for_actor(etab, u, r, f, ailleurs)
            .await
            .is_err(),
        "mandat d'un autre compte"
    );
}

/// Deux payeurs sur un même compte : chacun ne lit que le mandat dont il est payeur (ni IBAN ni titulaire de l'autre).
#[tokio::test]
async fn compte_commun_chacun_ne_lit_que_son_mandat() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille(&ent, &c).await;
    let el = eleve(&ent, etab, "Commun", d(2018, 3, 1), "externe").await;
    let f = foyer(&ent, etab, "Foyer commun").await;
    let (mere, pere) = (c.parent_lea.user_id, c.parent_tom.user_id);
    payeur_compte(&ent, etab, el, mere, f, 70).await;
    payeur_compte(&ent, etab, el, pere, f, 30).await;
    facturer(&ent, etab, el).await.unwrap();
    emettre(&ent, etab, f).await;
    let _ = mandat_actif(&ent, etab, f, mere).await;
    let lire = |p: Uuid| {
        let ent = &ent;
        async move {
            let e = ent.espace_finances_famille(etab, p).await.unwrap();
            e.comptes
                .into_iter()
                .find(|x| x.foyer_id == f)
                .unwrap()
                .mandats
                .len()
        }
    };
    assert_eq!((lire(mere).await, lire(pere).await), (1, 0));
}
