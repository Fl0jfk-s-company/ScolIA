//! Corrections à la main autour des automatismes de facturation :
//!
//! * tarif d'un élève remplacé pour un article (motif et trace), avec la raison du tarif retenu ;
//! * écarts entre le facturé et les tarifs d'aujourd'hui : complément ou avoir **préparé en brouillon**, émis par une personne ;
//! * accord du foyer avant de déduire une avance, quand l'établissement le demande.

use std::collections::{BTreeMap, HashMap};

use ent_auth::Action;
use ent_types::finances_auto::*;
use sqlx::{Connection, PgConnection, Row};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    annee_valide, aujourd_hui, conflit, db, depuis_pour_facturer, introuvable, invalide, params_tx,
    texte, verrou_foyer, AvoirAFaire, LigneAFacturer, LigneExistante,
};
use crate::finances_calcul::{self as calcul, TarifCandidat};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Remplace, pour les articles corrigés à la main, les tarifs de la grille par le montant choisi.
pub(crate) async fn appliquer_forcages<K>(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
    grilles: &mut HashMap<K, Vec<TarifCandidat>>,
) -> Result<(), EntDbError> {
    let forces: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT id, article_id, montant_annuel_centimes FROM ent_fin_tarif_force
          WHERE etablissement_id = $1 AND annee_scolaire = $2 AND eleve_id = $3 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    for tarifs in grilles.values_mut() {
        for (id, article, montant) in &forces {
            tarifs.retain(|t| t.article_id != *article);
            tarifs.push(TarifCandidat {
                id: *id,
                article_id: *article,
                niveau: None,
                regime: None,
                precision: u8::MAX,
                qf_min: None,
                qf_max: None,
                montant_annuel: *montant,
            });
        }
    }
    Ok(())
}

async fn accord_demande(conn: &mut PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE((SELECT accord_payeur_credit FROM ent_fin_parametres WHERE etablissement_id = $1), false)",
    )
    .bind(etab)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Foyers dont l'avance peut être déduite : tous si l'accord n'est pas demandé, sinon ceux qui l'ont donné.
pub(crate) async fn foyers_sans_accord(
    conn: &mut PgConnection,
    etab: Uuid,
    foyers: &[Uuid],
) -> Result<Vec<Uuid>, EntDbError> {
    if !accord_demande(conn, etab).await? {
        return Ok(Vec::new());
    }
    let donnes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT foyer_id FROM ent_fin_credit_accord WHERE etablissement_id = $1 AND foyer_id = ANY($2)",
    )
    .bind(etab)
    .bind(foyers)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(foyers
        .iter()
        .copied()
        .filter(|f| !donnes.contains(f))
        .collect())
}

const SQL_NOM_FOYER: &str =
    "COALESCE(NULLIF(btrim(fo.libelle), ''), 'Foyer ' || left(fo.id::text, 8))";

/// Ce que l'année coûterait à chaque foyer pour cet élève, sans rien poser. `None` : le calcul n'aboutit pas.
async fn annee_par_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
) -> Result<Option<BTreeMap<Uuid, i64>>, EntDbError> {
    let mut sp = conn.begin().await.map_err(db)?;
    let lignes = crate::finances::lignes_annuelles(
        &mut sp,
        etab,
        annee,
        eleve,
        None,
        None,
        &format!("annuel:{annee}"),
    )
    .await?;
    sp.rollback().await.map_err(db)?;
    Ok(lignes.ok().map(|l| {
        let mut t = BTreeMap::new();
        for x in l {
            *t.entry(x.foyer_id).or_insert(0) += x.unitaire * i64::from(x.quantite);
        }
        t
    }))
}

/// Au-delà du seuil de l'établissement, une baisse est une décision de la direction : la même règle que pour un geste.
pub(crate) async fn exiger_sous_le_seuil(
    conn: &mut PgConnection,
    etab: Uuid,
    baisse: Option<i64>,
) -> Result<(), EntDbError> {
    let (seuil,): (i64,) = sqlx::query_as(
        "SELECT COALESCE((SELECT exception_seuil_direction_centimes FROM ent_fin_parametres WHERE etablissement_id = $1), 15000)",
    )
    .bind(etab)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    match baisse {
        Some(b) if b <= seuil => Ok(()),
        _ => Err(conflit(
            "cette baisse dépasse le seuil de la direction (ou ne peut pas être mesurée) : la direction doit l'accorder",
        )),
    }
}

/// Baisse annuelle que les corrections en cours représentent pour un élève, gestes déjà accordés compris.
pub(crate) async fn baisse_de_l_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
    actor: Uuid,
) -> Result<Option<i64>, EntDbError> {
    let mut sp = conn.begin().await.map_err(db)?;
    sqlx::query(
        "UPDATE ent_fin_tarif_force SET retire_le = now(), retire_par = $4
          WHERE etablissement_id = $1 AND annee_scolaire = $2 AND eleve_id = $3 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .bind(actor)
    .execute(&mut *sp)
    .await
    .map_err(db)?;
    let grille = annee_par_foyer(&mut sp, etab, annee, eleve).await?;
    sp.rollback().await.map_err(db)?;
    let apres = annee_par_foyer(conn, etab, annee, eleve).await?;
    let gestes = gestes_sans_direction(conn, etab, annee, eleve).await?;
    Ok(grille
        .zip(apres)
        .map(|(g, a)| (g.values().sum::<i64>() - a.values().sum::<i64>()).saturating_add(gestes)))
}

/// Baisse annuelle que représentent, pour un élève, les réductions du catalogue qui lui sont accordées (celle qu'on vient de
/// poser comprise) et les gestes accordés sans la direction. Vide si elle ne se mesure pas (année sans tarif).
pub(crate) async fn baisse_des_reductions(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
) -> Result<Option<i64>, EntDbError> {
    let mut sp = conn.begin().await.map_err(db)?;
    sqlx::query(
        "DELETE FROM ent_fin_reduction_eleve b USING ent_fin_reduction r
          WHERE b.etablissement_id = $1 AND b.eleve_id = $3
            AND r.etablissement_id = $1 AND r.id = b.reduction_id AND r.annee_scolaire = $2",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .execute(&mut *sp)
    .await
    .map_err(db)?;
    let sans = annee_par_foyer(&mut sp, etab, annee, eleve).await?;
    sp.rollback().await.map_err(db)?;
    let avec = annee_par_foyer(conn, etab, annee, eleve).await?;
    let gestes = gestes_sans_direction(conn, etab, annee, eleve).await?;
    Ok(sans
        .zip(avec)
        .map(|(s, a)| (s.values().sum::<i64>() - a.values().sum::<i64>()).saturating_add(gestes)))
}

async fn gestes_sans_direction(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fin_exception
          WHERE etablissement_id = $1 AND annee_scolaire = $2 AND eleve_id = $3 AND statut = 'active' AND decide_par IS NULL",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Ce que l'année coûte à un foyer pour les élèves dont il est payeur.
pub(crate) async fn annee_du_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    foyer: Uuid,
) -> Result<Option<i64>, EntDbError> {
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT eleve_id FROM ent_eleve_lien l
          WHERE etablissement_id = $1 AND est_payeur AND ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) = $2",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Aucun élève encore : la baisse ne se mesure pas, donc la direction.
    if eleves.is_empty() {
        return Ok(None);
    }
    let mut total = 0;
    for e in eleves {
        let Some(t) = annee_par_foyer(conn, etab, annee, e).await? else {
            return Ok(None);
        };
        total += t.get(&foyer).copied().unwrap_or(0);
    }
    Ok(Some(total))
}

/// Ce qui est posé sur les factures de l'année pour un élève, par (article, foyer). Les brouillons de régularisation
/// sont ignorés : ils sont refaits à chaque préparation.
async fn facture_par_article(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
) -> Result<BTreeMap<(Uuid, Uuid), (i64, bool, bool)>, EntDbError> {
    // (montant, au moins une ligne émise, régularisation d'une autre nature)
    let lignes: Vec<(Uuid, Uuid, i64, bool, bool)> = sqlx::query_as(
        "SELECT COALESCE(l.article_id, o.article_id), f.foyer_id,
                (l.quantite::bigint * l.montant_unitaire_centimes)::bigint, f.statut <> 'brouillon',
                NOT (l.source_cle LIKE 'annuel:' || $3 || ':%' OR l.source_cle LIKE 'regul:' || $3 || ':%')
           FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
           LEFT JOIN ent_fac_ligne o ON o.etablissement_id = l.etablissement_id AND o.id = l.ligne_origine_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.annee_scolaire = $3 AND f.statut <> 'annulee'
            AND COALESCE(l.article_id, o.article_id) IS NOT NULL
            AND NOT (f.statut = 'brouillon' AND l.source_cle LIKE 'regul:%')",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut out: BTreeMap<(Uuid, Uuid), (i64, bool, bool)> = BTreeMap::new();
    for (article, foyer, montant, emise, autre) in lignes {
        let e = out.entry((article, foyer)).or_default();
        e.0 += montant;
        e.1 |= emise;
        e.2 |= autre;
    }
    Ok(out)
}

/// Écarts d'un élève, à partir d'un calcul qui ne pose rien (l'appelant annule la transaction ou le point de reprise).
async fn ecarts_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Uuid,
) -> Result<Vec<(Uuid, Uuid, i64, i64, bool)>, EntDbError> {
    let factures = facture_par_article(conn, etab, annee, eleve).await?;
    if !factures.values().any(|v| v.1) {
        return Ok(Vec::new());
    }
    let depuis = depuis_pour_facturer(conn, etab, annee, eleve).await?;
    let mut sp = conn.begin().await.map_err(db)?;
    let attendues = crate::finances::lignes_annuelles(
        &mut sp,
        etab,
        annee,
        eleve,
        depuis,
        None,
        &format!("annuel:{annee}"),
    )
    .await?;
    sp.rollback().await.map_err(db)?;
    let Ok(attendues) = attendues else {
        return Ok(Vec::new());
    };
    let mut voulu: BTreeMap<(Uuid, Uuid), i64> = BTreeMap::new();
    for l in attendues {
        if let Some(a) = l.article_id {
            *voulu.entry((a, l.foyer_id)).or_default() += l.unitaire * i64::from(l.quantite);
        }
    }
    Ok(factures
        .into_iter()
        .filter(|(_, v)| v.1)
        .filter_map(|((article, foyer), (facture, _, autre))| {
            let attendu = voulu.get(&(article, foyer)).copied().unwrap_or(0);
            (attendu != facture).then_some((article, foyer, facture, attendu, autre))
        })
        .collect())
}

impl PgEnt {
    /// Le tarif retenu pour chaque article d'un élève, aujourd'hui, avec la raison.
    pub async fn tarifs_retenus_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
        eleve: Uuid,
    ) -> Result<Vec<TarifRetenuDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        let fiche = crate::finances::eleve_facturable(&mut tx, etab, eleve)
            .await?
            .ok_or_else(introuvable)?;
        let p = params_tx(&mut tx, etab).await?;
        let cal = p
            .calendrier(annee)
            .ok_or_else(|| invalide("année scolaire invalide"))?;
        let (an, mois) = cal.mois(0);
        let debut = chrono::NaiveDate::from_ymd_opt(an, mois, 1).expect("date valide");
        let jour = aujourd_hui().max(debut);
        let regime = calcul::regime_normalise(Some(&fiche.regime));
        // Critères propres à l'élève, avec leur nom pour l'expliquer.
        let lignes = sqlx::query(&format!(
            "SELECT t.id, t.article_id, t.niveau, t.regime, t.qf_min_centimes, t.qf_max_centimes, t.montant_annuel_centimes,
                    (CASE WHEN t.classe_id IS NULL THEN 0 ELSE 8 END + CASE WHEN t.mef_id IS NULL THEN 0 ELSE 4 END
                     + CASE WHEN t.statut_apprenant IS NULL THEN 0 ELSE 2 END + CASE WHEN t.site_id IS NULL THEN 0 ELSE 1 END)::INT AS precision,
                    concat_ws(', ',
                      CASE WHEN t.classe_id IS NOT NULL THEN 'classe ' || c.libelle END,
                      CASE WHEN t.mef_id IS NOT NULL THEN 'sa formation' END,
                      CASE WHEN t.site_id IS NOT NULL THEN 'son site' END,
                      CASE t.statut_apprenant WHEN 'apprenti' THEN 'apprentis' WHEN 'scolaire' THEN 'statut scolaire' END,
                      CASE WHEN t.niveau IS NOT NULL THEN 'niveau ' || t.niveau END,
                      CASE t.regime WHEN 'externe' THEN 'régime externe' WHEN 'demi_pension' THEN 'régime demi-pension'
                                    WHEN 'interne' THEN 'régime interne' END,
                      CASE WHEN t.qf_min_centimes IS NOT NULL OR t.qf_max_centimes IS NOT NULL THEN 'son quotient familial' END
                    ) AS criteres
               FROM ent_fin_tarif t
               JOIN ent_fin_article a ON a.id = t.article_id AND a.etablissement_id = t.etablissement_id AND a.actif
                                    AND a.unite IS DISTINCT FROM 'repas'
               JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = $3
               LEFT JOIN ent_classe c ON c.id = e.classe_id AND c.etablissement_id = e.etablissement_id
              WHERE t.etablissement_id = $1 AND t.annee_scolaire = $2 AND t.actif
                AND (t.classe_id IS NULL OR t.classe_id = e.classe_id)
                AND (t.mef_id IS NULL OR t.mef_id = c.mef_id)
                AND (t.site_id IS NULL OR t.site_id = c.site_id)
                AND (t.statut_apprenant IS NULL OR t.statut_apprenant = CASE WHEN EXISTS (
                       SELECT 1 FROM ent_apprentissage_contrat k WHERE k.etablissement_id = e.etablissement_id
                          AND k.eleve_id = e.id AND k.fin >= $4
                          AND k.etat IN ('signe', 'transmis_opco', 'depose', 'en_cours')) THEN 'apprenti' ELSE 'scolaire' END)
                AND {}",
            crate::finances::sql_tarif_applicable("$4")
        ))
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut criteres: HashMap<Uuid, String> = HashMap::new();
        let mut candidats = Vec::new();
        for r in &lignes {
            let id: Uuid = r.get("id");
            criteres.insert(id, r.get("criteres"));
            candidats.push(TarifCandidat {
                id,
                article_id: r.get("article_id"),
                niveau: r.get("niveau"),
                regime: r.get("regime"),
                precision: r.get::<i32, _>("precision") as u8,
                qf_min: r.get("qf_min_centimes"),
                qf_max: r.get("qf_max_centimes"),
                montant_annuel: r.get("montant_annuel_centimes"),
            });
        }
        let qf: Option<i64> = sqlx::query_scalar(
            "SELECT q.quotient_centimes FROM ent_eleve_lien l
               JOIN ent_foyer_quotient q ON q.etablissement_id = l.etablissement_id
                    AND q.foyer_id = ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AND q.annee_scolaire = $3
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.est_payeur AND l.suspendu_le IS NULL
              ORDER BY q.quotient_centimes LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let forces: Vec<(Uuid, Uuid, i64, String)> = sqlx::query_as(
            "SELECT id, article_id, montant_annuel_centimes, motif FROM ent_fin_tarif_force
              WHERE etablissement_id = $1 AND annee_scolaire = $2 AND eleve_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let articles: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, libelle, categorie FROM ent_fin_article WHERE etablissement_id = $1 AND actif ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let out = articles
            .into_iter()
            .filter_map(|(article_id, article, categorie)| {
                let force = forces.iter().find(|f| f.1 == article_id);
                let du = calcul::categorie_due(&categorie, &regime);
                if let Some(f) = force {
                    return Some(TarifRetenuDto {
                        article_id,
                        article,
                        montant_annuel_centimes: Some(f.2),
                        // Un tarif corrigé sur un article que le régime n'appelle pas ne sera pas facturé : le dire.
                        raison: if du {
                            format!("Corrigé à la main : {}", f.3)
                        } else {
                            format!("Corrigé à la main : {} (non facturé : le régime de l'élève n'appelle pas cet article)", f.3)
                        },
                        forcage_id: Some(f.0),
                    });
                }
                if !du {
                    return None;
                }
                let t = calcul::choisir_tarif(&candidats, article_id, fiche.niveau.as_deref(), &regime, qf);
                let raison = match t.map(|t| criteres.get(&t.id).map(String::as_str).unwrap_or("")) {
                    None => "Aucun tarif de la grille ne convient".to_string(),
                    Some("") => "Tarif commun à tous les élèves".to_string(),
                    Some(c) => format!("Tarif le plus précis pour : {c}"),
                };
                Some(TarifRetenuDto {
                    article_id,
                    article,
                    montant_annuel_centimes: t.map(|t| t.montant_annuel),
                    raison,
                    forcage_id: None,
                })
            })
            .collect();
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Remplace le tarif d'un élève pour un article (une correction antérieure est close) et recalcule les brouillons.
    pub async fn forcer_tarif_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &TarifForceBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReductions)
            .await?;
        self.exiger_pas_de_conflit(etab, actor, role, b.eleve_id)
            .await?;
        annee_valide(&b.annee_scolaire)?;
        if !(1..=100_000_000).contains(&b.montant_annuel_centimes) {
            return Err(invalide(
                "montant hors limites (pour la gratuité, accordez un geste de 100 %)",
            ));
        }
        let motif = texte(&b.motif, 300, "motif obligatoire (3 à 300 caractères)")?;
        if motif.chars().count() < 3 {
            return Err(invalide("motif obligatoire (3 à 300 caractères)"));
        }
        let direction = self
            .a_action_etablissement(etab, actor, role, Action::FacturationVoter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        crate::finances::eleve_facturable(&mut tx, etab, b.eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        let _: (i32,) =
            sqlx::query_as("SELECT 1 FROM ent_fin_article WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(b.article_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        sqlx::query(
            "UPDATE ent_fin_tarif_force SET retire_le = now(), retire_par = $5
              WHERE etablissement_id = $1 AND annee_scolaire = $2 AND eleve_id = $3 AND article_id = $4 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(&b.annee_scolaire)
        .bind(b.eleve_id)
        .bind(b.article_id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_tarif_force (id, etablissement_id, annee_scolaire, eleve_id, article_id,
                    montant_annuel_centimes, motif, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.annee_scolaire)
        .bind(b.eleve_id)
        .bind(b.article_id)
        .bind(b.montant_annuel_centimes)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if !direction {
            let baisse =
                baisse_de_l_eleve(&mut tx, etab, &b.annee_scolaire, b.eleve_id, actor).await?;
            // La transaction abandonnée ne laisse rien de la correction refusée.
            exiger_sous_le_seuil(&mut tx, etab, baisse).await?;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "tarif.forcer",
                "tarif",
            )
            .objet(id)
            .montant(b.montant_annuel_centimes)
            .motif(&motif),
        )
        .await?;
        crate::finances_auto::rafraichir_brouillons(&mut tx, etab, &b.annee_scolaire, Some(actor))
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Revient au tarif de la grille.
    pub async fn retirer_forcage_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReductions)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (annee,): (String,) = sqlx::query_as(
            "UPDATE ent_fin_tarif_force SET retire_le = now(), retire_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL RETURNING annee_scolaire",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "tarif.forcage_retirer",
                "tarif",
            )
            .objet(id),
        )
        .await?;
        crate::finances_auto::rafraichir_brouillons(&mut tx, etab, &annee, Some(actor)).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Élèves déjà facturés dont les tarifs d'aujourd'hui donneraient un autre montant. Rien n'est écrit.
    pub async fn ecarts_facturation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<EcartDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        let eleves: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT e.id, btrim(e.prenom || ' ' || e.nom) FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status IN ('actif', 'preinscrit') AND EXISTS (
                    SELECT 1 FROM ent_fac_ligne l
                      JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                     WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND f.annee_scolaire = $2
                       AND f.statut NOT IN ('brouillon', 'annulee'))
              ORDER BY e.nom, e.prenom LIMIT 5000",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let articles: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, libelle FROM ent_fin_article WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let foyers: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(&format!(
            "SELECT fo.id, {SQL_NOM_FOYER} FROM ent_foyer fo WHERE fo.etablissement_id = $1"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let brouillons: Vec<String> = sqlx::query_scalar(
            "SELECT l.source_cle FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
              WHERE l.etablissement_id = $1 AND f.statut = 'brouillon' AND l.source_cle LIKE 'regul:' || $2 || ':%'",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (eleve, nom) in eleves {
            for (article, foyer, facture, attendu, a_la_main) in
                ecarts_eleve(&mut tx, etab, annee, eleve).await?
            {
                out.push(EcartDto {
                    eleve_id: eleve,
                    eleve: nom.clone(),
                    article_id: article,
                    article: articles.get(&article).cloned().unwrap_or_default(),
                    foyer_id: foyer,
                    foyer: foyers.get(&foyer).cloned().unwrap_or_default(),
                    facture_centimes: facture,
                    attendu_centimes: attendu,
                    ecart_centimes: attendu - facture,
                    a_la_main,
                    prepare: {
                        let prefixe = format!("regul:{annee}:{eleve}:{article}:{foyer}:");
                        brouillons.iter().any(|c| c.starts_with(&prefixe))
                    },
                });
            }
        }
        // Le calcul peut ouvrir des tâches de payeur : la consultation n'écrit rien.
        tx.rollback().await.map_err(db)?;
        Ok(out)
    }

    /// Prépare les compléments et avoirs choisis, **en brouillon**. Le montant est recalculé ici.
    pub async fn preparer_regularisations_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RegularisationsBody,
    ) -> Result<i64, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        annee_valide(&b.annee_scolaire)?;
        if b.ecarts.is_empty() || b.ecarts.len() > 500 {
            return Err(invalide("entre 1 et 500 régularisations"));
        }
        let annee = b.annee_scolaire.as_str();
        let mut tx = self.fin_tx(etab).await?;
        let mut faites = 0;
        for c in &b.ecarts {
            crate::finances::eleve_facturable(&mut tx, etab, c.eleve_id)
                .await?
                .ok_or_else(introuvable)?;
            verrou_foyer(&mut tx, etab, c.foyer_id).await?;
            let trouve = ecarts_eleve(&mut tx, etab, annee, c.eleve_id)
                .await?
                .into_iter()
                .find(|e| e.0 == c.article_id && e.1 == c.foyer_id);
            let Some((_, _, facture, attendu, a_la_main)) = trouve else {
                return Err(conflit(
                    "la liste a changé : relancez la recherche des écarts",
                ));
            };
            if a_la_main {
                return Err(conflit(
                    "cet article porte déjà une autre régularisation : à calculer à la main",
                ));
            }
            let prefixe = format!(
                "regul:{annee}:{}:{}:{}",
                c.eleve_id, c.article_id, c.foyer_id
            );
            crate::finances_auto::retirer_lignes_brouillon(
                &mut tx,
                etab,
                &format!("{prefixe}:%"),
                Some(c.eleve_id),
                Some(c.foyer_id),
            )
            .await?;
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_fac_ligne WHERE etablissement_id = $1 AND source_cle LIKE $2",
            )
            .bind(etab)
            .bind(format!("{prefixe}:%"))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let (article, nom, categorie): (String, String, String) = sqlx::query_as(
                "SELECT a.libelle, btrim(e.prenom || ' ' || e.nom), a.categorie FROM ent_fin_article a, ent_eleve e
                  WHERE a.etablissement_id = $1 AND a.id = $2 AND e.etablissement_id = $1 AND e.id = $3",
            )
            .bind(etab)
            .bind(c.article_id)
            .bind(c.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let libelle = format!("Régularisation de tarif — {article} — {nom} ({annee})");
            let ecart = attendu - facture;
            let cle = format!("{prefixe}:{}", n + 1);
            if ecart > 0 {
                crate::finances::inserer_lignes(
                    &mut tx,
                    etab,
                    Some(annee),
                    "evenement",
                    &format!("Complément {annee}"),
                    vec![LigneAFacturer {
                        foyer_id: c.foyer_id,
                        eleve_id: Some(c.eleve_id),
                        article_id: Some(c.article_id),
                        categorie,
                        libelle,
                        quantite: 1,
                        unitaire: ecart,
                        source_cle: cle,
                        periode: None,
                    }],
                    Some(actor),
                    Causalite::default(),
                )
                .await?;
            } else {
                let origines: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT l.id FROM ent_fac_ligne l
                       JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                      WHERE l.etablissement_id = $1 AND f.foyer_id = $2 AND f.annee_scolaire = $3 AND f.type_piece = 'facture'
                        AND f.statut NOT IN ('brouillon', 'annulee') AND l.eleve_id = $4 AND l.article_id = $5
                        AND l.montant_unitaire_centimes > 0
                      ORDER BY l.periode_debut DESC NULLS LAST, l.id",
                )
                .bind(etab)
                .bind(c.foyer_id)
                .bind(annee)
                .bind(c.eleve_id)
                .bind(c.article_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let existantes: HashMap<Uuid, LigneExistante> =
                    crate::finances::lignes_existantes(&mut tx, etab, &origines)
                        .await?
                        .into_iter()
                        .map(|l| (l.id, l))
                        .collect();
                let mut reste = -ecart;
                let mut avoirs: Vec<AvoirAFaire> = Vec::new();
                for id in &origines {
                    let Some(o) = existantes.get(id) else {
                        continue;
                    };
                    let part = reste.min(o.total - o.deja_credite);
                    if part <= 0 {
                        continue;
                    }
                    reste -= part;
                    avoirs.push(AvoirAFaire {
                        origine: o.clone(),
                        eleve_id: Some(c.eleve_id),
                        credit: part,
                        libelle: libelle.clone(),
                        source_cle: if avoirs.is_empty() {
                            cle.clone()
                        } else {
                            format!("{cle}:{}", avoirs.len() + 1)
                        },
                        periode: None,
                    });
                    if reste == 0 {
                        break;
                    }
                }
                if reste != 0 {
                    return Err(conflit(
                        "le montant à rendre dépasse ce qui reste facturé : à calculer à la main",
                    ));
                }
                crate::finances::inserer_avoirs(
                    &mut tx,
                    etab,
                    Some(annee),
                    &libelle,
                    avoirs,
                    Some(actor),
                    Causalite::default(),
                )
                .await?;
            }
            faites += 1;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "tarifs.regulariser",
                "facture",
            )
            .detail(&format!("{faites} régularisations en brouillon")),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(faites)
    }

    /// Foyers et état de leur accord, pour le service.
    pub async fn accords_credit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AccordCreditDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let demande = accord_demande(&mut tx, etab).await?;
        let lignes: Vec<(Uuid, String)> = sqlx::query_as(&format!(
            "SELECT fo.id, {SQL_NOM_FOYER} FROM ent_fin_credit_accord a
               JOIN ent_foyer fo ON fo.etablissement_id = a.etablissement_id AND fo.id = a.foyer_id
              WHERE a.etablissement_id = $1 ORDER BY 2 LIMIT 5000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(foyer_id, foyer)| AccordCreditDto {
                foyer_id,
                foyer,
                donne: true,
                demande,
            })
            .collect())
    }

    /// Le service note l'accord reçu d'un foyer (ou son retrait).
    pub async fn noter_accord_credit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AccordCreditBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let _: (i32,) =
            sqlx::query_as("SELECT 1 FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(b.foyer_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        poser_accord(&mut tx, etab, b.foyer_id, actor, b.donne, true).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "credits.accord",
                "foyer",
            )
            .foyer(b.foyer_id)
            .detail(if b.donne {
                "accord noté"
            } else {
                "accord retiré"
            }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Accord des foyers dont l'utilisateur est payeur.
    pub async fn mes_accords_credit(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<AccordCreditDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let demande = accord_demande(&mut tx, etab).await?;
        let foyers = foyers_payeurs(&mut tx, etab, user).await?;
        let lignes: Vec<(Uuid, String, bool)> = sqlx::query_as(&format!(
            "SELECT fo.id, {SQL_NOM_FOYER}, EXISTS (SELECT 1 FROM ent_fin_credit_accord a
                     WHERE a.etablissement_id = fo.etablissement_id AND a.foyer_id = fo.id)
               FROM ent_foyer fo WHERE fo.etablissement_id = $1 AND fo.id = ANY($2) ORDER BY 2"
        ))
        .bind(etab)
        .bind(&foyers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(foyer_id, foyer, donne)| AccordCreditDto {
                foyer_id,
                foyer,
                donne,
                demande,
            })
            .collect())
    }

    /// Un payeur donne ou retire l'accord de son foyer.
    pub async fn donner_mon_accord_credit(
        &self,
        etab: Uuid,
        user: Uuid,
        b: &AccordCreditBody,
    ) -> Result<(), EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        if !foyers_payeurs(&mut tx, etab, user)
            .await?
            .contains(&b.foyer_id)
        {
            return Err(introuvable());
        }
        poser_accord(&mut tx, etab, b.foyer_id, user, b.donne, false).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(user),
                "payeur",
                Chemin::Finances,
                "credits.accord",
                "foyer",
            )
            .foyer(b.foyer_id)
            .detail(if b.donne {
                "accord donné"
            } else {
                "accord retiré"
            }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

pub(crate) async fn foyers_payeurs(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT foyer_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND user_id = $2 AND NOT ancien
          UNION SELECT foyer_id FROM ent_eleve_lien_finances WHERE etablissement_id = $1 AND user_id = $2 AND payeur",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn poser_accord(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    auteur: Uuid,
    donne: bool,
    par_le_service: bool,
) -> Result<(), EntDbError> {
    let sql = if donne {
        "INSERT INTO ent_fin_credit_accord (etablissement_id, foyer_id, donne_par, par_le_service)
         VALUES ($1, $2, $3, $4) ON CONFLICT (etablissement_id, foyer_id) DO NOTHING"
    } else {
        "DELETE FROM ent_fin_credit_accord WHERE etablissement_id = $1 AND foyer_id = $2
            AND $3::uuid IS NOT NULL AND $4::boolean IS NOT NULL"
    };
    sqlx::query(sql)
        .bind(etab)
        .bind(foyer)
        .bind(auteur)
        .bind(par_le_service)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}
