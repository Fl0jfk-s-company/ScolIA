//! Socle 47 (pilotage), lot PI3 : **calcul**, valeurs de cellules, **porte unique de lecture** et figement (`47_PILOTAGE.md` §8.1, §24 ; R-PI4,
//! R-PI5, R-PI8, R-PI18). Les ports des socles (PI4) fournissent des cellules de comptage **sans identifiant de personne** ; ce module
//! applique les règles du secret statistique à l'écriture (état de diffusion stocké), les revérifie à la lecture (un seuil k relevé joue
//! aussitôt) et ne rend **jamais** la valeur ni l'effectif d'une cellule masquée.
//!
//! * `pilotage_ecrire_calcul` : appelé par le worker de calcul (système) ; idempotent par (indicateur, version, période, modalités).
//! * `pilotage_valeur` : **seule** fonction qui lit `pil_valeur` (test d'architecture `aucune_autre_lecture_de_pil_valeur`).
//! * `pilotage_instantane_figer` : copie en lignes, sans valeur pour les cellules masquées, jamais modifiée ensuite.
//!
//! La consultation n'est pas encore journalisée (journal du copilote en PI0, journal des tableaux en PI2).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::pilotage::{
    self, Cellule, Diffusion, ErreurPilotage, Finesse, Regles, Sensibilite, TauxAffiche,
};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Une cellule calculée par un port : des comptages, jamais une personne.
#[derive(Debug, Clone, PartialEq)]
pub struct CelluleCalculee {
    pub modalite_1: Option<Uuid>,
    pub modalite_2: Option<Uuid>,
    pub numerateur: f64,
    pub denominateur: Option<f64>,
    pub effectif_base: i64,
    pub effectif_complement: Option<i64>,
    /// La source est incomplète (R-PI8) : la valeur est rendue « incomplet », jamais lissée.
    pub incomplet: bool,
    pub fiabilite_pct: Option<i16>,
}

/// Ce que la porte unique rend : les nombres n'existent que si la cellule est publiable.
#[derive(Debug, Clone, PartialEq)]
pub struct ValeurDiffusee {
    pub modalite_1: Option<Uuid>,
    pub modalite_2: Option<Uuid>,
    pub diffusion: Diffusion,
    pub numerateur: Option<f64>,
    pub denominateur: Option<f64>,
    pub effectif_base: Option<i64>,
    pub taux: Option<TauxAffiche>,
    pub fiabilite_pct: Option<i16>,
    /// Date du calcul (R-PI7 : toute valeur affiche sa date).
    pub calcule_le: DateTime<Utc>,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur(e: ErreurPilotage) -> EntDbError {
    match e {
        ErreurPilotage::SeuilBaisse => {
            refus("le seuil ne peut pas être inférieur à celui de l'indicateur")
        }
        ErreurPilotage::SeuilInvalide => refus("le seuil minimal est de 5"),
        ErreurPilotage::AxeInterdit => refus("cet axe n'est jamais permis"),
        ErreurPilotage::TropDAxes => refus("au plus deux axes se croisent"),
        ErreurPilotage::CroisementInterdit => {
            refus("ce croisement est interdit pour cet indicateur")
        }
        ErreurPilotage::PeriodeTropFine => {
            refus("période plus fine que celle permise pour cet indicateur")
        }
        ErreurPilotage::ReserveAuService => refus("indicateur réservé au service concerné"),
    }
}

/// Règle 4 du §8.1 pour un total publié à côté de cellules à un seul axe : la somme des cellules cachées doit atteindre `k`. Tant qu'une
/// cellule est masquée et que la somme cachée reste sous `k` (ou qu'une seule cellule est cachée), la plus petite cellule encore publiable
/// est masquée à son tour ; s'il n'en reste aucune, le total l'est lui-même. Sans effet hors de ce cas (axes croisés : grille du lot).
fn masquer_par_soustraction(cellules: &[CelluleCalculee], d: &mut [Diffusion], k: i64) {
    let Some(total) = cellules
        .iter()
        .position(|c| c.modalite_1.is_none() && c.modalite_2.is_none())
    else {
        return;
    };
    if cellules.iter().any(|c| c.modalite_2.is_some()) || d[total] != Diffusion::Publiable {
        return;
    }
    let mut cachees: Vec<usize> = (0..cellules.len())
        .filter(|i| *i != total && d[*i].masquee())
        .collect();
    if cachees.is_empty() {
        return;
    }
    loop {
        let somme: i64 = cachees.iter().map(|i| cellules[*i].effectif_base).sum();
        if cachees.len() >= 2 && somme >= k {
            return;
        }
        let petite = (0..cellules.len())
            .filter(|i| *i != total && d[*i] == Diffusion::Publiable)
            .min_by_key(|i| cellules[*i].effectif_base);
        match petite {
            Some(i) => {
                d[i] = Diffusion::MasqueSecondaire;
                cachees.push(i);
            }
            None => {
                d[total] = Diffusion::MasqueSecondaire;
                return;
            }
        }
    }
}

/// Masquage secondaire d'un jeu de cellules dont le primaire est déjà posé dans `d` : grille à deux axes, puis soustraction du total.
/// Sert à l'écriture **et à la lecture** : un seuil relevé depuis le calcul masque de nouvelles cellules, qui doivent être protégées aussi.
fn masquer_secondairement(cellules: &[CelluleCalculee], d: &mut [Diffusion], k: i64) {
    if cellules.iter().any(|c| c.modalite_2.is_some()) {
        let lignes: Vec<Option<Uuid>> = cellules
            .iter()
            .map(|c| c.modalite_1)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let colonnes: Vec<Option<Uuid>> = cellules
            .iter()
            .map(|c| c.modalite_2)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut grille = vec![vec![Diffusion::SansObjet; colonnes.len()]; lignes.len()];
        let mut eff = vec![vec![0i64; colonnes.len()]; lignes.len()];
        let place = |c: &CelluleCalculee| {
            (
                lignes
                    .iter()
                    .position(|x| *x == c.modalite_1)
                    .expect("ligne"),
                colonnes
                    .iter()
                    .position(|x| *x == c.modalite_2)
                    .expect("colonne"),
            )
        };
        for (c, di) in cellules.iter().zip(d.iter()) {
            let (i, j) = place(c);
            grille[i][j] = *di;
            eff[i][j] = c.effectif_base;
        }
        let protegee = masquer(&mut grille, &eff);
        for (c, di) in cellules.iter().zip(d.iter_mut()) {
            let (i, j) = place(c);
            *di = grille[i][j];
        }
        if !protegee {
            // Une ligne ou colonne ne peut pas être protégée : toutes ses cases publiables sont masquées.
            for di in d.iter_mut().filter(|x| **x == Diffusion::Publiable) {
                *di = Diffusion::MasqueSecondaire;
            }
        }
    }
    // Le total d'établissement n'est jamais la différence d'une cellule masquée : si un niveau est masqué, assez d'autres cellules le sont
    // pour que les cellules cachées pèsent au moins k personnes, sinon le total l'est aussi (règle 4 du §8.1, par soustraction).
    masquer_par_soustraction(cellules, d, k);
}

/// Revérifie un jeu **complet** de cellules stockées (un indicateur, une période) avec le seuil actuel : primaire puis secondaire sur tout le
/// jeu. Un masque stocké ne se lève jamais.
fn diffuser_tout(lignes: Vec<LigneValeur>, regles: Regles, unite: &str) -> Vec<ValeurDiffusee> {
    let cellules: Vec<CelluleCalculee> = lignes
        .iter()
        .map(|l| CelluleCalculee {
            modalite_1: l.modalite_1_id,
            modalite_2: l.modalite_2_id,
            numerateur: l.numerateur,
            denominateur: l.denominateur,
            effectif_base: i64::from(l.effectif_base),
            effectif_complement: l.effectif_complement.map(i64::from),
            incomplet: diffusion_depuis(&l.diffusion) == Diffusion::Incomplet,
            fiabilite_pct: l.fiabilite_pct,
        })
        .collect();
    let mut d: Vec<Diffusion> = lignes
        .iter()
        .zip(&cellules)
        .map(|(l, c)| match diffusion_depuis(&l.diffusion) {
            Diffusion::Publiable => pilotage::diffusion_primaire(
                Cellule {
                    effectif_base: c.effectif_base,
                    effectif_complement: c.effectif_complement,
                    incomplet: c.incomplet,
                },
                regles,
            ),
            stockee => stockee,
        })
        .collect();
    masquer_secondairement(&cellules, &mut d, regles.k);
    lignes
        .into_iter()
        .zip(d)
        .map(|(l, di)| diffuser(l, di, unite))
        .collect()
}

fn texte_diffusion(d: Diffusion) -> &'static str {
    match d {
        Diffusion::Publiable => "publiable",
        Diffusion::MasquePrimaire => "masque_primaire",
        Diffusion::MasqueSecondaire => "masque_secondaire",
        Diffusion::SansObjet => "sans_objet",
        Diffusion::Incomplet => "incomplet",
    }
}

fn diffusion_depuis(t: &str) -> Diffusion {
    match t {
        "publiable" => Diffusion::Publiable,
        "masque_primaire" => Diffusion::MasquePrimaire,
        "masque_secondaire" => Diffusion::MasqueSecondaire,
        "sans_objet" => Diffusion::SansObjet,
        // Valeur inconnue : le plus prudent.
        "incomplet" => Diffusion::Incomplet,
        _ => Diffusion::MasquePrimaire,
    }
}

#[derive(sqlx::FromRow)]
struct Contexte {
    version_id: Uuid,
    sensibilite: String,
    unite: String,
    periode_min: String,
    k_defaut: i16,
    complement: bool,
    k_etab: Option<i16>,
    masque: Option<bool>,
    lecteurs_action: String,
}

async fn contexte(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    code: &str,
) -> Result<Contexte, EntDbError> {
    sqlx::query_as(
        "SELECT v.id AS version_id, i.sensibilite, i.unite, v.periode_min, v.k_defaut, v.complement, p.k AS k_etab, p.masque, i.lecteurs_action \
           FROM ref_pil_indicateur i \
           JOIN ref_pil_indicateur_version v ON v.indicateur_code = i.code \
                AND v.version = (SELECT max(version) FROM ref_pil_indicateur_version WHERE indicateur_code = i.code) \
           LEFT JOIN pil_parametre_indicateur p ON p.etablissement_id = $1 AND p.indicateur_code = i.code \
          WHERE i.code = $2",
    )
    .bind(etab)
    .bind(code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

fn regles(c: &Contexte) -> Result<Regles, EntDbError> {
    let sens = Sensibilite::depuis(&c.sensibilite).ok_or_else(introuvable)?;
    let k = pilotage::k_applique(i64::from(c.k_defaut), sens, c.k_etab.map(i64::from))
        .map_err(erreur)?;
    Ok(Regles {
        k,
        complement: c.complement,
    })
}

impl PgEnt {
    /// Écrit le calcul d'un indicateur sur une période (appelé par le worker, jamais par un utilisateur). Applique le seuil primaire et le
    /// complément à chaque cellule, puis le masquage secondaire quand les cellules forment un tableau à deux axes, et **stocke l'état de
    /// diffusion**. Idempotent : une cellule déjà calculée est remplacée. Retire la période de la file « à recalculer ».
    pub async fn pilotage_ecrire_calcul(
        &self,
        etab: Uuid,
        code: &str,
        periode: Uuid,
        declencheur: &str,
        cellules: &[CelluleCalculee],
    ) -> Result<Uuid, EntDbError> {
        if !["nuit", "evenement", "demande", "figement", "restauration"].contains(&declencheur) {
            return Err(refus("déclencheur inconnu"));
        }
        if cellules.is_empty() || cellules.len() > 5000 {
            return Err(refus("un calcul compte de 1 à 5000 cellules"));
        }
        if cellules.iter().any(|c| {
            c.effectif_base < 0
                || c.effectif_complement.is_some_and(|n| n < 0)
                || !c.numerateur.is_finite()
        }) {
            return Err(refus("effectif ou valeur invalide"));
        }
        let mut vus = std::collections::HashSet::new();
        if !cellules
            .iter()
            .all(|c| vus.insert((c.modalite_1, c.modalite_2)))
        {
            return Err(refus("une cellule n'est calculée qu'une fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ctx = contexte(&mut tx, etab, code).await?;
        let sens = Sensibilite::depuis(&ctx.sensibilite).ok_or_else(introuvable)?;
        if sens == Sensibilite::S2 {
            return Err(erreur(ErreurPilotage::ReserveAuService));
        }
        let regles = regles(&ctx)?;
        let (nature,): (String,) = sqlx::query_as(
            "SELECT nature FROM pil_periode WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let entier = cellules
            .iter()
            .all(|c| c.modalite_1.is_none() && c.modalite_2.is_none());
        let minimale = Finesse::depuis(&ctx.periode_min).ok_or_else(introuvable)?;
        pilotage::periode_permise(
            Finesse::depuis(&nature).ok_or_else(introuvable)?,
            minimale,
            entier,
        )
        .map_err(erreur)?;

        // Seuil primaire et complément, puis masquage secondaire (le même qu'à la lecture).
        let mut d: Vec<Diffusion> = cellules
            .iter()
            .map(|c| {
                pilotage::diffusion_primaire(
                    Cellule {
                        effectif_base: c.effectif_base,
                        effectif_complement: c.effectif_complement,
                        incomplet: c.incomplet,
                    },
                    regles,
                )
            })
            .collect();
        masquer_secondairement(cellules, &mut d, regles.k);

        // Un seul calcul à la fois par (indicateur, période) : pas d'écritures croisées ni d'interblocage.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended($1 || ':' || $2 || ':' || $3, 0))",
        )
        .bind(etab.to_string())
        .bind(code)
        .bind(periode.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let calcul = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO pil_calcul (id, etablissement_id, indicateur_version_id, periode_id, declencheur, etat, fin) \
             VALUES ($1,$2,$3,$4,$5,'fait', now())",
        )
        .bind(calcul)
        .bind(etab)
        .bind(ctx.version_id)
        .bind(periode)
        .bind(declencheur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (c, di) in cellules.iter().zip(&d) {
            sqlx::query(
                "INSERT INTO pil_valeur (id, etablissement_id, calcul_id, indicateur_version_id, periode_id, modalite_1_id, modalite_2_id, \
                    numerateur, denominateur, effectif_base, effectif_complement, diffusion, fiabilite_pct) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8::float8::numeric,$9::float8::numeric,$10,$11,$12,$13) \
                 ON CONFLICT (etablissement_id, indicateur_version_id, periode_id, \
                    COALESCE(modalite_1_id, '00000000-0000-0000-0000-000000000000'::uuid), COALESCE(modalite_2_id, '00000000-0000-0000-0000-000000000000'::uuid)) \
                 DO UPDATE SET calcul_id = EXCLUDED.calcul_id, numerateur = EXCLUDED.numerateur, denominateur = EXCLUDED.denominateur, \
                    effectif_base = EXCLUDED.effectif_base, effectif_complement = EXCLUDED.effectif_complement, \
                    diffusion = EXCLUDED.diffusion, fiabilite_pct = EXCLUDED.fiabilite_pct, cree_le = now()",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(calcul)
            .bind(ctx.version_id)
            .bind(periode)
            .bind(c.modalite_1)
            .bind(c.modalite_2)
            .bind(c.numerateur)
            .bind(c.denominateur)
            .bind(c.effectif_base as i32)
            .bind(c.effectif_complement.map(|n| n as i32))
            .bind(texte_diffusion(*di))
            .bind(c.fiabilite_pct)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(x) if x.code().as_deref() == Some("23503") => introuvable(),
                _ => db(e),
            })?;
        }
        // Les ports rendent leur périmètre complet : une cellule absente du nouveau calcul (niveau vidé) est retirée, jamais conservée périmée.
        sqlx::query("DELETE FROM pil_valeur WHERE etablissement_id = $1 AND indicateur_version_id = $2 AND periode_id = $3 AND calcul_id <> $4")
            .bind(etab)
            .bind(ctx.version_id)
            .bind(periode)
            .bind(calcul)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("DELETE FROM pil_a_recalculer WHERE etablissement_id = $1 AND indicateur_code = $2 AND periode_id = $3")
            .bind(etab)
            .bind(code)
            .bind(periode)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(calcul)
    }

    /// Marque une (indicateur, période) à recalculer (consommateur d'événements, §24.2). Idempotent.
    pub async fn pilotage_marquer_a_recalculer(
        &self,
        etab: Uuid,
        code: &str,
        periode: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO pil_a_recalculer (etablissement_id, indicateur_code, periode_id) VALUES ($1,$2,$3) \
             ON CONFLICT (etablissement_id, indicateur_code, periode_id) DO NOTHING",
        )
        .bind(etab)
        .bind(code)
        .bind(periode)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(x) if x.code().as_deref() == Some("23503") => introuvable(),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// File « à recalculer » de l'établissement (le worker la traite par lots).
    pub async fn pilotage_a_recalculer(
        &self,
        etab: Uuid,
        limite: i64,
    ) -> Result<Vec<(String, Uuid)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT indicateur_code, periode_id FROM pil_a_recalculer WHERE etablissement_id = $1 ORDER BY marque_le LIMIT $2")
            .bind(etab)
            .bind(limite.clamp(1, 1000))
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// **Porte unique** de lecture des valeurs (R-PI4). Droit `pilotage.lire` ; un indicateur masqué par l'établissement est introuvable. L'état
    /// stocké est revérifié avec le seuil **actuel** : un k relevé depuis le calcul masque aussitôt. Aucune valeur ni aucun effectif pour une
    /// cellule masquée, incomplète ou sans objet.
    pub async fn pilotage_valeur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        periode: Uuid,
    ) -> Result<Vec<ValeurDiffusee>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ctx = contexte(&mut tx, etab, code).await?;
        if ctx.masque == Some(true) {
            return Err(introuvable());
        }
        // La transaction est rendue avant la vérification des droits, qui prend sa propre connexion : jamais deux à la fois.
        drop(tx);
        if !self
            .pilotage_peut_lire(etab, acteur, role, &ctx.lecteurs_action)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let regles = regles(&ctx)?;
        let lignes: Vec<LigneValeur> = sqlx::query_as(
            "SELECT v.modalite_1_id, v.modalite_2_id, v.numerateur::float8 AS numerateur, v.denominateur::float8 AS denominateur, \
                    v.effectif_base, v.effectif_complement, v.diffusion, v.fiabilite_pct, c.fin AS calcule_le \
               FROM pil_valeur v JOIN pil_calcul c ON c.etablissement_id = v.etablissement_id AND c.id = v.calcul_id \
              WHERE v.etablissement_id = $1 AND v.indicateur_version_id = $2 AND v.periode_id = $3 \
              ORDER BY v.modalite_1_id NULLS FIRST, v.modalite_2_id NULLS FIRST",
        )
        .bind(etab)
        .bind(ctx.version_id)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(diffuser_tout(lignes, regles, &ctx.unite))
    }

    /// Fige les valeurs d'une période en un instantané (mois arrêté, période close, constat…). Les cellules masquées n'y gardent aucune
    /// valeur. Refuse une période sans valeur. L'instantané ne se modifie ni ne se supprime.
    pub async fn pilotage_instantane_figer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: &str,
        periode: Uuid,
        libelle: &str,
    ) -> Result<Uuid, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let libelle = libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 200 {
            return Err(refus("un libellé de 200 caractères au plus est requis"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO pil_instantane (id, etablissement_id, nature, periode_id, libelle, fige_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(nature)
            .bind(periode)
            .bind(libelle)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(x) if x.code().as_deref() == Some("23503") => introuvable(),
                sqlx::Error::Database(x) if x.code().as_deref() == Some("23514") => refus("nature d'instantané inconnue"),
                _ => db(e),
            })?;
        // Même lecture que la porte unique : seuil actuel, aucune valeur pour une cellule masquée.
        let toutes: Vec<(Uuid, i16, bool, bool, Option<i16>)> = sqlx::query_as(
            "SELECT DISTINCT v.indicateur_version_id, ver.k_defaut, ver.complement, COALESCE(p.masque, false), p.k \
               FROM pil_valeur v JOIN ref_pil_indicateur_version ver ON ver.id = v.indicateur_version_id \
               LEFT JOIN pil_parametre_indicateur p ON p.etablissement_id = v.etablissement_id AND p.indicateur_code = ver.indicateur_code \
              WHERE v.etablissement_id = $1 AND v.periode_id = $2",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if toutes.is_empty() {
            return Err(conflit("aucune valeur calculée sur cette période"));
        }
        for (version, k_defaut, complement, masque, k_etab) in toutes {
            if masque {
                continue;
            }
            let (sens,): (String,) = sqlx::query_as(
                "SELECT i.sensibilite FROM ref_pil_indicateur i JOIN ref_pil_indicateur_version v ON v.indicateur_code = i.code WHERE v.id = $1",
            )
            .bind(version)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let Some(s) = Sensibilite::depuis(&sens) else {
                continue;
            };
            if s == Sensibilite::S2 {
                continue;
            }
            let regles = Regles {
                k: pilotage::k_applique(i64::from(k_defaut), s, k_etab.map(i64::from))
                    .map_err(erreur)?,
                complement,
            };
            let lignes: Vec<LigneValeur> = sqlx::query_as(
                "SELECT v.modalite_1_id, v.modalite_2_id, v.numerateur::float8 AS numerateur, v.denominateur::float8 AS denominateur, \
                        v.effectif_base, v.effectif_complement, v.diffusion, v.fiabilite_pct, c.fin AS calcule_le \
                   FROM pil_valeur v JOIN pil_calcul c ON c.etablissement_id = v.etablissement_id AND c.id = v.calcul_id \
                  WHERE v.etablissement_id = $1 AND v.indicateur_version_id = $2 AND v.periode_id = $3",
            )
            .bind(etab)
            .bind(version)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for v in diffuser_tout(lignes, regles, "effectif") {
                let pub_ = v.diffusion == Diffusion::Publiable;
                sqlx::query(
                    "INSERT INTO pil_instantane_valeur (id, etablissement_id, instantane_id, indicateur_version_id, modalite_1_id, modalite_2_id, \
                        numerateur, denominateur, effectif_base, diffusion) VALUES ($1,$2,$3,$4,$5,$6,$7::float8::numeric,$8::float8::numeric,$9,$10)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(version)
                .bind(v.modalite_1)
                .bind(v.modalite_2)
                .bind(if pub_ { v.numerateur } else { None })
                .bind(if pub_ { v.denominateur } else { None })
                .bind(if pub_ { v.effectif_base.map(|n| n as i32) } else { None })
                .bind(texte_diffusion(v.diffusion))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }
}

#[derive(sqlx::FromRow)]
struct LigneValeur {
    modalite_1_id: Option<Uuid>,
    modalite_2_id: Option<Uuid>,
    numerateur: f64,
    denominateur: Option<f64>,
    effectif_base: i32,
    effectif_complement: Option<i32>,
    diffusion: String,
    fiabilite_pct: Option<i16>,
    calcule_le: Option<DateTime<Utc>>,
}

/// Ne laisse sortir que ce qui est publiable, selon l'état de diffusion déjà décidé par `diffuser_tout`.
fn diffuser(l: LigneValeur, diffusion: Diffusion, unite: &str) -> ValeurDiffusee {
    let publiable = diffusion == Diffusion::Publiable;
    let taux = if publiable && unite == "taux" {
        l.denominateur.filter(|d| *d > 0.0).and_then(|d| {
            pilotage::arrondir_taux(
                l.numerateur.round() as i64,
                d.round() as i64,
                i64::from(l.effectif_base),
            )
        })
    } else {
        None
    };
    ValeurDiffusee {
        modalite_1: l.modalite_1_id,
        modalite_2: l.modalite_2_id,
        diffusion,
        numerateur: publiable.then_some(l.numerateur),
        denominateur: if publiable { l.denominateur } else { None },
        effectif_base: publiable.then_some(i64::from(l.effectif_base)),
        taux,
        fiabilite_pct: if publiable { l.fiabilite_pct } else { None },
        calcule_le: l.calcule_le.unwrap_or_else(Utc::now),
    }
}

fn masquer(grille: &mut [Vec<Diffusion>], eff: &[Vec<i64>]) -> bool {
    pilotage::masquage_secondaire(grille, eff)
}

#[cfg(test)]
mod architecture {
    /// R-PI4 : aucune autre fonction ne lit `pil_valeur` que la porte unique (et ce module). Les tests et les migrations sont exclus.
    #[test]
    fn aucune_autre_lecture_de_pil_valeur() {
        let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut fautifs = Vec::new();
        for e in std::fs::read_dir(dossier).unwrap() {
            let p = e.unwrap().path();
            let nom = p.file_name().unwrap().to_string_lossy().to_string();
            if !nom.ends_with(".rs")
                || nom.starts_with("tests_")
                || nom == "pilotage_pi3.rs"
                || nom == "registre_donnees.rs"
            {
                continue;
            }
            let src = std::fs::read_to_string(&p).unwrap();
            let lu = src.lines().any(|l| {
                let l = l.to_lowercase();
                (l.contains("from pil_valeur")
                    || l.contains("join pil_valeur")
                    || l.contains("pil_valeur v"))
                    && !l.trim_start().starts_with("//")
            });
            if lu {
                fautifs.push(nom);
            }
        }
        assert!(
            fautifs.is_empty(),
            "lecture de pil_valeur hors de la porte unique : {fautifs:?}"
        );
    }
}
