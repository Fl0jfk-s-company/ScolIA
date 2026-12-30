//! Socle 42, lot V8-b (migration 7413) : honorabilité des accompagnateurs non personnels de l'Éducation nationale (FIJAIS ;
//! VOY-153, CV-28, conception §5.6, §10, §16, §21.3).
//!
//! ScolIA **prépare** la liste que la direction transmet à la DSDEN ; elle n'est jamais envoyée automatiquement (R-SV3).
//! - Suivi par accompagnateur et par sortie : `a_demander` → `accord_recueilli` → `liste_transmise` (« contrôle demandé le ») →
//!   `avis_recu` (« avis reçu le »). Le **résultat** du contrôle n'est jamais stocké : seulement la date de l'avis et qui l'a cochée.
//! - État civil complémentaire (sexe, nom de naissance, premier prénom, date et lieu de naissance) : table dédiée, minimale, saisie
//!   avec l'accord de la personne, **effacée** à « avis reçu » (ou à la clôture, ou à la fin de l'année) ; trace d'effacement en
//!   ajout seul, sans nom.
//! - Garde : sortie avec nuitée, réglage d'établissement `exige` (défaut prudent : exigé, public comme privé ; Q-V39). À J-3 (ou
//!   après), un accompagnateur à contrôler sans avis reçu **bloque** le passage `prête` tant que la direction n'a pas pris une
//!   décision tracée (dérogation motivée, ajout seul).
//! - Qui est « à contrôler » : une ligne de suivi existante (hors « exempté »), ou, sans ligne, un encadrant dont l'engagement
//!   actif au départ est bénévole, intervenant, service civique, stagiaire d'école, ou d'employeur « association » / « aucun ».
//!   Un employeur inconnu n'est pas présumé extérieur ; la direction corrige à la main (ajout au suivi, ou exemption motivée).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEvent, MetierEventDraft};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, journaliser_par, refus, texte, texte_opt, tx, Fait,
    SortieLigne,
};

// ───────────────────────── Types ─────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ReglageVue {
    pub exige: bool,
    /// Le défaut prudent (exigé) est en vigueur : aucune règle propre à l'établissement.
    pub par_defaut: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReglageSaisie {
    pub exige: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EtatCivilSaisie {
    /// `F` ou `M`.
    pub sexe: String,
    pub nom_naissance: String,
    #[serde(default)]
    pub premier_prenom: Option<String>,
    pub date_naissance: NaiveDate,
    pub lieu_naissance: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccordSaisie {
    /// Jour où l'accord de la personne a été recueilli.
    pub accord_le: NaiveDate,
    pub etat_civil: EtatCivilSaisie,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GesteSaisie {
    /// « Contrôle demandé le » / « avis reçu le ».
    pub date: NaiveDate,
    /// Sans liste : toutes les personnes concernées par l'étape.
    #[serde(default)]
    pub personnes: Option<Vec<Uuid>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExemptionSaisie {
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DerogationSaisie {
    /// Motif de la décision de la direction. Jamais de nom ni de donnée sur une personne.
    pub motif: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DerogationVue {
    pub motif: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct LigneBrute {
    personne_id: Uuid,
    nom: String,
    prenom: Option<String>,
    role: String,
    etat: Option<String>,
    accord_le: Option<NaiveDate>,
    transmise_le: Option<NaiveDate>,
    avis_le: Option<NaiveDate>,
    motif_exemption: Option<String>,
    etat_civil_saisi: bool,
    non_en_presume: bool,
    /// Jour et heure où la personne a rejoint l'encadrement de la sortie.
    encadrant_depuis: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccompagnateurVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
    /// `a_demander`, `accord_recueilli`, `liste_transmise`, `avis_recu` ou `exempte`.
    pub etat: String,
    pub a_controler: bool,
    pub accord_le: Option<NaiveDate>,
    pub transmise_le: Option<NaiveDate>,
    pub avis_le: Option<NaiveDate>,
    pub motif_exemption: Option<String>,
    /// L'état civil complémentaire est présent (ses valeurs ne sont jamais relues, sauf dans la liste DSDEN).
    pub etat_civil_saisi: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FijaisEtat {
    /// Réglage de l'établissement.
    pub exige: bool,
    /// La règle s'applique à cette sortie (voyage avec nuitée et réglage actif).
    pub applicable: bool,
    pub jours_avant_depart: i64,
    pub nb_a_controler: i64,
    pub nb_sans_avis: i64,
    /// Avertissement : J-3 atteint et au moins un accompagnateur sans avis reçu.
    pub alerte: bool,
    /// L'avertissement bloque le passage `prête` (aucune dérogation ne couvre tous les accompagnateurs sans avis).
    pub bloque_prete: bool,
    pub derogation: Option<DerogationVue>,
    pub accompagnateurs: Vec<AccompagnateurVue>,
}

/// Liste à transmettre à la DSDEN : les seuls champs exigés.
#[derive(Debug, Clone, Serialize)]
pub struct LigneDsden {
    pub sexe: String,
    pub nom_naissance: String,
    pub premier_prenom: Option<String>,
    pub date_naissance: NaiveDate,
    pub lieu_naissance: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeDsden {
    pub reference_sortie: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub destination: Option<String>,
    pub personnes: Vec<LigneDsden>,
}

// ───────────────────────── Aides ─────────────────────────

/// Jours avant le départ où un accompagnateur sans avis reçu alerte la direction et bloque le passage `prete` (CV-28).
const JOURS_ALERTE: i64 = 3;

async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

async fn exige(conn: &mut PgConnection, etab: Uuid) -> Result<(bool, bool), EntDbError> {
    let v: Option<bool> = sqlx::query_scalar(
        "SELECT exige FROM ent_sortie_fijais_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    // (exigé, défaut en vigueur) : sans règle, exigé.
    Ok((v.unwrap_or(true), v.is_none()))
}

fn terminal(etat: &str) -> bool {
    matches!(etat, "close" | "refusee" | "annulee")
}

fn a_controler(l: &LigneBrute) -> bool {
    match l.etat.as_deref() {
        Some("exempte") => false,
        Some(_) => true,
        None => l.non_en_presume,
    }
}

async fn lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<Vec<LigneBrute>, EntDbError> {
    sqlx::query_as::<_, LigneBrute>(
        "SELECT en.personne_id, p.nom, p.prenom, en.role, en.cree_le AS encadrant_depuis,
                f.etat, f.accord_le, f.transmise_le, f.avis_le, f.motif_exemption,
                EXISTS (SELECT 1 FROM ent_sortie_fijais_etat_civil ec
                         WHERE ec.etablissement_id = en.etablissement_id AND ec.suivi_id = f.id) AS etat_civil_saisi,
                EXISTS (SELECT 1 FROM ent_agent ag
                          JOIN ent_agent_engagement e ON e.etablissement_id = ag.etablissement_id AND e.agent_id = ag.id
                         WHERE ag.etablissement_id = en.etablissement_id AND ag.personne_id = en.personne_id
                           AND e.annule_le IS NULL AND e.du <= ent_aujourdhui_etab(en.etablissement_id, $3)
                           AND (e.au IS NULL OR e.au >= ent_aujourdhui_etab(en.etablissement_id, $3))
                           AND (e.nature IN ('benevole', 'intervenant', 'service_civique', 'stagiaire_ecole')
                                OR e.employeur_type IN ('association', 'aucun'))) AS non_en_presume
           FROM ent_sortie_encadrant en
           JOIN ent_personne p ON p.etablissement_id = en.etablissement_id AND p.id = en.personne_id
           LEFT JOIN ent_sortie_fijais_suivi f
                  ON f.etablissement_id = en.etablissement_id AND f.sortie_id = en.sortie_id AND f.personne_id = en.personne_id
          WHERE en.etablissement_id = $1 AND en.sortie_id = $2
          ORDER BY p.nom, p.prenom, en.personne_id",
    )
    .bind(etab)
    .bind(s.id)
    .bind(s.debut)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn derogation(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Option<DerogationVue>, EntDbError> {
    sqlx::query_as::<_, DerogationVue>(
        "SELECT motif, cree_le FROM ent_sortie_fijais_derogation
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le DESC, id LIMIT 1",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn calcul(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<FijaisEtat, EntDbError> {
    calcul_au(conn, etab, s, Utc::now()).await
}

async fn calcul_au(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
    maintenant: DateTime<Utc>,
) -> Result<FijaisEtat, EntDbError> {
    let (exige_regle, _) = exige(conn, etab).await?;
    let brutes = lignes(conn, etab, s).await?;
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
        .bind(etab)
        .bind(maintenant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let depart: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
        .bind(etab)
        .bind(s.debut)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let jours = (depart - jour).num_days();
    let applicable = exige_regle && s.forme == "voyage";
    let der = derogation(conn, etab, s.id).await?;
    let nb_a_controler = brutes.iter().filter(|l| a_controler(l)).count() as i64;
    let sans_avis = |l: &&LigneBrute| a_controler(l) && l.etat.as_deref() != Some("avis_recu");
    let nb_sans_avis = brutes.iter().filter(sans_avis).count() as i64;
    // La décision de la direction porte sur les accompagnateurs qu'elle avait sous les yeux : une personne ajoutée ensuite sans
    // avis reçu demande une nouvelle décision.
    let couvert = der.as_ref().is_some_and(|d| {
        brutes
            .iter()
            .filter(sans_avis)
            .all(|l| l.encadrant_depuis <= d.cree_le)
    });
    let alerte = applicable
        && !sortie_en_cours_ou_close(&s.etat)
        && jours <= JOURS_ALERTE
        && nb_sans_avis > 0;
    let accompagnateurs = brutes
        .iter()
        .map(|l| AccompagnateurVue {
            personne_id: l.personne_id,
            nom: l.nom.clone(),
            prenom: l.prenom.clone(),
            role: l.role.clone(),
            etat: l.etat.clone().unwrap_or_else(|| "a_demander".into()),
            a_controler: a_controler(l),
            accord_le: l.accord_le,
            transmise_le: l.transmise_le,
            avis_le: l.avis_le,
            motif_exemption: l.motif_exemption.clone(),
            etat_civil_saisi: l.etat_civil_saisi,
        })
        .collect();
    Ok(FijaisEtat {
        exige: exige_regle,
        applicable,
        jours_avant_depart: jours,
        nb_a_controler,
        nb_sans_avis,
        alerte,
        bloque_prete: alerte && !couvert,
        derogation: der,
        accompagnateurs,
    })
}

/// Une sortie partie, rentrée, close ou annulée n'a plus de passage à « prête » à bloquer : ni alerte ni bandeau.
fn sortie_en_cours_ou_close(etat: &str) -> bool {
    matches!(etat, "en_cours" | "rentree" | "close" | "annulee")
}

/// Garde CV-28 : appelée là où une sortie deviendrait `prete`.
pub(crate) async fn exiger_avant_prete(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    if s.forme != "voyage" {
        return Ok(());
    }
    let e = calcul(conn, a.etablissement_id, s).await?;
    if e.bloque_prete {
        Err(refus(
            RefusMetier::Conflit,
            "Honorabilité (FIJAIS) : un accompagnateur n'a pas d'avis reçu à moins de trois jours du départ. La direction doit d'abord prendre une décision tracée.",
        ))
    } else {
        Ok(())
    }
}

/// Supprime l'état civil des suivis donnés et laisse une trace sans nom.
async fn effacer(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    suivis: Vec<Uuid>,
    cause: &str,
    par: Option<Uuid>,
) -> Result<u64, EntDbError> {
    if suivis.is_empty() {
        return Ok(0);
    }
    let n = sqlx::query("DELETE FROM ent_sortie_fijais_etat_civil WHERE etablissement_id = $1 AND suivi_id = ANY($2)")
        .bind(etab)
        .bind(suivis)
        .execute(&mut *conn)
        .await
        .map_err(db)?
        .rows_affected();
    if n > 0 {
        trace(conn, etab, sortie, cause, n as i32, par).await?;
    }
    Ok(n)
}

async fn trace(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    cause: &str,
    nb: i32,
    par: Option<Uuid>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_sortie_fijais_effacement (id, etablissement_id, sortie_id, cause, nb_lignes, fait_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(sortie)
    .bind(cause)
    .bind(nb)
    .bind(par)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// La personne quitte l'encadrement : son état civil n'a plus de raison d'être (minimisation) et est effacé avec sa trace. Un accord
/// non encore transmis retombe à `a_demander` : si elle revient, l'accord et l'état civil se redemandent.
pub(crate) async fn encadrant_retire(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    sortie: Uuid,
    personne: Uuid,
) -> Result<(), EntDbError> {
    let Some(l) = suivi(conn, a.etablissement_id, sortie, personne).await? else {
        return Ok(());
    };
    effacer(
        conn,
        a.etablissement_id,
        sortie,
        vec![l.id],
        "retrait_encadrant",
        Some(a.user_id),
    )
    .await?;
    if l.etat == "accord_recueilli" {
        sqlx::query(
            "UPDATE ent_sortie_fijais_suivi SET etat = 'a_demander', accord_le = NULL, accord_par_user_id = NULL, maj_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(l.id)
        .execute(conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Rappel à la direction (une fois par sortie) : à J-3 ou après, un voyage déjà autorisé dont un accompagnateur à contrôler n'a pas
/// d'avis reçu et que nulle décision ne couvre. La garde de `prete` ne suffit pas : une sortie peut être prête bien avant J-3, ou
/// recevoir un accompagnateur après. Jamais un nom.
pub(crate) async fn rappels_avis(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Vec<MetierEvent>, EntDbError> {
    let sorties: Vec<SortieLigne> = sqlx::query_as(
        "SELECT s.* FROM ent_sortie s
          WHERE s.etablissement_id = $1 AND s.forme = 'voyage' AND s.etat IN ('ouverte', 'prete')
            AND ent_aujourdhui_etab($1, s.debut) - ent_aujourdhui_etab($1, $2) BETWEEN 0 AND $3
            AND NOT EXISTS (SELECT 1 FROM ent_sortie_rappel r
                             WHERE r.etablissement_id = s.etablissement_id AND r.sortie_id = s.id AND r.code = 'fijais_avis')
          ORDER BY s.debut, s.id",
    )
    .bind(etab)
    .bind(maintenant)
    .bind(JOURS_ALERTE as i32)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut events = Vec::new();
    for s in sorties {
        let e = calcul_au(conn, etab, &s, maintenant).await?;
        if !e.bloque_prete {
            continue;
        }
        let cree = sqlx::query(
            "INSERT INTO ent_sortie_rappel (id, etablissement_id, sortie_id, code, jour, jours_avant)
             VALUES ($1, $2, $3, 'fijais_avis', ent_aujourdhui_etab($2, $4), $5)
             ON CONFLICT (sortie_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(s.id)
        .bind(maintenant)
        .bind(e.jours_avant_depart as i32)
        .execute(&mut *conn)
        .await
        .map_err(db)?
        .rows_affected();
        if cree == 0 {
            continue;
        }
        events.push(
            conn.publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: "voyages.fijais_avis_manquant".to_string(),
                aggregate: AggregateKind::Voyage,
                aggregate_id: s.id,
                eleve_id: None,
                payload: json!({ "code": "fijais_avis", "jours_avant": e.jours_avant_depart }),
                actor_user_id: None,
            })
            .await?,
        );
    }
    Ok(events)
}

#[derive(Debug, FromRow)]
struct SuiviLigne {
    id: Uuid,
    etat: String,
}

async fn suivi(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    personne: Uuid,
) -> Result<Option<SuiviLigne>, EntDbError> {
    sqlx::query_as::<_, SuiviLigne>(
        "SELECT id, etat FROM ent_sortie_fijais_suivi
          WHERE etablissement_id = $1 AND sortie_id = $2 AND personne_id = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(sortie)
    .bind(personne)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn est_encadrant(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    personne: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_sortie_encadrant WHERE etablissement_id = $1 AND sortie_id = $2 AND personne_id = $3)",
    )
    .bind(etab)
    .bind(sortie)
    .bind(personne)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "Cette personne n'est pas accompagnateur de la sortie.",
        ))
    }
}

async fn creer_suivi(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    sortie: Uuid,
    personne: Uuid,
) -> Result<SuiviLigne, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_sortie_fijais_suivi (id, etablissement_id, sortie_id, personne_id, etat, cree_par_user_id)
         VALUES ($1,$2,$3,$4,'a_demander',$5)",
    )
    .bind(id)
    .bind(a.etablissement_id)
    .bind(sortie)
    .bind(personne)
    .bind(a.user_id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(SuiviLigne {
        id,
        etat: "a_demander".into(),
    })
}

fn valider_etat_civil(
    e: &EtatCivilSaisie,
    jour: NaiveDate,
) -> Result<(String, String, Option<String>, String), EntDbError> {
    if !matches!(e.sexe.as_str(), "F" | "M") {
        return Err(invalide());
    }
    let nom = texte(&e.nom_naissance, 120)?;
    let lieu = texte(&e.lieu_naissance, 120)?;
    let prenom = texte_opt(e.premier_prenom.as_deref(), 80)?;
    if e.date_naissance >= jour
        || e.date_naissance < NaiveDate::from_ymd_opt(1900, 1, 1).ok_or_else(invalide)?
    {
        return Err(invalide());
    }
    Ok((nom, lieu, prenom, e.sexe.clone()))
}

fn ouverte(s: &SortieLigne) -> Result<(), EntDbError> {
    if terminal(&s.etat) {
        Err(refus(
            RefusMetier::Conflit,
            "Ce dossier est clos : le suivi de l'honorabilité n'est plus modifiable.",
        ))
    } else {
        Ok(())
    }
}

// ───────────────────────── Service ─────────────────────────

impl PgEnt {
    async fn fijais_etat_dans(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        droit_gestion: bool,
    ) -> Result<FijaisEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        let ok = acces.a(Action::VoyagesValider) || (droit_gestion && acces.porteur);
        if !ok {
            return Err(interdit());
        }
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Réglage d'établissement : exigé ou non (direction).
    pub async fn voyage_fijais_reglage(&self, a: &Acteur<'_>) -> Result<ReglageVue, EntDbError> {
        if !self
            .voyages_droits(a)
            .await?
            .contains(&Action::VoyagesValider)
        {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let (e, d) = exige(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(ReglageVue {
            exige: e,
            par_defaut: d,
        })
    }

    pub async fn voyage_fijais_regler(
        &self,
        a: &Acteur<'_>,
        saisie: ReglageSaisie,
    ) -> Result<ReglageVue, EntDbError> {
        if !self
            .voyages_droits(a)
            .await?
            .contains(&Action::VoyagesValider)
        {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let (avant, _) = exige(&mut t, a.etablissement_id).await?;
        // Chaque changement (arrêt ou rétablissement) laisse une trace en ajout seul : qui, quand, avant, après.
        if avant != saisie.exige {
            sqlx::query(
                "INSERT INTO ent_sortie_fijais_reglage_histo (id, etablissement_id, exige_avant, exige_apres, fait_par_user_id) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(avant)
            .bind(saisie.exige)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "INSERT INTO ent_sortie_fijais_reglage (id, etablissement_id, exige, modifie_par_user_id) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id)
             DO UPDATE SET exige = EXCLUDED.exige, modifie_le = now(), modifie_par_user_id = EXCLUDED.modifie_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(saisie.exige)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(ReglageVue {
            exige: saisie.exige,
            par_defaut: false,
        })
    }

    /// État du suivi d'une sortie (direction ; le porteur voit l'état de sa propre sortie).
    pub async fn voyage_fijais(&self, a: &Acteur<'_>, id: Uuid) -> Result<FijaisEtat, EntDbError> {
        self.fijais_etat_dans(a, id, true).await
    }

    /// Ajoute (ou rétablit après une exemption) un accompagnateur au suivi, à l'état `a_demander`.
    pub async fn voyage_fijais_suivre(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        personne: Uuid,
    ) -> Result<FijaisEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        ouverte(&s)?;
        est_encadrant(&mut t, a.etablissement_id, id, personne).await?;
        match suivi(&mut t, a.etablissement_id, id, personne).await? {
            None => {
                creer_suivi(&mut t, a, id, personne).await?;
            }
            Some(l) if l.etat == "exempte" => {
                sqlx::query(
                    "UPDATE ent_sortie_fijais_suivi SET etat = 'a_demander', motif_exemption = NULL, maj_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(a.etablissement_id)
                .bind(l.id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
            Some(_) => {}
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_apres: Some("a_demander"),
                ..Fait::simple("fijais_suivi_ouvert")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Accord de la personne recueilli, avec l'état civil complémentaire (saisi par la direction ou le porteur). Rejouable tant que
    /// la liste n'est pas transmise (correction).
    pub async fn voyage_fijais_accord(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        personne: Uuid,
        saisie: AccordSaisie,
    ) -> Result<FijaisEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.a(Action::VoyagesValider) || acces.gere(Action::VoyagesEncadrement)) {
            return Err(interdit());
        }
        ouverte(&s)?;
        est_encadrant(&mut t, a.etablissement_id, id, personne).await?;
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        if saisie.accord_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "L'accord n'est pas daté dans le futur.",
            ));
        }
        let (nom, lieu, prenom, sexe) = valider_etat_civil(&saisie.etat_civil, jour)?;
        let l = match suivi(&mut t, a.etablissement_id, id, personne).await? {
            Some(l) => l,
            None => creer_suivi(&mut t, a, id, personne).await?,
        };
        if !matches!(l.etat.as_str(), "a_demander" | "accord_recueilli") {
            return Err(refus(RefusMetier::Conflit, "La liste est déjà transmise ou la personne est exemptée : l'état civil ne se saisit plus."));
        }
        sqlx::query(
            "UPDATE ent_sortie_fijais_suivi SET etat = 'accord_recueilli', accord_le = $3, accord_par_user_id = $4, maj_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(l.id)
        .bind(saisie.accord_le)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sortie_fijais_etat_civil
                 (id, etablissement_id, suivi_id, personne_id, sexe, nom_naissance, premier_prenom, date_naissance, lieu_naissance, saisi_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
             ON CONFLICT (suivi_id) DO UPDATE SET sexe = EXCLUDED.sexe, nom_naissance = EXCLUDED.nom_naissance,
                 premier_prenom = EXCLUDED.premier_prenom, date_naissance = EXCLUDED.date_naissance,
                 lieu_naissance = EXCLUDED.lieu_naissance, saisi_le = now(), saisi_par_user_id = EXCLUDED.saisi_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(l.id)
        .bind(personne)
        .bind(sexe)
        .bind(nom)
        .bind(prenom)
        .bind(saisie.etat_civil.date_naissance)
        .bind(lieu)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_apres: Some("accord_recueilli"),
                ..Fait::simple("fijais_accord_recueilli")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// La personne retire son accord : retour à `a_demander`, état civil effacé.
    pub async fn voyage_fijais_retirer_accord(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        personne: Uuid,
    ) -> Result<FijaisEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.a(Action::VoyagesValider) || acces.gere(Action::VoyagesEncadrement)) {
            return Err(interdit());
        }
        ouverte(&s)?;
        let Some(l) = suivi(&mut t, a.etablissement_id, id, personne).await? else {
            return Err(refus(RefusMetier::Conflit, "Aucun accord à retirer."));
        };
        if !matches!(l.etat.as_str(), "accord_recueilli" | "liste_transmise") {
            return Err(refus(RefusMetier::Conflit, "Aucun accord à retirer."));
        }
        sqlx::query(
            "UPDATE ent_sortie_fijais_suivi SET etat = 'a_demander', accord_le = NULL, accord_par_user_id = NULL,
                    transmise_le = NULL, transmise_par_user_id = NULL, maj_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(l.id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        effacer(
            &mut t,
            a.etablissement_id,
            id,
            vec![l.id],
            "accord_retire",
            Some(a.user_id),
        )
        .await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_avant: Some(l.etat.as_str()),
                etat_apres: Some("a_demander"),
                ..Fait::simple("fijais_accord_retire")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Case « contrôle demandé le » (direction) : la liste a été transmise à la DSDEN. Sans liste de personnes : tous les
    /// accords recueillis.
    pub async fn voyage_fijais_transmise(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: GesteSaisie,
    ) -> Result<FijaisEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        ouverte(&s)?;
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        if saisie.date > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La date n'est pas dans le futur.",
            ));
        }
        let n = sqlx::query(
            "UPDATE ent_sortie_fijais_suivi SET etat = 'liste_transmise', transmise_le = $3, transmise_par_user_id = $4, maj_le = now()
              WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'accord_recueilli' AND accord_le <= $3
                AND ($5::uuid[] IS NULL OR personne_id = ANY($5))",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.date)
        .bind(a.user_id)
        .bind(saisie.personnes)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun accord recueilli à marquer comme transmis.",
            ));
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_apres: Some("liste_transmise"),
                apres: Some(n.to_string()),
                ..Fait::simple("fijais_liste_transmise")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Case « avis reçu le » (direction) : le résultat n'est PAS stocké ; l'état civil est effacé dans la même transaction.
    pub async fn voyage_fijais_avis_recu(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: GesteSaisie,
    ) -> Result<FijaisEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        ouverte(&s)?;
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        if saisie.date > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La date n'est pas dans le futur.",
            ));
        }
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_sortie_fijais_suivi SET etat = 'avis_recu', avis_le = $3, avis_par_user_id = $4, maj_le = now()
              WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'liste_transmise' AND transmise_le <= $3
                AND ($5::uuid[] IS NULL OR personne_id = ANY($5))
          RETURNING id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.date)
        .bind(a.user_id)
        .bind(saisie.personnes)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        if ids.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucune liste transmise en attente d'avis.",
            ));
        }
        let nb = ids.len();
        effacer(
            &mut t,
            a.etablissement_id,
            id,
            ids,
            "avis_recu",
            Some(a.user_id),
        )
        .await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_apres: Some("avis_recu"),
                apres: Some(nb.to_string()),
                ..Fait::simple("fijais_avis_recu")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Correction manuelle : la personne est reconnue personnel de l'Éducation nationale (hors contrôle). Motif court, sans nom.
    pub async fn voyage_fijais_exempter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        personne: Uuid,
        saisie: ExemptionSaisie,
    ) -> Result<FijaisEtat, EntDbError> {
        let motif = texte(&saisie.motif, 200)?;
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        ouverte(&s)?;
        est_encadrant(&mut t, a.etablissement_id, id, personne).await?;
        let l = match suivi(&mut t, a.etablissement_id, id, personne).await? {
            Some(l) => l,
            None => creer_suivi(&mut t, a, id, personne).await?,
        };
        if matches!(l.etat.as_str(), "liste_transmise" | "avis_recu") {
            return Err(refus(
                RefusMetier::Conflit,
                "La liste est déjà transmise : l'exemption n'est plus possible.",
            ));
        }
        sqlx::query(
            "UPDATE ent_sortie_fijais_suivi SET etat = 'exempte', motif_exemption = $3, accord_le = NULL, accord_par_user_id = NULL,
                    maj_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(l.id)
        .bind(&motif)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        effacer(
            &mut t,
            a.etablissement_id,
            id,
            vec![l.id],
            "exemption",
            Some(a.user_id),
        )
        .await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_apres: Some("exempte"),
                motif: Some(&motif),
                ..Fait::simple("fijais_exemption")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Décision de la direction d'avancer malgré l'absence d'avis (CV-28) : dérogation motivée, en ajout seul.
    pub async fn voyage_fijais_deroger(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: DerogationSaisie,
    ) -> Result<FijaisEtat, EntDbError> {
        let motif = texte(&saisie.motif, 500)?;
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        ouverte(&s)?;
        sqlx::query(
            "INSERT INTO ent_sortie_fijais_derogation (id, etablissement_id, sortie_id, motif, cree_par_user_id) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&motif)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                motif: Some(&motif),
                ..Fait::simple("fijais_derogation")
            },
        )
        .await?;
        let e = calcul(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Liste à transmettre à la DSDEN (direction) : les seuls champs exigés, personnes dont l'accord est recueilli (liste non
    /// encore ou déjà transmise). Journalisée sans nom ; jamais envoyée par ScolIA.
    pub async fn voyage_fijais_liste_dsden(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ListeDsden, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        #[derive(FromRow)]
        struct L {
            sexe: String,
            nom_naissance: String,
            premier_prenom: Option<String>,
            date_naissance: NaiveDate,
            lieu_naissance: String,
        }
        let rows = sqlx::query_as::<_, L>(
            "SELECT ec.sexe, ec.nom_naissance,
                    COALESCE(ec.premier_prenom, NULLIF(split_part(btrim(COALESCE(p.prenom, '')), ' ', 1), '')) AS premier_prenom,
                    ec.date_naissance, ec.lieu_naissance
               FROM ent_sortie_fijais_etat_civil ec
               JOIN ent_sortie_fijais_suivi f ON f.etablissement_id = ec.etablissement_id AND f.id = ec.suivi_id
               JOIN ent_personne p ON p.etablissement_id = f.etablissement_id AND p.id = f.personne_id
              WHERE f.etablissement_id = $1 AND f.sortie_id = $2 AND f.etat IN ('accord_recueilli', 'liste_transmise')
              ORDER BY ec.nom_naissance, ec.date_naissance, ec.id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(rows.len().to_string()),
                ..Fait::simple("fijais_liste_exportee")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(ListeDsden {
            reference_sortie: s.reference,
            debut: s.debut,
            fin: s.fin,
            destination: s.destination_libelle,
            personnes: rows
                .into_iter()
                .map(|r| LigneDsden {
                    sexe: r.sexe,
                    nom_naissance: r.nom_naissance,
                    premier_prenom: r.premier_prenom,
                    date_naissance: r.date_naissance,
                    lieu_naissance: r.lieu_naissance,
                })
                .collect(),
        })
    }

    /// Fin de vie (à brancher au passage quotidien) : efface l'état civil resté en base quand l'avis est reçu, la personne exemptée,
    /// la sortie close, refusée ou annulée, ou l'année de la sortie terminée. Trace sans nom, sans acteur. Rend le nombre de lignes.
    pub async fn voyages_fijais_effacer_echus(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(db)?;
        let faits: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "WITH cibles AS (
                 SELECT ec.id, s.id AS sortie_id,
                        CASE WHEN f.etat = 'avis_recu' THEN 'avis_recu'
                             WHEN f.etat = 'exempte' THEN 'exemption'
                             WHEN s.etat IN ('close', 'refusee', 'annulee') THEN 'cloture'
                             ELSE 'fin_annee' END AS cause
                   FROM ent_sortie_fijais_etat_civil ec
                   JOIN ent_sortie_fijais_suivi f ON f.etablissement_id = ec.etablissement_id AND f.id = ec.suivi_id
                   JOIN ent_sortie s ON s.etablissement_id = f.etablissement_id AND s.id = f.sortie_id
                  WHERE ec.etablissement_id = $1
                    AND (f.etat IN ('avis_recu', 'exempte') OR s.etat IN ('close', 'refusee', 'annulee')
                         OR EXISTS (SELECT 1 FROM ent_annee_scolaire an
                                     WHERE an.etablissement_id = s.etablissement_id AND an.id = s.annee_id
                                       AND an.date_fin < ent_aujourdhui_etab($1)))
             ), sup AS (
                 DELETE FROM ent_sortie_fijais_etat_civil ec USING cibles c
                  WHERE ec.etablissement_id = $1 AND ec.id = c.id
              RETURNING c.sortie_id, c.cause
             )
             SELECT sortie_id, cause, count(*) FROM sup GROUP BY sortie_id, cause",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let mut total = 0usize;
        for (sortie, cause, nb) in faits {
            trace(&mut t, etab, sortie, &cause, nb as i32, None).await?;
            journaliser_par(
                &mut t,
                etab,
                None,
                sortie,
                Fait {
                    apres: Some(nb.to_string()),
                    motif: Some(&cause),
                    ..Fait::simple("fijais_etat_civil_efface")
                },
            )
            .await?;
            total += nb as usize;
        }
        t.commit().await.map_err(db)?;
        Ok(total)
    }
}

#[cfg(test)]
mod tests_etat_sortie {
    use super::sortie_en_cours_ou_close;

    #[test]
    fn plus_d_alerte_une_fois_la_sortie_partie_ou_close() {
        for e in ["en_cours", "rentree", "close", "annulee"] {
            assert!(sortie_en_cours_ou_close(e), "{e}");
        }
        for e in ["ouverte", "prete", "soumise"] {
            assert!(!sortie_en_cours_ou_close(e), "{e}");
        }
    }
}
