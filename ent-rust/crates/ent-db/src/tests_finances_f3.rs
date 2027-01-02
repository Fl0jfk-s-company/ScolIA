//! Socle 24, lot F3 : catalogue d'articles qualifiés, grilles tarifaires versionnées et votées, tranches de
//! quotient, simulateur de scénarios, familles types, état des contributions — contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés (exigés en CI).
//!
//! Chaque scénario crée un établissement neuf (`seed_labo_cast`) ; année facturée 2030-2031 (lointaine :
//! aucune dépendance à l'horloge réelle, toutes les dates sont fixes).

use super::*;
use crate::service::RefusMetier;
use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::finances::*;
use ent_types::finances_comptes::*;
use ent_types::finances_grilles::*;
use uuid::Uuid;

const ANNEE: &str = "2030-2031";

/// Jour de référence des tests (jamais l'horloge réelle, règle 33) : 1er juillet 2030, après le vote du 20 juin.
fn jour_test() -> NaiveDate {
    NaiveDate::from_ymd_opt(2030, 7, 1).unwrap()
}

/// Vote au jour de référence fixe (le service lit sinon le jour de l'établissement).
trait VoterAuJourFixe {
    async fn voter_grille_test(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
        b: &VoteGrilleBody,
    ) -> Result<GrilleVersionDto, EntDbError>;
}
impl VoterAuJourFixe for PgEnt {
    async fn voter_grille_test(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
        b: &VoteGrilleBody,
    ) -> Result<GrilleVersionDto, EntDbError> {
        self.voter_grille_au_jour(etab, actor, role, version, b, jour_test())
            .await
    }
}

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

/// Erreur de base attendue : SQLSTATE exact et message (un échec pour une autre raison ne passe pas).
fn erreur_base(e: &sqlx::Error, sqlstate: &str, message: &str) {
    let db = e
        .as_database_error()
        .unwrap_or_else(|| panic!("erreur de base attendue, reçu : {e}"));
    assert_eq!(db.code().as_deref(), Some(sqlstate), "{e}");
    assert!(db.message().contains(message), "{e}");
}

fn conflit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Conflit, _)) | Err(EntDbError::ConflitDossier(_))
    )
}
fn interdit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _)))
}
fn invalide<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::SaisieInvalide(_)))
}
fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}
fn refuse<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

async fn eleve(ent: &PgEnt, etab: Uuid, prenom: &str, regime: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance)
         VALUES ($1, $2, 'Testf3', $3, 'actif', $4, '2018-03-01')",
    )
    .bind(id)
    .bind(etab)
    .bind(prenom)
    .bind(regime)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn foyer_payeur(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid, libelle: &str) -> Uuid {
    foyer_payeur_id(ent, etab, eleve, user, libelle, Uuid::new_v4()).await
}

/// Même foyer payeur, d'identifiant imposé (clés de complément : un UUID qui commence par `c` ou `m`).
async fn foyer_payeur_id(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    user: Uuid,
    libelle: &str,
    f: Uuid,
) -> Uuid {
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, $3)")
        .bind(f)
        .bind(etab)
        .bind(libelle)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur, part_paiement)
         VALUES ($1, $2, $3, $4, $5, 'mere', true, 100)",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(user).bind(f)
    .execute(ent.pool_verif()).await.unwrap();
    f
}

/// Lance le moteur de génération pour un élève (même chemin que FIN-02 et que l'inscription validée).
async fn facturer(ent: &PgEnt, etab: Uuid, eleve: Uuid) {
    facturer_depuis(ent, etab, eleve, None).await;
}

/// Même génération pour un élève entré à `depuis` : le tarif se choisit **mois par mois**, au premier jour de chaque
/// mois dû (D-069, M-A) ; le jour de la génération n'intervient pas (donc aucune horloge dans les tests).
async fn facturer_depuis(ent: &PgEnt, etab: Uuid, eleve: Uuid, depuis: Option<NaiveDate>) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        eleve,
        depuis,
        None,
        Default::default(),
    )
    .await
    .unwrap()
    .expect("facturation de l'élève");
    tx.commit().await.unwrap();
}

async fn article_modele(ent: &PgEnt, c: &LaboCast, modele: &str, code: &str) -> ArticleQualifieDto {
    let (u, r) = compta(c);
    ent.article_depuis_modele_for_actor(
        c.etablissement_id,
        u,
        r,
        &ArticleDepuisModeleBody {
            modele_code: modele.into(),
            code: Some(code.into()),
            libelle: None,
            compte_produit: None,
        },
    )
    .await
    .unwrap()
}

fn tarif_body(article: Uuid, montant: i64, defaut: bool) -> TarifGrilleBody {
    TarifGrilleBody {
        classe_id: None,
        mef_id: None,
        site_id: None,
        statut_apprenant: None,
        article_id: article,
        niveau: None,
        regime: None,
        qf_min_centimes: None,
        qf_max_centimes: None,
        montant_annuel_centimes: montant,
        tarif_par_defaut: Some(defaut),
    }
}

/// Grille de l'année avec deux articles qualifiés (contribution 1 200 €, demi-pension 450 €), proposée par la
/// comptabilité. Renvoie (version, article contribution, article demi-pension).
async fn grille_proposee(ent: &PgEnt, c: &LaboCast) -> (Uuid, Uuid, Uuid) {
    let (u, r) = compta(c);
    let etab = c.etablissement_id;
    let contrib = article_modele(ent, c, "CONTRIBUTION", "CONTRIB").await;
    let dp = article_modele(ent, c, "DEMI_PENSION", "DP").await;
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(contrib.id, 120_000, true))
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(dp.id, 45_000, true))
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    (v.id, contrib.id, dp.id)
}

/// Établissement **antérieur à la 523** : qualification non exigée (valeur transitoire, M7). Les scénarios qui
/// créent des articles « à l'ancienne » ou émettent sans catalogue qualifié se placent dans cet état ; le défaut
/// d'un établissement créé après la 523 (exigée) est éprouvé par `f3r_m7_*`.
pub(crate) async fn etablissement_anterieur(ent: &PgEnt, etab: Uuid) {
    sqlx::query(
        "INSERT INTO ent_fin_parametres (etablissement_id, exiger_qualification_articles) VALUES ($1, false)
         ON CONFLICT (etablissement_id) DO UPDATE SET exiger_qualification_articles = false",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

fn vote(reference: &str) -> VoteGrilleBody {
    VoteGrilleBody {
        vote_le: d(2030, 6, 20),
        reference: reference.into(),
        document_id: None,
    }
}

async fn journal_contient(ent: &PgEnt, etab: Uuid, action: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_journal WHERE etablissement_id = $1 AND action = $2",
    )
    .bind(etab)
    .bind(action)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    n
}

// ───────────────────────── Catalogue (FAC-103 à FAC-106, R-F9, MIG-6) ─────────────────────────

/// Un modèle crée un article **déjà qualifié** (nature, TVA, unité, mode) ; un article existant reste non
/// qualifié avec une **proposition** ; la qualification est validée par la comptabilité ; nature et TVA se
/// figent dès qu'une ligne existe ; les rôles sans droit n'accèdent à rien.
#[tokio::test]
async fn f3_catalogue_modele_qualification_et_nature_figee() {
    let Some((ent, c)) = labo().await else { return };
    etablissement_anterieur(&ent, c.etablissement_id).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (us, rs) = secretariat(&c);
    assert!(
        refuse(ent.modeles_articles_for_actor(etab, us, rs).await),
        "le secrétariat n'a pas le catalogue"
    );
    assert!(
        ent.modeles_articles_for_actor(etab, u, r)
            .await
            .unwrap()
            .len()
            >= 15
    );

    let repas = article_modele(&ent, &c, "DEMI_PENSION_REPAS", "REPAS").await;
    assert!(repas.qualifie && repas.proposition.is_none());
    assert_eq!(repas.nature_legale.as_deref(), Some("demi_pension"));
    assert_eq!(
        (repas.unite.as_deref(), repas.mode.as_str()),
        (Some("repas"), "reel")
    );
    // même code : conflit ; modèle inconnu : refus
    assert!(conflit(
        ent.article_depuis_modele_for_actor(
            etab,
            u,
            r,
            &ArticleDepuisModeleBody {
                modele_code: "DEMI_PENSION_REPAS".into(),
                code: Some("REPAS".into()),
                libelle: None,
                compte_produit: None
            }
        )
        .await
    ));
    assert!(invalide(
        ent.article_depuis_modele_for_actor(
            etab,
            u,
            r,
            &ArticleDepuisModeleBody {
                modele_code: "INCONNU".into(),
                code: None,
                libelle: None,
                compte_produit: None
            }
        )
        .await
    ));
    // le modèle « pour compte de tiers » (APEL) porte son régime
    let apel = article_modele(&ent, &c, "COTISATION_APEL", "APEL").await;
    assert_eq!(apel.regime_tva.as_deref(), Some("pour_compte_tiers"));

    // Article existant (chemin historique) : non qualifié, proposition par règle, jamais appliquée seule.
    let ancien = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "ANCIEN".into(),
                libelle: "Ancien".into(),
                categorie: "internat".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    let cat = ent.articles_qualifies_for_actor(etab, u, r).await.unwrap();
    let a = cat.iter().find(|x| x.id == ancien.id).unwrap();
    assert!(!a.qualifie);
    assert_eq!(a.proposition.as_ref().unwrap().nature_legale, "internat");
    // Qualification invalide : taxable sans taux ; exonéré avec taux ; nature inconnue.
    let q = |nature: &str, regime: &str, taux: Option<i32>| QualifierArticleBody {
        nature_legale: nature.into(),
        regime_tva: regime.into(),
        taux_tva_bps: taux,
        unite: "annee".into(),
        mode: None,
        remboursable: None,
        soumis_reductions: None,
        soumis_remise_ordre: None,
    };
    assert!(invalide(
        ent.qualifier_article_for_actor(etab, u, r, ancien.id, &q("internat", "taxable", None))
            .await
    ));
    assert!(invalide(
        ent.qualifier_article_for_actor(
            etab,
            u,
            r,
            ancien.id,
            &q("internat", "exonere_261_4_4", Some(550))
        )
        .await
    ));
    assert!(invalide(
        ent.qualifier_article_for_actor(
            etab,
            u,
            r,
            ancien.id,
            &q("n_importe_quoi", "exonere_261_4_4", None)
        )
        .await
    ));
    assert!(refuse(
        ent.qualifier_article_for_actor(
            etab,
            us,
            rs,
            ancien.id,
            &q("internat", "exonere_261_4_4", None)
        )
        .await
    ));
    let ok = ent
        .qualifier_article_for_actor(
            etab,
            u,
            r,
            ancien.id,
            &q("internat", "exonere_261_4_4", None),
        )
        .await
        .unwrap();
    assert!(ok.qualifie && ok.proposition.is_none());
    // Une ligne de pièce porte désormais l'article : nature et TVA ne bougent plus (FAC-104).
    let el = eleve(&ent, etab, "Noé", "interne").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer F3-1").await;
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: ANNEE.into(),
            article_id: ancien.id,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 500_000,
        },
    )
    .await
    .unwrap();
    facturer(&ent, etab, el).await;
    let usage = ent
        .usage_article_for_actor(etab, u, r, ancien.id)
        .await
        .unwrap();
    assert_eq!(
        usage.nb_lignes, 0,
        "brouillons non comptés : seules les pièces émises"
    );
    assert!(conflit(
        ent.qualifier_article_for_actor(
            etab,
            u,
            r,
            ancien.id,
            &q("autre_motivee", "hors_champ", None)
        )
        .await
    ));
    let direct =
        sqlx::query("UPDATE ent_fin_article SET nature_legale = 'autre_motivee' WHERE id = $1")
            .bind(ancien.id)
            .execute(ent.pool_verif())
            .await;
    assert!(
        direct.is_err(),
        "déclencheur : nature figée dès qu'une ligne existe"
    );
    let retrait = sqlx::query("UPDATE ent_fin_article SET qualifie_le = NULL WHERE id = $1")
        .bind(repas.id)
        .execute(ent.pool_verif())
        .await;
    assert!(retrait.is_err(), "la qualification ne se retire pas");
    assert_eq!(journal_contient(&ent, etab, "article.qualifier").await, 1);
    assert_eq!(
        journal_contient(&ent, etab, "article.creer_depuis_modele").await,
        2
    );
    assert!(introuvable(
        ent.usage_article_for_actor(etab, u, r, Uuid::new_v4())
            .await
    ));
}

/// MIG-6 : quand l'établissement exige la qualification, une pièce dont un article n'est pas qualifié ne
/// s'émet pas ; elle s'émet une fois l'article qualifié ; la création d'un article « à l'ancienne » est refusée.
#[tokio::test]
async fn f3_emission_exige_un_article_qualifie() {
    let Some((ent, c)) = labo().await else { return };
    etablissement_anterieur(&ent, c.etablissement_id).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let art = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "SCOL".into(),
                libelle: "Scolarité".into(),
                categorie: "scolarite".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: ANNEE.into(),
            article_id: art.id,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 900_000,
        },
    )
    .await
    .unwrap();
    let el = eleve(&ent, etab, "Lou", "externe").await;
    let f = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer F3-2").await;
    facturer(&ent, etab, el).await;
    let (brouillon,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab).bind(f).fetch_one(ent.pool_verif()).await.unwrap();
    // Défaut de transition : rien n'est exigé tant que l'établissement ne l'a pas décidé ; le compte des
    // articles à qualifier est annoncé.
    let rg = ent.reglages_grilles_for_actor(etab, u, r).await.unwrap();
    assert!(
        !rg.exiger_qualification_articles
            && rg.grille_second_regard
            && rg.articles_non_qualifies == 1
    );
    // Seule la comptabilité / direction (droit `parametrer`) règle l'exigence.
    let (us, rs) = secretariat(&c);
    assert!(refuse(
        ent.definir_reglages_grilles_for_actor(
            etab,
            us,
            rs,
            &ReglagesGrillesBody {
                exiger_qualification_articles: Some(true),
                grille_second_regard: None
            }
        )
        .await
    ));
    let rg = ent
        .definir_reglages_grilles_for_actor(
            etab,
            u,
            r,
            &ReglagesGrillesBody {
                exiger_qualification_articles: Some(true),
                grille_second_regard: None,
            },
        )
        .await
        .unwrap();
    assert!(
        rg.exiger_qualification_articles && rg.grille_second_regard,
        "le second regard reste actif"
    );
    let rapport = ent
        .emettre_for_actor(
            etab,
            u,
            r,
            &EmissionBody {
                factures: vec![brouillon],
            },
        )
        .await
        .unwrap();
    assert!(
        rapport.emises.is_empty()
            && rapport.refus.len() == 1
            && rapport.refus[0].motif.contains("non qualifié"),
        "{rapport:?}"
    );
    // Création « à l'ancienne » refusée : il faut un modèle ou la qualification.
    assert!(conflit(
        ent.enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "NEUF".into(),
                libelle: "Neuf".into(),
                categorie: "frais".into(),
                compte_produit: None,
                actif: None
            }
        )
        .await
    ));
    ent.qualifier_article_for_actor(
        etab,
        u,
        r,
        art.id,
        &QualifierArticleBody {
            nature_legale: "contribution_r442_48_2".into(),
            regime_tva: "exonere_261_4_4".into(),
            taux_tva_bps: None,
            unite: "annee".into(),
            mode: None,
            remboursable: None,
            soumis_reductions: None,
            soumis_remise_ordre: None,
        },
    )
    .await
    .unwrap();
    let rapport = ent
        .emettre_for_actor(
            etab,
            u,
            r,
            &EmissionBody {
                factures: vec![brouillon],
            },
        )
        .await
        .unwrap();
    assert_eq!(rapport.emises.len(), 1, "{rapport:?}");
    assert_eq!(journal_contient(&ent, etab, "grille.reglages").await, 1);
}

// ───────────────────────── Grilles (R-F10, R-F23, FAC-116 à FAC-129) ─────────────────────────

/// Cycle complet : brouillon → proposée → votée → en vigueur ; second regard ; gel par la base (tarifs, tranches,
/// transitions) ; la génération ne facture que la grille en vigueur ; correction par nouvelle version ; publication.
#[tokio::test]
async fn f3_cycle_de_vie_gel_correction_et_publication() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    // Tarif historique : valable tant qu'aucune grille n'est en vigueur pour l'année.
    let (v, contrib, dp) = grille_proposee(&ent, &c).await;
    let detail = ent.grille_for_actor(etab, u, r, v).await.unwrap();
    assert_eq!(detail.version.statut, "proposee");
    assert_eq!((detail.version.numero, detail.tarifs.len()), (1, 2));
    // Proposée : plus aucune modification possible par le service.
    assert!(conflit(
        ent.ajouter_tarif_grille_for_actor(etab, u, r, v, &tarif_body(contrib, 1, false))
            .await
    ));
    assert!(conflit(
        ent.appliquer_hausse_for_actor(
            etab,
            u,
            r,
            v,
            &HausseBody {
                mode: ModeHausse::Montant,
                valeur: 100,
                arrondi: Arrondi::Aucun,
                article_id: None,
                niveaux: Vec::new(),
                regimes: Vec::new(),
                exclus: Vec::new(),
                apercu: false
            }
        )
        .await
    ));
    assert!(conflit(
        ent.definir_tranches_for_actor(etab, u, r, v, &TranchesBody { tranches: vec![] })
            .await
    ));
    // R-F23 : la comptabilité ne vote pas (droit absent) ; celui qui a proposé ne vote pas non plus.
    assert!(refuse(
        ent.voter_grille_test(etab, u, r, v, &vote("CA du 20 juin"))
            .await
    ));
    // Direction : vote valide ; référence obligatoire, vote d'une grille déjà votée refusé.
    assert!(invalide(
        ent.voter_grille_test(etab, ud, rd, v, &vote("   ")).await
    ));
    let votee = ent
        .voter_grille_test(etab, ud, rd, v, &vote("CA du 20 juin"))
        .await
        .unwrap();
    assert_eq!(
        (votee.statut.as_str(), votee.vote_reference.as_deref()),
        ("votee", Some("CA du 20 juin"))
    );
    assert!(conflit(
        ent.voter_grille_test(etab, ud, rd, v, &vote("encore"))
            .await
    ));
    // Le gel est tenu par la base elle-même, pas seulement par le service (R-F10).
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "UPDATE ent_fin_tarif SET montant_annuel_centimes = 1 WHERE grille_version_id = $1"
    )
    .bind(v)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_fin_tarif WHERE grille_version_id = $1")
            .bind(v)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_fin_tarif SET actif = false WHERE grille_version_id = $1")
            .bind(v)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("INSERT INTO ent_fin_tarif (id, etablissement_id, annee_scolaire, article_id, montant_annuel_centimes, grille_version_id) VALUES (gen_random_uuid(), $1, $2, $3, 5, $4)")
        .bind(etab).bind(ANNEE).bind(contrib).bind(v).execute(pool).await.is_err());
    assert!(
        sqlx::query("UPDATE ent_fin_grille_version SET libelle = 'autre' WHERE id = $1")
            .bind(v)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_fin_grille_version SET statut = 'brouillon' WHERE id = $1")
            .bind(v)
            .execute(pool)
            .await
            .is_err(),
        "transition interdite"
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_grille_version WHERE id = $1")
            .bind(v)
            .execute(pool)
            .await
            .is_err()
    );
    // Un tarif historique n'est plus saisi sur une année qui a une grille votée.
    assert!(conflit(
        ent.creer_tarif_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                annee_scolaire: ANNEE.into(),
                article_id: contrib,
                niveau: None,
                regime: None,
                qf_min_centimes: None,
                qf_max_centimes: None,
                montant_annuel_centimes: 7
            }
        )
        .await
    ));
    // Mise en vigueur : par la comptabilité (`tarifs`), seulement une grille votée.
    let en_vigueur = ent
        .mettre_en_vigueur_for_actor(etab, u, r, v, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    assert_eq!(
        (en_vigueur.statut.as_str(), en_vigueur.en_vigueur_du),
        ("en_vigueur", Some(d(2030, 9, 1)))
    );
    // La génération facture au tarif de la grille en vigueur (1 200 €), pas à un autre.
    let el = eleve(&ent, etab, "Mia", "externe").await;
    let f = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer F3-3").await;
    facturer(&ent, etab, el).await;
    let (total,): (i64,) = sqlx::query_as("SELECT COALESCE(sum(l.montant_unitaire_centimes * l.quantite), 0)::bigint FROM ent_fac_ligne l JOIN ent_fac_facture fa ON fa.id = l.facture_id WHERE fa.etablissement_id = $1 AND fa.foyer_id = $2 AND l.categorie = 'scolarite'")
        .bind(etab).bind(f).fetch_one(pool).await.unwrap();
    assert_eq!(total, 120_000);

    // Correction (FAC-128) : nouvelle version en brouillon, copie, motif obligatoire ; la comptabilité ne corrige pas.
    assert!(refuse(
        ent.corriger_grille_for_actor(
            etab,
            u,
            r,
            v,
            &CorrectionGrilleBody {
                motif: "erreur".into(),
                effet_retroactif: false
            }
        )
        .await
    ));
    assert!(invalide(
        ent.corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v,
            &CorrectionGrilleBody {
                motif: "  ".into(),
                effet_retroactif: false
            }
        )
        .await
    ));
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v,
            &CorrectionGrilleBody {
                motif: "erreur de saisie sur la contribution".into(),
                effet_retroactif: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (v2.numero, v2.statut.as_str(), v2.remplace_id, v2.nb_tarifs),
        (2, "brouillon", Some(v), 2)
    );
    assert!(
        conflit(
            ent.corriger_grille_for_actor(
                etab,
                ud,
                rd,
                v,
                &CorrectionGrilleBody {
                    motif: "bis".into(),
                    effet_retroactif: false
                }
            )
            .await
        ),
        "une seule correction en cours"
    );
    // Le brouillon de correction est modifiable ; la grille en vigueur reste intacte tant que v2 n'est pas votée.
    let det2 = ent.grille_for_actor(etab, u, r, v2.id).await.unwrap();
    let t_contrib = det2
        .tarifs
        .iter()
        .find(|t| t.article_id == contrib)
        .unwrap();
    ent.modifier_tarif_grille_for_actor(
        etab,
        u,
        r,
        v2.id,
        t_contrib.id,
        &tarif_body(contrib, 118_000, true),
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    // la correction est rédigée par la direction : le second regard est une autre personne (administrateur)
    ent.voter_grille_test(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v2.id,
        &vote("CA du 3 octobre"),
    )
    .await
    .unwrap();
    let nouvelle = ent
        .mettre_en_vigueur_for_actor(
            etab,
            u,
            r,
            v2.id,
            &MiseEnVigueurBody {
                du: d(2030, 10, 15),
            },
        )
        .await
        .unwrap();
    assert_eq!(nouvelle.statut, "en_vigueur");
    let (anciennes,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_grille_version WHERE id = $1")
            .bind(v)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        anciennes, "close",
        "la version précédente est close : une seule en vigueur par année"
    );
    assert!(
        sqlx::query("UPDATE ent_fin_grille_version SET statut = 'en_vigueur' WHERE id = $1")
            .bind(v)
            .execute(pool)
            .await
            .is_err()
    );
    // Les pièces déjà générées ne changent pas : aucune réécriture rétroactive (proposition au lot F4).
    let (total2,): (i64,) = sqlx::query_as("SELECT COALESCE(sum(l.montant_unitaire_centimes * l.quantite), 0)::bigint FROM ent_fac_ligne l JOIN ent_fac_facture fa ON fa.id = l.facture_id WHERE fa.etablissement_id = $1 AND fa.foyer_id = $2 AND l.categorie = 'scolarite'")
        .bind(etab).bind(f).fetch_one(pool).await.unwrap();
    assert_eq!(total2, 120_000);
    let _ = dp;

    // Publication (FAC-129) : droit `publier` (direction) ; aucune donnée personnelle ; date posée une fois.
    assert!(refuse(
        ent.publier_grille_for_actor(etab, u, r, nouvelle.id).await
    ));
    let p1 = ent
        .publier_grille_for_actor(etab, ud, rd, nouvelle.id)
        .await
        .unwrap();
    let p2 = ent
        .publier_grille_for_actor(etab, ud, rd, nouvelle.id)
        .await
        .unwrap();
    assert_eq!(p1.publiee_le, p2.publiee_le);
    assert_eq!(p1.lignes.len(), 2);
    assert!(p1
        .lignes
        .iter()
        .any(|l| l.montant_annuel_centimes == 118_000));
    assert_eq!(
        journal_contient(&ent, etab, "grille.publier").await,
        1,
        "publiée une seule fois"
    );
    for a in [
        "grille.creer",
        "grille.proposer",
        "grille.voter",
        "grille.en_vigueur",
        "grille.corriger",
    ] {
        assert!(journal_contient(&ent, etab, a).await >= 1, "journal : {a}");
    }
    // Aucune charge d'événement ne porte montant ni libellé ; les événements ont bien été émis (non-vacuité).
    let (emis,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'facturation.grille_%'")
        .bind(etab).fetch_one(pool).await.unwrap();
    assert!(emis >= 5, "événements de grille émis : {emis}");
    let (fuites,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'facturation.grille_%' AND payload::text ~* '(centimes|montant|libelle)'")
        .bind(etab).fetch_one(pool).await.unwrap();
    assert_eq!(fuites, 0);
}

/// R-F23 : avec le second regard (défaut), celui qui a proposé ne vote pas ; l'établissement peut le désactiver
/// (une seule direction) ; l'abandon et le retour en brouillon sont motivés.
#[tokio::test]
async fn f3_second_regard_retour_brouillon_et_abandon() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (ud, rd) = direction(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let v = ent
        .creer_grille_for_actor(
            etab,
            ud,
            rd,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: Some("Grille direction".into()),
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, ud, rd, v.id, &tarif_body(contrib.id, 100_000, true))
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, ud, rd, v.id)
        .await
        .unwrap();
    assert!(
        interdit(ent.voter_grille_test(etab, ud, rd, v.id, &vote("CA")).await),
        "même personne : second regard"
    );
    // Retour en brouillon motivé (le conseil demande un changement), puis nouvelle proposition.
    assert!(invalide(
        ent.retour_brouillon_for_actor(
            etab,
            ud,
            rd,
            v.id,
            &RetourBrouillonBody { motif: " ".into() }
        )
        .await
    ));
    let b = ent
        .retour_brouillon_for_actor(
            etab,
            ud,
            rd,
            v.id,
            &RetourBrouillonBody {
                motif: "le conseil demande +1 %".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(b.statut, "brouillon");
    // L'établissement n'a qu'une direction : il désactive le second regard (paramètre, journalisé) — hors
    // proposition en cours, jamais pendant le vote (règle 3).
    ent.definir_reglages_grilles_for_actor(
        etab,
        ud,
        rd,
        &ReglagesGrillesBody {
            exiger_qualification_articles: None,
            grille_second_regard: Some(false),
        },
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, ud, rd, v.id)
        .await
        .unwrap();
    let votee = ent
        .voter_grille_test(etab, ud, rd, v.id, &vote("CA"))
        .await
        .unwrap();
    assert_eq!(votee.statut, "votee");
    assert!(
        conflit(
            ent.retour_brouillon_for_actor(
                etab,
                ud,
                rd,
                v.id,
                &RetourBrouillonBody {
                    motif: "trop tard".into()
                }
            )
            .await
        ),
        "une grille votée ne revient pas en brouillon"
    );
    assert!(conflit(
        ent.abandonner_grille_for_actor(
            etab,
            ud,
            rd,
            v.id,
            &RetourBrouillonBody { motif: "x".into() }
        )
        .await
    ));
    // Un second brouillon abandonné reste visible (jamais supprimé).
    let v2 = ent
        .creer_grille_for_actor(
            etab,
            ud,
            rd,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: Some(v.id),
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    assert_eq!((v2.numero, v2.nb_tarifs), (2, 1), "copie d'une version");
    ent.abandonner_grille_for_actor(
        etab,
        ud,
        rd,
        v2.id,
        &RetourBrouillonBody {
            motif: "essai".into(),
        },
    )
    .await
    .unwrap();
    let toutes = ent
        .grilles_for_actor(etab, ud, rd, Some(ANNEE.into()))
        .await
        .unwrap();
    assert!(toutes
        .iter()
        .any(|g| g.id == v2.id && g.statut == "abandonnee"));
    // Pièce de la délibération : un document d'un autre établissement ou inexistant est introuvable.
    let v3 = ent
        .creer_grille_for_actor(
            etab,
            ud,
            rd,
            &CreerGrilleBody {
                annee_scolaire: "2031-2032".into(),
                libelle: None,
                copier_de: Some(v.id),
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, ud, rd, v3.id)
        .await
        .unwrap();
    assert!(introuvable(
        ent.voter_grille_test(
            etab,
            ud,
            rd,
            v3.id,
            &VoteGrilleBody {
                vote_le: d(2030, 6, 1),
                reference: "CA".into(),
                document_id: Some(Uuid::new_v4())
            }
        )
        .await
    ));
}

/// Hausse (aperçu puis application), tranches sans trou, contrôles bloquants avant proposition, reprise de
/// l'historique (MIG-6) : tout se joue sur un brouillon.
#[tokio::test]
async fn f3_hausse_tranches_controles_et_reprise_historique() {
    let Some((ent, c)) = labo().await else { return };
    etablissement_anterieur(&ent, c.etablissement_id).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    // Tarifs historiques (avant les versions) repris dans un brouillon.
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: ANNEE.into(),
            article_id: contrib.id,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 123_456,
        },
    )
    .await
    .unwrap();
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: Some(true),
            },
        )
        .await
        .unwrap();
    assert_eq!(v.nb_tarifs, 1);
    // Un tarif par tranche sans tranche définie, sans tarif par défaut : anomalies bloquantes.
    ent.ajouter_tarif_grille_for_actor(
        etab,
        u,
        r,
        v.id,
        &TarifGrilleBody {
            classe_id: None,
            mef_id: None,
            site_id: None,
            statut_apprenant: None,
            article_id: contrib.id,
            niveau: None,
            regime: None,
            qf_min_centimes: Some(0),
            qf_max_centimes: Some(50_000),
            montant_annuel_centimes: 80_000,
            tarif_par_defaut: None,
        },
    )
    .await
    .unwrap();
    let ctl = ent
        .controles_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    assert!(
        !ctl.proposable
            && ctl
                .anomalies
                .iter()
                .any(|a| a.code == "tranches_manquantes"),
        "{ctl:?}"
    );
    assert!(conflit(
        ent.proposer_grille_for_actor(etab, u, r, v.id).await
    ));
    // Tranches : trou, chevauchement, ouverture ; puis bonnes tranches.
    let tr = |code: &str, min: i64, max: Option<i64>| TrancheQfBody {
        code: code.into(),
        libelle: format!("Tranche {code}"),
        qf_min_centimes: min,
        qf_max_centimes: max,
    };
    assert!(invalide(
        ent.definir_tranches_for_actor(
            etab,
            u,
            r,
            v.id,
            &TranchesBody {
                tranches: vec![tr("A", 0, Some(50_000)), tr("B", 60_000, None)]
            }
        )
        .await
    ));
    assert!(invalide(
        ent.definir_tranches_for_actor(
            etab,
            u,
            r,
            v.id,
            &TranchesBody {
                tranches: vec![tr("A", 0, Some(60_000)), tr("B", 50_000, None)]
            }
        )
        .await
    ));
    let tranches = ent
        .definir_tranches_for_actor(
            etab,
            u,
            r,
            v.id,
            &TranchesBody {
                tranches: vec![tr("A", 0, Some(50_000)), tr("B", 50_000, None)],
            },
        )
        .await
        .unwrap();
    assert_eq!(tranches.len(), 2);
    // Le tarif historique repris (123 456) est sans borne : on le désigne tarif par défaut.
    let det = ent.grille_for_actor(etab, u, r, v.id).await.unwrap();
    let pleins = det
        .tarifs
        .iter()
        .find(|t| t.qf_min_centimes.is_none())
        .unwrap();
    ent.modifier_tarif_grille_for_actor(
        etab,
        u,
        r,
        v.id,
        pleins.id,
        &tarif_body(contrib.id, pleins.montant_annuel_centimes, true),
    )
    .await
    .unwrap();
    assert!(
        ent.controles_grille_for_actor(etab, u, r, v.id)
            .await
            .unwrap()
            .proposable
    );
    // Aperçu : rien n'est écrit. Application : +3 % arrondi à l'euro ; le tarif d'un autre article est épargné.
    let apercu = ent
        .appliquer_hausse_for_actor(
            etab,
            u,
            r,
            v.id,
            &HausseBody {
                mode: ModeHausse::Pourcentage,
                valeur: 300,
                arrondi: Arrondi::Euro,
                article_id: None,
                niveaux: Vec::new(),
                regimes: Vec::new(),
                exclus: Vec::new(),
                apercu: true,
            },
        )
        .await
        .unwrap();
    assert!(apercu.apercu);
    let avant = ent.grille_for_actor(etab, u, r, v.id).await.unwrap();
    assert_eq!(
        avant
            .tarifs
            .iter()
            .map(|t| t.montant_annuel_centimes)
            .sum::<i64>(),
        123_456 + 80_000,
        "aperçu sans écriture"
    );
    let apres = ent
        .appliquer_hausse_for_actor(
            etab,
            u,
            r,
            v.id,
            &HausseBody {
                mode: ModeHausse::Pourcentage,
                valeur: 300,
                arrondi: Arrondi::Euro,
                article_id: None,
                niveaux: Vec::new(),
                regimes: Vec::new(),
                exclus: Vec::new(),
                apercu: false,
            },
        )
        .await
        .unwrap();
    let nouveaux: Vec<i64> = apres.lignes.iter().map(|l| l.apres_centimes).collect();
    assert!(
        nouveaux.contains(&127_200) && nouveaux.contains(&82_400),
        "{nouveaux:?}"
    );
    let det = ent.grille_for_actor(etab, u, r, v.id).await.unwrap();
    assert_eq!(
        det.tarifs
            .iter()
            .map(|t| t.montant_annuel_centimes)
            .sum::<i64>(),
        127_200 + 82_400
    );
    // Par niveau, régime et à la main : seules les lignes retenues sont proposées.
    let regle = |niveaux: Vec<String>, regimes: Vec<String>, exclus: Vec<Uuid>| HausseBody {
        mode: ModeHausse::Pourcentage,
        valeur: 100,
        arrondi: Arrondi::Aucun,
        article_id: None,
        niveaux,
        regimes,
        exclus,
        apercu: true,
    };
    let tous = ent.appliquer_hausse_for_actor(etab, u, r, v.id, &regle(vec![], vec![], vec![])).await.unwrap();
    let premier = det.tarifs[0].id;
    let sans = ent.appliquer_hausse_for_actor(etab, u, r, v.id, &regle(vec![], vec![], vec![premier])).await.unwrap();
    assert_eq!(sans.lignes.len() + 1, tous.lignes.len());
    assert!(sans.lignes.iter().all(|l| l.tarif_id != premier));
    for filtre in [regle(vec!["inconnu".into()], vec![], vec![]), regle(vec![], vec!["inconnu".into()], vec![])] {
        assert!(ent.appliquer_hausse_for_actor(etab, u, r, v.id, &filtre).await.unwrap().lignes.is_empty());
    }
    // Hausse sur un article absent de la grille : introuvable ; hors bornes : invalide.
    assert!(introuvable(
        ent.appliquer_hausse_for_actor(
            etab,
            u,
            r,
            v.id,
            &HausseBody {
                mode: ModeHausse::Montant,
                valeur: 1,
                arrondi: Arrondi::Aucun,
                article_id: Some(Uuid::new_v4()),
                niveaux: Vec::new(),
                regimes: Vec::new(),
                exclus: Vec::new(),
                apercu: true
            }
        )
        .await
    ));
    assert!(invalide(
        ent.appliquer_hausse_for_actor(
            etab,
            u,
            r,
            v.id,
            &HausseBody {
                mode: ModeHausse::Montant,
                valeur: 99_000_000,
                arrondi: Arrondi::Aucun,
                article_id: None,
                niveaux: Vec::new(),
                regimes: Vec::new(),
                exclus: Vec::new(),
                apercu: true
            }
        )
        .await
    ));
    // Un tarif par défaut en double est refusé par la base (un seul par article et par version).
    assert!(conflit(
        ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(contrib.id, 5, true))
            .await
    ));
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    // Un article non qualifié bloque la proposition (R-F9).
    let legacy = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "LEG".into(),
                libelle: "Legacy".into(),
                categorie: "frais".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    let v2 = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: Some(v.id),
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v2.id, &tarif_body(legacy.id, 5_000, false))
        .await
        .unwrap();
    let ctl = ent
        .controles_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    assert!(ctl
        .anomalies
        .iter()
        .any(|a| a.code == "article_non_qualifie" && a.bloquante));
    assert!(conflit(
        ent.proposer_grille_for_actor(etab, u, r, v2.id).await
    ));
}

// ───────────────────────── Simulateur et familles types (FAC-121 à FAC-124) ─────────────────────────

/// Produit attendu sur des effectifs prévus, hausse par article, familles types avec tranche et fratrie,
/// comparaison de deux scénarios, export pour le conseil : tout en centimes entiers, sans aucun nom.
#[tokio::test]
async fn f3_simulation_effectifs_familles_types_comparaison_et_export() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (us, rs) = secretariat(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let dp = ent
        .article_depuis_modele_for_actor(
            etab,
            u,
            r,
            &ArticleDepuisModeleBody {
                modele_code: "DEMI_PENSION".into(),
                code: Some("DP".into()),
                libelle: Some("=SOMME(A1:A9)".into()),
                compte_produit: None,
            },
        )
        .await
        .unwrap();
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    let tarif = |article: Uuid,
                 niveau: Option<&str>,
                 regime: Option<&str>,
                 min: Option<i64>,
                 max: Option<i64>,
                 m: i64,
                 defaut: bool| TarifGrilleBody {
        classe_id: None,
        mef_id: None,
        site_id: None,
        statut_apprenant: None,
        article_id: article,
        niveau: niveau.map(Into::into),
        regime: regime.map(Into::into),
        qf_min_centimes: min,
        qf_max_centimes: max,
        montant_annuel_centimes: m,
        tarif_par_defaut: Some(defaut),
    };
    ent.ajouter_tarif_grille_for_actor(
        etab,
        u,
        r,
        v.id,
        &tarif(contrib.id, None, None, None, None, 100_000, true),
    )
    .await
    .unwrap();
    ent.ajouter_tarif_grille_for_actor(
        etab,
        u,
        r,
        v.id,
        &tarif(contrib.id, Some("6EME"), None, None, None, 120_000, false),
    )
    .await
    .unwrap();
    ent.ajouter_tarif_grille_for_actor(
        etab,
        u,
        r,
        v.id,
        &tarif(contrib.id, None, None, Some(0), Some(50_000), 60_000, false),
    )
    .await
    .unwrap();
    ent.ajouter_tarif_grille_for_actor(
        etab,
        u,
        r,
        v.id,
        &tarif(dp.id, None, Some("demi_pension"), None, None, 50_000, true),
    )
    .await
    .unwrap();
    ent.definir_tranches_for_actor(
        etab,
        u,
        r,
        v.id,
        &TranchesBody {
            tranches: vec![
                TrancheQfBody {
                    code: "A".into(),
                    libelle: "Tranche A".into(),
                    qf_min_centimes: 0,
                    qf_max_centimes: Some(50_000),
                },
                TrancheQfBody {
                    code: "B".into(),
                    libelle: "Tranche B".into(),
                    qf_min_centimes: 50_000,
                    qf_max_centimes: None,
                },
            ],
        },
    )
    .await
    .unwrap();
    // Fratrie : -10 % à partir du 2e enfant sur la scolarité.
    ent.creer_reduction_for_actor(
        etab,
        c.direction.user_id,
        Role::Direction.as_str(),
        &ReductionBody {
            montant_centimes: None,
            annee_scolaire: ANNEE.into(),
            code: "FRAT2".into(),
            libelle: "Fratrie".into(),
            nature: "fratrie".into(),
            rang_min: Some(2),
            taux_bps: 1_000,
            categories: vec!["scolarite".into()],
        },
    )
    .await
    .unwrap();
    // Familles types fictives ; régime inconnu refusé ; droit `simuler` exigé.
    let ft = |libelle: &str, tranche: Option<&str>, enfants: Vec<(&str, &str)>| FamilleTypeBody {
        libelle: libelle.into(),
        tranche_code: tranche.map(Into::into),
        enfants: enfants
            .into_iter()
            .map(|(n, rg)| EnfantTypeBody {
                niveau: n.into(),
                regime: rg.into(),
            })
            .collect(),
    };
    assert!(refuse(
        ent.creer_famille_type_for_actor(etab, us, rs, &ft("X", None, vec![("6EME", "externe")]))
            .await
    ));
    assert!(invalide(
        ent.creer_famille_type_for_actor(
            etab,
            u,
            r,
            &ft("X", None, vec![("6EME", "pensionnaire")])
        )
        .await
    ));
    assert!(invalide(
        ent.creer_famille_type_for_actor(etab, u, r, &ft("X", None, vec![]))
            .await
    ));
    let f_deux = ent
        .creer_famille_type_for_actor(
            etab,
            u,
            r,
            &ft(
                "2 enfants DP, tranche A",
                Some("A"),
                vec![("6EME", "externe"), ("5EME", "demi_pension")],
            ),
        )
        .await
        .unwrap();
    assert_eq!(f_deux.enfants.len(), 2);
    assert!(conflit(
        ent.creer_famille_type_for_actor(
            etab,
            u,
            r,
            &ft("2 enfants DP, tranche A", None, vec![("6EME", "externe")])
        )
        .await
    ));
    ent.creer_famille_type_for_actor(
        etab,
        u,
        r,
        &ft("1 enfant plein tarif", None, vec![("6EME", "externe")]),
    )
    .await
    .unwrap();
    // Effet de la grille sur les familles types (FAC-124), sans hausse.
    let effet = ent
        .effet_familles_types_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    let e2 = effet
        .iter()
        .find(|e| e.libelle.starts_with("2 enfants"))
        .unwrap();
    // Spécificité de `choisir_tarif` : niveau > régime > tranche. Enfant 1 (6EME) : le tarif du niveau, 1 200 €.
    // Enfant 2 (5EME, demi-pension, quotient de la tranche A) : tarif de la tranche 600 €, -10 % de fratrie =
    // 540 €, plus demi-pension 500 €.
    assert_eq!(e2.total_base_centimes, 120_000 + 54_000 + 50_000);
    let e1 = effet
        .iter()
        .find(|e| e.libelle.starts_with("1 enfant"))
        .unwrap();
    assert_eq!(
        e1.total_base_centimes, 120_000,
        "plein tarif : le tarif du niveau 6EME"
    );

    // Scénario : +3 % arrondi à l'euro sur la contribution seulement ; effectifs prévus saisis.
    let sc = SimulationBody {
        annee_scolaire: ANNEE.into(),
        libelle: "Hausse 3 %".into(),
        base_version_id: v.id,
        regles: vec![RegleHausseBody {
            article_id: Some(contrib.id),
            mode: ModeHausse::Pourcentage,
            valeur: 300,
            arrondi: Arrondi::Euro,
        }],
        effectifs: vec![
            EffectifPrevuBody {
                niveau: "6EME".into(),
                regime: "externe".into(),
                effectif: 10,
            },
            EffectifPrevuBody {
                niveau: "5EME".into(),
                regime: "demi_pension".into(),
                effectif: 4,
            },
        ],
    };
    assert!(refuse(
        ent.creer_simulation_for_actor(etab, us, rs, &sc).await
    ));
    let res = ent
        .creer_simulation_for_actor(etab, u, r, &sc)
        .await
        .unwrap();
    assert_eq!(
        res.produit_base_centimes,
        10 * 120_000 + 4 * 100_000 + 4 * 50_000
    );
    assert_eq!(
        res.produit_simule_centimes,
        10 * 123_600 + 4 * 103_000 + 4 * 50_000
    );
    assert_eq!(
        res.ecart_centimes,
        res.produit_simule_centimes - res.produit_base_centimes
    );
    assert!(res.effectifs.iter().all(|e| e.origine == "prevu"));
    assert_eq!(res.par_article.len(), 2);
    // Écart par famille type : 1 200 € → 1 236 € (6EME) ; tranche A 600 € → 618 €, fratrie -10 % = 556,20 €.
    let f = res
        .familles
        .iter()
        .find(|f| f.libelle.starts_with("2 enfants"))
        .unwrap();
    assert_eq!(
        (f.total_base_centimes, f.total_simule_centimes),
        (224_000, 123_600 + 55_620 + 50_000)
    );
    // Doublon d'effectif, effectif négatif, année différente de la version, version abandonnée : refus.
    let mut mauvais = SimulationBody {
        effectifs: vec![
            EffectifPrevuBody {
                niveau: "6EME".into(),
                regime: "externe".into(),
                effectif: 1,
            },
            EffectifPrevuBody {
                niveau: "6EME".into(),
                regime: "externe".into(),
                effectif: 2,
            },
        ],
        ..clone_sim(&sc)
    };
    assert!(invalide(
        ent.creer_simulation_for_actor(etab, u, r, &mauvais).await
    ));
    mauvais.effectifs = vec![EffectifPrevuBody {
        niveau: "6EME".into(),
        regime: "externe".into(),
        effectif: -1,
    }];
    assert!(invalide(
        ent.creer_simulation_for_actor(etab, u, r, &mauvais).await
    ));
    mauvais.effectifs = vec![];
    mauvais.annee_scolaire = "2031-2032".into();
    assert!(invalide(
        ent.creer_simulation_for_actor(etab, u, r, &mauvais).await
    ));
    mauvais.annee_scolaire = ANNEE.into();
    mauvais.base_version_id = Uuid::new_v4();
    assert!(introuvable(
        ent.creer_simulation_for_actor(etab, u, r, &mauvais).await
    ));
    // Deuxième scénario sans effectifs prévus : effectifs actuels (dénombrement), origine « actuel ».
    let sc2 = SimulationBody {
        libelle: "Hausse 5 € par article".into(),
        regles: vec![RegleHausseBody {
            article_id: None,
            mode: ModeHausse::Montant,
            valeur: 500,
            arrondi: Arrondi::Aucun,
        }],
        effectifs: vec![],
        ..clone_sim(&sc)
    };
    let res2 = ent
        .creer_simulation_for_actor(etab, u, r, &sc2)
        .await
        .unwrap();
    assert!(res2.effectifs.iter().all(|e| e.origine == "actuel"));
    // Comparaison : écarts de produit et par famille type, calcul à la demande.
    let cmp = ent
        .comparer_simulations_for_actor(etab, u, r, res.simulation_id, res2.simulation_id)
        .await
        .unwrap();
    assert_eq!(
        cmp.ecart_produit_centimes,
        res2.produit_simule_centimes - res.produit_simule_centimes
    );
    assert!(cmp
        .familles
        .iter()
        .any(|e| e.libelle.starts_with("2 enfants")));
    assert!(introuvable(
        ent.comparer_simulations_for_actor(etab, u, r, res.simulation_id, Uuid::new_v4())
            .await
    ));
    assert_eq!(
        ent.simulations_for_actor(etab, u, r).await.unwrap().len(),
        2
    );
    // Export : tableau CSV sans donnée personnelle ; une formule dans un libellé est neutralisée.
    let exp = ent
        .exporter_conseil_for_actor(etab, u, r, res.simulation_id)
        .await
        .unwrap();
    assert!(exp.csv.starts_with("rubrique;libelle;") && exp.csv.contains("total;;"));
    assert!(!exp.csv.contains("Testf3"), "aucun nom");
    assert!(
        exp.csv.contains("'=SOMME(A1:A9)") && !exp.csv.contains(";=SOMME"),
        "formule neutralisée dans le CSV"
    );
    // Les simulations ne s'effacent pas directement (historique des scénarios présentés) : la suppression passe par
    // le service, journalisée. Erreur attendue précisée (faible f) : un DELETE direct échoue pour la bonne raison.
    let e = sqlx::query("DELETE FROM ent_fin_simulation WHERE id = $1")
        .bind(res.simulation_id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    erreur_base(
        &e,
        "23503",
        "violates foreign key constraint \"ent_fin_simulation_regle_fk\"",
    );
    let e = sqlx::query("DELETE FROM ent_fin_famille_type WHERE id = $1")
        .bind(f_deux.id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    erreur_base(
        &e,
        "23503",
        "violates foreign key constraint \"ent_fin_famille_type_enfant_fk\"",
    );
    ent.desactiver_famille_type_for_actor(etab, u, r, f_deux.id)
        .await
        .unwrap();
    assert!(introuvable(
        ent.desactiver_famille_type_for_actor(etab, u, r, f_deux.id)
            .await
    ));
    assert_eq!(
        ent.familles_types_for_actor(etab, u, r)
            .await
            .unwrap()
            .len(),
        1
    );
    let recalcul = ent
        .calculer_simulation_for_actor(etab, u, r, res.simulation_id)
        .await
        .unwrap();
    assert_eq!(
        recalcul.produit_simule_centimes, res.produit_simule_centimes,
        "recalcul identique"
    );
}

fn clone_sim(s: &SimulationBody) -> SimulationBody {
    SimulationBody {
        annee_scolaire: s.annee_scolaire.clone(),
        libelle: s.libelle.clone(),
        base_version_id: s.base_version_id,
        regles: s
            .regles
            .iter()
            .map(|r| RegleHausseBody {
                article_id: r.article_id,
                mode: r.mode,
                valeur: r.valeur,
                arrondi: r.arrondi,
            })
            .collect(),
        effectifs: s
            .effectifs
            .iter()
            .map(|e| EffectifPrevuBody {
                niveau: e.niveau.clone(),
                regime: e.regime.clone(),
                effectif: e.effectif,
            })
            .collect(),
    }
}

// ───────────────────────── État des contributions (FAC-196) ─────────────────────────

/// L'état agrège les pièces émises par **nature légale** ; un article non qualifié apparaît « non_qualifie » ;
/// les avoirs se soustraient ; aucun nom.
#[tokio::test]
async fn f3_etat_des_contributions_par_nature_legale() {
    let Some((ent, c)) = labo().await else { return };
    etablissement_anterieur(&ent, c.etablissement_id).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let scol = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "SCOL".into(),
                libelle: "Scolarité".into(),
                categorie: "scolarite".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    let dp = article_modele(&ent, &c, "DEMI_PENSION", "DP").await;
    for (a, m) in [(scol.id, 800_000_i64), (dp.id, 300_000)] {
        ent.creer_tarif_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                annee_scolaire: ANNEE.into(),
                article_id: a,
                niveau: None,
                regime: None,
                qf_min_centimes: None,
                qf_max_centimes: None,
                montant_annuel_centimes: m,
            },
        )
        .await
        .unwrap();
    }
    let el = eleve(&ent, etab, "Eli", "demi_pension").await;
    let f = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer F3-6").await;
    facturer(&ent, etab, el).await;
    let ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab).bind(f).fetch_all(ent.pool_verif()).await.unwrap().into_iter().map(|x| x.0).collect();
    assert!(
        ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: ids })
            .await
            .unwrap()
            .emises
            .len()
            == 1
    );
    let etat = ent
        .etat_contributions_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    let nat = |n: &str| {
        etat.lignes
            .iter()
            .find(|l| l.nature_legale == n)
            .map(|l| l.net_centimes)
    };
    assert_eq!(
        nat("non_qualifie"),
        Some(800_000),
        "scolarité non qualifiée"
    );
    assert_eq!(nat("demi_pension"), Some(300_000));
    assert_eq!(etat.total_net_centimes, 1_100_000);
    assert_eq!(etat.articles_non_qualifies, 1);
    // Qualification de la scolarité (MIG-6 : première qualification permise malgré les lignes) : elle migre
    // vers sa nature ; le total ne change pas.
    ent.qualifier_article_for_actor(
        etab,
        u,
        r,
        scol.id,
        &QualifierArticleBody {
            nature_legale: "contribution_r442_48_2".into(),
            regime_tva: "exonere_261_4_4".into(),
            taux_tva_bps: None,
            unite: "annee".into(),
            mode: None,
            remboursable: None,
            soumis_reductions: None,
            soumis_remise_ordre: None,
        },
    )
    .await
    .unwrap();
    let etat = ent
        .etat_contributions_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    let nat = |n: &str| {
        etat.lignes
            .iter()
            .find(|l| l.nature_legale == n)
            .map(|l| l.net_centimes)
    };
    assert_eq!(
        (nat("non_qualifie"), nat("contribution_r442_48_2")),
        (None, Some(800_000))
    );
    assert_eq!(
        (etat.total_net_centimes, etat.articles_non_qualifies),
        (1_100_000, 0)
    );
    let (us, rs) = secretariat(&c);
    assert!(refuse(
        ent.etat_contributions_for_actor(etab, us, rs, ANNEE).await
    ));
    assert!(invalide(
        ent.etat_contributions_for_actor(etab, u, r, "2030").await
    ));
    assert!(ent
        .etat_contributions_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap()
        .csv
        .starts_with("nature_legale;"));
}

// ───────────────────────── Isolation entre établissements ─────────────────────────

/// Un second établissement vise la grille, l'article, la simulation et la famille type du premier :
/// « introuvable » à chaque fois, et rien n'a changé en base.
#[tokio::test]
async fn f3_acces_inter_etablissements_refuse_sans_effet() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab2 = c2.etablissement_id;
    let (u, r) = compta(&c);
    let (u2, r2) = compta(&c2);
    let (ud2, rd2) = direction(&c2);
    let (v, contrib, _dp) = grille_proposee(&ent, &c).await;
    let fam = ent
        .creer_famille_type_for_actor(
            etab,
            u,
            r,
            &FamilleTypeBody {
                libelle: "Fam".into(),
                tranche_code: None,
                enfants: vec![EnfantTypeBody {
                    niveau: "6EME".into(),
                    regime: "externe".into(),
                }],
            },
        )
        .await
        .unwrap();
    let sim = ent
        .creer_simulation_for_actor(
            etab,
            u,
            r,
            &SimulationBody {
                annee_scolaire: ANNEE.into(),
                libelle: "S".into(),
                base_version_id: v,
                regles: vec![],
                effectifs: vec![EffectifPrevuBody {
                    niveau: "6EME".into(),
                    regime: "externe".into(),
                    effectif: 1,
                }],
            },
        )
        .await
        .unwrap();
    let compte = |ent: &PgEnt| {
        let p = ent.pool_verif().clone();
        // Les deux établissements de CE test : la base est commune, les voisins écrivent en parallèle.
        let etabs = vec![etab, etab2];
        async move {
            sqlx::query_as::<_, (i64, i64, i64, i64)>("SELECT (SELECT count(*) FROM ent_fin_grille_version WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_tarif WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_simulation WHERE etablissement_id = ANY($1)), (SELECT count(*) FROM ent_fin_famille_type WHERE etablissement_id = ANY($1))")
                .bind(&etabs)
                .fetch_one(&p).await.unwrap()
        }
    };
    let avant = compte(&ent).await;
    assert!(introuvable(
        ent.grille_for_actor(etab2, u2, r2, v).await.map(|_| ())
    ));
    assert!(introuvable(
        ent.ajouter_tarif_grille_for_actor(etab2, u2, r2, v, &tarif_body(contrib, 1, false))
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.proposer_grille_for_actor(etab2, u2, r2, v)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.voter_grille_test(etab2, ud2, rd2, v, &vote("x"))
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.corriger_grille_for_actor(
            etab2,
            ud2,
            rd2,
            v,
            &CorrectionGrilleBody {
                motif: "x".into(),
                effet_retroactif: false
            }
        )
        .await
        .map(|_| ())
    ));
    assert!(introuvable(
        ent.publier_grille_for_actor(etab2, ud2, rd2, v)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.controles_grille_for_actor(etab2, u2, r2, v)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.qualifier_article_for_actor(
            etab2,
            u2,
            r2,
            contrib,
            &QualifierArticleBody {
                nature_legale: "internat".into(),
                regime_tva: "hors_champ".into(),
                taux_tva_bps: None,
                unite: "annee".into(),
                mode: None,
                remboursable: None,
                soumis_reductions: None,
                soumis_remise_ordre: None
            }
        )
        .await
        .map(|_| ())
    ));
    assert!(introuvable(
        ent.calculer_simulation_for_actor(etab2, u2, r2, sim.simulation_id)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.exporter_conseil_for_actor(etab2, u2, r2, sim.simulation_id)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.desactiver_famille_type_for_actor(etab2, u2, r2, fam.id)
            .await
            .map(|_| ())
    ));
    assert!(introuvable(
        ent.creer_simulation_for_actor(
            etab2,
            u2,
            r2,
            &SimulationBody {
                annee_scolaire: ANNEE.into(),
                libelle: "S".into(),
                base_version_id: v,
                regles: vec![],
                effectifs: vec![]
            }
        )
        .await
        .map(|_| ())
    ));
    assert!(
        ent.grilles_for_actor(etab2, u2, r2, None)
            .await
            .unwrap()
            .is_empty(),
        "le second établissement ne voit aucune grille"
    );
    assert!(ent
        .simulations_for_actor(etab2, u2, r2)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(avant, compte(&ent).await, "aucun effet en base");
}

// ───────────────────────── Correctifs de revue (D-069) ─────────────────────────

fn tarif_historique(article: Uuid, montant: i64) -> TarifBody {
    TarifBody {
        annee_scolaire: ANNEE.into(),
        article_id: article,
        niveau: None,
        regime: None,
        qf_min_centimes: None,
        qf_max_centimes: None,
        montant_annuel_centimes: montant,
    }
}

async fn total_scolarite(ent: &PgEnt, eleve: Uuid) -> i64 {
    let (t,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(l.montant_unitaire_centimes * l.quantite), 0)::bigint FROM ent_fac_ligne l
          WHERE l.eleve_id = $1 AND l.categorie = 'scolarite'",
    )
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    t
}

/// Direction (créatrice) rédige, comptabilité propose ; renvoie la version proposée.
async fn grille_par_direction_proposee_par_compta(
    ent: &PgEnt,
    c: &LaboCast,
    copier_de: Option<Uuid>,
    reprendre: bool,
    montant: Option<i64>,
    article: Uuid,
) -> Uuid {
    let (ud, rd) = direction(c);
    let (u, r) = compta(c);
    let etab = c.etablissement_id;
    let v = ent
        .creer_grille_for_actor(
            etab,
            ud,
            rd,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de,
                reprendre_historique: Some(reprendre),
            },
        )
        .await
        .unwrap();
    if let Some(m) = montant {
        ent.ajouter_tarif_grille_for_actor(etab, ud, rd, v.id, &tarif_body(article, m, true))
            .await
            .unwrap();
    }
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    v.id
}

/// M1 (règle 2) : une grille ne tarifie qu'à partir de sa date de vigueur ; la précédente reste applicable
/// jusqu'à la veille ; vote jamais dans le futur ; vigueur jamais avant le vote ni hors de l'année.
#[tokio::test]
async fn f3r_m1_grille_tarifie_a_partir_de_sa_date_de_vigueur() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    ent.creer_tarif_for_actor(etab, u, r, &tarif_historique(contrib.id, 100_000))
        .await
        .unwrap();
    // v1 : reprise de l'historique (1 000 €), +200 €, votée le 20 juin, en vigueur le 1er septembre.
    let v1 = grille_par_direction_proposee_par_compta(&ent, &c, None, true, None, contrib.id).await;
    // (la reprise s'est faite à la création ; la hausse se fait en brouillon : on repart d'un brouillon)
    let _ = v1;
    let b1 = ent
        .creer_grille_for_actor(
            etab,
            ud,
            rd,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: Some(true),
            },
        )
        .await
        .unwrap();
    ent.appliquer_hausse_for_actor(
        etab,
        ud,
        rd,
        b1.id,
        &HausseBody {
            mode: ModeHausse::Montant,
            valeur: 20_000,
            arrondi: Arrondi::Aucun,
            article_id: None,
            niveaux: Vec::new(),
            regimes: Vec::new(),
            exclus: Vec::new(),
            apercu: false,
        },
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, b1.id)
        .await
        .unwrap();
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    // vote daté dans le futur (jour de référence : 1er juillet 2030) : refusé
    assert!(invalide(
        ent.voter_grille_test(
            etab,
            ua,
            ra,
            b1.id,
            &VoteGrilleBody {
                vote_le: d(2030, 7, 2),
                reference: "CA".into(),
                document_id: None
            }
        )
        .await
    ));
    ent.voter_grille_test(etab, ua, ra, b1.id, &vote("CA du 20 juin"))
        .await
        .unwrap();
    // vigueur hors de l'année scolaire visée : refusée
    assert!(invalide(
        ent.mettre_en_vigueur_for_actor(
            etab,
            u,
            r,
            b1.id,
            &MiseEnVigueurBody { du: d(2030, 8, 31) }
        )
        .await
    ));
    assert!(invalide(
        ent.mettre_en_vigueur_for_actor(
            etab,
            u,
            r,
            b1.id,
            &MiseEnVigueurBody { du: d(2031, 9, 1) }
        )
        .await
    ));
    ent.mettre_en_vigueur_for_actor(etab, u, r, b1.id, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    // Contre-revue du pilote (Élevé 1) : un élève facturé AVANT la mise en vigueur de v2 (une seule ligne, v1 sur
    // l'année entière). La génération rejouée après v2 ne doit rien refacturer (sinon janvier-juin deux fois).
    let avant = eleve(&ent, etab, "Avant", "externe").await;
    let _ = foyer_payeur(&ent, etab, avant, c.parent_lea.user_id, "Foyer Avant").await;
    facturer_depuis(&ent, etab, avant, None).await;
    assert_eq!(total_scolarite(&ent, avant).await, 120_000);
    // v2 : correction de v1 (+100 €), votée le 10 décembre, en vigueur le 1er janvier.
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            b1.id,
            &CorrectionGrilleBody {
                motif: "revalorisation".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.appliquer_hausse_for_actor(
        etab,
        ud,
        rd,
        v2.id,
        &HausseBody {
            mode: ModeHausse::Montant,
            valeur: 10_000,
            arrondi: Arrondi::Aucun,
            article_id: None,
            niveaux: Vec::new(),
            regimes: Vec::new(),
            exclus: Vec::new(),
            apercu: false,
        },
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        ua,
        ra,
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    // vigueur avant le vote : refusée ; avant la date de la version appliquée : refusée
    assert!(invalide(
        ent.mettre_en_vigueur_for_actor(
            etab,
            u,
            r,
            v2.id,
            &MiseEnVigueurBody { du: d(2030, 12, 5) }
        )
        .await
    ));
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    let statut_v1: (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_grille_version WHERE id = $1")
            .bind(b1.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut_v1.0, "close");
    // Génération mois par mois (M-A, D-069) : le tarif est celui du premier jour de chaque mois dû.
    // Année facturée de septembre à juin (10 mois) : v1 (1 200 €) de septembre à décembre, v2 (1 300 €) ensuite.
    //   - année entière : 1 200 × 4/10 + 1 300 × 6/10 = 480 + 780 = 1 260 € ;
    //   - entré en novembre : 1 200 × 2/10 + 780 = 240 + 780 = 1 020 € ;
    //   - entré en janvier : 780 € (tout au tarif v2).
    let mut attendu = Vec::new();
    for (prenom, depuis, montant) in [
        ("Ann", None, 126_000),
        ("Sep", Some(d(2030, 9, 1)), 126_000),
        ("Nov", Some(d(2030, 11, 15)), 102_000),
        ("Jan", Some(d(2031, 1, 1)), 78_000),
    ] {
        let el = eleve(&ent, etab, prenom, "externe").await;
        let _ = foyer_payeur(
            &ent,
            etab,
            el,
            c.parent_lea.user_id,
            &format!("Foyer {prenom}"),
        )
        .await;
        facturer_depuis(&ent, etab, el, depuis).await;
        attendu.push((el, montant));
    }
    let premier = attendu[0].0;
    for (el, montant) in attendu {
        assert_eq!(total_scolarite(&ent, el).await, montant);
    }
    // Rejouer la génération ne double rien (clés de source stables par segment).
    let (rejoue,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1 AND categorie = 'scolarite'",
    )
    .bind(premier)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(rejoue, 2, "deux segments : deux lignes");
    // Rejeu réel : la même génération, une seconde fois, ne crée rien.
    facturer_depuis(&ent, etab, premier, None).await;
    let (rejoue,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1 AND categorie = 'scolarite'",
    )
    .bind(premier)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(rejoue, 2, "le rejeu ne double rien");
    assert_eq!(total_scolarite(&ent, premier).await, 126_000);
    // Élève facturé avant v2 : la génération après v2 est refusée (anomalie), rien n'est écrit ni doublé.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let refus = crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        avant,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap()
    .expect_err("tarif changé depuis la génération : anomalie");
    tx.commit().await.unwrap();
    assert!(
        refus.contains("a changé depuis la génération précédente pour des mois déjà facturés"),
        "{refus}"
    );
    assert_eq!(
        total_scolarite(&ent, avant).await,
        120_000,
        "aucun mois facturé deux fois"
    );

    // M-A : la liste des tarifs accepte une date (jamais l'horloge réelle dans ce test).
    let montants_au = |jour: NaiveDate| {
        let ent = &ent;
        async move {
            let rows = ent
                .tarifs_for_actor(etab, u, r, Some(ANNEE.into()), Some(jour))
                .await
                .unwrap();
            rows.iter()
                .filter(|t| t.article_id == contrib.id)
                .map(|t| t.montant_annuel_centimes)
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(
        montants_au(d(2030, 8, 31)).await,
        vec![100_000],
        "la veille de v1 : historique"
    );
    assert_eq!(
        montants_au(d(2030, 9, 1)).await,
        vec![120_000],
        "v1 le 1er septembre"
    );
    assert_eq!(
        montants_au(d(2030, 12, 31)).await,
        vec![120_000],
        "v1 la veille de v2"
    );
    assert_eq!(
        montants_au(d(2031, 1, 1)).await,
        vec![130_000],
        "v2 le 1er janvier"
    );

    // M-B : une version votée mise en vigueur le même jour qu'une version déjà appliquée est refusée.
    let v3 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v2.id,
            &CorrectionGrilleBody {
                motif: "essai du même jour".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v3.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        ua,
        ra,
        v3.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 11),
            reference: "CA du 11 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    assert!(invalide(
        ent.mettre_en_vigueur_for_actor(
            etab,
            u,
            r,
            v3.id,
            &MiseEnVigueurBody { du: d(2031, 1, 1) }
        )
        .await
    ));
    // … et la base le refuse aussi (déclencheur), SQLSTATE 23514, sans passer par le service
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let e = sqlx::query(
        "UPDATE ent_fin_grille_version SET statut = 'en_vigueur', en_vigueur_du = $2, en_vigueur_par = $3 WHERE id = $1",
    )
    .bind(v3.id)
    .bind(d(2031, 1, 1))
    .bind(ua)
    .execute(&mut *tx)
    .await
    .unwrap_err();
    erreur_base(
        &e,
        "23514",
        "antérieure ou égale à celle d'une version déjà appliquée",
    );
    drop(tx);
    // un jour plus tard : accepté
    ent.mettre_en_vigueur_for_actor(etab, u, r, v3.id, &MiseEnVigueurBody { du: d(2031, 1, 2) })
        .await
        .unwrap();
}

/// M2 (règle 3) : le second regard est une autre personne que l'auteur réel ; il ne se désactive pas pendant
/// qu'une grille est proposée ; sa désactivation exige `voter` et est signalée.
#[tokio::test]
async fn f3r_m2_second_regard_autre_personne_que_l_auteur() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    // direction rédige, comptabilité propose, direction vote → refus ; une autre personne vote.
    let v =
        grille_par_direction_proposee_par_compta(&ent, &c, None, false, Some(120_000), contrib.id)
            .await;
    assert!(interdit(
        ent.voter_grille_test(etab, ud, rd, v, &vote("CA")).await
    ));
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_grille_version WHERE id = $1")
            .bind(v)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "proposee");
    // même chose vérifiée en base : un vote écrit directement par l'auteur est refusé
    let e = sqlx::query(
        "UPDATE ent_fin_grille_version SET statut = 'votee', vote_le = '2030-06-20', vote_reference = 'x',
                vote_par = $2 WHERE id = $1",
    )
    .bind(v)
    .bind(ud)
    .execute(ent.pool_verif())
    .await
    .unwrap_err();
    erreur_base(
        &e,
        "23001",
        "second regard : le votant est l'auteur de la grille",
    );
    // le second regard ne se désactive pas pendant qu'une grille est proposée
    assert!(conflit(
        ent.definir_reglages_grilles_for_actor(
            etab,
            ud,
            rd,
            &ReglagesGrillesBody {
                exiger_qualification_articles: None,
                grille_second_regard: Some(false)
            }
        )
        .await
    ));
    let e = sqlx::query(
        "INSERT INTO ent_fin_parametres (etablissement_id, grille_second_regard) VALUES ($1, false)
         ON CONFLICT (etablissement_id) DO UPDATE SET grille_second_regard = false",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap_err();
    erreur_base(
        &e,
        "23001",
        "second regard : désactivation interdite pendant qu'une grille est proposée",
    );
    ent.voter_grille_test(etab, ua, ra, v, &vote("CA"))
        .await
        .unwrap();
    // la désactivation exige `voter` en plus de `parametrer` : la comptabilité est refusée
    assert!(refuse(
        ent.definir_reglages_grilles_for_actor(
            etab,
            u,
            r,
            &ReglagesGrillesBody {
                exiger_qualification_articles: None,
                grille_second_regard: Some(false)
            }
        )
        .await
    ));
    // direction (parametrer + voter) : possible, journalisée et signalée
    let apres = ent
        .definir_reglages_grilles_for_actor(
            etab,
            ud,
            rd,
            &ReglagesGrillesBody {
                exiger_qualification_articles: None,
                grille_second_regard: Some(false),
            },
        )
        .await
        .unwrap();
    assert!(!apres.grille_second_regard);
    assert!(apres.alertes.iter().any(|a| a.contains("second regard")));
    assert_eq!(
        journal_contient(&ent, etab, "grille.second_regard_desactive").await,
        1
    );
}

/// M3 : ce qui est voté est figé en base, colonne par colonne, sans échappatoire par la transition.
#[tokio::test]
async fn f3r_m3_version_figee_par_la_base() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (v, _, _) = grille_proposee(&ent, &c).await;
    let pool = ent.pool_verif();
    let echoue = |sql: &'static str| {
        let id = v;
        async move { sqlx::query(sql).bind(id).execute(pool).await.is_err() }
    };
    // INSERT : une version naît brouillon, vierge de toute transition
    assert!(
        sqlx::query(
            "INSERT INTO ent_fin_grille_version (id, etablissement_id, annee_scolaire, numero, libelle, statut,
                    vote_le, vote_reference, vote_par)
             VALUES (gen_random_uuid(), $1, '2031-2032', 1, 'x', 'votee', '2031-06-01', 'x', $2)"
        )
        .bind(etab)
        .bind(ua)
        .execute(pool)
        .await
        .is_err(),
        "insertion directe d'une version votée"
    );
    assert!(sqlx::query(
        "INSERT INTO ent_fin_grille_version (id, etablissement_id, annee_scolaire, numero, libelle, close_le)
         VALUES (gen_random_uuid(), $1, '2031-2032', 1, 'x', now())"
    )
    .bind(etab)
    .execute(pool)
    .await
    .is_err());
    // proposée : transition qui change aussi une autre colonne (ancienne échappatoire `RETURN NEW`)
    assert!(
        echoue("UPDATE ent_fin_grille_version SET statut = 'brouillon', libelle = 'autre' WHERE id = $1").await
    );
    assert!(
        echoue("UPDATE ent_fin_grille_version SET propose_le = now() WHERE id = $1").await,
        "date de proposition figée"
    );
    // vote par le service puis tentatives directes
    ent.voter_grille_test(etab, ua, ra, v, &vote("CA du 20 juin"))
        .await
        .unwrap();
    assert!(
        echoue("UPDATE ent_fin_grille_version SET statut = 'en_vigueur', en_vigueur_du = '2030-09-01', en_vigueur_par = vote_par, libelle = 'autre' WHERE id = $1").await,
        "transition + autre colonne"
    );
    assert!(
        echoue("UPDATE ent_fin_grille_version SET statut = 'en_vigueur', en_vigueur_du = '2030-06-01', en_vigueur_par = vote_par WHERE id = $1").await,
        "vigueur avant le vote"
    );
    assert!(
        echoue("UPDATE ent_fin_grille_version SET statut = 'close', close_le = now(), vote_reference = 'autre' WHERE id = $1").await,
        "clôture + référence du vote"
    );
    assert!(
        echoue("UPDATE ent_fin_grille_version SET statut = 'close' WHERE id = $1").await,
        "clôture sans date"
    );
    ent.mettre_en_vigueur_for_actor(etab, u, r, v, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    for (nom, sql) in [
        ("en_vigueur_du", "UPDATE ent_fin_grille_version SET en_vigueur_du = '2030-10-01' WHERE id = $1"),
        ("en_vigueur_par", "UPDATE ent_fin_grille_version SET en_vigueur_par = vote_par WHERE id = $1"),
        ("vote_le", "UPDATE ent_fin_grille_version SET vote_le = '2030-06-01' WHERE id = $1"),
        ("vote_par", "UPDATE ent_fin_grille_version SET vote_par = cree_par WHERE id = $1"),
        ("close_le posé avec la clôture + libellé", "UPDATE ent_fin_grille_version SET statut = 'close', close_le = now(), libelle = 'z' WHERE id = $1"),
        ("effet_retroactif", "UPDATE ent_fin_grille_version SET effet_retroactif = true WHERE id = $1"),
    ] {
        assert!(echoue(sql).await, "{nom} doit rester figé");
    }
    // clôture légitime, puis close_le figé une fois posé
    sqlx::query(
        "UPDATE ent_fin_grille_version SET statut = 'close', close_le = now() WHERE id = $1",
    )
    .bind(v)
    .execute(pool)
    .await
    .unwrap();
    assert!(
        echoue(
            "UPDATE ent_fin_grille_version SET close_le = now() + interval '1 day' WHERE id = $1"
        )
        .await,
        "close_le figé"
    );
    assert!(echoue("DELETE FROM ent_fin_grille_version WHERE id = $1").await);
    assert!(sqlx::query("TRUNCATE ent_fin_grille_version")
        .execute(pool)
        .await
        .is_err());
}

async fn brouillon_vide(ent: &PgEnt, etab: Uuid, u: Uuid, r: &str) -> GrilleVersionDto {
    ent.creer_grille_for_actor(
        etab,
        u,
        r,
        &CreerGrilleBody {
            annee_scolaire: ANNEE.into(),
            libelle: None,
            copier_de: None,
            reprendre_historique: None,
        },
    )
    .await
    .unwrap()
}

/// M4 : les tranches ne se déplacent pas d'une version à l'autre ; l'ancienne version est contrôlée aussi.
#[tokio::test]
async fn f3r_m4_tranche_ne_change_ni_de_version_ni_d_etablissement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let tranches = TranchesBody {
        tranches: vec![
            TrancheQfBody {
                code: "T1".into(),
                libelle: "bas".into(),
                qf_min_centimes: 0,
                qf_max_centimes: Some(50_000),
            },
            TrancheQfBody {
                code: "T2".into(),
                libelle: "haut".into(),
                qf_min_centimes: 50_000,
                qf_max_centimes: None,
            },
        ],
    };
    let figee = brouillon_vide(&ent, etab, u, r).await;
    let brouillon = brouillon_vide(&ent, etab, u, r).await;
    ent.definir_tranches_for_actor(etab, u, r, figee.id, &tranches)
        .await
        .unwrap();
    ent.definir_tranches_for_actor(etab, u, r, brouillon.id, &tranches)
        .await
        .unwrap();
    // la grille figée porte un tarif pour être proposable
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    ent.ajouter_tarif_grille_for_actor(
        etab,
        u,
        r,
        figee.id,
        &tarif_body(contrib.id, 100_000, true),
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, figee.id)
        .await
        .unwrap();
    let pool = ent.pool_verif();
    // déplacement d'une tranche de la version figée vers un brouillon : refusé (OLD contrôlé)
    assert!(sqlx::query(
        "UPDATE ent_fin_tranche_qf SET grille_version_id = $2, code = 'D1'
          WHERE grille_version_id = $1 AND code = 'T1'"
    )
    .bind(figee.id)
    .bind(brouillon.id)
    .execute(pool)
    .await
    .is_err());
    // déplacement d'un brouillon vers la version figée : refusé
    assert!(sqlx::query(
        "UPDATE ent_fin_tranche_qf SET grille_version_id = $2, code = 'D2'
          WHERE grille_version_id = $1 AND code = 'T1'"
    )
    .bind(brouillon.id)
    .bind(figee.id)
    .execute(pool)
    .await
    .is_err());
    // même entre deux brouillons : la version ne change jamais
    let autre = brouillon_vide(&ent, etab, u, r).await;
    assert!(sqlx::query(
        "UPDATE ent_fin_tranche_qf SET grille_version_id = $2, code = 'D3'
          WHERE grille_version_id = $1 AND code = 'T1'"
    )
    .bind(brouillon.id)
    .bind(autre.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "UPDATE ent_fin_tranche_qf SET etablissement_id = gen_random_uuid() WHERE grille_version_id = $1"
    )
    .bind(brouillon.id)
    .execute(pool)
    .await
    .is_err());
    // un brouillon garde la modification légitime de son libellé
    sqlx::query("UPDATE ent_fin_tranche_qf SET libelle = 'très bas' WHERE grille_version_id = $1 AND code = 'T1'")
        .bind(brouillon.id)
        .execute(pool)
        .await
        .unwrap();
    // un tarif ne change ni de version ni d'établissement
    assert!(sqlx::query("UPDATE ent_fin_tarif SET etablissement_id = gen_random_uuid() WHERE grille_version_id = $1")
        .bind(figee.id)
        .execute(pool)
        .await
        .is_err());
    // F4 : le vidage de la table des tarifs est bloqué
    assert!(sqlx::query("TRUNCATE ent_fin_tarif")
        .execute(pool)
        .await
        .is_err());
}

/// M5 : à la mise en vigueur, les autres versions votées de l'année sont supplantées et ne s'activent plus.
#[tokio::test]
async fn f3r_m5_versions_votees_concurrentes_supplantees() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (v1, _, _) = grille_proposee(&ent, &c).await;
    ent.voter_grille_test(etab, ud, rd, v1, &vote("CA du 20 juin"))
        .await
        .unwrap();
    // deux corrections concurrentes d'une même version : impossible (une seule en cours) ; on en vote une,
    // puis l'autre grille votée de l'année doit être supplantée.
    let c1 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "ajustement".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, c1.id)
        .await
        .unwrap();
    ent.voter_grille_test(etab, ua, ra, c1.id, &vote("CA du 21 juin"))
        .await
        .unwrap();
    // v1 et c1 sont toutes deux votées
    ent.mettre_en_vigueur_for_actor(etab, u, r, c1.id, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_grille_version WHERE id = $1")
            .bind(v1)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "supplantee");
    // faible 8 : le journal garde les identifiants des versions supplantées, pas seulement leur nombre
    let (detail,): (String,) = sqlx::query_as(
        "SELECT detail FROM ent_fin_journal WHERE etablissement_id = $1 AND action = 'grille.en_vigueur'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(detail.contains(&v1.to_string()), "{detail}");
    // elle ne se met plus en vigueur, ni par le service, ni par la base
    assert!(conflit(
        ent.mettre_en_vigueur_for_actor(etab, u, r, v1, &MiseEnVigueurBody { du: d(2030, 10, 1) })
            .await
    ));
    assert!(sqlx::query("UPDATE ent_fin_grille_version SET statut = 'en_vigueur', en_vigueur_du = '2030-10-01', en_vigueur_par = vote_par WHERE id = $1")
        .bind(v1)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

/// M6 (règle 4) : un article tarifé par l'historique ou la version précédente ne disparaît pas en silence.
#[tokio::test]
async fn f3r_m6_article_oublie_bloque_la_proposition() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let dp = article_modele(&ent, &c, "DEMI_PENSION", "DP").await;
    ent.creer_tarif_for_actor(etab, u, r, &tarif_historique(contrib.id, 100_000))
        .await
        .unwrap();
    ent.creer_tarif_for_actor(etab, u, r, &tarif_historique(dp.id, 40_000))
        .await
        .unwrap();
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(contrib.id, 120_000, true))
        .await
        .unwrap();
    // la demi-pension de l'historique est oubliée : blocage
    let ctrl = ent
        .controles_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    assert!(!ctrl.proposable);
    assert!(ctrl
        .anomalies
        .iter()
        .any(|a| a.code == "article_oublie" && a.bloquante));
    assert!(conflit(
        ent.proposer_grille_for_actor(etab, u, r, v.id).await
    ));
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(dp.id, 45_000, true))
        .await
        .unwrap();
    assert!(
        ent.controles_grille_for_actor(etab, u, r, v.id)
            .await
            .unwrap()
            .proposable
    );
}

/// M7 : qualification exigée par défaut (ligne de paramètres absente) ; transitoire faux avec alerte ;
/// une ligne sans article compte comme non qualifiée ; un modèle taxable reste « à valider ».
#[tokio::test]
async fn f3r_m7_qualification_exigee_par_defaut() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    sqlx::query("DELETE FROM ent_fin_parametres WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let reglages = ent.reglages_grilles_for_actor(etab, u, r).await.unwrap();
    assert!(
        reglages.exiger_qualification_articles,
        "ligne absente : exigée"
    );
    assert!(reglages.alertes.is_empty());
    // le défaut de la colonne est « vrai » pour un établissement créé après la 523
    sqlx::query("INSERT INTO ent_fin_parametres (etablissement_id) VALUES ($1)")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.reglages_grilles_for_actor(etab, u, r)
            .await
            .unwrap()
            .exiger_qualification_articles
    );
    // transitoire (établissement antérieur) : faux, avec l'alerte à la direction
    sqlx::query("UPDATE ent_fin_parametres SET exiger_qualification_articles = false WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let transitoire = ent.reglages_grilles_for_actor(etab, ud, rd).await.unwrap();
    assert!(!transitoire.exiger_qualification_articles);
    assert!(transitoire
        .alertes
        .iter()
        .any(|a| a.contains("qualification des articles non exigée") && !a.contains("2027")));
    ent.definir_reglages_grilles_for_actor(
        etab,
        u,
        r,
        &ReglagesGrillesBody {
            exiger_qualification_articles: Some(true),
            grille_second_regard: None,
        },
    )
    .await
    .unwrap();
    // un modèle taxable n'est pas qualifié d'emblée ; un modèle exonéré, si
    let loc = article_modele(&ent, &c, "LOCATION_SALLE", "LOC").await;
    assert!(!loc.qualifie && loc.a_valider, "taxable : à valider");
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    assert!(contrib.qualifie && !contrib.a_valider);
    // une ligne sans article ne passe pas l'émission quand la qualification est exigée
    let el = eleve(&ent, etab, "Sans", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer sans article").await;
    ent.creer_tarif_for_actor(etab, u, r, &tarif_historique(contrib.id, 100_000))
        .await
        .unwrap();
    facturer(&ent, etab, el).await;
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne l WHERE l.eleve_id = $1 AND l.article_id IS NOT NULL",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(n > 0);
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let (fid,): (Uuid,) =
        sqlx::query_as("SELECT l.facture_id FROM ent_fac_ligne l WHERE l.eleve_id = $1 LIMIT 1")
            .bind(el)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    sqlx::query("UPDATE ent_fac_ligne SET article_id = NULL WHERE facture_id = $1")
        .bind(fid)
        .execute(&mut *tx)
        .await
        .unwrap();
    let non_qualifiees =
        crate::facturation_grilles::articles_non_qualifies_de_piece_tx(&mut tx, etab, fid)
            .await
            .unwrap();
    assert!(
        non_qualifiees > 0,
        "une ligne sans article compte comme non qualifiée"
    );
    tx.rollback().await.unwrap();
}

/// F1, F4, F5 : clé composite de l'article d'une règle, historique des recalculs, plafonds et suppression,
/// refus (422) plutôt que troncature.
#[tokio::test]
async fn f3r_f1_f4_f5_simulation_historique_plafond_et_suppression() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (v, contrib, _) = grille_proposee(&ent, &c).await;
    let sim = ent
        .creer_simulation_for_actor(
            etab,
            u,
            r,
            &SimulationBody {
                annee_scolaire: ANNEE.into(),
                libelle: "hausse 3 %".into(),
                base_version_id: v,
                regles: vec![RegleHausseBody {
                    article_id: Some(contrib),
                    mode: ModeHausse::Pourcentage,
                    valeur: 300,
                    arrondi: Arrondi::Euro,
                }],
                effectifs: vec![EffectifPrevuBody {
                    niveau: "6EME".into(),
                    regime: "externe".into(),
                    effectif: 10,
                }],
            },
        )
        .await
        .unwrap();
    // F4 : recalculer ajoute à l'historique, rien n'est écrasé en silence
    ent.calculer_simulation_for_actor(etab, u, r, sim.simulation_id)
        .await
        .unwrap();
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_fin_simulation_calcul WHERE simulation_id = $1")
            .bind(sim.simulation_id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 2);
    assert!(
        sqlx::query("UPDATE ent_fin_simulation_calcul SET produit_base_centimes = 0")
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // F1 : l'article d'une règle appartient à l'établissement (clé composite)
    let autre_etab = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fin_article (id, etablissement_id, code, libelle, categorie, compte_produit) VALUES ($1, $2, 'AUTRE', 'autre', 'scolarite', '706000')")
        .bind(Uuid::new_v4())
        .bind(autre_etab)
        .execute(ent.pool_verif())
        .await
        .ok();
    let (art_autre,): (Option<Uuid>,) =
        sqlx::query_as("SELECT id FROM ent_fin_article WHERE etablissement_id = $1 LIMIT 1")
            .bind(autre_etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap_or((None,));
    if let Some(art) = art_autre {
        assert!(sqlx::query(
            "INSERT INTO ent_fin_simulation_regle (id, etablissement_id, simulation_id, article_id, hausse_mode, hausse_valeur)
             VALUES (gen_random_uuid(), $1, $2, $3, 'montant', 100)"
        )
        .bind(etab)
        .bind(sim.simulation_id)
        .bind(art)
        .execute(ent.pool_verif())
        .await
        .is_err());
    }
    // F5 : texte trop long refusé (422), jamais tronqué
    assert!(invalide(
        ent.article_depuis_modele_for_actor(
            etab,
            u,
            r,
            &ArticleDepuisModeleBody {
                modele_code: "DEMI_PENSION".into(),
                code: Some("C".repeat(31)),
                libelle: None,
                compte_produit: None,
            },
        )
        .await
        .map(|_| ())
    ));
    // suppression d'une simulation : ses règles, effectifs et calculs partent avec
    ent.supprimer_simulation_for_actor(etab, u, r, sim.simulation_id)
        .await
        .unwrap();
    assert!(introuvable(
        ent.supprimer_simulation_for_actor(etab, u, r, sim.simulation_id)
            .await
    ));
    // familles types : plafond et suppression
    let fam = ent
        .creer_famille_type_for_actor(
            etab,
            u,
            r,
            &FamilleTypeBody {
                libelle: "Famille 1".into(),
                tranche_code: None,
                enfants: vec![EnfantTypeBody {
                    niveau: "6EME".into(),
                    regime: "externe".into(),
                }],
            },
        )
        .await
        .unwrap();
    ent.supprimer_famille_type_for_actor(etab, u, r, fam.id)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_fin_famille_type (id, etablissement_id, libelle)
         SELECT gen_random_uuid(), $1, 'F' || g FROM generate_series(1, 200) g",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(conflit(
        ent.creer_famille_type_for_actor(
            etab,
            u,
            r,
            &FamilleTypeBody {
                libelle: "Une de trop".into(),
                tranche_code: None,
                enfants: vec![EnfantTypeBody {
                    niveau: "6EME".into(),
                    regime: "externe".into(),
                }],
            },
        )
        .await
        .map(|_| ())
    ));
}

// ───────────────────────── Suites de la contre-revue (D-069 : M-A à M-D, faibles 1 à 12) ─────────────────────────

/// M-A, scénario 1 : rentrée votée en juin pour une grille en vigueur au 1er septembre, sans aucun tarif
/// historique : l'élève est facturé (le jour de génération n'intervient pas).
#[tokio::test]
async fn f3s_ma_rentree_votee_en_juin_pour_une_grille_du_premier_septembre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(contrib.id, 120_000, true))
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    // vote du 20 juin 2030 (jour de référence : 1er juillet) ; vigueur au 1er septembre
    ent.voter_grille_test(etab, ua, ra, v.id, &vote("CA du 20 juin"))
        .await
        .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v.id, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Rentree", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer rentrée").await;
    // génération « en juin » : aucune version applicable ce jour-là, mais chaque mois dû (septembre à juin)
    // est tarifé au 1er de son mois : l'élève est facturé, pas de « aucun tarif applicable »
    facturer(&ent, etab, el).await;
    assert_eq!(total_scolarite(&ent, el).await, 120_000);
}

/// M-C : le réglage du second regard et la proposition d'une grille se sérialisent par un verrou d'établissement
/// (deux connexions, ordre imposé par le verrou lui-même, sans `sleep`).
#[tokio::test]
async fn f3s_mc_verrou_proposition_et_second_regard() {
    let Some((ent, c)) = labo().await else { return };
    let ent = std::sync::Arc::new(ent);
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let brouillon = |montant: i64| {
        let ent = ent.clone();
        async move {
            let v = ent
                .creer_grille_for_actor(
                    etab,
                    u,
                    r,
                    &CreerGrilleBody {
                        annee_scolaire: ANNEE.into(),
                        libelle: None,
                        copier_de: None,
                        reprendre_historique: None,
                    },
                )
                .await
                .unwrap();
            ent.ajouter_tarif_grille_for_actor(
                etab,
                u,
                r,
                v.id,
                &tarif_body(contrib.id, montant, true),
            )
            .await
            .unwrap();
            v.id
        }
    };
    let cle = crate::facturation_grilles::cle_verrou_second_regard(etab);

    // 1. La désactivation attend le verrou ; pendant ce temps une proposition est validée : au réveil, la
    //    désactivation la voit (sans le verrou, elle lisait avant et passait : la direction aurait voté seule).
    let v1 = brouillon(120_000).await;
    let mut tenant = ent.pool_verif().begin().await.unwrap();
    verrou_pris(&mut tenant, &cle).await;
    let ent2 = ent.clone();
    let reglage = tokio::spawn(async move {
        ent2.definir_reglages_grilles_for_actor(
            etab,
            ud,
            rd,
            &ReglagesGrillesBody {
                exiger_qualification_articles: None,
                grille_second_regard: Some(false),
            },
        )
        .await
    });
    attendre_verrou(&ent, &cle).await;
    assert!(
        !reglage.is_finished(),
        "la désactivation doit attendre le verrou"
    );
    sqlx::query(
        "UPDATE ent_fin_grille_version SET statut = 'proposee', propose_le = now(), propose_par = $2 WHERE id = $1",
    )
    .bind(v1)
    .bind(u)
    .execute(&mut *tenant)
    .await
    .unwrap();
    tenant.commit().await.unwrap();
    assert!(
        conflit(reglage.await.unwrap()),
        "une proposition validée avant le réveil bloque la désactivation"
    );
    let (second,): (bool,) = sqlx::query_as(
        "SELECT COALESCE((SELECT grille_second_regard FROM ent_fin_parametres WHERE etablissement_id = $1), true)",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(second, "le second regard est resté actif");

    // 2. La proposition attend, elle aussi, le verrou (le même), puis passe quand il est levé.
    let v2 = brouillon(130_000).await;
    let mut tenant = ent.pool_verif().begin().await.unwrap();
    verrou_pris(&mut tenant, &cle).await;
    let ent2 = ent.clone();
    let proposition =
        tokio::spawn(async move { ent2.proposer_grille_for_actor(etab, u, r, v2).await });
    attendre_verrou(&ent, &cle).await;
    assert!(
        !proposition.is_finished(),
        "la proposition doit attendre le verrou"
    );
    tenant.commit().await.unwrap();
    assert_eq!(proposition.await.unwrap().unwrap().statut, "proposee");
}

/// Prend le verrou consultatif de transaction `cle` sur une connexion à part.
async fn verrou_pris(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, cle: &str) {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(cle)
        .execute(&mut **tx)
        .await
        .unwrap();
}

/// Attend (sans `sleep` : on rend la main au planificateur entre deux lectures de `pg_locks`) qu'une autre
/// connexion soit **en attente** du verrou `cle`.
async fn attendre_verrou(ent: &PgEnt, cle: &str) {
    for _ in 0..200_000 {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM pg_locks
              WHERE locktype = 'advisory' AND NOT granted
                AND ((classid::bigint << 32) | objid::bigint) = hashtextextended($1, 0)",
        )
        .bind(cle)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        if n > 0 {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("aucune connexion n'attend le verrou {cle}");
}

/// Faible 5 : les plafonds (familles types, simulations) se décomptent sous un verrou d'établissement.
#[tokio::test]
async fn f3s_plafonds_sous_verrou() {
    let Some((ent, c)) = labo().await else { return };
    let ent = std::sync::Arc::new(ent);
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let cle = format!("fin:plafond:famille_type:{etab}");
    let mut tenant = ent.pool_verif().begin().await.unwrap();
    verrou_pris(&mut tenant, &cle).await;
    let ent2 = ent.clone();
    let creation = tokio::spawn(async move {
        ent2.creer_famille_type_for_actor(
            etab,
            u,
            r,
            &FamilleTypeBody {
                libelle: "Verrouillée".into(),
                tranche_code: None,
                enfants: vec![EnfantTypeBody {
                    niveau: "6EME".into(),
                    regime: "externe".into(),
                }],
            },
        )
        .await
        .map(|f| f.id)
    });
    attendre_verrou(&ent, &cle).await;
    assert!(!creation.is_finished());
    tenant.commit().await.unwrap();
    creation.await.unwrap().unwrap();
}

/// M-D : qualification exigée **par défaut** (établissement créé après la 523 : ligne absente) : refus de création
/// d'article « à l'ancienne » et d'émission d'une pièce non qualifiée, messages exacts.
#[tokio::test]
async fn f3s_md_qualification_exigee_par_defaut_refuse_creation_et_emission() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    // un brouillon portant un article non qualifié ne se crée que dans l'état « établissement antérieur »
    etablissement_anterieur(&ent, etab).await;
    let art = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "SCOL".into(),
                libelle: "Scolarité".into(),
                categorie: "scolarite".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    ent.creer_tarif_for_actor(etab, u, r, &tarif_historique(art.id, 90_000))
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Defaut", "externe").await;
    let f = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer défaut").await;
    facturer(&ent, etab, el).await;
    let (brouillon,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'",
    )
    .bind(etab)
    .bind(f)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    // retour à l'état d'un établissement créé après la 523 : aucune ligne de paramètres (exigée par défaut)
    sqlx::query("DELETE FROM ent_fin_parametres WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.reglages_grilles_for_actor(etab, u, r)
            .await
            .unwrap()
            .exiger_qualification_articles
    );
    // création d'article « à l'ancienne » : refusée, message exact
    match ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "NEUF".into(),
                libelle: "Neuf".into(),
                categorie: "frais".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
    {
        Err(EntDbError::Refus(RefusMetier::Conflit, m)) => assert_eq!(
            m,
            "la qualification des articles est exigée : créer l'article depuis un modèle (nature légale, TVA)"
        ),
        autre => panic!("refus attendu : {autre:?}"),
    }
    // émission d'une pièce portant un article non qualifié : refusée par pièce, message exact
    let rapport = ent
        .emettre_for_actor(
            etab,
            u,
            r,
            &EmissionBody {
                factures: vec![brouillon],
            },
        )
        .await
        .unwrap();
    assert!(rapport.emises.is_empty(), "{rapport:?}");
    assert_eq!(rapport.refus.len(), 1, "{rapport:?}");
    assert_eq!(
        rapport.refus[0].motif,
        "article non qualifié (nature légale et TVA) : qualifier le catalogue avant d'émettre (R-F9)"
    );
}

/// Faibles 2 et 6 : alerte « qui, quand » à l'heure de l'établissement ; ordre personnel, droit, existence avant
/// la validation du corps.
#[tokio::test]
async fn f3s_alerte_second_regard_et_ordre_des_controles() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    // fuseau de l'établissement : loin de l'UTC, pour que l'heure affichée ne puisse pas être celle de l'UTC
    sqlx::query(
        "INSERT INTO ent_etablissement_parametre (etablissement_id, fuseau) VALUES ($1, 'Pacific/Auckland')
         ON CONFLICT (etablissement_id) DO UPDATE SET fuseau = 'Pacific/Auckland'",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let reglages = ent
        .definir_reglages_grilles_for_actor(
            etab,
            ud,
            rd,
            &ReglagesGrillesBody {
                exiger_qualification_articles: None,
                grille_second_regard: Some(false),
            },
        )
        .await
        .unwrap();
    let (attendu,): (String,) = sqlx::query_as(
        "SELECT to_char(second_regard_desactive_le AT TIME ZONE 'Pacific/Auckland', 'DD/MM/YYYY à HH24:MI')
           FROM ent_fin_parametres WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let alerte = reglages
        .alertes
        .iter()
        .find(|a| a.contains("second regard"))
        .expect("alerte du second regard");
    assert!(alerte.contains(&format!(" le {attendu}")), "{alerte}");
    assert!(
        alerte.contains(" par "),
        "l'auteur de la désactivation est nommé : {alerte}"
    );
    // faible a : jamais d'adresse e-mail en repli, jamais de date de rentrée en dur ; l'alerte ne va qu'à ceux qui
    // règlent ou votent (le secrétariat, qui lit seulement, ne la reçoit pas)
    // la date de désactivation est retirée d'abord : elle tombe en 2027 dès le 1er janvier à Auckland
    let sans_date = alerte.replace(&attendu, "");
    assert!(
        !sans_date.contains('@') && !sans_date.contains("2027"),
        "{alerte}"
    );
    sqlx::query("UPDATE ent_user SET display_name = NULL WHERE id = $1")
        .bind(ud)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let direction_lit = ent.reglages_grilles_for_actor(etab, ud, rd).await.unwrap();
    assert!(
        direction_lit.alertes.iter().all(|a| !a.contains('@')),
        "sans nom, ni e-mail ni identifiant : {:?}",
        direction_lit.alertes
    );
    assert!(!direction_lit.alertes.is_empty());
    // un compte qui lit seulement (rôle délégué `facturation.lire`) voit les réglages mais pas l'alerte
    let (us, rs) = secretariat(&c);
    let lecteur = ent
        .creer_role_for_actor(
            etab,
            ud,
            rd,
            RoleSaisie {
                nom: format!(
                    "Lecteur facturation {}",
                    &Uuid::new_v4().simple().to_string()[..6]
                ),
                description: None,
                modele: None,
                droits: vec![Droit {
                    action: ent_auth::Action::FacturationLire,
                    portee: ent_auth::Portee::Etablissement,
                    cibles: vec![],
                }],
            },
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, ud, rd, lecteur.id, us, None)
        .await
        .unwrap();
    let lu = ent
        .avec_acteur(etab, us, rs, ent.reglages_grilles_for_actor(etab, us, rs))
        .await
        .unwrap()
        .unwrap();
    assert!(!lu.grille_second_regard, "les réglages restent lisibles");
    assert!(lu.alertes.is_empty(), "{:?}", lu.alertes);

    // ordre des contrôles : une grille inconnue répond « introuvable » avant toute erreur de saisie
    let inconnue = Uuid::new_v4();
    assert!(introuvable(
        ent.retour_brouillon_for_actor(
            etab,
            u,
            r,
            inconnue,
            &RetourBrouillonBody {
                motif: String::new()
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.abandonner_grille_for_actor(
            etab,
            u,
            r,
            inconnue,
            &RetourBrouillonBody {
                motif: String::new()
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.corriger_grille_for_actor(
            etab,
            ud,
            rd,
            inconnue,
            &CorrectionGrilleBody {
                motif: String::new(),
                effet_retroactif: false
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.voter_grille_au_jour(
            etab,
            c.admin.user_id,
            Role::Admin.as_str(),
            inconnue,
            &VoteGrilleBody {
                vote_le: d(1999, 1, 1),
                reference: String::new(),
                document_id: None
            },
            jour_test()
        )
        .await
    ));
}

/// Faible 7 : le second regard garde ses auteurs : tarif retiré, tranches, proposant d'avant un retour en
/// brouillon ; le vote les refuse (service et base). Faible 9 : l'année d'un tarif versionné est figée.
#[tokio::test]
async fn f3s_contributeurs_du_second_regard_et_annee_du_tarif() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let dp = article_modele(&ent, &c, "DEMI_PENSION", "DP").await;
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    let t = ent
        .ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(contrib.id, 120_000, true))
        .await
        .unwrap();
    // faible 9 : l'année d'un tarif versionné ne change pas, même en brouillon
    let e = sqlx::query("UPDATE ent_fin_tarif SET annee_scolaire = '2031-2032' WHERE id = $1")
        .bind(t.id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    erreur_base(
        &e,
        "23514",
        "tarif : année différente de celle de la version",
    );
    // la direction ajoute puis retire un tarif, et pose les tranches : elle reste contributrice
    let extra = ent
        .ajouter_tarif_grille_for_actor(etab, ud, rd, v.id, &tarif_body(dp.id, 45_000, true))
        .await
        .unwrap();
    ent.retirer_tarif_grille_for_actor(etab, ud, rd, v.id, extra.id)
        .await
        .unwrap();
    let (contributeurs,): (Vec<Uuid>,) =
        sqlx::query_as("SELECT contributeurs FROM ent_fin_grille_version WHERE id = $1")
            .bind(v.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        contributeurs.contains(&ud) && contributeurs.contains(&u),
        "{contributeurs:?}"
    );
    // les contributeurs ne se retirent pas du brouillon
    let e = sqlx::query("UPDATE ent_fin_grille_version SET contributeurs = '{}' WHERE id = $1")
        .bind(v.id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    erreur_base(&e, "23001", "un contributeur ne se retire pas du brouillon");
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    // la direction (contributrice) ne vote pas : service et base
    assert!(interdit(
        ent.voter_grille_test(etab, ud, rd, v.id, &vote("CA")).await
    ));
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let e = sqlx::query(
        "UPDATE ent_fin_grille_version SET statut = 'votee', vote_le = '2030-06-20', vote_reference = 'x',
                vote_par = $2 WHERE id = $1",
    )
    .bind(v.id)
    .bind(ud)
    .execute(&mut *tx)
    .await
    .unwrap_err();
    erreur_base(
        &e,
        "23001",
        "second regard : le votant est l'auteur de la grille",
    );
    drop(tx);
    // retour en brouillon : le proposant (direction, qui propose une autre fois) reste parmi les contributeurs
    ent.retour_brouillon_for_actor(
        etab,
        u,
        r,
        v.id,
        &RetourBrouillonBody {
            motif: "à revoir".into(),
        },
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, ud, rd, v.id)
        .await
        .unwrap();
    ent.retour_brouillon_for_actor(
        etab,
        ud,
        rd,
        v.id,
        &RetourBrouillonBody {
            motif: "encore".into(),
        },
    )
    .await
    .unwrap();
    let (propose_par, contributeurs): (Option<Uuid>, Vec<Uuid>) = sqlx::query_as(
        "SELECT propose_par, contributeurs FROM ent_fin_grille_version WHERE id = $1",
    )
    .bind(v.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(propose_par.is_none(), "le retour efface la proposition");
    assert!(
        contributeurs.contains(&ud),
        "… mais garde son auteur : {contributeurs:?}"
    );
    // un autre proposant, un autre votant : l'administrateur vote
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    ent.voter_grille_test(etab, ua, ra, v.id, &vote("CA"))
        .await
        .unwrap();
}

/// Faible 3 : une version `close` (encore applicable jusqu'à la veille de la suivante) se publie ; faible 4 :
/// suppression d'une simulation réservée à son auteur ou à la direction, journalisée avec ses produits ; le
/// DELETE direct d'un calcul est refusé par la base.
#[tokio::test]
async fn f3s_publication_close_et_suppression_de_simulation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (v1, contrib, _) = grille_proposee(&ent, &c).await;
    ent.voter_grille_test(etab, ud, rd, v1, &vote("CA du 20 juin"))
        .await
        .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v1, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "revalorisation".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_grille_version WHERE id = $1")
            .bind(v1)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "close");
    // au jour de référence (v2 pas encore en effet) v1 est la version applicable la plus récente : elle se publie
    let pub1 = ent
        .publier_grille_au_jour(etab, ud, rd, v1, jour_test())
        .await
        .unwrap();
    assert_eq!(pub1.numero, 1);
    assert!(!pub1.lignes.is_empty());
    // faible b : une fois v2 en effet, v1 est supplantée ; déjà publiée (suites 3, faible 4) elle reste relisible ;
    // v2 se publie
    ent.publier_grille_au_jour(etab, ud, rd, v1, d(2031, 1, 1))
        .await
        .expect("déjà publiée : relisible");
    ent.publier_grille_au_jour(etab, ud, rd, v2.id, d(2031, 1, 1))
        .await
        .unwrap();
    // une version abandonnée, elle, ne se publie jamais
    let ab = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.abandonner_grille_for_actor(
        etab,
        u,
        r,
        ab.id,
        &RetourBrouillonBody {
            motif: "essai".into(),
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.publier_grille_au_jour(etab, ud, rd, ab.id, jour_test())
            .await
    ));

    // ── simulations : auteur ou direction seulement ──
    let corps = |libelle: &str| SimulationBody {
        annee_scolaire: ANNEE.into(),
        libelle: libelle.into(),
        base_version_id: v1,
        regles: vec![RegleHausseBody {
            article_id: Some(contrib),
            mode: ModeHausse::Pourcentage,
            valeur: 300,
            arrondi: Arrondi::Euro,
        }],
        effectifs: vec![EffectifPrevuBody {
            niveau: "6EME".into(),
            regime: "externe".into(),
            effectif: 10,
        }],
    };
    let par_direction = ent
        .creer_simulation_for_actor(etab, ud, rd, &corps("scénario de la direction"))
        .await
        .unwrap();
    let par_compta = ent
        .creer_simulation_for_actor(etab, u, r, &corps("scénario de la comptabilité"))
        .await
        .unwrap();
    ent.calculer_simulation_for_actor(etab, u, r, par_compta.simulation_id)
        .await
        .unwrap();
    // la comptabilité (simuler, sans voter) ne supprime pas le scénario d'un autre ; la direction oui
    assert!(refuse(
        ent.supprimer_simulation_for_actor(etab, u, r, par_direction.simulation_id)
            .await
    ));
    // le DELETE direct d'un calcul historisé est refusé par la base (seule la suppression de la simulation passe)
    let e = sqlx::query("DELETE FROM ent_fin_simulation_calcul WHERE simulation_id = $1")
        .bind(par_compta.simulation_id)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    erreur_base(
        &e,
        "23001",
        "un calcul historisé ne se supprime qu'avec sa simulation",
    );
    ent.supprimer_simulation_for_actor(etab, ud, rd, par_compta.simulation_id)
        .await
        .unwrap();
    let (restants,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_fin_simulation_calcul WHERE simulation_id = $1")
            .bind(par_compta.simulation_id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(restants, 0, "l'historique part avec la simulation");
    // le journal garde le libellé, le nombre de calculs et leurs produits avant → après
    let (detail,): (String,) = sqlx::query_as(
        "SELECT detail FROM ent_fin_journal WHERE etablissement_id = $1 AND action = 'simulation.supprimer'
          AND objet_id = $2",
    )
    .bind(etab)
    .bind(par_compta.simulation_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(detail.contains("scénario de la comptabilité"), "{detail}");
    assert!(
        detail.contains("calcul(s) supprimé(s)") && detail.contains('→'),
        "{detail}"
    );
    // l'auteur supprime son propre scénario sans autre droit que `simuler`
    ent.supprimer_simulation_for_actor(etab, ud, rd, par_direction.simulation_id)
        .await
        .unwrap();
}

// ───────────────────────── Suites, 2 (contre-revue des suites, D-069) ─────────────────────────

/// Génération annuelle sans rien écrire en cas d'anomalie : renvoie le motif de refus.
async fn facturer_motif(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Result<(), String> {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let r = crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        eleve,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    r.map(|_| ())
}

async fn lignes_de(ent: &PgEnt, eleve: Uuid) -> Vec<(String, i64)> {
    sqlx::query_as(
        "SELECT source_cle, (montant_unitaire_centimes * quantite)::bigint FROM ent_fac_ligne
          WHERE eleve_id = $1 AND categorie <> 'reduction' ORDER BY source_cle",
    )
    .bind(eleve)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

/// Moyen 1 (suite), cas 1 : première grille de l'année en vigueur au 1er octobre, sans historique : septembre n'a
/// aucun tarif applicable, la génération refuse (rien d'écrit) au lieu de facturer zéro en silence.
#[tokio::test]
async fn f3s2_premiere_grille_au_premier_octobre_sans_historique() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (v1, _, _) = grille_proposee(&ent, &c).await;
    ent.voter_grille_test(etab, ua, ra, v1, &vote("CA du 20 juin"))
        .await
        .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v1, &MiseEnVigueurBody { du: d(2030, 10, 1) })
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Octobre", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer octobre").await;
    let motif = facturer_motif(&ent, etab, el).await.unwrap_err();
    assert!(
        motif.contains("aucun tarif applicable à partir du 01/09/2030"),
        "{motif}"
    );
    assert!(lignes_de(&ent, el).await.is_empty(), "rien n'est écrit");
}

/// Faible c : un article inchangé (tarif recopié à l'identique dans la version suivante) n'est ni coupé en deux
/// lignes ni arrondi deux fois quand un autre article change de tarif ; l'article révisé a deux tronçons.
#[tokio::test]
async fn f3s2_article_inchange_non_coupe_quand_un_autre_change() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (v1, contrib, dp) = grille_proposee(&ent, &c).await;
    ent.voter_grille_test(etab, ua, ra, v1, &vote("CA du 20 juin"))
        .await
        .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v1, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    // v2 : copie de v1 ; la demi-pension est portée à 500 € (inchangée pour la contribution, recopiée à l'identique)
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "revalorisation".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    let (t_dp,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_tarif WHERE grille_version_id = $1 AND article_id = $2",
    )
    .bind(v2.id)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.modifier_tarif_grille_for_actor(etab, ud, rd, v2.id, t_dp, &tarif_body(dp, 50_000, true))
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        ua,
        ra,
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Inchange", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer inchangé").await;
    facturer(&ent, etab, el).await;
    let lignes = lignes_de(&ent, el).await;
    let de = |a: Uuid| -> Vec<&(String, i64)> {
        lignes
            .iter()
            .filter(|(k, _)| k.contains(&a.to_string()))
            .collect()
    };
    let l_contrib = de(contrib);
    assert_eq!(
        l_contrib.len(),
        1,
        "article inchangé : une seule ligne {lignes:?}"
    );
    assert!(
        !l_contrib[0].0.contains(":m"),
        "clé historique : {lignes:?}"
    );
    assert_eq!(l_contrib[0].1, 120_000);
    let l_dp = de(dp);
    assert_eq!(l_dp.len(), 2, "article révisé : deux tronçons {lignes:?}");
    assert_eq!(l_dp.iter().map(|l| l.1).sum::<i64>(), 18_000 + 30_000);
}

/// Moyen 1 (suite), cas 2, revu par le pilote (contre-revue, Moyen 2, D-069) : un trou **en tête** propre à un article
/// (service arrivé en cours d'année) n'est pas bloquant : la demi-pension, sans tarif en septembre, est facturée à partir
/// d'octobre (9 mois sur 10), la contribution toute l'année.
#[tokio::test]
async fn f3s2_trou_en_tete_d_un_article_facture_a_partir_du_premier_mois_tarife() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (v1, contrib, dp) = grille_proposee(&ent, &c).await;
    ent.creer_tarif_for_actor(etab, u, r, &tarif_historique(contrib, 100_000))
        .await
        .unwrap();
    ent.voter_grille_test(etab, ua, ra, v1, &vote("CA du 20 juin"))
        .await
        .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v1, &MiseEnVigueurBody { du: d(2030, 10, 1) })
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Tete", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer tete").await;
    facturer_motif(&ent, etab, el)
        .await
        .expect("trou en tête : facturé");
    let (dp_total,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_unitaire_centimes * quantite), 0)::bigint FROM ent_fac_ligne WHERE eleve_id = $1 AND article_id = $2",
    )
    .bind(el)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(dp_total, 45_000 * 9 / 10, "demi-pension d'octobre à juin");
}

/// Moyen 2 : le test « contributeurs » est discriminant. La direction n'a jamais touché un tarif ni créé la grille :
/// elle ne devient contributrice que parce qu'elle l'a **proposée**. Après un retour en brouillon et une nouvelle
/// proposition par la comptabilité, elle reste exclue du vote (service et SQL direct) ; avant sa proposition elle
/// n'était pas contributrice.
#[tokio::test]
async fn f3s2_proposant_sans_tarif_reste_exclu_du_vote_apres_retour_en_brouillon() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let v = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v.id, &tarif_body(contrib.id, 120_000, true))
        .await
        .unwrap();
    let contributeurs = async || -> Vec<Uuid> {
        let (c,): (Vec<Uuid>,) =
            sqlx::query_as("SELECT contributeurs FROM ent_fin_grille_version WHERE id = $1")
                .bind(v.id)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
        c
    };
    assert!(
        !contributeurs().await.contains(&ud),
        "pas encore contributrice"
    );
    ent.proposer_grille_for_actor(etab, ud, rd, v.id)
        .await
        .unwrap();
    ent.retour_brouillon_for_actor(
        etab,
        ud,
        rd,
        v.id,
        &RetourBrouillonBody {
            motif: "à revoir".into(),
        },
    )
    .await
    .unwrap();
    let (propose_par,): (Option<Uuid>,) =
        sqlx::query_as("SELECT propose_par FROM ent_fin_grille_version WHERE id = $1")
            .bind(v.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(propose_par.is_none(), "le retour efface la proposition");
    assert!(
        contributeurs().await.contains(&ud),
        "le proposant d'avant le retour est conservé"
    );
    // la comptabilité propose à nouveau : la direction (aucun tarif touché) ne vote pas, la base non plus
    ent.proposer_grille_for_actor(etab, u, r, v.id)
        .await
        .unwrap();
    assert!(interdit(
        ent.voter_grille_test(etab, ud, rd, v.id, &vote("CA")).await
    ));
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let e = sqlx::query(
        "UPDATE ent_fin_grille_version SET statut = 'votee', vote_le = '2030-06-20', vote_reference = 'x',
                vote_par = $2 WHERE id = $1",
    )
    .bind(v.id)
    .bind(ud)
    .execute(&mut *tx)
    .await
    .unwrap_err();
    erreur_base(
        &e,
        "23001",
        "second regard : le votant est l'auteur de la grille",
    );
    drop(tx);
    // l'administrateur, étranger à la grille, vote
    ent.voter_grille_test(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v.id,
        &vote("CA"),
    )
    .await
    .unwrap();
}

// ───────────────────────── Suites, 3 (contre-revue des suites, 2 ; D-069) ─────────────────────────

use crate::tests_finances_f2 as f2;

/// Prépare l'organisme payeur de la restauration (rang 1, la famille en rang 2 si `suivant`) et la famille payeuse de
/// la scolarité. Renvoie (élève, foyer famille, foyer de l'organisme, compte de l'organisme).
async fn eleve_pris_en_charge(
    ent: &PgEnt,
    c: &LaboCast,
    prenom: &str,
    prise: (NaiveDate, NaiveDate),
    suivant: bool,
) -> (Uuid, Uuid, Uuid, Uuid) {
    eleve_pris_en_charge_gen(
        ent,
        c,
        prenom,
        prise,
        suivant,
        "demi_pension",
        &["restauration"],
        &["restauration"],
    )
    .await
}

/// Variante : régime de la fiche, catégories de la prise en charge (`toutes` possible) et catégories dont l'organisme
/// est le payeur désigné (rang 1 ; la famille en rang 2 si `suivant`).
async fn eleve_pris_en_charge_gen(
    ent: &PgEnt,
    c: &LaboCast,
    prenom: &str,
    prise: (NaiveDate, NaiveDate),
    suivant: bool,
    fiche: &str,
    categories_prise: &[&str],
    categories_designees: &[&str],
) -> (Uuid, Uuid, Uuid, Uuid) {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let org = ent
        .creer_compte_organisme_for_actor(
            etab,
            u,
            r,
            &CreerCompteOrganismeBody {
                libelle: format!("Employeur {prenom}"),
                siret: None,
                reference_client: None,
                organisme_public: false,
                chorus_pro: false,
            },
        )
        .await
        .unwrap();
    let fm = f2::foyer(ent, etab, &format!("Foyer {prenom}")).await;
    let el = eleve(ent, etab, prenom, fiche).await;
    f2::payeur_compte(ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    let cm = f2::compte_du_foyer(ent, etab, fm).await;
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org.id,
            eleve_id: el,
            reference: format!("PEC-{prenom}"),
            du: prise.0,
            au: prise.1,
            categories: categories_prise.iter().map(|c| (*c).to_string()).collect(),
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    f2::piece_accord(ent, c, el, "scolarite", vec![(cm, 10_000)], d(2030, 9, 1)).await;
    let (us, rs) = secretariat(c);
    let mut parts = vec![PartBody {
        compte_id: org.id,
        part_bps: 10_000,
        rang: Some(1),
    }];
    if suivant {
        parts.push(PartBody {
            compte_id: cm,
            part_bps: 10_000,
            rang: Some(2),
        });
    }
    for categorie in categories_designees {
        ent.designer_payeurs_for_actor(
            etab,
            us,
            rs,
            el,
            &DesignerPayeursBody {
                categorie: (*categorie).to_string(),
                parts: parts.clone(),
                date_effet: d(2030, 9, 1),
                piece: Some(PieceBody {
                    nature: "convention_homologuee".into(),
                    reference: "Convention employeur".into(),
                    document_id: Some(f2::document_de(ent, etab, el).await),
                }),
                motif: None,
            },
        )
        .await
        .unwrap();
    }
    let (fe,): (Uuid,) = sqlx::query_as("SELECT foyer_id FROM ent_fin_compte WHERE id = $1")
        .bind(org.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    (el, fm, fe, org.id)
}

/// Grille v1 (contribution 1 200 €, demi-pension 450 €) votée et en vigueur au 1er septembre 2030.
async fn grille_en_vigueur(ent: &PgEnt, c: &LaboCast) -> (Uuid, Uuid, Uuid) {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let (v1, contrib, dp) = grille_proposee(ent, c).await;
    ent.voter_grille_test(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v1,
        &vote("CA du 20 juin"),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v1, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    (v1, contrib, dp)
}

/// Faible 3 (prioritaire) : une prise en charge qui expire en décembre n'est plus vérifiée au seul début du tronçon.
/// Septembre-décembre sont facturés à l'organisme (4 mois × 45 €), janvier-juin rouvrent `part_non_couverte` (rien
/// n'est reporté sur la famille sans payeur suivant) ; avec un payeur suivant, la famille porte janvier-juin.
/// Rejeu : aucune ligne de plus, aucune double facturation.
#[tokio::test]
async fn f3s3_prise_expirant_en_decembre_rouvre_part_non_couverte_les_mois_suivants() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille_en_vigueur(&ent, &c).await;
    // sans payeur suivant
    let (el, fm, fe, _) = eleve_pris_en_charge(
        &ent,
        &c,
        "Decembre",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el).await;
    let somme_org = || async { f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration") };
    assert_eq!(
        somme_org().await,
        18_000,
        "septembre à décembre : 4 mois à l'organisme"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        0,
        "rien sur la famille"
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1,
        "janvier à juin : la prise est échue, tâche ouverte"
    );
    let (depuis,): (NaiveDate,) = sqlx::query_as(
        "SELECT depuis FROM ent_fin_tache WHERE etablissement_id = $1 AND nature = 'part_non_couverte' AND eleve_id = $2",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        depuis,
        d(2031, 1, 1),
        "la tâche dit depuis quand la part n'est plus couverte"
    );
    // rejeu : rien de plus
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
    assert_eq!(somme_org().await, 18_000);
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1,
        "pas de doublon"
    );

    // avec un payeur suivant désigné
    let (el2, fm2, fe2, _) =
        eleve_pris_en_charge(&ent, &c, "Suivant", (d(2030, 9, 1), d(2030, 12, 31)), true).await;
    facturer(&ent, etab, el2).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe2).await, "restauration"),
        18_000
    );
    // une prise échue ne bascule jamais d'office sur le payeur suivant (E2 : décision humaine) : tâche, rien sur la famille
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm2).await, "restauration"),
        0
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el2).await,
        1
    );
    let avant = lignes_de(&ent, el2).await;
    facturer(&ent, etab, el2).await;
    assert_eq!(
        lignes_de(&ent, el2).await,
        avant,
        "rejeu sans double facturation"
    );
}

/// Faible 3 : une prise qui commence en cours d'année (au 1er janvier) : septembre-décembre ne sont pas couverts
/// (tâche depuis septembre), janvier-juin sont facturés à l'organisme (6 mois × 45 €) ; rejeu inchangé.
#[tokio::test]
async fn f3s3_prise_commencant_en_cours_d_annee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _) =
        eleve_pris_en_charge(&ent, &c, "Janvier", (d(2031, 1, 1), d(2031, 6, 30)), false).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        27_000
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        0
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1
    );
    let (depuis,): (NaiveDate,) = sqlx::query_as(
        "SELECT depuis FROM ent_fin_tache WHERE etablissement_id = $1 AND nature = 'part_non_couverte' AND eleve_id = $2",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(depuis, d(2030, 9, 1));
    let cles: Vec<String> = lignes_de(&ent, el)
        .await
        .into_iter()
        .map(|l| l.0)
        .filter(|k| k.contains(":m2031-01"))
        .collect();
    assert_eq!(
        cles.len(),
        1,
        "le second tronçon porte la clé :m2031-01 {cles:?}"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu inchangé");
}

/// Total net (hors réductions) d'un article pour un élève.
async fn somme_art(ent: &PgEnt, a: Uuid, e: Uuid) -> i64 {
    let (t,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_unitaire_centimes * quantite), 0)::bigint FROM ent_fac_ligne
          WHERE eleve_id = $1 AND article_id = $2 AND categorie <> 'reduction'",
    )
    .bind(e)
    .bind(a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    t
}

/// Historique daté de régime tel que l'écrivent les deux chemins de changement (finances et ELV-10) : jamais de ligne
/// `regime:` (régime mois par mois). Idempotent : sans période, ouvre `de` depuis le 1er janvier 2030 puis `vers` à
/// `date` ; sinon ferme la période ouverte la veille de `date` et ouvre `vers` (rien si `vers` est déjà ouverte).
async fn historique_regime(
    ent: &PgEnt,
    etab: Uuid,
    el: Uuid,
    de: &str,
    vers: &str,
    date: NaiveDate,
) {
    let ouverte: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, valeur FROM ent_eleve_periode
          WHERE eleve_id = $1 AND kind = 'regime' AND date_fin IS NULL",
    )
    .bind(el)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap();
    match ouverte {
        Some((_, v)) if v == vers => return,
        Some((id, _)) => {
            sqlx::query("UPDATE ent_eleve_periode SET date_fin = $2 WHERE id = $1")
                .bind(id)
                .bind(date - chrono::Duration::days(1))
                .execute(ent.pool_verif())
                .await
                .unwrap();
        }
        None => {
            nouvelle_periode(
                ent,
                etab,
                el,
                de,
                d(2030, 1, 1),
                Some(date - chrono::Duration::days(1)),
            )
            .await;
        }
    }
    nouvelle_periode(ent, etab, el, vers, date, None).await;
}

async fn nouvelle_periode(
    ent: &PgEnt,
    etab: Uuid,
    el: Uuid,
    valeur: &str,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
) {
    sqlx::query(
        "INSERT INTO ent_eleve_periode (id, etablissement_id, eleve_id, kind, valeur, date_debut, date_fin)
         VALUES ($1, $2, $3, 'regime', $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(el)
    .bind(valeur)
    .bind(debut)
    .bind(fin)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// Réaction de la facturation à un changement de régime (même fonction que le consommateur d'événements).
async fn reaction_regime(
    ent: &PgEnt,
    etab: Uuid,
    el: Uuid,
    date: NaiveDate,
    evt: Uuid,
) -> crate::finances::ResultatInsertion {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let r = crate::finances_regime::reagir_changement_regime(
        &mut tx,
        etab,
        el,
        date,
        evt,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    r
}

/// Externe → demi-pension au 15 octobre : historique puis réaction.
async fn changer_regime(
    ent: &PgEnt,
    etab: Uuid,
    el: Uuid,
    evt: Uuid,
) -> crate::finances::ResultatInsertion {
    historique_regime(ent, etab, el, "externe", "demi_pension", d(2030, 10, 15)).await;
    reaction_regime(ent, etab, el, d(2030, 10, 15), evt).await
}

async fn nb_lignes_eleve(ent: &PgEnt, el: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1")
        .bind(el)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    n
}

async fn tarif_dp(ent: &PgEnt, dp: Uuid, v: Uuid) -> Uuid {
    let (t,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_tarif WHERE grille_version_id = $1 AND article_id = $2",
    )
    .bind(v)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    t
}

/// v2 = copie de v1 sans la demi-pension, votée puis en vigueur au 1er janvier 2031 (fin de tarif).
async fn v2_sans_demi_pension(
    ent: &PgEnt,
    c: &LaboCast,
    v1: Uuid,
    dp: Uuid,
    avant_retrait: bool,
) -> Uuid {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let (ud, rd) = direction(c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "fin de la demi-pension".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    let (t_dp,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_tarif WHERE grille_version_id = $1 AND article_id = $2",
    )
    .bind(v2.id)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.retirer_tarif_grille_for_actor(etab, ud, rd, v2.id, t_dp)
        .await
        .unwrap();
    if avant_retrait {
        assert!(
            conflit(ent.proposer_grille_for_actor(etab, u, r, v2.id).await),
            "sans fin de tarif datée, l'article oublié bloque la proposition"
        );
        return v2.id;
    }
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        ua,
        ra,
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    v2.id
}

async fn retrait(
    ent: &PgEnt,
    c: &LaboCast,
    article: Uuid,
    du: Option<NaiveDate>,
) -> Result<ArticleQualifieDto, EntDbError> {
    let (u, r) = compta(c);
    ent.retirer_article_a_la_date_for_actor(
        c.etablissement_id,
        u,
        r,
        article,
        &RetraitArticleBody {
            a_partir_du: du,
            motif: "fin du service de demi-pension".into(),
        },
    )
    .await
}

/// Fin de tarif datée : les mois commencés avant la date restent dus (septembre-décembre : 4 × 45 €), les suivants
/// ne le sont plus ; le trou de la grille après la fin n'est pas bloquant ; un élève entré après la fin n'a pas
/// l'article. Les contrôles : sans fin datée, l'article oublié bloque la proposition ; désactiver n'est pas retirer.
#[tokio::test]
async fn f3s3_fin_de_tarif_datee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, contrib, dp) = grille_en_vigueur(&ent, &c).await;
    let _ = v2_sans_demi_pension(&ent, &c, v1, dp, true).await; // refus avant la fin datée (brouillon laissé)
                                                                // contrôles de la fin datée : premier jour d'un mois, motif obligatoire, droit `tarifs`
    assert!(
        invalide(retrait(&ent, &c, dp, Some(d(2031, 1, 15))).await),
        "premier jour d'un mois"
    );
    let (u, r) = compta(&c);
    assert!(invalide(
        ent.retirer_article_a_la_date_for_actor(
            etab,
            u,
            r,
            dp,
            &RetraitArticleBody {
                a_partir_du: Some(d(2031, 1, 1)),
                motif: "  ".into()
            }
        )
        .await
    ));
    assert!(matches!(
        ent.retirer_article_a_la_date_for_actor(
            etab,
            c.prof.user_id,
            "prof",
            dp,
            &RetraitArticleBody {
                a_partir_du: Some(d(2031, 1, 1)),
                motif: "x".into()
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let dto = retrait(&ent, &c, dp, Some(d(2031, 1, 1))).await.unwrap();
    assert_eq!(dto.retire_a_partir_du, Some(d(2031, 1, 1)));
    // le brouillon sans demi-pension se propose maintenant, se vote et entre en vigueur au 1er janvier
    let (ud, rd) = direction(&c);
    let brouillon: (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_grille_version WHERE etablissement_id = $1 AND statut = 'brouillon' AND remplace_id = $2",
    )
    .bind(etab)
    .bind(v1)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let _ = (ud, rd);
    ent.proposer_grille_for_actor(etab, u, r, brouillon.0)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        brouillon.0,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(
        etab,
        u,
        r,
        brouillon.0,
        &MiseEnVigueurBody { du: d(2031, 1, 1) },
    )
    .await
    .unwrap();
    let el = eleve(&ent, etab, "Fin", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer fin").await;
    facturer_motif(&ent, etab, el)
        .await
        .expect("trou après la fin datée : non bloquant");
    assert_eq!(
        somme_art(&ent, dp, el).await,
        18_000,
        "septembre à décembre restent dus, janvier à juin non"
    );
    assert_eq!(
        somme_art(&ent, contrib, el).await,
        120_000,
        "la contribution est facturée toute l'année"
    );
    // rejeu : rien de plus
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
    // entré en février : l'article n'est pas dû du tout, le reste est facturé
    let el2 = eleve(&ent, etab, "Fevrier", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el2, c.parent_tom.user_id, "Foyer février").await;
    facturer_depuis(&ent, etab, el2, Some(d(2031, 2, 1))).await;
    assert_eq!(somme_art(&ent, dp, el2).await, 0);
    assert_eq!(somme_art(&ent, contrib, el2).await, 120_000 * 5 / 10);
    // la fin ne réécrit rien : un élève déjà facturé garde ses lignes (régularisation = F4)
    let (jour,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1 AND article_id = $2",
    )
    .bind(el)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(jour, 1);
    // levée de la fin : le trou de la grille redevient un trou (bloquant), jamais un article gratuit
    retrait(&ent, &c, dp, None).await.unwrap();
    let el3 = eleve(&ent, etab, "Trou", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el3, c.parent_lea.user_id, "Foyer trou").await;
    let motif = facturer_motif(&ent, etab, el3).await.unwrap_err();
    assert!(
        motif.contains("aucun tarif applicable pour l'article"),
        "{motif}"
    );
    // la fin datée est journalisée
    assert_eq!(journal_contient(&ent, etab, "article.retirer").await, 2);
}

/// Moyen 1 (suite) : un changement de régime que la génération ne peut pas facturer ouvre une tâche d'anomalie
/// (nature nouvelle, une seule par élève : le rejeu n'en crée pas d'autre), visible des gestionnaires de
/// l'établissement seulement ; elle est close quand la régularisation passe. Un trou propre à l'article après un mois
/// tarifé (faible 5) en est un cas : rien n'est écrit.
#[tokio::test]
async fn f3s3_changement_de_regime_sur_un_trou_ouvre_une_tache_close_a_la_regularisation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    // grille v2 sans demi-pension au 1er janvier : fin datée, puis levée = vrai trou après décembre
    let _ = v2_sans_demi_pension(&ent, &c, v1, dp, true).await;
    retrait(&ent, &c, dp, Some(d(2031, 1, 1))).await.unwrap();
    let (u, r) = compta(&c);
    let brouillon: (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_grille_version WHERE etablissement_id = $1 AND statut = 'brouillon' AND remplace_id = $2",
    )
    .bind(etab)
    .bind(v1)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, brouillon.0)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        brouillon.0,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(
        etab,
        u,
        r,
        brouillon.0,
        &MiseEnVigueurBody { du: d(2031, 1, 1) },
    )
    .await
    .unwrap();
    retrait(&ent, &c, dp, None).await.unwrap(); // la fin est levée : trou réel
    let el = eleve(&ent, etab, "Regime", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer régime").await;
    let evt = Uuid::new_v4();
    let _ = changer_regime(&ent, etab, el, evt).await;
    assert_eq!(nb_lignes_eleve(&ent, el).await, 0, "rien n'est écrit");
    let nature = crate::finances::NATURE_TACHE_REGIME_NON_FACTURE;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, nature, el).await,
        1,
        "tâche d'anomalie ouverte"
    );
    let _ = changer_regime(&ent, etab, el, evt).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, nature, el).await,
        1,
        "rejeu : pas de doublon"
    );
    // visible des gestionnaires de l'établissement seulement
    let (us, rs) = secretariat(&c);
    let vues = ent
        .taches_for_actor(etab, us, rs, &TachesFiltre::default())
        .await
        .unwrap();
    let t = vues
        .iter()
        .find(|t| t.nature == nature)
        .expect("visible du secrétariat (engagements)");
    assert!(
        t.detail
            .as_deref()
            .unwrap_or("")
            .contains("aucun tarif applicable pour l'article"),
        "{t:?}"
    );
    assert_eq!(t.eleve_id, Some(el));
    assert!(matches!(
        ent.taches_for_actor(etab, c.prof.user_id, "prof", &TachesFiltre::default())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.taches_for_actor(
            etab,
            c.parent_lea.user_id,
            "parent",
            &TachesFiltre::default()
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // cloisonnement : un autre établissement ne voit pas la tâche (service) ; SQL direct sous RLS d'établissement
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (u2, r2) = compta(&c2);
    let chez_l_autre = ent
        .taches_for_actor(c2.etablissement_id, u2, r2, &TachesFiltre::default())
        .await
        .unwrap();
    assert!(
        chez_l_autre.iter().all(|t| t.nature != nature),
        "cloisonnement par établissement"
    );
    // cloisonnement SQL sous le rôle applicatif strict : `f3s4_m4_cloisonnement_sql_des_taches_sous_le_role_strict`
    // la base refuse une nature inconnue (contrainte) : SQL direct
    let e = sqlx::query("INSERT INTO ent_fin_tache (id, etablissement_id, nature, depuis) VALUES (gen_random_uuid(), $1, 'inconnue', '2030-09-01')")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap_err();
    erreur_base(&e, "23514", "ent_fin_tache_nature_check");
    // régularisation : la fin datée est reposée (plus de trou), l'événement est rejoué : lignes posées, tâche close
    retrait(&ent, &c, dp, Some(d(2031, 1, 1))).await.unwrap();
    let res = changer_regime(&ent, etab, el, evt).await;
    assert!(
        nb_lignes_eleve(&ent, el).await >= 1,
        "novembre-décembre facturés : {res:?}"
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, nature, el).await,
        0,
        "tâche close"
    );
    let (resolues,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_tache WHERE etablissement_id = $1 AND nature = $2 AND eleve_id = $3 AND statut = 'resolue'",
    )
    .bind(etab)
    .bind(nature)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(resolues, 1);
    let (total_dp,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_unitaire_centimes * quantite), 0)::bigint FROM ent_fac_ligne WHERE eleve_id = $1 AND article_id = $2",
    )
    .bind(el)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(total_dp, 9_000, "novembre et décembre : 2 mois × 45 €");
}

/// Faible 1 (troncature par tronçon, documentée) et faible 2 (segmentation par article et foyer) : un montant impair
/// révisé en cours d'année donne deux tronçons arrondis chacun au centime inférieur ; la somme des tronçons diffère
/// du prorata d'une année entière de moins de 1 centime par tronçon, jamais en trop pour la famille ; les réductions
/// suivent le tronçon qu'elles réduisent (arrondi inférieur aussi). Deux foyers payeurs : le foyer dont le tarif ne
/// change pas n'est pas coupé quand l'autre change.
#[tokio::test]
async fn f3s3_troncature_par_troncon_reductions_et_deux_foyers() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (v1, contrib, dp) = grille_en_vigueur(&ent, &c).await;
    // v2 : demi-pension à 450,03 € puis 500,03 € ; on fixe v1 à 450,03 € par correction avant d'avoir facturé
    let _ = (contrib, v1);
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "revalorisation".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.modifier_tarif_grille_for_actor(
        etab,
        ud,
        rd,
        v2.id,
        tarif_dp(&ent, dp, v2.id).await,
        &tarif_body(dp, 50_003, true),
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    // réduction individuelle de 7,5 % sur la restauration
    let red = ent
        .creer_reduction_for_actor(
            etab,
            u,
            r,
            &ReductionBody {
                montant_centimes: None,
                annee_scolaire: ANNEE.into(),
                code: "REM75".into(),
                libelle: "Remise 7,5 %".into(),
                nature: "autre".into(),
                rang_min: None,
                taux_bps: 750,
                categories: vec!["restauration".into()],
            },
        )
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Impair", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer impair").await;
    ent.accorder_reduction_for_actor(etab, u, r, red.id, el, None, None)
        .await
        .unwrap();
    facturer(&ent, etab, el).await;
    let lignes_dp: Vec<(String, i64)> = sqlx::query_as(
        "SELECT source_cle, (montant_unitaire_centimes * quantite)::bigint FROM ent_fac_ligne
          WHERE eleve_id = $1 AND article_id = $2 AND categorie <> 'reduction' ORDER BY source_cle",
    )
    .bind(el)
    .bind(dp)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lignes_dp.len(), 2, "{lignes_dp:?}");
    assert!(!lignes_dp[0].0.contains(":m") || lignes_dp[1].0.contains(":m"));
    // tronçon 1 : 45 000 × 4/10 = 18 000 ; tronçon 2 : 50 003 × 6/10 = 30 001,8 → 30 001 (arrondi inférieur)
    let mut montants: Vec<i64> = lignes_dp.iter().map(|l| l.1).collect();
    montants.sort();
    assert_eq!(montants, vec![18_000, 30_001]);
    let entiere = 50_003 * 10 / 10;
    let _ = entiere;
    // réductions : 7,5 % de chaque tronçon, arrondi **supérieur** en faveur de la famille (M3 : 1 350 et 2 251 ;
    // 30 001 × 0,075 = 2 250,075)
    let (remise,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_unitaire_centimes * quantite), 0)::bigint FROM ent_fac_ligne
          WHERE eleve_id = $1 AND article_id = $2 AND categorie = 'reduction'",
    )
    .bind(el)
    .bind(dp)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(remise, -(1_350 + 2_251));
    // jamais en trop : le total des tronçons ne dépasse pas le prorata calculé tronçon par tronçon en rationnel
    let rationnel = 45_000.0 * 4.0 / 10.0 + 50_003.0 * 6.0 / 10.0;
    assert!(
        rationnel - (montants.iter().sum::<i64>() as f64) < 2.0,
        "au plus 1 centime perdu par tronçon"
    );
    assert!(
        montants.iter().sum::<i64>() as f64 <= rationnel,
        "jamais un centime de trop pour la famille"
    );
    // rejeu : mêmes clés, mêmes montants
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
}

/// Faible 2 : deux foyers payeurs à quotients différents ; la demi-pension a deux tarifs de tranche, et la grille v2
/// ne change que celui de la tranche haute : le foyer de la tranche basse garde **une seule ligne** (non coupée).
#[tokio::test]
async fn f3s3_segmentation_par_article_et_par_foyer() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let contrib = article_modele(&ent, &c, "CONTRIBUTION", "CONTRIB").await;
    let dp = article_modele(&ent, &c, "DEMI_PENSION", "DP").await;
    let v1 = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: ANNEE.into(),
                libelle: None,
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v1.id, &tarif_body(contrib.id, 120_000, true))
        .await
        .unwrap();
    let tranche = |min: Option<i64>, max: Option<i64>, montant: i64| TarifGrilleBody {
        qf_min_centimes: min,
        qf_max_centimes: max,
        ..tarif_body(dp.id, montant, false)
    };
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v1.id, &tranche(Some(0), Some(100_000), 30_000))
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v1.id, &tranche(Some(100_000), None, 45_000))
        .await
        .unwrap();
    ent.ajouter_tarif_grille_for_actor(etab, u, r, v1.id, &tarif_body(dp.id, 45_000, true))
        .await
        .unwrap();
    ent.definir_tranches_for_actor(
        etab,
        u,
        r,
        v1.id,
        &TranchesBody {
            tranches: vec![
                TrancheQfBody {
                    code: "B".into(),
                    libelle: "Basse".into(),
                    qf_min_centimes: 0,
                    qf_max_centimes: Some(100_000),
                },
                TrancheQfBody {
                    code: "H".into(),
                    libelle: "Haute".into(),
                    qf_min_centimes: 100_000,
                    qf_max_centimes: None,
                },
            ],
        },
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v1.id)
        .await
        .unwrap();
    ent.voter_grille_test(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v1.id,
        &vote("CA du 20 juin"),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v1.id, &MiseEnVigueurBody { du: d(2030, 9, 1) })
        .await
        .unwrap();
    // v2 : seule la tranche haute change
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1.id,
            &CorrectionGrilleBody {
                motif: "hausse de la tranche haute".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    let (t_haut,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_tarif WHERE grille_version_id = $1 AND article_id = $2 AND qf_min_centimes = 100000",
    )
    .bind(v2.id)
    .bind(dp.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.modifier_tarif_grille_for_actor(
        etab,
        ud,
        rd,
        v2.id,
        t_haut,
        &tranche(Some(100_000), None, 55_000),
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    // élève à deux foyers payeurs (50 % chacun), quotients 800 € et 1 500 €
    let el = eleve(&ent, etab, "Deuxfoyers", "demi_pension").await;
    let f_bas = f2::foyer(&ent, etab, "Foyer bas").await;
    let f_haut = f2::foyer(&ent, etab, "Foyer haut").await;
    f2::payeur_compte(&ent, etab, el, c.parent_lea.user_id, f_bas, 50).await;
    f2::payeur_compte(&ent, etab, el, c.parent_tom.user_id, f_haut, 50).await;
    for (f, q) in [(f_bas, 80_000_i64), (f_haut, 150_000)] {
        sqlx::query("INSERT INTO ent_foyer_quotient (id, etablissement_id, foyer_id, annee_scolaire, quotient_centimes, parts_x100, updated_by_user_id) VALUES ($5, $1, $2, $3, $4, 200, $6)")
            .bind(etab)
            .bind(f)
            .bind(ANNEE)
            .bind(q)
            .bind(Uuid::new_v4())
            .bind(c.compta.user_id)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    let (cb, ch) = (
        f2::compte_du_foyer(&ent, etab, f_bas).await,
        f2::compte_du_foyer(&ent, etab, f_haut).await,
    );
    f2::piece_accord(
        &ent,
        &c,
        el,
        "toutes",
        vec![(cb, 5_000), (ch, 5_000)],
        d(2030, 9, 1),
    )
    .await;
    facturer_motif(&ent, etab, el)
        .await
        .expect("deux foyers : facturé");
    let par_foyer = async |f: Uuid| {
        let l: Vec<(String, i64)> = sqlx::query_as(
                "SELECT l.source_cle, (l.montant_unitaire_centimes * l.quantite)::bigint FROM ent_fac_ligne l
                   JOIN ent_fac_facture fa ON fa.id = l.facture_id
                  WHERE l.eleve_id = $1 AND l.article_id = $2 AND fa.foyer_id = $3 AND l.categorie <> 'reduction'
                  ORDER BY l.source_cle",
            )
            .bind(el)
            .bind(dp.id)
            .bind(f)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
        l
    };
    let bas = par_foyer(f_bas).await;
    let haut = par_foyer(f_haut).await;
    assert_eq!(
        bas.len(),
        1,
        "le foyer de la tranche basse n'est pas coupé : {bas:?}"
    );
    assert!(!bas[0].0.contains(":m"), "clé historique {bas:?}");
    assert_eq!(
        haut.len(),
        2,
        "le foyer de la tranche haute a deux tronçons : {haut:?}"
    );
    // rejeu : mêmes lignes
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
}

/// Faible 4 : le refus 409 d'une version `close` supplantée ne vaut que pour la **première** publication ; une version
/// déjà publiée se relit (les familles la voient) même après la mise en vigueur de la suivante.
#[tokio::test]
async fn f3s3_publication_close_deja_publiee_reste_relisible() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (u, r) = compta(&c);
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    let _ = dp;
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            direction(&c).0,
            direction(&c).1,
            v1,
            &CorrectionGrilleBody {
                motif: "révision".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        ua,
        ra,
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    // jamais publiée et supplantée au 1er février 2031 : première publication refusée (409)
    assert!(conflit(
        ent.publier_grille_au_jour(etab, ua, ra, v1, d(2031, 2, 1))
            .await
    ));
    // publiée avant la mise en vigueur de v2, elle reste relisible
    ent.publier_grille_au_jour(etab, ua, ra, v1, d(2030, 12, 25))
        .await
        .unwrap();
    // au 1er février 2031, v1 est close et supplantée, mais déjà publiée : relisible
    ent.publier_grille_au_jour(etab, ua, ra, v1, d(2031, 2, 1))
        .await
        .expect("déjà publiée : relisible");
    // une close supplantée jamais publiée reste refusée (409) : voir `f3s_publication_close_…`
}

// ───────────────────────── Suites 3, correctifs de la contre-revue (garde par périodes, M1 à M4) ─────────────────────────

/// Prise en charge de l'élève (id), lue en base.
async fn prise_de(ent: &PgEnt, el: Uuid) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_prise_en_charge WHERE eleve_id = $1 ORDER BY du LIMIT 1",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn nb_lignes_restauration(ent: &PgEnt, el: Uuid) -> i64 {
    nb_lignes_eleve(ent, el).await
}

/// E1 : prolongation d'une prise en charge (échue au 31/12, réactivée jusqu'au 30/06). Septembre-décembre sont déjà
/// facturés (4 × 45 € = 180 €) ; au rejeu, les 6 mois manquants sont facturés **une fois** (270 €, clé `:c2031-01`),
/// jamais ignorés ni refacturés ; le rejeu suivant, comme un double rejeu, ne change plus rien.
#[tokio::test]
async fn f3s4_e1_prolongation_de_prise_puis_rejeu_facture_les_six_mois_manquants() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _) = eleve_pris_en_charge(
        &ent,
        &c,
        "Prolonge",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        18_000
    );
    // l'alerte de la prise en charge (jour fixe) la passe en « échue » ; elle est réactivée jusqu'au 30/06/2031
    ent.alerter_prises_en_charge_for_actor(etab, u, r, d(2031, 1, 15))
        .await
        .unwrap();
    ent.reactiver_prise_en_charge_for_actor(
        etab,
        u,
        r,
        prise_de(&ent, el).await,
        &ReactiverPriseBody {
            au: d(2031, 6, 30),
            motif: "prolongation de la convention".into(),
        },
    )
    .await
    .unwrap();
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        45_000,
        "180 € déjà posés + 270 € pour janvier-juin"
    );
    let cles: Vec<String> = lignes_de(&ent, el).await.into_iter().map(|l| l.0).collect();
    assert_eq!(
        cles.iter().filter(|k| k.contains(":c2031-01")).count(),
        1,
        "{cles:?}"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        0,
        "rien sur la famille"
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0,
        "mois manquants facturés : la tâche est close (suites 4, M3)"
    );
    // rejeu sans modification, puis double rejeu : rien de nouveau
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        45_000
    );
}

/// E2 : renouvellement par une **nouvelle** prise (janvier-juin) après une première prise septembre-décembre : la
/// période est disjointe, la facturation n'est plus refusée à tort ; 180 € + 270 €, une clé `:m2031-01`, rejeu inchangé.
#[tokio::test]
async fn f3s4_e2_renouvellement_par_une_nouvelle_prise_est_facturable() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille_en_vigueur(&ent, &c).await;
    let (el, _, fe, org) = eleve_pris_en_charge(
        &ent,
        &c,
        "Renouvele",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        18_000
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1
    );
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org,
            eleve_id: el,
            reference: "PEC-renouvellement".into(),
            du: d(2031, 1, 1),
            au: d(2031, 6, 30),
            categories: vec!["restauration".into()],
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    let res = facturer_motif(&ent, etab, el).await;
    assert!(
        res.is_ok(),
        "la période disjointe n'est pas refusée : {res:?}"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        45_000
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0,
        "mois manquants facturés : la tâche est close (suites 4, M3)"
    );
    let cles: Vec<String> = lignes_de(&ent, el).await.into_iter().map(|l| l.0).collect();
    assert_eq!(
        cles.iter().filter(|k| k.contains(":m2031-01")).count(),
        1,
        "{cles:?}"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu sans modification");
}

/// Contre-revue du pilote (M2) : une ligne ancienne **sans période** couvre peut-être toute l'année : une nouvelle prise ne
/// fait jamais poser une clé nouvelle « disjointe » à côté d'elle (refus explicite, rien n'est facturé deux fois).
#[tokio::test]
async fn f3s4_pilote_ligne_ancienne_sans_periode_jamais_doublee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille_en_vigueur(&ent, &c).await;
    let (el, _, fe, org) = eleve_pris_en_charge(
        &ent,
        &c,
        "Ancienne",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el).await;
    // La ligne de la famille devient une ligne « ancienne », sans période.
    let n = sqlx::query(
        "UPDATE ent_fac_ligne SET periode_debut = NULL, periode_fin = NULL
          WHERE eleve_id = $1 AND source_cle LIKE 'annuel:%' AND periode_debut IS NOT NULL",
    )
    .bind(el)
    .execute(ent.pool_verif())
    .await
    .unwrap()
    .rows_affected();
    assert!(n > 0, "des lignes deviennent anciennes");
    let _ = fe;
    let avant = lignes_de(&ent, el).await;
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org,
            eleve_id: el,
            reference: "PEC-apres-ancienne".into(),
            du: d(2031, 1, 1),
            au: d(2031, 6, 30),
            categories: vec!["restauration".into()],
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    let res = facturer_motif(&ent, etab, el).await;
    assert!(
        res.as_ref().is_err_and(|m| m.contains("sans période")),
        "refus explicite face à une ligne sans période : {res:?}"
    );
    assert_eq!(lignes_de(&ent, el).await, avant, "rien n'est posé");
}

/// M1 : une prise `echue` reste valide pour les mois de sa période ; l'alerte est passée **avant** la première
/// génération : septembre-décembre sont facturés à l'organisme. Une prise **annulée** reste exclue.
#[tokio::test]
async fn f3s4_m1_prise_echue_valide_pour_ses_mois_annulee_exclue() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille_en_vigueur(&ent, &c).await;
    let (el, _, fe, _) =
        eleve_pris_en_charge(&ent, &c, "Echue", (d(2030, 9, 1), d(2030, 12, 31)), false).await;
    ent.alerter_prises_en_charge_for_actor(etab, u, r, d(2031, 1, 15))
        .await
        .unwrap();
    let (statut,): (String,) =
        sqlx::query_as("SELECT statut FROM ent_fin_prise_en_charge WHERE eleve_id = $1")
            .bind(el)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statut, "echue", "l'alerte est passée avant la génération");
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        18_000,
        "les 4 mois de la période restent facturés à l'organisme"
    );
    // annulée : exclue
    let (el2, _, fe2, _) =
        eleve_pris_en_charge(&ent, &c, "Annulee", (d(2030, 9, 1), d(2031, 6, 30)), false).await;
    sqlx::query("UPDATE ent_fin_prise_en_charge SET statut = 'annulee' WHERE eleve_id = $1")
        .bind(el2)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    facturer(&ent, etab, el2).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe2).await, "restauration"),
        0
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el2).await,
        1
    );
}

/// Faible 4 : plafond de prise consommé, deux tronçons (demi-pension portée à 500 € en janvier), payeur suivant
/// désigné. Plafond 400 € : tronçon 1 = 180 € à l'organisme, tronçon 2 = 300 € dont 220 € à l'organisme et 80 € au
/// payeur suivant. Au rejeu le plafond est consommé : aucune ligne de plus, aucun double comptage.
#[tokio::test]
async fn f3s4_faible4_plafond_consomme_au_rejeu_en_deux_troncons() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    let (ua, ra) = (c.admin.user_id, Role::Admin.as_str());
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "revalorisation".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    let t = tarif_dp(&ent, dp, v2.id).await;
    ent.modifier_tarif_grille_for_actor(etab, ud, rd, v2.id, t, &tarif_body(dp, 50_000, true))
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        ua,
        ra,
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
    let (el, fm, fe, _) =
        eleve_pris_en_charge(&ent, &c, "Plafond", (d(2030, 9, 1), d(2031, 6, 30)), true).await;
    sqlx::query("UPDATE ent_fin_prise_en_charge SET plafond_centimes = 40000 WHERE eleve_id = $1")
        .bind(el)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    facturer(&ent, etab, el).await;
    let org = f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration");
    let fam = f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration");
    assert_eq!(org, 40_000, "plafond de 400 € consommé par l'organisme");
    assert_eq!(fam, 8_000, "480 € − 400 € passent au payeur suivant");
    let avant = lignes_de(&ent, el).await;
    let n = nb_lignes_restauration(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu stérile");
    assert_eq!(nb_lignes_restauration(&ent, el).await, n);
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        8_000
    );
}

/// Mise en vigueur au 1er janvier d'une v2 sans demi-pension (proposée après la fin datée).
async fn v2_sans_dp_en_vigueur(ent: &PgEnt, c: &LaboCast, v1: Uuid) {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let (brouillon,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_grille_version WHERE etablissement_id = $1 AND statut = 'brouillon' AND remplace_id = $2",
    )
    .bind(etab)
    .bind(v1)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, brouillon)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        brouillon,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(
        etab,
        u,
        r,
        brouillon,
        &MiseEnVigueurBody { du: d(2031, 1, 1) },
    )
    .await
    .unwrap();
}

/// M2 : la tâche est liée à l'**événement**. L'événement A échoue (trou de tarif) ; après réparation, l'événement B du
/// même élève réussit : la tâche de A reste **ouverte** (B ne la ferme pas) ; seul le rejeu de A la ferme.
#[tokio::test]
async fn f3s4_m2_tache_de_regime_close_par_la_regularisation_de_son_evenement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    let _ = v2_sans_demi_pension(&ent, &c, v1, dp, true).await;
    retrait(&ent, &c, dp, Some(d(2031, 1, 1))).await.unwrap();
    v2_sans_dp_en_vigueur(&ent, &c, v1).await;
    retrait(&ent, &c, dp, None).await.unwrap(); // vrai trou après décembre
    let el = eleve(&ent, etab, "DeuxEvt", "externe").await;
    let _ = foyer_payeur(
        &ent,
        etab,
        el,
        c.parent_lea.user_id,
        "Foyer deux événements",
    )
    .await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let nature = crate::finances::NATURE_TACHE_REGIME_NON_FACTURE;
    let _ = changer_regime(&ent, etab, el, a).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, nature, el).await,
        1,
        "A : tâche ouverte"
    );
    // réparation : le trou est comblé par une fin datée ; l'événement B réussit
    retrait(&ent, &c, dp, Some(d(2031, 1, 1))).await.unwrap();
    let _ = changer_regime(&ent, etab, el, b).await;
    assert!(nb_lignes_eleve(&ent, el).await >= 1, "B facturé");
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, nature, el).await,
        1,
        "la régularisation de B ne ferme pas la tâche de A"
    );
    let (lie,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_tache WHERE etablissement_id = $1 AND nature = $2 AND eleve_id = $3
            AND statut = 'ouverte' AND evenement_id = $4",
    )
    .bind(etab)
    .bind(nature)
    .bind(el)
    .bind(a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lie, 1, "la tâche ouverte est bien celle de l'événement A");
    // le rejeu de A (même événement) la ferme
    let _ = changer_regime(&ent, etab, el, a).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, nature, el).await,
        0,
        "A régularisé : tâche close"
    );
}

/// Faible 2 (a) : fin de tarif au 01/03 alors que la grille v2 n'a plus l'article dès janvier : janvier et février
/// sont des mois dus sans tarif, après des mois tarifés : trou **bloquant**, rien n'est écrit.
/// Faible 2 (b) : tous les articles retirés dès septembre : plus rien n'est dû, la génération refuse (anomalie
/// explicite), rien n'est écrit.
#[tokio::test]
async fn f3s4_faible2_fin_de_tarif_au_premier_mars_avec_trou_des_janvier_et_tous_articles_retires()
{
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, contrib, dp) = grille_en_vigueur(&ent, &c).await;
    let _ = v2_sans_demi_pension(&ent, &c, v1, dp, true).await;
    retrait(&ent, &c, dp, Some(d(2031, 3, 1))).await.unwrap();
    v2_sans_dp_en_vigueur(&ent, &c, v1).await;
    let el = eleve(&ent, etab, "Mars", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer mars").await;
    let motif = facturer_motif(&ent, etab, el).await.unwrap_err();
    assert!(
        motif.contains("aucun tarif applicable pour l'article") && motif.contains("01/01/2031"),
        "{motif}"
    );
    assert_eq!(nb_lignes_eleve(&ent, el).await, 0, "rien n'est écrit");
    // tous les articles retirés dès le 1er septembre : rien n'est dû
    retrait(&ent, &c, dp, Some(d(2030, 9, 1))).await.unwrap();
    retrait(&ent, &c, contrib, Some(d(2030, 9, 1)))
        .await
        .unwrap();
    let motif = facturer_motif(&ent, etab, el).await.unwrap_err();
    assert!(motif.contains("aucun tarif applicable"), "{motif}");
    assert_eq!(nb_lignes_eleve(&ent, el).await, 0, "rien n'est écrit");
}

/// Faible 1 : une grille qui tarifie un article dont la fin de tarif est datée est signalée à la proposition
/// (avertissement, jamais bloquant : la date est peut-être périmée, elle ne porte pas d'année).
#[tokio::test]
async fn f3s4_faible1_avertissement_grille_qui_tarifie_un_article_retire() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (v1, _, dp) = grille_proposee(&ent, &c).await;
    retrait(&ent, &c, dp, Some(d(2030, 3, 1))).await.unwrap(); // date d'une année précédente
    let controles = ent
        .controles_grille_for_actor(etab, u, r, v1)
        .await
        .unwrap();
    let a = controles
        .anomalies
        .iter()
        .find(|a| a.code == "article_retire_tarife")
        .unwrap_or_else(|| panic!("avertissement attendu : {controles:?}"));
    assert!(!a.bloquante);
    assert_eq!(a.article_id, Some(dp));
    assert!(controles.proposable, "jamais bloquant");
}

/// M4 : cloisonnement SQL **discriminant** sous le rôle applicatif strict (non propriétaire, sans BYPASSRLS) : dans le
/// contexte de l'autre établissement, la tâche de l'établissement A est invisible (0 ligne) ; dans le sien elle est
/// visible (contrôle positif : le test ne passe pas à vide).
#[tokio::test]
async fn f3s4_m4_cloisonnement_sql_des_taches_sous_le_role_strict() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    let _ = v2_sans_demi_pension(&ent, &c, v1, dp, true).await;
    retrait(&ent, &c, dp, Some(d(2031, 1, 1))).await.unwrap();
    v2_sans_dp_en_vigueur(&ent, &c, v1).await;
    retrait(&ent, &c, dp, None).await.unwrap();
    let el = eleve(&ent, etab, "Cloison", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer cloison").await;
    let _ = changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    let nature = crate::finances::NATURE_TACHE_REGIME_NON_FACTURE;
    assert_eq!(f2::taches_ouvertes(&ent, etab, nature, el).await, 1);
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    // pool du rôle applicatif strict, quel que soit le mode du harnais
    let url = crate::url_guard::url_labo_ou_echec().expect("base de test");
    crate::tests_rls_stricte::assurer_role_strict(ent.pool_verif()).await;
    let mut u = url::Url::parse(&url).unwrap();
    u.set_username(crate::tests_rls_stricte::ROLE_STRICT)
        .unwrap();
    u.set_password(Some("rls")).unwrap();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(u.as_str())
        .await
        .unwrap();
    let compter = |contexte: Uuid| {
        let pool = pool.clone();
        async move {
            let mut tx = crate::tenant_tx::TenantTx::begin_mode(
                &pool,
                contexte,
                crate::tenant_tx::RlsMode::Strict,
            )
            .await
            .unwrap();
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_fin_tache WHERE nature = $1 AND eleve_id = $2",
            )
            .bind(nature)
            .bind(el)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            n
        }
    };
    assert_eq!(
        compter(etab).await,
        1,
        "contrôle positif : visible dans son établissement"
    );
    assert_eq!(
        compter(c2.etablissement_id).await,
        0,
        "invisible dans le contexte d'un autre établissement"
    );
}

// ---------------------------------------------------------------------------
// Suites, 4 (contre-revue des correctifs des suites 3)
// ---------------------------------------------------------------------------

/// Désigne `cm` (compte de la famille) payeur suivant (rang 2) de la restauration, **après** la première génération.
async fn designer_suivant_apres_coup(ent: &PgEnt, c: &LaboCast, el: Uuid, org: Uuid, cm: Uuid) {
    let (us, rs) = secretariat(c);
    ent.designer_payeurs_for_actor(
        c.etablissement_id,
        us,
        rs,
        el,
        &DesignerPayeursBody {
            categorie: "restauration".into(),
            parts: vec![
                PartBody {
                    compte_id: org,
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
                reference: "Avenant : payeur suivant".into(),
                document_id: Some(f2::document_de(ent, c.etablissement_id, el).await),
            }),
            motif: None,
        },
    )
    .await
    .unwrap();
}

async fn plafonner(ent: &PgEnt, el: Uuid, plafond: i64) {
    sqlx::query("UPDATE ent_fin_prise_en_charge SET plafond_centimes = $2 WHERE eleve_id = $1")
        .bind(el)
        .bind(plafond)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// M1 (prioritaire) : plafond de 400 € sur 450 € dus (v1, 10 mois), aucun payeur suivant à la première génération
/// (tâche `part_non_couverte`, 400 € à l'organisme). Un payeur suivant désigné **après coup** reçoit les 50 € non
/// couverts, une seule fois : rejeu et double rejeu ne changent rien, l'organisme reste à 400 €, la tâche est close.
#[tokio::test]
async fn f3s5_m1_payeur_suivant_designe_apres_coup_recoit_la_part_non_couverte_une_fois() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, org) =
        eleve_pris_en_charge(&ent, &c, "Apres", (d(2030, 9, 1), d(2031, 6, 30)), false).await;
    plafonner(&ent, el, 40_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        0
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1
    );
    // rejeu sans payeur suivant : toujours rien de plus, la tâche reste ouverte
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1
    );
    // le payeur suivant est désigné après coup
    let cm = f2::compte_du_foyer(&ent, etab, fm).await;
    designer_suivant_apres_coup(&ent, &c, el, org, cm).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "l'organisme n'est pas refacturé"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000,
        "450 € − 400 € au payeur suivant, ni plus ni moins"
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0,
        "la part non couverte est facturée : tâche close"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rejeu et double rejeu : aucune ligne de plus"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000
    );
}

/// Prise `echue` réactivée sans passer par l'horloge réelle : la période et le statut sont posés directement.
async fn prolonger_prise(ent: &PgEnt, el: Uuid, au: NaiveDate) {
    sqlx::query(
        "UPDATE ent_fin_prise_en_charge SET statut = 'active', au = $2 WHERE eleve_id = $1",
    )
    .bind(el)
    .bind(au)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// M3 + faible 8 : prolongation sans plafond (E1 sans `aujourd_hui()`), la tâche `part_non_couverte` ouverte pour les
/// mois manquants est close quand ils sont facturés.
#[tokio::test]
async fn f3s5_m3_tache_part_non_couverte_close_par_la_prolongation_et_le_renouvellement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille_en_vigueur(&ent, &c).await;
    // E1 : prolongation
    let (el, _, fe, _) = eleve_pris_en_charge(
        &ent,
        &c,
        "Prolonge2",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1
    );
    prolonger_prise(&ent, el, d(2031, 6, 30)).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        45_000
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0,
        "mois manquants facturés : tâche close"
    );
    // E2 : renouvellement par une nouvelle prise
    let (el2, _, fe2, org2) = eleve_pris_en_charge(
        &ent,
        &c,
        "Renouvele2",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el2).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el2).await,
        1
    );
    ent.creer_prise_en_charge_for_actor(
        etab,
        u,
        r,
        &PriseEnChargeBody {
            compte_id: org2,
            eleve_id: el2,
            reference: "PEC-renouvellement-2".into(),
            du: d(2031, 1, 1),
            au: d(2031, 6, 30),
            categories: vec!["restauration".into()],
            plafond_centimes: None,
        },
    )
    .await
    .unwrap();
    facturer(&ent, etab, el2).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe2).await, "restauration"),
        45_000
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el2).await,
        0
    );
}

/// M4 : prolongation sous plafond **serré** (400 €, 180 € déjà posés, payeur suivant désigné) : le complément est
/// facturé, jamais refusé comme « le tarif a changé » ; l'organisme s'arrête à 400 €, la famille porte 50 € ; rejeu et
/// double rejeu sans ligne de plus.
#[tokio::test]
async fn f3s5_m4_prolongation_sous_plafond_serre_facture_le_complement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _) =
        eleve_pris_en_charge(&ent, &c, "Serre", (d(2030, 9, 1), d(2030, 12, 31)), true).await;
    plafonner(&ent, el, 40_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        18_000
    );
    prolonger_prise(&ent, el, d(2031, 6, 30)).await;
    let res = facturer_motif(&ent, etab, el).await;
    assert!(
        res.is_ok(),
        "pas de faux refus « le tarif a changé » : {res:?}"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "18 000 déjà posés + 22 000 : plafond de 400 € atteint, pas dépassé"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000,
        "450 € − 400 € au payeur suivant"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rejeu et double rejeu : aucune ligne de plus"
    );
}

/// M4 : un taux de remise qui monte à clé et période identiques est refusé avec un motif propre à la remise.
#[tokio::test]
async fn f3s5_m4_taux_de_remise_modifie_motif_distinct() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille_en_vigueur(&ent, &c).await;
    let red = ent
        .creer_reduction_for_actor(
            etab,
            u,
            r,
            &ReductionBody {
                montant_centimes: None,
                annee_scolaire: ANNEE.into(),
                code: "REMX".into(),
                libelle: "Remise test".into(),
                nature: "autre".into(),
                rang_min: None,
                taux_bps: 500,
                categories: vec!["restauration".into()],
            },
        )
        .await
        .unwrap();
    let el = eleve(&ent, etab, "Remise", "demi_pension").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer remise").await;
    ent.accorder_reduction_for_actor(etab, u, r, red.id, el, None, None)
        .await
        .unwrap();
    facturer(&ent, etab, el).await;
    let avant = lignes_de(&ent, el).await;
    sqlx::query("UPDATE ent_fin_reduction SET taux_bps = 1000 WHERE id = $1")
        .bind(red.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let res = facturer_motif(&ent, etab, el).await;
    let motif = res.expect_err("la remise a changé sur des mois facturés");
    assert!(
        motif.contains("remise"),
        "motif propre à la remise : {motif}"
    );
    assert!(
        !motif.contains("le tarif de l'article"),
        "pas le motif du tarif : {motif}"
    );
    assert_eq!(lignes_de(&ent, el).await, avant, "rien n'est refacturé");
}

/// Faible 9 : un changement de régime facture la restauration (`regime:{événement}`) ; un rejeu **annuel** ensuite
/// (régime désormais demi-pension) ne refacture pas ces mois sous le préfixe `annuel:`.
#[tokio::test]
async fn f3s5_faible9_rejeu_annuel_apres_changement_de_regime_sans_double_facturation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = eleve(&ent, etab, "Bascule", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer bascule").await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        somme_art(&ent, dp, el).await,
        0,
        "externe : pas de demi-pension"
    );
    let _ = changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    let apres_regime = somme_art(&ent, dp, el).await;
    assert!(
        apres_regime > 0,
        "la demi-pension est facturée à partir de novembre"
    );
    sqlx::query("UPDATE ent_eleve SET regime = 'demi_pension' WHERE id = $1")
        .bind(el)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let res = facturer_motif(&ent, etab, el).await;
    assert!(res.is_ok(), "le rejeu annuel passe : {res:?}");
    // Le changement a facturé novembre-juin (8 mois, 360 €) ; contre-revue du pilote (D-069) : le rejeu annuel (régime
    // désormais demi-pension) ne facture pas septembre-octobre, mois d'externat : 360 € au total, aucun mois deux fois.
    assert_eq!(apres_regime, 36_000);
    assert_eq!(
        somme_art(&ent, dp, el).await,
        36_000,
        "seuls les mois en demi-pension sont facturés, une fois chacun"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rejeu et double rejeu : aucune ligne de plus"
    );
}

/// Somme nette d'un article pour un élève, avoirs compris (une ligne d'avoir ne porte pas l'article).
async fn net_art(ent: &PgEnt, a: Uuid, e: Uuid) -> i64 {
    let (t,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(l.montant_unitaire_centimes * l.quantite), 0)::bigint FROM ent_fac_ligne l
          WHERE l.eleve_id = $1 AND l.categorie <> 'reduction'
            AND (l.article_id = $2 OR l.ligne_origine_id IN (SELECT id FROM ent_fac_ligne WHERE article_id = $2))",
    )
    .bind(e)
    .bind(a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    t
}

async fn facturer_annee(ent: &PgEnt, etab: Uuid, eleve: Uuid, annee: &str) -> Result<(), String> {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let r = crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        annee,
        eleve,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    r.map(|_| ())
}

async fn regime_de_a(ent: &PgEnt, etab: Uuid, el: Uuid, de: &str, vers: &str, date: NaiveDate) {
    historique_regime(ent, etab, el, de, vers, date).await;
    reaction_regime(ent, etab, el, date, Uuid::new_v4()).await;
}

async fn regime_eleve(ent: &PgEnt, el: Uuid, regime: &str) {
    sqlx::query("UPDATE ent_eleve SET regime = $2 WHERE id = $1")
        .bind(el)
        .bind(regime)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// E-1 (a) : changement de régime en 2030-2031 puis génération annuelle 2031-2032 : la ligne de régime (période
/// novembre 2030 – juin 2031) ne chevauche pas l'année suivante, les 450 € de 2031-2032 sont facturés.
#[tokio::test]
async fn f3s6_e1_changement_de_regime_en_n_puis_generation_annuelle_n_plus_1() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = eleve(&ent, etab, "AnneeSuivante", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer N+1").await;
    facturer(&ent, etab, el).await;
    changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    assert_eq!(somme_art(&ent, dp, el).await, 36_000);
    regime_eleve(&ent, el, "demi_pension").await;
    let v2 = ent
        .creer_grille_for_actor(
            etab,
            u,
            r,
            &CreerGrilleBody {
                annee_scolaire: "2031-2032".into(),
                libelle: None,
                copier_de: Some(v1),
                reprendre_historique: None,
            },
        )
        .await
        .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_test(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v2.id,
        &vote("CA du 20 juin"),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 9, 1) })
        .await
        .unwrap();
    facturer_annee(&ent, etab, el, "2031-2032")
        .await
        .expect("génération 2031-2032");
    assert_eq!(
        somme_art(&ent, dp, el).await,
        36_000 + 45_000,
        "l'année N+1 est facturée en entier (450 €), la ligne de régime de N n'est pas une couverture"
    );
}

/// E-1 (b) : changement de régime en cours d'année puis rejeu annuel : novembre-juin couverts par le régime (360 €) ;
/// contre-revue du pilote (D-069) : septembre-octobre, mois d'externat, ne sont **pas** facturés en demi-pension par
/// l'annuel ; aucun mois deux fois ; rejeux neutres.
#[tokio::test]
async fn f3s6_e1_changement_en_cours_d_annee_puis_rejeu_annuel_chaque_mois_une_fois() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = eleve(&ent, etab, "Milieu", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer milieu").await;
    facturer(&ent, etab, el).await;
    changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    regime_eleve(&ent, el, "demi_pension").await;
    facturer(&ent, etab, el).await;
    assert_eq!(somme_art(&ent, dp, el).await, 36_000);
    let cles: Vec<String> = lignes_de(&ent, el)
        .await
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    assert!(
        !cles.iter().any(|k| k.contains(":c2030-09")),
        "septembre-octobre (externat) jamais facturés en demi-pension : {cles:?}"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
}

/// E-1 (c) : une ligne de régime **entièrement** créditée par avoir ne couvre rien : le rejeu annuel facture l'année
/// (450 € nets) ; créditée en partie (fin février), elle ne couvre que les mois conservés.
#[tokio::test]
async fn f3s6_e1_ligne_de_regime_creditee_par_avoir_ne_couvre_que_ce_qui_reste() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    // avoir total : retour à l'externat avant le premier mois de la ligne de régime
    let el = eleve(&ent, etab, "Credite", "externe").await;
    let _ = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer crédité").await;
    facturer(&ent, etab, el).await;
    changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 36_000);
    regime_de_a(&ent, etab, el, "demi_pension", "externe", d(2030, 10, 20)).await;
    assert_eq!(net_art(&ent, dp, el).await, 0, "régime crédité en entier");
    // régime mois par mois : le régime se lit dans l'historique, plus dans la fiche seule. Le retour à la demi-pension
    // est donc écrit dans l'historique (corrigé : demi-pension depuis le début de l'année, le passage à l'externat
    // du 20 octobre étant une erreur de saisie) ; le montant attendu (450 €) est inchangé.
    sqlx::query("DELETE FROM ent_eleve_periode WHERE eleve_id = $1 AND kind = 'regime'")
        .bind(el)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    nouvelle_periode(&ent, etab, el, "demi_pension", d(2030, 1, 1), None).await;
    regime_eleve(&ent, el, "demi_pension").await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        45_000,
        "ligne créditée : l'année est facturée une fois"
    );
    // avoir partiel : retour à l'externat le 10 février (novembre à février gardés, 180 €)
    let el2 = eleve(&ent, etab, "Partiel", "externe").await;
    let _ = foyer_payeur(&ent, etab, el2, c.parent_lea.user_id, "Foyer partiel").await;
    facturer(&ent, etab, el2).await;
    changer_regime(&ent, etab, el2, Uuid::new_v4()).await;
    regime_de_a(&ent, etab, el2, "demi_pension", "externe", d(2031, 2, 10)).await;
    assert_eq!(net_art(&ent, dp, el2).await, 18_000);
    // retour à la demi-pension au 1er mars, écrit dans l'historique (régime mois par mois)
    regime_de_a(&ent, etab, el2, "externe", "demi_pension", d(2031, 3, 1)).await;
    regime_eleve(&ent, el2, "demi_pension").await;
    facturer(&ent, etab, el2).await;
    assert_eq!(
        net_art(&ent, dp, el2).await,
        36_000,
        "novembre-février (régime) + mars-juin (annuel) ; septembre-octobre jamais en demi-pension (D-069)"
    );
    let avant = lignes_de(&ent, el2).await;
    facturer(&ent, etab, el2).await;
    assert_eq!(lignes_de(&ent, el2).await, avant);
}

/// M-1 : la garde refuse (ligne ancienne sans période) alors que la prolongation de la prise aurait clos la tâche
/// `part_non_couverte` : le refus laisse la tâche ouverte, rien n'est facturé. Une fois la cause levée, la tâche est close.
#[tokio::test]
async fn f3s6_m1_refus_de_la_garde_laisse_la_tache_ouverte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille_en_vigueur(&ent, &c).await;
    let (el, _, fe, _) = eleve_pris_en_charge(
        &ent,
        &c,
        "RefusGarde",
        (d(2030, 9, 1), d(2030, 12, 31)),
        false,
    )
    .await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1
    );
    let periodes: Vec<(Uuid, Option<NaiveDate>, Option<NaiveDate>, String)> = sqlx::query_as(
        "SELECT id, periode_debut, periode_fin, source_cle FROM ent_fac_ligne WHERE eleve_id = $1
            AND article_id IS NOT NULL AND categorie = 'restauration'",
    )
    .bind(el)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "UPDATE ent_fac_ligne SET periode_debut = NULL, periode_fin = NULL,
                source_cle = regexp_replace(source_cle, '^(annuel:[^:]+:[^:]+:[^:]+)(:.*)$', '\\1:m2030-09\\2')
          WHERE eleve_id = $1 AND categorie = 'restauration'",
    )
    .bind(el)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    prolonger_prise(&ent, el, d(2031, 6, 30)).await;
    let avant = lignes_de(&ent, el).await;
    let res = facturer_motif(&ent, etab, el).await;
    assert!(
        res.is_err(),
        "la garde refuse une ligne ancienne sans période : {res:?}"
    );
    assert_eq!(lignes_de(&ent, el).await, avant, "rien n'est facturé");
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1,
        "garde refusée : la tâche reste ouverte"
    );
    // cause levée : les périodes sont rétablies, la génération passe et clôt la tâche
    for (id, pd, pf, cle) in periodes {
        sqlx::query("UPDATE ent_fac_ligne SET periode_debut = $2, periode_fin = $3, source_cle = $4 WHERE id = $1")
            .bind(id)
            .bind(pd)
            .bind(pf)
            .bind(cle)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        45_000
    );
}

/// M-2 : plafond **relevé** (400 € → 450 €) à clé et période identiques : le complément est facturé à l'organisme
/// (50 €), jamais refusé comme « le tarif a changé » ; rejeux neutres. Plafond **abaissé** ensuite (300 €) : rien n'est
/// refacturé ni crédité d'office, une tâche signale le dépassement.
#[tokio::test]
async fn f3s6_m2_plafond_releve_facture_le_complement_puis_abaisse_signale() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    grille_en_vigueur(&ent, &c).await;
    let (el, _, fe, _) = eleve_pris_en_charge(
        &ent,
        &c,
        "PlafondMonte",
        (d(2030, 9, 1), d(2031, 6, 30)),
        false,
    )
    .await;
    plafonner(&ent, el, 40_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000
    );
    plafonner(&ent, el, 45_000).await;
    let res = facturer_motif(&ent, etab, el).await;
    assert!(
        res.is_ok(),
        "plafond relevé : pas de refus « tarif changé » : {res:?}"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        45_000,
        "40 000 déjà posés + 5 000 de complément : plafond de 450 € atteint"
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0,
        "tout est couvert"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rejeu et double rejeu : aucune ligne de plus"
    );
    // plafond abaissé : règle prudente, rien n'est touché, la tâche signale
    plafonner(&ent, el, 30_000).await;
    let res = facturer_motif(&ent, etab, el).await;
    assert!(res.is_ok(), "plafond abaissé : pas de refus : {res:?}");
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rien n'est refacturé ni crédité d'office"
    );
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        1,
        "le plafond abaissé sous le facturé est signalé"
    );
}

/// F-1 : l'accès par préfixe de clé est borné (une requête par préfixe, motif constant) ; sous la collation `C`,
/// l'index unique `(établissement, source_cle)` sert le `LIKE` (sinon la lecture reste bornée par l'établissement).
#[tokio::test]
async fn f3s6_f1_lecture_par_prefixe_bornee_par_l_index_unique() {
    let Some((ent, c)) = labo().await else { return };
    let (colonne,): (String,) = sqlx::query_as(
        "SELECT COALESCE(a.attcollation::regcollation::text, '')
           FROM pg_attribute a WHERE a.attrelid = 'ent_fac_ligne'::regclass AND a.attname = 'source_cle'",
    )
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    let plan: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN SELECT l.source_cle FROM ent_fac_ligne l
          WHERE l.etablissement_id = $1 AND l.source_cle LIKE 'annuel:2030-2031:%'",
    )
    .bind(c.etablissement_id)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let plan = plan
        .into_iter()
        .map(|(l,)| l)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        plan.contains("ent_fac_ligne_source_uq"),
        "la lecture par préfixe passe par l'index unique (collation de la colonne : {colonne}) :\n{plan}"
    );
}

// ---------------------------------------------------------------------------
// Régime mois par mois (conception 24_F3_REGIME_MOIS) : R1 à R13, défaut 2 (D2a à D2c)
// Demi-pension 450 €/an = 45 €/mois sur 10 mois (grille v1) sauf mention. Dates fixes, aucune horloge réelle.
// ---------------------------------------------------------------------------

/// Élève (régime de la fiche `fiche`, sans historique) avec un foyer payeur.
async fn el_regime(ent: &PgEnt, c: &LaboCast, prenom: &str, fiche: &str) -> Uuid {
    let etab = c.etablissement_id;
    let el = eleve(ent, etab, prenom, fiche).await;
    let _ = foyer_payeur(
        ent,
        etab,
        el,
        c.parent_lea.user_id,
        &format!("Foyer {prenom}"),
    )
    .await;
    el
}

async fn nb_taches(ent: &PgEnt, etab: Uuid, nature: &str, el: Uuid) -> i64 {
    f2::taches_ouvertes(ent, etab, nature, el).await
}

/// Aucune ligne `regime:` (hors avoirs mois par mois) : le changement ne pose plus que des clés `annuel:`.
async fn lignes_regime_residuelles(ent: &PgEnt, el: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1 AND source_cle LIKE 'regime:%'
            AND source_cle NOT LIKE 'regime:mois:avoir:%'",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    n
}

async fn nb_lignes_a_zero(ent: &PgEnt, el: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1 AND montant_unitaire_centimes * quantite = 0",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    n
}

/// R1 : externe puis demi-pension au 1er juin, **sans réaction** : l'annuel lit l'historique et facture juin (45 €),
/// pas l'année entière au régime courant (450 €). Rejeu neutre.
#[tokio::test]
async fn regime_mois_r1_externe_puis_demi_pension_au_1er_juin_sans_reaction() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R1", "demi_pension").await;
    nouvelle_periode(
        &ent,
        etab,
        el,
        "externe",
        d(2030, 1, 1),
        Some(d(2031, 5, 31)),
    )
    .await;
    nouvelle_periode(&ent, etab, el, "demi_pension", d(2031, 6, 1), None).await;
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 4_500);
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu neutre");
}

/// R2 : chemin ELV-10 (charge `ancienne_valeur` / `nouvelle_valeur`, sans `ancien` ni `nouveau`) au 15 octobre : le
/// consommateur facture novembre-juin (360 €) ; rejeu de l'événement et rejeux annuels neutres.
#[tokio::test]
async fn regime_mois_r2_chemin_elv10_au_15_octobre_est_facture() {
    use crate::outbox::{ConfigDistribution, Publier};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R2", "externe").await;
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 0);
    historique_regime(&ent, etab, el, "externe", "demi_pension", d(2030, 10, 15)).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let evt = tx
        .publier(ent_events::MetierEventDraft {
            etablissement_id: etab,
            type_name: ent_events::types::ELEVE_REGIME_CHANGED.into(),
            aggregate: ent_events::AggregateKind::Regime,
            aggregate_id: el,
            eleve_id: Some(el),
            payload: serde_json::json!({
                "kind": "regime", "ancienne_valeur": "externe", "nouvelle_valeur": "demi_pension",
                "date_effet": "2030-10-15"
            }),
            actor_user_id: None,
        })
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let dist = ent.distributeur(ConfigDistribution {
        taille_lot: 100,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    });
    dist.distribuer_tout().await.unwrap();
    assert_eq!(
        net_art(&ent, dp, el).await,
        36_000,
        "novembre à juin facturés par la réaction"
    );
    assert_eq!(lignes_regime_residuelles(&ent, el).await, 0);
    let avant = lignes_de(&ent, el).await;
    // rejeu de l'événement
    sqlx::query("DELETE FROM ent_event_traitement WHERE event_id = $1")
        .bind(evt.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_outbox SET statut = 'a_distribuer' WHERE event_id = $1")
        .bind(evt.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    dist.distribuer_tout().await.unwrap();
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(net_art(&ent, dp, el).await, 36_000);
}

/// R3 : externe puis demi-pension au 1er septembre (écart documenté : l'ancien code partait d'octobre) : septembre est
/// dû au nouveau régime, 450 €.
#[tokio::test]
async fn regime_mois_r3_changement_au_1er_septembre_septembre_est_facture() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R3", "externe").await;
    facturer(&ent, etab, el).await;
    historique_regime(&ent, etab, el, "externe", "demi_pension", d(2030, 9, 1)).await;
    reaction_regime(&ent, etab, el, d(2030, 9, 1), Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 45_000);
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
}

/// R4 : annuel rejoué **avant** la réaction, puis après : 360 € dans les deux ordres, jamais de double facturation.
#[tokio::test]
async fn regime_mois_r4_annuel_rejoue_avant_la_reaction_dans_les_deux_ordres() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    // ordre 1 : annuel puis réaction
    let a = el_regime(&ent, &c, "R4a", "externe").await;
    facturer(&ent, etab, a).await;
    historique_regime(&ent, etab, a, "externe", "demi_pension", d(2030, 10, 15)).await;
    facturer(&ent, etab, a).await;
    assert_eq!(
        net_art(&ent, dp, a).await,
        36_000,
        "l'annuel lit l'historique avant la réaction"
    );
    reaction_regime(&ent, etab, a, d(2030, 10, 15), Uuid::new_v4()).await;
    assert_eq!(
        net_art(&ent, dp, a).await,
        36_000,
        "la réaction ne double rien"
    );
    // ordre 2 : réaction puis annuel
    let b = el_regime(&ent, &c, "R4b", "externe").await;
    facturer(&ent, etab, b).await;
    historique_regime(&ent, etab, b, "externe", "demi_pension", d(2030, 10, 15)).await;
    reaction_regime(&ent, etab, b, d(2030, 10, 15), Uuid::new_v4()).await;
    facturer(&ent, etab, b).await;
    assert_eq!(net_art(&ent, dp, b).await, 36_000);
    assert_eq!(
        lignes_de(&ent, a).await.len(),
        lignes_de(&ent, b).await.len()
    );
    assert_eq!(
        lignes_regime_residuelles(&ent, a).await + lignes_regime_residuelles(&ent, b).await,
        0
    );
}

/// Aller-retour de R5 : demi-pension toute l'année, externe au 15 novembre, demi-pension au 1er mars.
async fn aller_retour(ent: &PgEnt, c: &LaboCast, prenom: &str) -> Uuid {
    let etab = c.etablissement_id;
    let el = el_regime(ent, c, prenom, "demi_pension").await;
    nouvelle_periode_si_absente(ent, etab, el).await;
    facturer(ent, etab, el).await;
    regime_de_a(ent, etab, el, "demi_pension", "externe", d(2030, 11, 15)).await;
    regime_de_a(ent, etab, el, "externe", "demi_pension", d(2031, 3, 1)).await;
    el
}

/// Historique initial (demi-pension dès le 1er janvier 2030) si l'élève n'a aucune période, comme à la création réelle.
async fn nouvelle_periode_si_absente(ent: &PgEnt, etab: Uuid, el: Uuid) {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_eleve_periode WHERE eleve_id = $1 AND kind = 'regime'",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    if n == 0 {
        nouvelle_periode(ent, etab, el, "demi_pension", d(2030, 1, 1), None).await;
    }
}

/// R5 : aller-retour (externe au 15 novembre, demi-pension au 1er mars) : septembre-novembre et mars-juin, 7 mois,
/// 315 € ; rejeu (réaction et annuel) neutre.
#[tokio::test]
async fn regime_mois_r5_aller_retour_315_euros_rejeu_neutre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = aller_retour(&ent, &c, "R5").await;
    assert_eq!(net_art(&ent, dp, el).await, 31_500);
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2031, 3, 1), Uuid::new_v4()).await;
    reaction_regime(&ent, etab, el, d(2030, 11, 15), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu neutre");
    assert_eq!(net_art(&ent, dp, el).await, 31_500);
    assert_eq!(lignes_regime_residuelles(&ent, el).await, 0);
}

/// R6 : demi-pension → externe au 1er novembre (écart documenté : novembre n'est plus dû, l'ancien code le facturait) :
/// septembre-octobre seuls, 90 €.
#[tokio::test]
async fn regime_mois_r6_demi_pension_vers_externe_au_1er_novembre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R6", "demi_pension").await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 45_000);
    regime_de_a(&ent, etab, el, "demi_pension", "externe", d(2030, 11, 1)).await;
    assert_eq!(net_art(&ent, dp, el).await, 9_000);
    let avant = lignes_de(&ent, el).await;
    reaction_regime(&ent, etab, el, d(2030, 11, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
    assert_eq!(net_art(&ent, dp, el).await, 9_000);
}

/// R7 : sans période initiale, ligne posée (repli : demi-pension), externe au 1er février posé par finances : avoir de
/// février à juin seulement (225 €), septembre-janvier (inconnus) ni crédités ni refacturés ; ces mois étant posés,
/// aucune tâche. Sans ligne posée, les mois inconnus ouvrent une tâche (une seule par élève) et rien n'est facturé.
#[tokio::test]
async fn regime_mois_r7_sans_periode_initiale_avoir_de_fevrier_a_juin_et_tache_regime_inconnu() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let nature = crate::finances::NATURE_TACHE_REGIME_NON_FACTURE;
    let el = el_regime(&ent, &c, "R7", "demi_pension").await;
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 45_000);
    nouvelle_periode(&ent, etab, el, "externe", d(2031, 2, 1), None).await;
    regime_eleve(&ent, el, "externe").await;
    reaction_regime(&ent, etab, el, d(2031, 2, 1), Uuid::new_v4()).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        22_500,
        "février à juin crédités (5 × 45 €)"
    );
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 22_500);
    assert_eq!(
        nb_taches(&ent, etab, nature, el).await,
        0,
        "mois inconnus déjà posés : pas de tâche"
    );
    // sans ligne posée : tâche « régime inconnu », une seule, rien de facturé
    let el2 = el_regime(&ent, &c, "R7bis", "externe").await;
    nouvelle_periode(&ent, etab, el2, "demi_pension", d(2031, 2, 1), None).await;
    facturer(&ent, etab, el2).await;
    facturer(&ent, etab, el2).await;
    assert_eq!(
        net_art(&ent, dp, el2).await,
        22_500,
        "février à juin seulement : septembre-janvier inconnus non facturés"
    );
    assert_eq!(
        nb_taches(&ent, etab, nature, el2).await,
        1,
        "une seule tâche ouverte par élève"
    );
}

/// R8 : élève sans aucune période : l'année entière au régime de la fiche, aucun avoir automatique.
#[tokio::test]
async fn regime_mois_r8_sans_aucune_periode_annee_entiere_aucun_avoir() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R8", "demi_pension").await;
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 45_000);
    regime_eleve(&ent, el, "externe").await;
    reaction_regime(&ent, etab, el, d(2031, 2, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        45_000,
        "jamais d'avoir sur un régime de repli"
    );
    assert_eq!(
        nb_taches(
            &ent,
            etab,
            crate::finances::NATURE_TACHE_REGIME_NON_FACTURE,
            el
        )
        .await,
        0
    );
}

/// R9 : arrivée le 3 septembre en demi-pension : le mois d'arrivée est dû, 450 €.
#[tokio::test]
async fn regime_mois_r9_arrivee_le_3_septembre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R9", "demi_pension").await;
    nouvelle_periode(&ent, etab, el, "demi_pension", d(2030, 9, 3), None).await;
    facturer_depuis(&ent, etab, el, Some(d(2030, 9, 3))).await;
    assert_eq!(net_art(&ent, dp, el).await, 45_000);
}

async fn sortie_a(ent: &PgEnt, etab: Uuid, el: Uuid, date: NaiveDate, evt: Uuid) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_sortie(&mut tx, etab, el, date, evt, None, Default::default())
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

async fn absence_de(ent: &PgEnt, etab: Uuid, el: Uuid, debut: NaiveDate, fin: NaiveDate) {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif)
         VALUES ($1, $2, $3, $4, $5, (SELECT code FROM ent_absence_motif LIMIT 1))",
    )
    .bind(id)
    .bind(etab)
    .bind(el)
    .bind(debut)
    .bind(fin)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_absence_prolongee(&mut tx, etab, id, None, Default::default())
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// R10 : R5 puis sortie au 10 avril : septembre-novembre et mars-avril, 5 mois, 225 € ; rejeux neutres, aucune
/// refacturation par l'annuel.
#[tokio::test]
async fn regime_mois_r10_aller_retour_puis_sortie_au_10_avril() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = aller_retour(&ent, &c, "R10").await;
    let evt = Uuid::new_v4();
    sortie_a(&ent, etab, el, d(2031, 4, 10), evt).await;
    assert_eq!(net_art(&ent, dp, el).await, 22_500);
    sortie_a(&ent, etab, el, d(2031, 4, 10), evt).await;
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "l'annuel ne refacture rien après la sortie"
    );
    assert_eq!(net_art(&ent, dp, el).await, 22_500);
}

/// R11 : remise d'ordre de 3 mois puis rejeu annuel, et sortie puis rejeu : aucune refacturation (les avoirs de sortie
/// et d'absence ne découvrent aucun mois).
#[tokio::test]
async fn regime_mois_r11_remise_d_ordre_puis_rejeu_et_sortie_puis_rejeu() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "R11", "demi_pension").await;
    facturer(&ent, etab, el).await;
    absence_de(&ent, etab, el, d(2030, 10, 1), d(2030, 12, 31)).await;
    let apres_absence = net_art(&ent, dp, el).await;
    // F-3 : montant exact, 92 jours sur 303 (1er septembre au 30 juin) : 136,63 € crédités
    assert_eq!(
        apres_absence,
        45_000 - 13_663,
        "remise d'ordre d'octobre à décembre"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rejeu après remise d'ordre : aucune refacturation"
    );
    assert_eq!(net_art(&ent, dp, el).await, apres_absence);
    // sortie en octobre : le dû tombe sous le net restant après la remise d'ordre, le solde est crédité
    sortie_a(&ent, etab, el, d(2030, 10, 20), Uuid::new_v4()).await;
    let apres_sortie = net_art(&ent, dp, el).await;
    assert_eq!(
        apres_sortie, 9_000,
        "F-3 : septembre et octobre restent dus"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        lignes_de(&ent, el).await,
        avant,
        "rejeu après sortie : aucune refacturation"
    );
    assert_eq!(net_art(&ent, dp, el).await, apres_sortie);
}

/// R12 : payeur de restauration désigné à partir de novembre (la scolarité l'est dès septembre), passage en demi-pension
/// au 15 octobre : la restauration (novembre-juin) est facturée, aucune tâche « payeur manquant » (le payeur est lu au
/// premier mois dû, novembre).
#[tokio::test]
async fn regime_mois_r12_payeur_de_restauration_a_partir_de_novembre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let fm = f2::foyer(&ent, etab, "Foyer R12").await;
    let el = eleve(&ent, etab, "R12", "externe").await;
    f2::payeur_compte(&ent, etab, el, c.parent_lea.user_id, fm, 100).await;
    let cm = f2::compte_du_foyer(&ent, etab, fm).await;
    f2::piece_accord(&ent, &c, el, "scolarite", vec![(cm, 10_000)], d(2030, 9, 1)).await;
    facturer(&ent, etab, el).await;
    f2::piece_accord(
        &ent,
        &c,
        el,
        "restauration",
        vec![(cm, 10_000)],
        d(2030, 11, 1),
    )
    .await;
    historique_regime(&ent, etab, el, "externe", "demi_pension", d(2030, 10, 15)).await;
    reaction_regime(&ent, etab, el, d(2030, 10, 15), Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 36_000);
    assert_eq!(nb_taches(&ent, etab, "payeur_manquant", el).await, 0);
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
}

/// Grille v2 en vigueur au 1er janvier 2031 : demi-pension à `montant` (v1 : 450 € jusqu'en décembre).
async fn grille_dp_au_1er_janvier(ent: &PgEnt, c: &LaboCast, v1: Uuid, dp: Uuid, montant: i64) {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let (ud, rd) = direction(c);
    let v2 = ent
        .corriger_grille_for_actor(
            etab,
            ud,
            rd,
            v1,
            &CorrectionGrilleBody {
                motif: "revalorisation".into(),
                effet_retroactif: false,
            },
        )
        .await
        .unwrap();
    ent.modifier_tarif_grille_for_actor(
        etab,
        ud,
        rd,
        v2.id,
        tarif_dp(ent, dp, v2.id).await,
        &tarif_body(dp, montant, true),
    )
    .await
    .unwrap();
    ent.proposer_grille_for_actor(etab, u, r, v2.id)
        .await
        .unwrap();
    ent.voter_grille_au_jour(
        etab,
        c.admin.user_id,
        Role::Admin.as_str(),
        v2.id,
        &VoteGrilleBody {
            vote_le: d(2030, 12, 10),
            reference: "CA du 10 décembre".into(),
            document_id: None,
        },
        d(2030, 12, 20),
    )
    .await
    .unwrap();
    ent.mettre_en_vigueur_for_actor(etab, u, r, v2.id, &MiseEnVigueurBody { du: d(2031, 1, 1) })
        .await
        .unwrap();
}

/// D2a : restauration 450 €/an de septembre à décembre puis 600 €/an de janvier à juin (nouvelle grille), organisme à
/// 100 %, plafond 400 € : 1re génération 180 € + 220 € à l'organisme, 140 € non couverts, tâche ouverte. Payeur suivant
/// désigné après coup, rejeu : 140 € au suivant, une seule fois ; organisme 400 € ; tâche close ; second rejeu neutre.
#[tokio::test]
async fn regime_mois_d2a_payeur_suivant_apres_coup_sur_deux_troncons() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    grille_dp_au_1er_janvier(&ent, &c, v1, dp, 60_000).await;
    let (el, fm, fe, org) =
        eleve_pris_en_charge(&ent, &c, "D2a", (d(2030, 9, 1), d(2031, 6, 30)), false).await;
    plafonner(&ent, el, 40_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "180 € + 220 €"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        0
    );
    assert_eq!(nb_taches(&ent, etab, "part_non_couverte", el).await, 1);
    let cm = f2::compte_du_foyer(&ent, etab, fm).await;
    designer_suivant_apres_coup(&ent, &c, el, org, cm).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "organisme non refacturé"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        14_000,
        "140 € au payeur suivant"
    );
    assert_eq!(
        nb_taches(&ent, etab, "part_non_couverte", el).await,
        0,
        "tâche close"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(nb_lignes_a_zero(&ent, el).await, 0);
}

/// D2b : plafond abaissé à 180 € avant le rejeu : le payeur suivant reçoit 140 € (manque au dû), la tâche « plafond
/// modifié » est ouverte, rien n'est recrédité, aucune ligne à 0 €.
#[tokio::test]
async fn regime_mois_d2b_plafond_abaisse_avant_le_rejeu() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    grille_dp_au_1er_janvier(&ent, &c, v1, dp, 60_000).await;
    let (el, fm, fe, org) =
        eleve_pris_en_charge(&ent, &c, "D2b", (d(2030, 9, 1), d(2031, 6, 30)), false).await;
    plafonner(&ent, el, 40_000).await;
    facturer(&ent, etab, el).await;
    plafonner(&ent, el, 18_000).await;
    let cm = f2::compte_du_foyer(&ent, etab, fm).await;
    designer_suivant_apres_coup(&ent, &c, el, org, cm).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        14_000,
        "140 € au payeur suivant"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "rien n'est recrédité"
    );
    let (taches,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_tache WHERE eleve_id = $1 AND nature = 'part_non_couverte'
            AND statut = 'ouverte' AND detail LIKE '%plafond%'",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(taches, 1, "tâche « plafond modifié » ouverte");
    let (avoirs,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_ligne WHERE eleve_id = $1 AND ligne_origine_id IS NOT NULL",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avoirs, 0);
    assert_eq!(nb_lignes_a_zero(&ent, el).await, 0);
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu neutre");
}

/// D2c : une tâche `part_non_couverte` n'est jamais close sans que la part non couverte soit facturée. Plafond abaissé
/// à 180 € avant toute génération : le second tronçon est à part 0, sa ligne principale à 0 € n'est pas posée ; sans
/// payeur suivant la tâche reste ouverte et rien n'est facturé en plus ; avec un payeur suivant, 360 € lui sont
/// facturés et la tâche est close.
#[tokio::test]
async fn regime_mois_d2c_aucune_tache_close_sans_part_non_couverte_facturee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (v1, _, dp) = grille_en_vigueur(&ent, &c).await;
    grille_dp_au_1er_janvier(&ent, &c, v1, dp, 60_000).await;
    let (el, fm, fe, org) =
        eleve_pris_en_charge(&ent, &c, "D2c", (d(2030, 9, 1), d(2031, 6, 30)), false).await;
    plafonner(&ent, el, 18_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        18_000
    );
    assert!(
        nb_taches(&ent, etab, "part_non_couverte", el).await >= 1,
        "part non couverte : tâche ouverte"
    );
    facturer(&ent, etab, el).await;
    assert!(
        nb_taches(&ent, etab, "part_non_couverte", el).await >= 1,
        "rien n'est facturé : la tâche reste ouverte"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        0
    );
    let cm = f2::compte_du_foyer(&ent, etab, fm).await;
    designer_suivant_apres_coup(&ent, &c, el, org, cm).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        36_000,
        "360 € au payeur suivant"
    );
    assert_eq!(
        nb_taches(&ent, etab, "part_non_couverte", el).await,
        0,
        "part facturée : tâche close"
    );
    assert_eq!(nb_lignes_a_zero(&ent, el).await, 0);
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant);
}

// ---------------------------------------------------------------------------
// Contre-revue du lot « régime mois par mois » : M-1 à M-4
// ---------------------------------------------------------------------------

/// Somme nette (avoirs compris) des lignes d'une catégorie pour un élève (un avoir porte la catégorie de sa ligne).
async fn net_categorie(ent: &PgEnt, e: Uuid, categorie: &str) -> i64 {
    let (t,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_unitaire_centimes * quantite), 0)::bigint FROM ent_fac_ligne
          WHERE eleve_id = $1 AND categorie = $2",
    )
    .bind(e)
    .bind(categorie)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    t
}

/// M-1 : sortie au 10 avril (avoir de 90 € sur mai-juin), puis historique « externe » de décembre à février posé après
/// coup : les 3 mois de régime (135 €) sont crédités en entier, jamais 45 € (la valeur déjà créditée par la sortie ne
/// réserve pas deux fois les mois conservés). Net : 450 − 90 − 135 = 225 € ; rejeux neutres.
#[tokio::test]
async fn regime_mois_m1_sortie_deja_posee_puis_regime_externe_credite_en_entier() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "M1", "demi_pension").await;
    facturer(&ent, etab, el).await;
    sortie_a(&ent, etab, el, d(2031, 4, 10), Uuid::new_v4()).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        36_000,
        "sortie : mai et juin crédités"
    );
    nouvelle_periode(
        &ent,
        etab,
        el,
        "demi_pension",
        d(2030, 1, 1),
        Some(d(2030, 11, 30)),
    )
    .await;
    nouvelle_periode(
        &ent,
        etab,
        el,
        "externe",
        d(2030, 12, 1),
        Some(d(2031, 2, 28)),
    )
    .await;
    nouvelle_periode(&ent, etab, el, "demi_pension", d(2031, 3, 1), None).await;
    reaction_regime(&ent, etab, el, d(2030, 12, 1), Uuid::new_v4()).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        22_500,
        "450 € − 90 € (sortie) − 135 € (décembre à février)"
    );
    let avant = lignes_de(&ent, el).await;
    reaction_regime(&ent, etab, el, d(2030, 12, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(net_art(&ent, dp, el).await, 22_500);
}

/// M-2 (pur) : le suffixe de mois `:mAAAA-MM` / `:cAAAA-MM` n'est retiré que si les chiffres y sont ; un foyer dont
/// l'UUID commence par `c` ou `m` garde sa clé entière.
#[test]
fn regime_mois_m2_suffixe_de_mois_et_uuid_commencant_par_c() {
    use crate::finances::sans_suffixe_mois;
    let foyer = "c0ffee00-1111-4222-8333-444455556666";
    assert_eq!(sans_suffixe_mois(&format!(":{foyer}")), format!(":{foyer}"));
    assert_eq!(
        sans_suffixe_mois(&format!(":c2030-12:{foyer}")),
        format!(":{foyer}")
    );
    assert_eq!(
        sans_suffixe_mois(&format!(":m2031-01:{foyer}")),
        format!(":{foyer}")
    );
    let m = "m0000000-1111-4222-8333-444455556666";
    assert_eq!(sans_suffixe_mois(&format!(":{m}")), format!(":{m}"));
    assert_eq!(sans_suffixe_mois(":c2030"), ":c2030");
}

/// M-2 : un foyer payeur dont l'UUID commence par `c`, aller-retour de régime, puis retour avancé d'un mois (février
/// redevient dû : ligne de complément `:c…`) : aucune double facturation, rejeux neutres.
#[tokio::test]
async fn regime_mois_m2_foyer_dont_l_uuid_commence_par_c_complement_sans_double_facturation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = eleve(&ent, etab, "M2", "demi_pension").await;
    let id = Uuid::parse_str(&format!("c{}", &Uuid::new_v4().to_string()[1..])).unwrap();
    assert!(id.to_string().starts_with('c'));
    let _ = foyer_payeur_id(&ent, etab, el, c.parent_lea.user_id, "Foyer M2", id).await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    regime_de_a(&ent, etab, el, "demi_pension", "externe", d(2030, 11, 15)).await;
    regime_de_a(&ent, etab, el, "externe", "demi_pension", d(2031, 3, 1)).await;
    assert_eq!(net_art(&ent, dp, el).await, 31_500);
    // retour avancé au 1er février : février redevient dû
    sqlx::query(
        "UPDATE ent_eleve_periode SET date_fin = '2031-01-31' WHERE eleve_id = $1 AND kind = 'regime' AND valeur = 'externe'",
    )
    .bind(el)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "UPDATE ent_eleve_periode SET date_debut = '2031-02-01' WHERE eleve_id = $1 AND kind = 'regime' AND valeur = 'demi_pension' AND date_fin IS NULL",
    )
    .bind(el)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    facturer(&ent, etab, el).await;
    let apres = net_art(&ent, dp, el).await;
    assert_eq!(apres, 36_000, "février refacturé une fois : 8 mois");
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2031, 2, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(net_art(&ent, dp, el).await, apres);
}

/// M-3 : bourse de 300 € déduite de la restauration (450 €) ; demi-pension → externe au 1er novembre : la restauration
/// tombe à 90 € (septembre-octobre), la bourse est replafonnée à 90 € (l'excédent de 210 € n'est jamais imputé,
/// R-F14). Rejeux neutres.
#[tokio::test]
async fn regime_mois_m3_bourse_replafonnee_apres_un_avoir_de_regime() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "M3", "demi_pension").await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    let bt = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_bourse_type (id, etablissement_id, code, libelle) VALUES ($1, $2, 'M3', 'Bourse M3')")
        .bind(bt)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_fin_bourse_bareme (id, etablissement_id, annee_scolaire, bourse_type_id, echelon, montant_annuel_centimes)
         VALUES ($1, $2, $3, $4, '1', 30000)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(ANNEE)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_bourse (id, etablissement_id, eleve_id, bourse_type_id, echelon, avec_procuration, status, date_debut)
         VALUES ($1, $2, $3, $4, '1', true, 'acceptee', '2030-09-01')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(el)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    facturer(&ent, etab, el).await;
    assert_eq!(
        net_categorie(&ent, el, "bourse").await,
        -30_000,
        "bourse posée en entier"
    );
    regime_de_a(&ent, etab, el, "demi_pension", "externe", d(2030, 11, 1)).await;
    assert_eq!(net_art(&ent, dp, el).await, 9_000, "septembre et octobre");
    assert_eq!(
        net_categorie(&ent, el, "bourse").await,
        -9_000,
        "la bourse ne dépasse plus la restauration restant due"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2030, 11, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(net_categorie(&ent, el, "bourse").await, -9_000);
}

/// M-4 (a) : prise « toutes » plafonnée à 1 300 €, scolarité (1 200 €) déjà posée à l'organisme ; élève externe puis
/// demi-pension au 15 octobre : la restauration (360 €) ne reçoit que les 100 € de plafond restant (la scolarité compte
/// contre le plafond, correctif de la revue interne) ; le reste va au payeur suivant ; rien au-delà du plafond.
#[tokio::test]
async fn regime_mois_m4a_prise_toutes_plafonnee_la_scolarite_compte_contre_le_plafond() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) = eleve_pris_en_charge_gen(
        &ent,
        &c,
        "M4a",
        (d(2030, 9, 1), d(2031, 6, 30)),
        true,
        "externe",
        &["toutes"],
        &["scolarite", "restauration"],
    )
    .await;
    plafonner(&ent, el, 130_000).await;
    facturer(&ent, etab, el).await;
    let scolarite_org = f2::somme(&f2::lignes(&ent, etab, fe).await, "scolarite");
    assert_eq!(scolarite_org, 120_000, "scolarité à l'organisme");
    changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 36_000);
    let org = f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration");
    let suivant = f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration");
    assert_eq!(
        org, 10_000,
        "100 € : le plafond de 1 300 € moins la scolarité"
    );
    assert_eq!(suivant, 26_000, "260 € au payeur suivant");
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2030, 10, 15), Uuid::new_v4()).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
}

/// M-4 (b) : régime et prise plafonnée : demi-pension toute l'année, restauration prise en charge à 400 € (450 € dus,
/// 50 € au payeur suivant), externe de décembre à février : 3 mois crédités ; le net de la restauration est 315 €, sans
/// jamais dépasser le plafond de l'organisme ; rejeux neutres.
#[tokio::test]
async fn regime_mois_m4b_regime_et_prise_plafonnee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) =
        eleve_pris_en_charge(&ent, &c, "M4b", (d(2030, 9, 1), d(2031, 6, 30)), true).await;
    plafonner(&ent, el, 40_000).await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000
    );
    nouvelle_periode(
        &ent,
        etab,
        el,
        "externe",
        d(2030, 12, 1),
        Some(d(2031, 2, 28)),
    )
    .await;
    sqlx::query(
        "UPDATE ent_eleve_periode SET date_fin = '2030-11-30' WHERE eleve_id = $1 AND kind = 'regime' AND date_fin IS NULL",
    )
    .bind(el)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    nouvelle_periode(&ent, etab, el, "demi_pension", d(2031, 3, 1), None).await;
    reaction_regime(&ent, etab, el, d(2030, 12, 1), Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 31_500, "7 mois dus : 315 €");
    let org = f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration");
    assert!(
        org <= 40_000,
        "l'organisme ne dépasse pas son plafond : {org}"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2030, 12, 1), Uuid::new_v4()).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    // l'avoir de régime libère du plafond alors que 50 € sont au payeur suivant : signalé une fois, jamais fermé puis
    // rouvert par les rejeux (contre-revue du palier, M-1 et M-2)
    let (toutes, ouvertes): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE statut = 'ouverte') FROM ent_fin_tache
          WHERE eleve_id = $1 AND nature = 'part_non_couverte'
            AND detail LIKE 'plafond de la prise en charge non consommé%'",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((toutes, ouvertes), (1, 1));
}

/// M-5 : sortie au 10 avril (mai et juin crédités, 90 €), puis historique externe d'avril à juin : les 7 mois de
/// septembre à mars restent dus, 315 €. Mai et juin ne sont pas crédités une seconde fois (l'ancien calcul donnait
/// 225 €, 90 € de sous-facturation). Rejeux neutres.
#[tokio::test]
async fn regime_mois_m5_sortie_puis_regime_externe_sur_les_memes_mois_credites_une_fois() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "M5", "demi_pension").await;
    facturer(&ent, etab, el).await;
    sortie_a(&ent, etab, el, d(2031, 4, 10), Uuid::new_v4()).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        36_000,
        "sortie : mai et juin crédités"
    );
    nouvelle_periode(
        &ent,
        etab,
        el,
        "demi_pension",
        d(2030, 1, 1),
        Some(d(2031, 3, 31)),
    )
    .await;
    nouvelle_periode(&ent, etab, el, "externe", d(2031, 4, 1), None).await;
    reaction_regime(&ent, etab, el, d(2031, 4, 1), Uuid::new_v4()).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        31_500,
        "septembre à mars : avril crédité par le régime, mai et juin une seule fois"
    );
    let avant = lignes_de(&ent, el).await;
    reaction_regime(&ent, etab, el, d(2031, 4, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(net_art(&ent, dp, el).await, 31_500);
}

/// M-5 (absence) : remise d'ordre du 10 au 24 mai (15 jours sur 303 : 22,27 €), puis externe à partir de mai : mai et
/// juin ne sont plus dus ; mai n'est crédité que de ce que la remise ne lui a pas rendu. Net : septembre à avril, 360 €
/// (l'ancien calcul donnait 337,73 €).
#[tokio::test]
async fn regime_mois_m5_remise_d_ordre_puis_regime_externe_sur_le_meme_mois() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "M5b", "demi_pension").await;
    facturer(&ent, etab, el).await;
    absence_de(&ent, etab, el, d(2031, 5, 10), d(2031, 5, 24)).await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        45_000 - 2_227,
        "remise d'ordre de 15 jours"
    );
    let (debut, fin): (Option<NaiveDate>, Option<NaiveDate>) = sqlx::query_as(
        "SELECT periode_debut, periode_fin FROM ent_fac_ligne WHERE eleve_id = $1 AND source_cle LIKE 'absence:%'",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (debut, fin),
        (Some(d(2031, 5, 10)), Some(d(2031, 5, 24))),
        "l'avoir d'absence porte les jours de l'absence"
    );
    nouvelle_periode(
        &ent,
        etab,
        el,
        "demi_pension",
        d(2030, 1, 1),
        Some(d(2031, 4, 30)),
    )
    .await;
    nouvelle_periode(&ent, etab, el, "externe", d(2031, 5, 1), None).await;
    reaction_regime(&ent, etab, el, d(2031, 5, 1), Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 36_000, "septembre à avril");
    let avant = lignes_de(&ent, el).await;
    reaction_regime(&ent, etab, el, d(2031, 5, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
}

/// M-5 (pur) : imputation mois par mois des avoirs de sortie (depuis la fin, hors mois découverts) et d'absence (au
/// prorata des jours) ; un avoir manuel n'est imputé à aucun mois ; jamais plus que la valeur d'un mois.
#[test]
fn regime_mois_m5_imputation_des_sorties_et_absences() {
    use crate::finances::indice_mois;
    use crate::finances_regime::{imputer_hors_regime, AvoirRegime};
    let (debut, fin) = (d(2030, 9, 1), d(2031, 6, 30));
    let av = |cle: &str, periode: Option<(NaiveDate, NaiveDate)>, montant: i64| AvoirRegime {
        cle: cle.into(),
        periode,
        montant,
    };
    let m = |a: i32, mo: u32| indice_mois(d(a, mo, 1));
    let aucun = std::collections::BTreeSet::new();
    // sortie de 90 € : mai et juin
    let i = imputer_hors_regime(
        debut,
        fin,
        45_000,
        &aucun,
        &[av("sortie:e:l", Some((debut, fin)), -9_000)],
    );
    assert_eq!(
        i.into_iter().collect::<Vec<_>>(),
        vec![(m(2031, 5), 4_500), (m(2031, 6), 4_500)]
    );
    // juin découvert par le régime : la sortie remplit mai puis avril
    let juin: std::collections::BTreeSet<i32> = [m(2031, 6)].into_iter().collect();
    let i = imputer_hors_regime(debut, fin, 45_000, &juin, &[av("sortie:e:l", None, -9_000)]);
    assert_eq!(
        i.into_iter().collect::<Vec<_>>(),
        vec![(m(2031, 4), 4_500), (m(2031, 5), 4_500)]
    );
    // absence du 25 avril au 4 mai (10 jours : 6 en avril, 4 en mai), 30 €
    let i = imputer_hors_regime(
        debut,
        fin,
        45_000,
        &aucun,
        &[av(
            "absence:a:l",
            Some((d(2031, 4, 25), d(2031, 5, 4))),
            -3_000,
        )],
    );
    assert_eq!(
        i.into_iter().collect::<Vec<_>>(),
        vec![(m(2031, 4), 1_800), (m(2031, 5), 1_200)]
    );
    // avoir manuel et changement de payeur : aucun mois
    let i = imputer_hors_regime(
        debut,
        fin,
        45_000,
        &aucun,
        &[
            av("avoir:x:l", Some((debut, fin)), -10_000),
            av("chgpayeur:r", Some((debut, fin)), -5_000),
        ],
    );
    assert!(i.is_empty());
    // jamais plus d'un mois de valeur : sortie et absence sur juin
    let i = imputer_hors_regime(
        debut,
        fin,
        45_000,
        &aucun,
        &[
            av("sortie:e:l", None, -4_500),
            av("absence:a:l", Some((d(2031, 6, 1), d(2031, 6, 20))), -2_970),
        ],
    );
    assert_eq!(i.into_iter().collect::<Vec<_>>(), vec![(m(2031, 6), 4_500)]);
    // réduction (total négatif) : mêmes mois, en valeur absolue
    let i = imputer_hors_regime(debut, fin, -4_500, &aucun, &[av("sortie:e:l", None, 900)]);
    assert_eq!(
        i.into_iter().collect::<Vec<_>>(),
        vec![(m(2031, 5), 450), (m(2031, 6), 450)]
    );
}

/// F-9 : bourse de 300 €, demi-pension (450 €) et une consommation de restauration **sans période** (200 €) ;
/// demi-pension → externe au 1er novembre : la restauration restant due vaut 90 € + 200 € ; la bourse est replafonnée
/// à 290 €, pas à 90 € (la consommation compte dans le plafond, R-F14). Rejeux neutres.
#[tokio::test]
async fn regime_mois_f9_consommation_sans_periode_comptee_dans_le_plafond_de_la_bourse() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "F9", "demi_pension").await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    let bt = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_bourse_type (id, etablissement_id, code, libelle) VALUES ($1, $2, 'F9', 'Bourse F9')")
        .bind(bt)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_fin_bourse_bareme (id, etablissement_id, annee_scolaire, bourse_type_id, echelon, montant_annuel_centimes)
         VALUES ($1, $2, $3, $4, '1', 30000)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(ANNEE)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_bourse (id, etablissement_id, eleve_id, bourse_type_id, echelon, avec_procuration, status, date_debut)
         VALUES ($1, $2, $3, $4, '1', true, 'acceptee', '2030-09-01')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(el)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    facturer(&ent, etab, el).await;
    assert_eq!(
        net_categorie(&ent, el, "bourse").await,
        -30_000,
        "bourse posée en entier"
    );
    // consommation de restauration saisie sans dates, sur la facture de l'élève
    sqlx::query(
        "INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite,
                montant_unitaire_centimes, source_cle, categorie)
         SELECT $1, l.etablissement_id, l.facture_id, l.eleve_id, 'Repas hors forfait', 1, 20000, $2, 'restauration'
           FROM ent_fac_ligne l WHERE l.eleve_id = $3 AND l.article_id = $4 AND l.ligne_origine_id IS NULL LIMIT 1",
    )
    .bind(Uuid::new_v4())
    .bind(format!("conso:f9:{el}"))
    .bind(el)
    .bind(dp)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    regime_de_a(&ent, etab, el, "demi_pension", "externe", d(2030, 11, 1)).await;
    assert_eq!(net_art(&ent, dp, el).await, 9_000, "septembre et octobre");
    assert_eq!(
        net_categorie(&ent, el, "bourse").await,
        -29_000,
        "plafond : 90 € de forfait + 200 € de consommation"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2030, 11, 1), Uuid::new_v4()).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    assert_eq!(net_categorie(&ent, el, "bourse").await, -29_000);
}

/// F-2 : R2 de bout en bout par le vrai chemin ELV-10 (`changer_regime_ou_site`, charge publiée par la scolarité, pas
/// à la main) : externe puis demi-pension au 15 octobre ; la réaction facture novembre à juin, 360 €. Rejeux neutres.
#[tokio::test]
async fn regime_mois_f2_changement_par_le_chemin_elv10_de_bout_en_bout() {
    use crate::outbox::ConfigDistribution;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "F2", "externe").await;
    nouvelle_periode(&ent, etab, el, "externe", d(2030, 1, 1), None).await;
    facturer(&ent, etab, el).await;
    assert_eq!(net_art(&ent, dp, el).await, 0);
    ent.changer_regime_ou_site(
        "administratif",
        crate::scolarite::ChangementRegimeSite {
            etablissement_id: etab,
            eleve_id: el,
            kind: domain_eleve::AttributKind::Regime,
            valeur: "demi-pensionnaire".into(),
            date_effet: d(2030, 10, 15),
            derogation: None,
            acteur: c.administratif.user_id,
        },
    )
    .await
    .unwrap();
    let distribuer = || async {
        ent.distributeur(ConfigDistribution {
            taille_lot: 100,
            max_tentatives: 3,
            delai_base: std::time::Duration::ZERO,
            delai_max: std::time::Duration::ZERO,
            intervalle: std::time::Duration::from_millis(20),
            etablissement: Some(etab),
        })
        .distribuer_tout()
        .await
        .unwrap();
    };
    distribuer().await;
    assert_eq!(
        net_art(&ent, dp, el).await,
        36_000,
        "novembre à juin facturés par la réaction"
    );
    assert_eq!(lignes_regime_residuelles(&ent, el).await, 0);
    let avant = lignes_de(&ent, el).await;
    distribuer().await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
}

/// F-5 : une ligne déjà facturée à l'organisme puis **entièrement créditée** ne consomme plus le plafond de la prise
/// « toutes » (1 300 €) : la scolarité (1 200 €) va en entier à l'organisme, rien au payeur suivant. L'ancien calcul
/// comptait la ligne créditée (200 €) : 1 100 € à l'organisme et 100 € à la famille.
#[tokio::test]
async fn regime_mois_f5_ligne_creditee_ne_consomme_plus_le_plafond_de_la_prise() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let _ = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) = eleve_pris_en_charge_gen(
        &ent,
        &c,
        "F5",
        (d(2030, 9, 1), d(2031, 6, 30)),
        true,
        "externe",
        &["toutes"],
        &["scolarite"],
    )
    .await;
    plafonner(&ent, el, 130_000).await;
    // ligne de 200 € posée à l'organisme sur la période de la prise, puis créditée en entier
    let (facture, avoir, ligne) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for (id, type_piece, origine) in [(facture, "facture", None), (avoir, "avoir", Some(facture))] {
        sqlx::query(
            "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes,
                    nature, annee_scolaire, type_piece, origine, facture_origine_id, created_at)
             VALUES ($1, $2, $3, 'F5-' || $1::text, 'F5', 'brouillon', 0, 'evenement', $4, $5, 'evenement', $6, now())",
        )
        .bind(id)
        .bind(etab)
        .bind(fe)
        .bind(ANNEE)
        .bind(type_piece)
        .bind(origine)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    for (id, facture_id, montant, cle, origine) in [
        (ligne, facture, 20_000_i64, "manuel:f5", None),
        (Uuid::new_v4(), avoir, -20_000, "avoir:f5", Some(ligne)),
    ] {
        sqlx::query(
            "INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite,
                    montant_unitaire_centimes, source_cle, categorie, ligne_origine_id, periode_debut, periode_fin)
             VALUES ($1, $2, $3, $4, 'Frais F5', 1, $5, $6, 'frais', $7, '2030-09-01', '2030-09-30')",
        )
        .bind(id)
        .bind(etab)
        .bind(facture_id)
        .bind(el)
        .bind(montant)
        .bind(format!("{cle}:{el}"))
        .bind(origine)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "scolarite"),
        120_000,
        "scolarité en entier à l'organisme"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "scolarite"),
        0,
        "rien au payeur suivant"
    );
}

/// Suites 4, moyen 5 : plafond de 400 € (450 € dus : 50 € au payeur suivant), puis relevé à 450 € : la part du payeur
/// suivant pourrait revenir à l'organisme ; rien n'est crédité ni refacturé d'office, une tâche le signale. Rejeu neutre,
/// une seule tâche.
#[tokio::test]
async fn regime_mois_s4m5_plafond_releve_avec_payeur_suivant_deja_facture_signale() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let _ = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) =
        eleve_pris_en_charge(&ent, &c, "S4M5", (d(2030, 9, 1), d(2031, 6, 30)), true).await;
    plafonner(&ent, el, 40_000).await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000
    );
    plafonner(&ent, el, 45_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "rien n'est refacturé d'office à l'organisme"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000,
        "rien n'est crédité d'office"
    );
    // toutes les tâches de ce signal, quel que soit leur statut : un rejeu ne la ferme ni ne la rouvre
    let releve = || async {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fin_tache WHERE eleve_id = $1 AND nature = 'part_non_couverte'
                AND detail LIKE 'plafond de la prise en charge non consommé%'",
        )
        .bind(el)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        n
    };
    assert_eq!(releve().await, 1, "tâche « plafond non consommé » ouverte");
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu neutre");
    assert_eq!(
        releve().await,
        1,
        "une seule tâche, jamais fermée puis rouverte"
    );
    let (ouvertes,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_tache WHERE eleve_id = $1 AND nature = 'part_non_couverte'
            AND detail LIKE 'plafond de la prise en charge non consommé%' AND statut = 'ouverte'",
    )
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(ouvertes, 1);
}

// ---------------------------------------------------------------------------
// Palier des faibles de facturation (docs/socles/24_F3_PALIER_FAIBLES_FACTURATION.md)
// ---------------------------------------------------------------------------

/// Mise en scène d'un dû **antérieur plus bas** sur le même tronçon (même clé, même période : niveau de l'élève corrigé
/// sur toute l'année, par exemple) : la ligne déjà posée du payeur suivant est ramenée à `montant`. Seule la ligne change
/// (le total de la facture brouillon n'est pas recalculé : aucun calcul de la garde ne le lit).
async fn suivant_pose_a(ent: &PgEnt, el: Uuid, montant: i64) {
    let r = sqlx::query(
        "UPDATE ent_fac_ligne SET montant_unitaire_centimes = $2 WHERE eleve_id = $1 AND source_cle LIKE '%:suivant:%'",
    )
    .bind(el)
    .bind(montant)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(r.rows_affected(), 1, "une ligne du payeur suivant");
}

async fn taches_signal(ent: &PgEnt, el: Uuid, debut: &str) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE statut = 'ouverte') FROM ent_fin_tache
          WHERE eleve_id = $1 AND nature = 'part_non_couverte' AND starts_with(detail, $2)",
    )
    .bind(el)
    .bind(debut)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// C1 (F-5 par le vrai chemin, avoir partiel) : prise « toutes » plafonnée à 1 300 €, scolarité (1 200 €) facturée à
/// l'organisme, facture émise, **avoir manuel partiel** de 200 € accordé à l'organisme ; puis externe → demi-pension au
/// 15 octobre : restauration due 360 €. Plafond restant 300 € (1 300 − 1 000 net) : 300 € à l'organisme, 60 € à la
/// famille. L'ancien calcul (brut) donnait 100 € et 260 €. Rejeux neutres.
#[tokio::test]
async fn faibles_fac_c1_avoir_manuel_partiel_libere_le_plafond_par_le_vrai_chemin() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) = eleve_pris_en_charge_gen(
        &ent,
        &c,
        "FacC1",
        (d(2030, 9, 1), d(2031, 6, 30)),
        true,
        "externe",
        &["toutes"],
        &["scolarite", "restauration"],
    )
    .await;
    plafonner(&ent, el, 130_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "scolarite"),
        120_000
    );
    let ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'",
    )
    .bind(etab)
    .bind(fe)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
    .into_iter()
    .map(|x| x.0)
    .collect();
    assert_eq!(ids.len(), 1, "une facture de l'organisme");
    let emises = ent
        .emettre_for_actor(
            etab,
            u,
            r,
            &EmissionBody {
                factures: ids.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(emises.emises.len(), 1);
    ent.creer_avoir_for_actor(
        etab,
        u,
        r,
        ids[0],
        &AvoirBody {
            motif: "contestation de l'employeur".into(),
            montant_centimes: Some(20_000), ..Default::default()
},
    )
    .await
    .unwrap();
    changer_regime(&ent, etab, el, Uuid::new_v4()).await;
    assert_eq!(net_art(&ent, dp, el).await, 36_000, "huit mois dus");
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        30_000,
        "300 € : 1 300 € de plafond moins la scolarité nette (1 000 €)"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        6_000,
        "60 € à la famille (l'ancien calcul en mettait 260 €)"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    reaction_regime(&ent, etab, el, d(2030, 10, 15), Uuid::new_v4()).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeux neutres");
    // contre-revue M-2 : l'organisme est exactement à son plafond (1 000 € + 300 €) : aucun signal de plafond
    assert_eq!(
        taches_signal(&ent, el, "plafond de la prise en charge").await,
        (0, 0),
        "aucune fausse tâche de plafond au rejeu annuel"
    );
}

/// C2 (F-2, décrément du plafond libre) : demi-pension (450 € dus), plafond 350 € ; état d'avant (dû de 400 €) : 350 € à
/// l'organisme, 50 € à la famille. Plafond porté à 400 € : l'organisme reçoit un complément de 50 € (plafond atteint),
/// la famille garde ses 50 €. Plus de plafond libre après le complément : aucune tâche « plafond non consommé » (sans le
/// décrément, la garde voyait 50 € libres face aux 50 € de la famille). Rejeu neutre.
#[tokio::test]
async fn faibles_fac_c2_complement_du_plafond_releve_consomme_le_plafond_libre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let _ = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) =
        eleve_pris_en_charge(&ent, &c, "FacC2", (d(2030, 9, 1), d(2031, 6, 30)), true).await;
    plafonner(&ent, el, 35_000).await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        35_000
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        10_000
    );
    suivant_pose_a(&ent, el, 5_000).await;
    plafonner(&ent, el, 40_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "complément de 50 € : plafond atteint"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000,
        "famille inchangée"
    );
    assert_eq!(
        taches_signal(&ent, el, "plafond de la prise en charge non consommé").await,
        (0, 0),
        "plus aucun plafond libre : rien à signaler"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu neutre");
}

/// C3 (F-7) : demi-pension (450 € dus), plafond 400 € épuisé ; état d'avant (dû de 420 €) : 400 € à l'organisme, 20 € à
/// la famille. Les 30 € de hausse vont à la famille, sous une clé de complément : la clé `:suivant:` d'origine est déjà
/// posée, la base l'ignorait (30 € facturés à personne, tâche close quand même). Rejeu neutre ; aucune tâche ouverte.
#[tokio::test]
async fn faibles_fac_c3_hausse_sur_plafond_epuise_facturee_au_payeur_suivant_deja_pose() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let _ = grille_en_vigueur(&ent, &c).await;
    let (el, fm, fe, _org) =
        eleve_pris_en_charge(&ent, &c, "FacC3", (d(2030, 9, 1), d(2031, 6, 30)), true).await;
    plafonner(&ent, el, 40_000).await;
    nouvelle_periode_si_absente(&ent, etab, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000
    );
    suivant_pose_a(&ent, el, 2_000).await;
    facturer(&ent, etab, el).await;
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fe).await, "restauration"),
        40_000,
        "l'organisme reste à son plafond"
    );
    assert_eq!(
        f2::somme(&f2::lignes(&ent, etab, fm).await, "restauration"),
        5_000,
        "la hausse de 30 € va à la famille (20 € + 30 € de complément)"
    );
    let avant = lignes_de(&ent, el).await;
    facturer(&ent, etab, el).await;
    assert_eq!(lignes_de(&ent, el).await, avant, "rejeu neutre");
    assert_eq!(
        f2::taches_ouvertes(&ent, etab, "part_non_couverte", el).await,
        0
    );
}

/// Une maladie saisie jour par jour (l'appel) ouvre droit à la même remise qu'une période déclarée d'un bloc : les jours
/// qui se suivent sans retour, week-end compris, comptent ensemble, et la proposition n'est pas doublée.
#[tokio::test]
async fn absences_qui_se_suivent_comptent_comme_une_seule_periode() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = aller_retour(&ent, &c, "Suite").await;
    let avant = net_art(&ent, dp, el).await;
    let justifiee = |debut: NaiveDate, fin: NaiveDate| {
        let ent = &ent;
        async move {
            absence_de(ent, etab, el, debut, fin).await;
            sqlx::query("UPDATE ent_absence SET statut = 'justifiee' WHERE etablissement_id = $1 AND eleve_id = $2")
                .bind(etab)
                .bind(el)
                .execute(ent.pool_verif())
                .await
                .unwrap();
        }
    };
    // Septembre 2030 : deux semaines et demie, en trois saisies séparées par des week-ends.
    justifiee(d(2030, 9, 2), d(2030, 9, 6)).await;
    justifiee(d(2030, 9, 9), d(2030, 9, 13)).await;
    assert_eq!(net_art(&ent, dp, el).await, avant, "douze jours : sous le seuil de quinze");
    justifiee(d(2030, 9, 16), d(2030, 9, 18)).await;
    let apres = net_art(&ent, dp, el).await;
    assert!(apres < avant, "dix-sept jours : remise proposée");
    let lignes = lignes_de(&ent, el).await;
    // La saisie suivante allonge la même proposition, sans en ajouter une seconde.
    justifiee(d(2030, 9, 19), d(2030, 9, 20)).await;
    assert!(net_art(&ent, dp, el).await < apres);
    assert_eq!(lignes_de(&ent, el).await.len(), lignes.len());
}

/// F5 (R-F16) et FAC-173 : le PDF d'une pièce émise est conservé et toujours le même, sans état de paiement ; un avoir
/// se prépare ligne par ligne, jamais au-delà de ce qui reste.
#[tokio::test]
async fn f5_document_conserve_et_avoir_par_ligne() {
    let Some((ent, c)) = labo().await else { return };
    etablissement_anterieur(&ent, c.etablissement_id).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let art = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "SCOL5".into(),
                libelle: "Scolarité".into(),
                categorie: "scolarite".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: ANNEE.into(),
            article_id: art.id,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 900_000,
        },
    )
    .await
    .unwrap();
    let el = eleve(&ent, etab, "Nino", "externe").await;
    let f = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer F5").await;
    facturer(&ent, etab, el).await;
    let (id,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab).bind(f).fetch_one(ent.pool_verif()).await.unwrap();
    let emises = ent
        .emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![id] })
        .await
        .unwrap();
    assert_eq!(emises.emises.len(), 1);
    assert!(ent.figer_documents_manquants(etab).await.unwrap() >= 1);
    let lire = || async {
        let (facture, lignes, ..) = ent.get_facture_for_actor(etab, u, r, id).await.unwrap();
        ent.pdf_facture_original(&facture, &lignes).await.unwrap()
    };
    let avant = lire().await;
    let (ligne, total): (Uuid, i64) = sqlx::query_as(
        "SELECT id, quantite::bigint * montant_unitaire_centimes FROM ent_fac_ligne WHERE facture_id = $1 LIMIT 1",
    )
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let corps = |montant| AvoirBody {
        motif: "geste".into(),
        montant_centimes: None,
        lignes: vec![AvoirLigneBody { ligne_id: ligne, montant_centimes: montant }],
    };
    assert!(invalide(ent.creer_avoir_for_actor(etab, u, r, id, &corps(total + 1)).await));
    let avoir = ent.creer_avoir_for_actor(etab, u, r, id, &corps(1_000)).await.unwrap();
    assert_eq!(avoir.facture.total_centimes, -1_000);
    assert_eq!(lire().await, avant, "le document ne change pas");
    let efface = sqlx::query("DELETE FROM ent_fin_document WHERE facture_id = $1")
        .bind(id)
        .execute(ent.pool_verif())
        .await;
    assert!(efface.is_err(), "un document conservé ne s'efface pas");
    assert_eq!(ent.alerter_integrite_comptable(etab, jour_test()).await.unwrap(), 0);
}

/// F14 (FAC-220 à 223, CF-77) : une facture externe ne va qu'au payeur de l'élève, sinon rien n'est remis et l'écart entre
/// en file ; les exports disent ce qui a changé ; le solde lu ne se voit que de son payeur et n'écrit aucune pièce.
#[tokio::test]
async fn f14_cohabitation_seul_le_payeur_recoit() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let el = eleve(&ent, etab, "Zoé", "externe").await;
    foyer_payeur(&ent, etab, el, c.parent_lea.user_id, "Foyer F14").await;
    let (nom, prenom): (String, String) = sqlx::query_as(
        "SELECT p.nom, coalesce(p.prenom, '') FROM ent_eleve_lien l JOIN ent_personne p ON p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let corps = |payeur_nom: &str, payeur_prenom: &str| DepotFactureExterneBody {
        eleve_nom: "Testf3".into(),
        eleve_prenom: "Zoé".into(),
        eleve_naissance: NaiveDate::from_ymd_opt(2018, 3, 1),
        payeur_nom: payeur_nom.into(),
        payeur_prenom: payeur_prenom.into(),
        libelle: "Facture de septembre".into(),
        nom_fichier: "f.pdf".into(),
        ..Default::default()
    };
    let pdf = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec();
    let documents = || async {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_doc_document WHERE etablissement_id = $1 AND nature_code = 'financier.facture_externe'",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        n
    };
    // Un parent ne dépose rien.
    assert!(ent
        .deposer_facture_externe_for_actor(etab, c.parent_tom.user_id, "parent", &corps(&nom, &prenom), pdf.clone())
        .await
        .is_err());
    // La facture vise quelqu'un qui n'est pas payeur : rien n'est remis, l'écart est en file.
    let ecart = ent
        .deposer_facture_externe_for_actor(etab, u, r, &corps("Inconnu", "Victor"), pdf.clone())
        .await
        .unwrap();
    assert_eq!(ecart.issue, "ecart");
    assert_eq!(documents().await, 0);
    assert_eq!(ent.ecarts_payeur_for_actor(etab, u, r).await.unwrap().len(), 1);
    // Au bon payeur : remise une seule fois, et l'écart du même fichier est levé.
    let ok = ent
        .deposer_facture_externe_for_actor(etab, u, r, &corps(&nom, &prenom), pdf.clone())
        .await
        .unwrap();
    assert_eq!(ok.issue, "depose");
    let encore = ent
        .deposer_facture_externe_for_actor(etab, u, r, &corps(&nom, &prenom), pdf.clone())
        .await
        .unwrap();
    assert_eq!(encore.issue, "deja_depose");
    assert_eq!(documents().await, 1);
    assert!(ent.ecarts_payeur_for_actor(etab, u, r).await.unwrap().is_empty());
    let coffre = |user: Uuid| {
        let ent = &ent;
        async move {
            let a = crate::Acteur { etablissement_id: etab, user_id: user, role: "parent" };
            ent.coffre_for_actor(&a, &Default::default())
                .await
                .unwrap()
                .into_iter()
                .filter(|l| l.nature_code == "financier.facture_externe")
                .count()
        }
    };
    assert_eq!(coffre(c.parent_lea.user_id).await, 1);
    assert_eq!(coffre(c.parent_tom.user_id).await, 0);

    // Exports : la première fois sans comparaison, la seconde sans changement.
    let body = ExportCohabitationBody { type_export: "payeurs".into(), mois: None };
    let premier = ent.exporter_cohabitation_for_actor(etab, u, r, &body).await.unwrap();
    assert!(premier.premier_export && premier.contenu_csv.contains(&nom), "{}", premier.contenu_csv);
    let second = ent.exporter_cohabitation_for_actor(etab, u, r, &body).await.unwrap();
    assert!(!second.premier_export && second.ajouts.is_empty() && second.retraits.is_empty());
    sqlx::query("UPDATE ent_eleve SET date_entree = '2026-09-02' WHERE id = $1")
        .bind(el)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let faits = ent
        .exporter_cohabitation_for_actor(etab, u, r, &ExportCohabitationBody { type_export: "faits".into(), mois: Some("2026-09".into()) })
        .await
        .unwrap();
    assert!(faits.contenu_csv.contains("Testf3;Zoé;;02/09/2026"), "{}", faits.contenu_csv);

    // Solde lu : visible du seul payeur, aucune pièce créée.
    let csv = format!("numero;nom;prenom;date_naissance;payeur_nom;payeur_prenom;solde\n;Testf3;Zoé;01/03/2018;{nom};{prenom};12,50\n;Testf3;Zoé;01/03/2018;Inconnu;Victor;5");
    let lu = ent
        .importer_soldes_externes_for_actor(etab, u, r, &ImportSoldesBody { au: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(), contenu_csv: csv })
        .await
        .unwrap();
    assert_eq!((lu.importes, lu.refus.len()), (1, 1), "{:?}", lu.refus);
    let espace = ent.espace_finances_famille(etab, c.parent_lea.user_id).await.unwrap();
    let soldes: Vec<i64> = espace.comptes.iter().flat_map(|x| x.soldes_comptabilite.iter().map(|s| s.montant_centimes)).collect();
    assert_eq!(soldes, vec![1250]);
    let autre = ent.espace_finances_famille(etab, c.parent_tom.user_id).await.unwrap();
    assert!(autre.comptes.iter().all(|x| x.soldes_comptabilite.is_empty()));
}

/// F4 (FAC-158, FAC-215) : un lot de plus de vingt pièces ne part qu'après relecture d'un échantillon ; la solidarité du
/// contrat exige deux signataires responsables et le contrat signé.
#[tokio::test]
async fn f4_echantillon_avant_grand_lot_et_contrat_signe() {
    let Some((ent, c)) = labo().await else { return };
    etablissement_anterieur(&ent, c.etablissement_id).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let art = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody { code: "SCOL4".into(), libelle: "Scolarité".into(), categorie: "scolarite".into(), compte_produit: None, actif: None },
        )
        .await
        .unwrap();
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody { annee_scolaire: ANNEE.into(), article_id: art.id, niveau: None, regime: None, qf_min_centimes: None, qf_max_centimes: None, montant_annuel_centimes: 90_000 },
    )
    .await
    .unwrap();
    let mut ids = Vec::new();
    let mut premier = None;
    for i in 0..21 {
        let el = eleve(&ent, etab, &format!("Lot{i}"), "externe").await;
        let f = foyer_payeur(&ent, etab, el, c.parent_lea.user_id, &format!("Foyer lot {i}")).await;
        facturer(&ent, etab, el).await;
        let (id,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
            .bind(etab).bind(f).fetch_one(ent.pool_verif()).await.unwrap();
        ids.push(id);
        premier.get_or_insert(el);
    }
    let lot = EmissionBody { factures: ids.clone() };
    assert!(ent.emettre_for_actor(etab, u, r, &lot).await.is_err());
    assert_eq!(ent.echantillon_emission_for_actor(etab, u, r, &ids).await.unwrap().pieces.len(), 5);
    assert_eq!(ent.emettre_for_actor(etab, u, r, &lot).await.unwrap().emises.len(), 21);

    let eleve_id = premier.unwrap();
    let vu = ent.engagement_for_actor(etab, u, r, eleve_id, ANNEE).await.unwrap();
    assert_eq!(vu.clause, "a_verifier");
    let signataire = vu.candidats.first().expect("un responsable").personne_id;
    let corps = |clause: &str, s: Vec<Uuid>| EnregistrerEngagementBody {
        annee_scolaire: ANNEE.into(),
        clause: clause.into(),
        signataires: s,
        nom_fichier: None,
        contenu_base64: None,
    };
    let pdf = || Some(("contrat.pdf".to_string(), b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec()));
    assert!(ent.enregistrer_engagement_for_actor(etab, u, r, eleve_id, &corps("solidaire", vec![signataire]), pdf()).await.is_err());
    assert!(ent.enregistrer_engagement_for_actor(etab, u, r, eleve_id, &corps("non_solidaire", vec![signataire]), None).await.is_err());
    assert!(ent.enregistrer_engagement_for_actor(etab, u, r, eleve_id, &corps("non_solidaire", vec![Uuid::new_v4()]), pdf()).await.is_err());
    let ok = ent
        .enregistrer_engagement_for_actor(etab, u, r, eleve_id, &corps("non_solidaire", vec![signataire]), pdf())
        .await
        .unwrap();
    assert!(ok.a_un_document);
    assert_eq!(ok.signataires.len(), 1);
}

/// F6 (FAC-234) : une fermeture pour une classe rend les jours une seule fois ; refusée avec motif, la proposition
/// disparaît et n'est pas refaite ; le seuil ne retient que les pièces de consommations.
#[tokio::test]
async fn f6_remise_de_periode_refus_et_seuil() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, dp) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "F6", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (u, r) = compta(&c);
    let corps = RemisePeriodeBody {
        du: d(2030, 11, 4),
        au: d(2030, 11, 15),
        motif: "Stage en entreprise".into(),
        classe: None,
        eleves: vec![el],
    };
    let rapport = ent
        .remise_periode_for_actor(etab, u, r, &corps)
        .await
        .unwrap();
    assert_eq!(rapport.eleves, 1);
    let net = net_art(&ent, dp, el).await;
    assert!(net < 45_000, "{net}");
    // La même période, resaisie avec d'autres bornes, ne rend pas deux fois les mêmes jours.
    let encore = RemisePeriodeBody {
        du: d(2030, 11, 5),
        au: d(2030, 11, 14),
        ..corps.clone()
    };
    ent.remise_periode_for_actor(etab, u, r, &encore)
        .await
        .unwrap();
    assert_eq!(net_art(&ent, dp, el).await, net);

    let vues = ent.remises_proposees_for_actor(etab, u, r).await.unwrap();
    let p = vues.iter().find(|p| p.eleve_id == el).expect("proposée");
    let refus = RefusRemiseBody {
        eleve_id: el,
        du: p.du,
        au: p.au,
        motif: "Repas pris sur place".into(),
    };
    ent.refuser_remise_for_actor(etab, u, r, &refus)
        .await
        .unwrap();
    assert!(ent
        .remises_proposees_for_actor(etab, u, r)
        .await
        .unwrap()
        .iter()
        .all(|p| p.eleve_id != el));
    assert_eq!(net_art(&ent, dp, el).await, 45_000);

    let seuil = SeuilEmissionDto {
        seuil_centimes: 500,
        plafond_reductions_bps: 5_000,
        releve_non_payeur: false,
    };
    ent.modifier_seuil_emission_for_actor(etab, u, r, &seuil)
        .await
        .unwrap();
    assert_eq!(
        ent.seuil_emission_for_actor(etab, u, r).await.unwrap(),
        seuil
    );
}

/// F7 : la famille payeuse lit d'où vient chaque ligne et conteste ; un autre compte ne voit rien ; la réponse
/// revient à la famille.
#[tokio::test]
async fn f7_detail_explique_et_contestation_repondue() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let el = el_regime(&ent, &c, "F7", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (u, r) = compta(&c);
    let (facture,): (Uuid,) = sqlx::query_as(
        "SELECT DISTINCT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let parent = c.parent_lea.user_id;
    assert!(introuvable(ent.facture_famille(etab, parent, facture).await), "brouillon invisible");
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    let d = ent.facture_famille(etab, parent, facture).await.unwrap();
    assert!(d.lignes.iter().all(|l| l.explication.as_deref().is_some_and(|e| e.ends_with('.'))));
    assert!(introuvable(ent.facture_famille(etab, Uuid::new_v4(), facture).await));
    let q = ContestationBody {
        ligne_id: Some(d.lignes[0].id),
        message: "Pourquoi ce montant ?".into(),
    };
    ent.contester_for_famille(etab, parent, "parent", facture, &q).await.unwrap();
    let file = ent.contestations_for_actor(etab, u, r).await.unwrap();
    assert_eq!(file.len(), 1);
    let rep = ReponseContestationBody { reponse: "Tarif voté de la demi-pension.".into() };
    ent.repondre_contestation_for_actor(etab, u, r, file[0].id, &rep).await.unwrap();
    let vues = ent.mes_contestations(etab, parent).await.unwrap();
    assert_eq!(vues[0].statut, "traitee");
    assert!(vues[0].reponse.is_some());
}

/// F8 : les réductions cumulées s'arrêtent au plafond de l'établissement ; retirée à l'élève, la réduction quitte le
/// brouillon.
#[tokio::test]
async fn f8_plafond_des_reductions_et_retrait() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "F8", "demi_pension").await;
    let mut ids = Vec::new();
    for (code, taux) in [("F8A", 6_000), ("F8B", 6_000)] {
        let red = ent
            .creer_reduction_for_actor(
                etab,
                u,
                r,
                &ReductionBody {
                    montant_centimes: None,
                    annee_scolaire: ANNEE.into(),
                    code: code.into(),
                    libelle: code.into(),
                    nature: "autre".into(),
                    rang_min: None,
                    taux_bps: taux,
                    categories: vec!["restauration".into()],
                },
            )
            .await
            .unwrap();
        ent.accorder_reduction_for_actor(etab, c.direction.user_id, Role::Direction.as_str(), red.id, el, None, None)
            .await
            .unwrap();
        ids.push(red.id);
    }
    let regle = SeuilEmissionDto {
        seuil_centimes: 0,
        plafond_reductions_bps: 8_000,
        releve_non_payeur: false,
    };
    ent.modifier_seuil_emission_for_actor(etab, u, r, &regle)
        .await
        .unwrap();
    facturer(&ent, etab, el).await;
    let sommes = || async {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT COALESCE(sum(montant_unitaire_centimes) FILTER (WHERE categorie = 'restauration'), 0)::bigint,
                    COALESCE(sum(montant_unitaire_centimes) FILTER (WHERE categorie = 'reduction'), 0)::bigint
               FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(el)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    let (du, rendu) = sommes().await;
    assert!(du > 0 && rendu < 0, "{du} {rendu}");
    assert!(-rendu <= du * 8 / 10 + 12, "plafonné à 80 % : {du} {rendu}");
    for id in ids {
        ent.retirer_reduction_for_actor(etab, u, r, id, el, None)
            .await
            .unwrap();
    }
    assert_eq!(sommes().await.1, 0);
}

/// F8 : une réduction en montant ne dépasse jamais son montant annuel, quel que soit le nombre de lignes ; une
/// attribution arrêtée à une date ne réduit que les mois commencés avant.
#[tokio::test]
async fn f8_reduction_en_montant_et_attribution_datee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let creer = |code: &str| ReductionBody {
        montant_centimes: Some(10_000),
        annee_scolaire: ANNEE.into(),
        code: code.into(),
        libelle: code.into(),
        nature: "autre".into(),
        rang_min: None,
        taux_bps: 0,
        categories: vec!["restauration".into()],
    };
    let red = ent.creer_reduction_for_actor(etab, u, r, &creer("MONT")).await.unwrap();
    let entiere = el_regime(&ent, &c, "Montant", "demi_pension").await;
    let demie = el_regime(&ent, &c, "Datee", "demi_pension").await;
    for (el, au) in [(entiere, None), (demie, Some(d(2030, 12, 31)))] {
        ent.accorder_reduction_for_actor(etab, c.direction.user_id, Role::Direction.as_str(), red.id, el, None, au)
            .await
            .unwrap();
        facturer(&ent, etab, el).await;
    }
    let rendu = |el: Uuid| {
        let pool = ent.pool_verif();
        async move {
            sqlx::query_as::<_, (i64,)>(
                "SELECT COALESCE(sum(montant_unitaire_centimes), 0)::bigint FROM ent_fac_ligne
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND categorie = 'reduction'",
            )
            .bind(etab)
            .bind(el)
            .fetch_one(pool)
            .await
            .unwrap()
            .0
        }
    };
    let tout = rendu(entiere).await;
    assert!((-10_000..0).contains(&tout), "{tout}");
    let partiel = rendu(demie).await;
    assert!(partiel < 0 && partiel > tout, "{partiel} contre {tout}");
}

/// PAY-199 : la direction passe en perte une facture en retard ; elle n'est plus relancée, la dette reste affichée.
#[tokio::test]
async fn p6_creance_en_perte_refusee_sans_retard_puis_listee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let inconnue = CreancePerteBody { numero: "F-0000".into(), motif: "Irrécouvrable".into() };
    let dir = (c.direction.user_id, Role::Direction.as_str());
    assert!(introuvable(ent.passer_en_perte_for_actor(etab, dir.0, dir.1, &inconnue).await));
    assert!(refuse(ent.passer_en_perte_for_actor(etab, u, r, &inconnue).await));
    assert!(ent.creances_perte_for_actor(etab, u, r).await.unwrap().is_empty());
}

/// PAY-199 et R-P31 : ce qu'un organisme doit régler et ce qu'un report couvre ne passent pas en perte.
#[tokio::test]
async fn p6_perte_exclut_organisme_attendu_et_report() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let dir = (c.direction.user_id, Role::Direction.as_str());
    let el = el_regime(&ent, &c, "Perte", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture,): (Uuid,) = sqlx::query_as(
        "SELECT DISTINCT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    crate::tests_finances::exec_corrige(
        &ent,
        "UPDATE ent_fac_echeance SET date_echeance = (now() - interval '40 days')::date WHERE facture_id = $1",
        &[facture],
    )
    .await;
    let (numero, total, foyer): (String, i64, Uuid) = sqlx::query_as(
        "SELECT numero, total_centimes, foyer_id FROM ent_fac_facture WHERE id = $1",
    )
    .bind(facture)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let corps = CreancePerteBody { numero, motif: "Irrécouvrable".into() };
    // Tout est attendu d'un organisme : rien à passer en perte.
    sqlx::query(
        "INSERT INTO ent_pay_organisme_attente (id, etablissement_id, numero, organisme, objet, montant_centimes,
                mandatement_attendu_le, cree_par, facture_id)
         VALUES ($1, $2, 1, 'Mairie', 'Prise en charge', $3, ent_aujourdhui_etab($2), $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(total)
    .bind(u)
    .bind(facture)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.passer_en_perte_for_actor(etab, dir.0, dir.1, &corps).await.is_err());
    sqlx::query("UPDATE ent_pay_organisme_attente SET recu_le = ent_aujourdhui_etab($1) WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Un report demandé suspend aussi la perte.
    sqlx::query(
        "INSERT INTO ent_pay_demande (id, etablissement_id, foyer_id, facture_id, echeance_id, nature, date_souhaitee, cree_par)
         SELECT $1, $2, $3, facture_id, id, 'report', ent_aujourdhui_etab($2) + 30, $4 FROM ent_fac_echeance
          WHERE facture_id = $5 ORDER BY rang LIMIT 1",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(foyer)
    .bind(u)
    .bind(facture)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.passer_en_perte_for_actor(etab, dir.0, dir.1, &corps).await.is_err());
    sqlx::query("UPDATE ent_pay_demande SET statut = 'refusee' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.passer_en_perte_for_actor(etab, dir.0, dir.1, &corps).await.unwrap();
    assert_eq!(ent.creances_perte_for_actor(etab, u, r).await.unwrap().len(), 1);
}

/// F5 : la pièce porte le SIREN de l'émetteur, le motif d'exonération et la période des prestations.
#[tokio::test]
async fn f5_mentions_siren_et_tva_de_la_piece() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "Mention", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture, total): (Uuid, i64) = sqlx::query_as(
        "SELECT f.id, f.total_centimes FROM ent_fac_facture f
          WHERE f.id IN (SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2)",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fin_entite_facturation SET siren = '123456789' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let m = ent.mentions_facture(etab, facture).await.unwrap();
    assert_eq!(m.siren.as_deref(), Some("123456789"));
    let lignes = domain_eleve::mentions_tva(&m.tva, total);
    assert!(lignes.iter().any(|l| l.contains("261-4-4")), "{lignes:?}");
}

/// FAC-237 : la balance range le retard dans sa tranche et ne se lit qu'avec le droit de lire la facturation.
#[tokio::test]
async fn f9_balance_agee_range_le_retard_par_compte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "Balance", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture, foyer, total): (Uuid, Uuid, i64) = sqlx::query_as(
        "SELECT f.id, f.foyer_id, f.total_centimes FROM ent_fac_facture f
          WHERE f.id IN (SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2)",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    crate::tests_finances::exec_corrige(
        &ent,
        "UPDATE ent_fac_echeance SET date_echeance = (now() - interval '40 days')::date WHERE facture_id = $1",
        &[facture],
    )
    .await;
    let b = ent.balance_agee_for_actor(etab, u, r).await.unwrap();
    let compte = b.comptes.iter().find(|x| x.foyer_id == foyer).unwrap();
    assert_eq!(compte.retards_centimes, [0, total, 0, 0]);
    assert_eq!(compte.total_centimes(), total);
    assert!(refuse(ent.balance_agee_for_actor(etab, Uuid::new_v4(), Role::Eleve.as_str()).await));
}

/// FAC-239 et FAC-249 : le dossier contient les pièces émises et leur index ; le rapport ne nomme personne.
#[tokio::test]
async fn f9_dossier_de_pieces_et_rapport_annuel() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "Dossier", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture, annee): (Uuid, String) = sqlx::query_as(
        "SELECT f.id, f.annee_scolaire FROM ent_fac_facture f
          WHERE f.id IN (SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2)",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    let jour = crate::finances::aujourd_hui();
    let zip = ent.dossier_pieces_for_actor(etab, u, r, jour, jour).await.unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
    assert!(zip.windows(9).any(|w| w == b"index.csv"));
    assert!(ent.dossier_pieces_for_actor(etab, u, r, jour, jour.pred_opt().unwrap()).await.is_err());
    let pdf = ent.rapport_annuel_finances_for_actor(etab, c.direction.user_id, Role::Direction.as_str(), &annee).await.unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert!(refuse(ent.dossier_pieces_for_actor(etab, Uuid::new_v4(), Role::Eleve.as_str(), jour, jour).await));
}

/// F5 : corriger prépare un avoir de tout le reste et un brouillon qui reprend les lignes ; l'émetteur est figé à
/// l'émission, même si l'établissement change ensuite.
#[tokio::test]
async fn f5_correction_en_un_geste_et_emetteur_fige() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "Corrige", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture, total): (Uuid, i64) = sqlx::query_as(
        "SELECT f.id, f.total_centimes FROM ent_fac_facture f
          WHERE f.id IN (SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2)",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.corriger_facture_for_actor(etab, u, r, facture, "Erreur").await.is_err(), "brouillon");
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    let nom: (String,) = sqlx::query_as("SELECT nom FROM ent_fin_emetteur_piece WHERE facture_id = $1")
        .bind(facture)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(!nom.0.is_empty());
    let brouillon = ent.corriger_facture_for_actor(etab, u, r, facture, "Erreur de tarif").await.unwrap();
    assert_eq!(brouillon.facture.statut, "brouillon");
    assert_eq!(brouillon.facture.total_centimes, total);
    assert_eq!(brouillon.facture.facture_origine_id, Some(facture));
    let (avoirs,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_facture WHERE facture_origine_id = $1 AND type_piece = 'avoir' AND total_centimes = -$2",
    )
    .bind(facture)
    .bind(total)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avoirs, 1);
    assert!(ent.corriger_facture_for_actor(etab, u, r, facture, "Encore").await.is_err(), "déjà créditée");
}

#[tokio::test]
async fn f7_releve_et_avis_trois_jours_avant() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "Avise", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture, foyer): (Uuid, Uuid) = sqlx::query_as(
        "SELECT f.id, f.foyer_id FROM ent_fac_facture f
          WHERE f.id IN (SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2)",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    let (premiere, montant): (NaiveDate, i64) = sqlx::query_as(
        "SELECT date_echeance, montant_centimes FROM ent_fac_echeance WHERE facture_id = $1 ORDER BY date_echeance, rang LIMIT 1",
    )
    .bind(facture)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let releve = crate::finances_famille_vue::releves_simplifies(&mut tx, etab, &[foyer], premiere)
        .await
        .unwrap()
        .remove(0);
    assert_eq!((releve.en_retard_centimes, releve.prochaine_date), (0, Some(premiere)));
    let trop_tot = premiere - chrono::Duration::days(4);
    assert_eq!(crate::finances_sepa::informer_echeances_proches_tx(&mut tx, etab, trop_tot).await.unwrap(), 0);
    let a_temps = premiere - chrono::Duration::days(3);
    // Le délai est réglable : à un jour, trois jours avant c'est encore trop tôt.
    let regler = |n: i64| crate::tests_reglages_p28::regler(&ent, etab, c.direction.user_id, "finances.information_echeance_jours", serde_json::json!(n));
    regler(1).await;
    assert_eq!(crate::finances_sepa::informer_echeances_proches_tx(&mut tx, etab, a_temps).await.unwrap(), 0);
    regler(3).await;
    assert!(crate::finances_sepa::informer_echeances_proches_tx(&mut tx, etab, a_temps).await.unwrap() > 0);
    // Rejouable : le lendemain, pas de second avis pour la même échéance.
    crate::finances_sepa::informer_echeances_proches_tx(&mut tx, etab, premiere - chrono::Duration::days(2))
        .await
        .unwrap();
    let avis: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT destinataire_user_id, corps FROM ent_notification WHERE kind = 'fin.echeance_proche' AND etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let personnes: std::collections::HashSet<Uuid> = avis.iter().map(|a| a.0).collect();
    assert_eq!(avis.len(), personnes.len(), "un avis par payeur");
    assert!(avis[0].1.contains(&crate::finances::euros(montant)));
}

#[tokio::test]
async fn p6_courriers_papier_et_orientation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (_, _, _) = grille_en_vigueur(&ent, &c).await;
    let (u, r) = compta(&c);
    let el = el_regime(&ent, &c, "Courrier", "demi_pension").await;
    facturer(&ent, etab, el).await;
    let (facture, foyer): (Uuid, Uuid) = sqlx::query_as(
        "SELECT f.id, f.foyer_id FROM ent_fac_facture f
          WHERE f.id IN (SELECT facture_id FROM ent_fac_ligne WHERE etablissement_id = $1 AND eleve_id = $2)",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: vec![facture] })
        .await
        .unwrap();
    assert!(ent.courriers_relance_pdf_for_actor(etab, u, r, 2, None).await.is_err(), "aucune relance envoyée");
    assert!(ent.orienter_vers_aide_for_actor(etab, u, r, Uuid::new_v4()).await.is_err(), "foyer inconnu");
    ent.orienter_vers_aide_for_actor(etab, u, r, foyer).await.unwrap();
    ent.orienter_vers_aide_for_actor(etab, u, r, foyer).await.unwrap();
    let (avis, personnes): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT destinataire_user_id) FROM ent_notification
          WHERE kind = 'fin.orientation_sociale' AND etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, personnes, "un seul avis par mois et par payeur");
    assert!(ent.orienter_vers_aide_for_actor(etab, Uuid::new_v4(), Role::Eleve.as_str(), foyer).await.is_err());
    // Relance envoyée : le courrier sort, mais jamais au nom d'un payeur décédé.
    crate::tests_finances::exec_corrige(
        &ent,
        "UPDATE ent_fac_echeance SET date_echeance = (now() - interval '40 days')::date WHERE facture_id = $1",
        &[facture],
    )
    .await;
    let rel = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    crate::tests_finances::exec_corrige(
        &ent,
        "UPDATE ent_fin_relance SET statut = 'envoyee', decide_le = now() WHERE id = $1",
        &[rel.proposees[0].id],
    )
    .await;
    assert!(ent.courriers_relance_pdf_for_actor(etab, u, r, 1, None).await.unwrap().starts_with(b"%PDF"));
    sqlx::query(
        "INSERT INTO ent_pay_cosignataire_deces (etablissement_id, personne_id, date_deces, constate_par)
         SELECT DISTINCT $1::uuid, personne_id, ent_aujourdhui_etab($1), $3::uuid FROM ent_fin_payeur_compte
          WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .bind(u)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.courriers_relance_pdf_for_actor(etab, u, r, 1, None).await.is_err());
    // PAY-222 : courrier à l'organisme seulement après le délai de mandatement, en établissement public.
    crate::tests_finances::exec_corrige(&ent, "UPDATE ent_fin_entite_facturation SET regime = 'public_eple' WHERE etablissement_id = $1", &[etab]).await;
    let dans = |jours| (chrono::Utc::now() + chrono::Duration::days(jours)).date_naive();
    let attente = |le| ent_types::paiements_public::AttendreOrganismeBody {
        organisme: "Région".into(),
        objet: "Aide à la restauration".into(),
        montant_centimes: 12_000,
        mandatement_attendu_le: le,
        facture_numero: None,
    };
    let tot = ent.organisme_attendre_for_actor(etab, u, r, &attente(dans(30))).await.unwrap();
    assert!(ent.organisme_relance_pdf_for_actor(etab, u, r, tot.id).await.is_err(), "pas avant le délai");
    let tard = ent.organisme_attendre_for_actor(etab, u, r, &attente(dans(-10))).await.unwrap();
    assert!(ent.organisme_relance_pdf_for_actor(etab, u, r, tard.id).await.unwrap().starts_with(b"%PDF"));
}
