//! Socle 42, lot V8a (suite, migration 7411) : application du premier degré et note d'organisation DSDEN
//! (conception 42 §5.3, §5.6, §8.2, §8.3 ; R-SV3, R-SV4). Les règles pures sont dans `voyages_premier_degre.rs`.
//!
//! * **Application** : l'établissement déclare son degré dans son profil (socle 5, `ent_etablissement_profil.degres`) ; le réglage
//!   `ent_sortie_premier_degre_reglage` permet de forcer (`oui`) ou d'écarter (`non`) la règle, et de rendre **avertissement**
//!   chacune des trois règles bloquantes (taux, délai du directeur, réponse de l'IEN). Un avertissement est écrit au journal
//!   de la sortie (sans nom) au lieu de refuser.
//! * **Gardes** : le taux est vérifié à la confirmation de la liste (donc avant `prete`) ; le délai du directeur (sortie sans
//!   nuitée) et la réponse de l'IEN (voyage) à l'autorisation.
//! * **IEN** : un suivi en ajout seul (dépôt, réponse) saisi par la direction ; aucun flux automatique, rien n'est envoyé.
//! * **Note d'organisation** : PDF produit à la demande de la direction (`voyages.valider`), **non conservé** (régénérable) ;
//!   chaque génération est journalisée sans nom ; la trace « transmise à la DSDEN le … » est un geste humain (ajout seul).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_premier_degre::{
    delai_directeur, est_pays_frontalier, evaluer_encadrement, evaluer_ien, exception_proximite,
    DelaiDirecteur, Encadrement, EvaluationIen, SuiviIen,
};
use crate::voyages_prestataires_repo::nom_etablissement;
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, refus, texte_opt, tx, Fait, SortieLigne,
};

const ETATS_NOTE: [&str; 4] = ["a_autoriser", "ouverte", "prete", "en_cours"];
const ETATS_FIGES: [&str; 5] = ["rentree", "close", "refusee", "annulee", "en_cours"];
const ADULTES_MAX: i64 = 200;
const ELEVES_MAX: i64 = 2000;

// ───────────────────────── Types ─────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Reglage {
    /// `auto` (lu sur le profil), `oui` ou `non` (correction manuelle).
    pub application: String,
    pub taux_bloquant: bool,
    pub delai_bloquant: bool,
    pub ien_reponse_bloquante: bool,
}

impl Default for Reglage {
    fn default() -> Self {
        Self {
            application: "auto".into(),
            taux_bloquant: true,
            delai_bloquant: true,
            ien_reponse_bloquante: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct IenSaisie {
    /// `depose`, `reponse_favorable` ou `reponse_defavorable`.
    pub evenement: String,
    pub le: NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct IenLigne {
    pub id: Uuid,
    pub evenement: String,
    pub le: NaiveDate,
    pub reference: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TransmissionDsdenSaisie {
    pub transmise_le: NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TransmissionDsdenLigne {
    pub id: Uuid,
    pub transmise_le: NaiveDate,
    pub reference: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PremierDegreEtat {
    /// Les règles du premier degré s'appliquent à cette sortie.
    pub applicable: bool,
    pub reglage: Reglage,
    pub ecole_college_cycle3: bool,
    pub encadrement: Option<Encadrement>,
    /// Sortie sans nuitée : délai d'autorisation du directeur.
    pub delai_directeur: Option<DelaiDirecteur>,
    /// Voyage : échéances et écarts du suivi de l'IEN.
    pub ien: Option<EvaluationIen>,
    pub ien_historique: Vec<IenLigne>,
    pub transmissions_dsden: Vec<TransmissionDsdenLigne>,
    /// Le pays saisi borde la France : la destination devrait être « frontalier ».
    pub destination_a_corriger: Option<&'static str>,
}

// ───────────────────────── Lectures ─────────────────────────

pub(crate) async fn lire_reglage(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Reglage, EntDbError> {
    let r: Option<Reglage> = sqlx::query_as(
        "SELECT application, taux_bloquant, delai_bloquant, ien_reponse_bloquante
           FROM ent_sortie_premier_degre_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.unwrap_or_default())
}

async fn cycle3(conn: &mut PgConnection, etab: Uuid, sortie: Uuid) -> Result<bool, EntDbError> {
    let v: Option<bool> = sqlx::query_scalar(
        "SELECT ecole_college_cycle3 FROM ent_sortie_premier_degre WHERE etablissement_id = $1 AND sortie_id = $2",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(v.unwrap_or(false))
}

fn jour_depart(s: &SortieLigne) -> NaiveDate {
    domain_eleve::horloge::date_paris(s.debut)
}

/// Rang (PS 0 … CM2 7) des niveaux des classes des participants, à la date de la sortie.
async fn rangs_participants(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<Vec<u8>, EntDbError> {
    let codes: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT DISTINCT COALESCE(n.code, c.niveau)
           FROM ent_sortie_participant p
           JOIN ent_affectation af ON af.etablissement_id = p.etablissement_id AND af.eleve_id = p.eleve_id
                AND af.classe_id IS NOT NULL AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3)
           JOIN ent_classe c ON c.etablissement_id = af.etablissement_id AND c.id = af.classe_id
           LEFT JOIN ent_ecole_classe_niveau cn ON cn.etablissement_id = c.etablissement_id AND cn.classe_id = c.id
           LEFT JOIN ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
          WHERE p.etablissement_id = $1 AND p.sortie_id = $2 AND p.etat IN ('inscrit', 'pret', 'bloque')",
    )
    .bind(etab)
    .bind(s.id)
    .bind(jour_depart(s))
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut rangs: Vec<u8> = codes
        .into_iter()
        .flatten()
        .filter_map(|c| domain_eleve::rang_niveau(&c))
        .collect();
    rangs.sort_unstable();
    rangs.dedup();
    Ok(rangs)
}

/// (élèves, adultes comptés, dont enseignants). Sont comptés le responsable et les encadrants ; un enseignant est le
/// responsable ou un agent dont la fonction est de la famille « enseignement » à la date de la sortie.
async fn effectifs(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<(u32, u32, u32), EntDbError> {
    let eleves: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_participant
          WHERE etablissement_id = $1 AND sortie_id = $2 AND etat IN ('inscrit', 'pret', 'bloque')",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let (adultes, enseignants): (i64, i64) = sqlx::query_as(
        "SELECT count(*),
                count(*) FILTER (WHERE se.role = 'responsable' OR EXISTS (
                    SELECT 1 FROM ent_agent ag
                      JOIN ent_agent_fonction af ON af.etablissement_id = ag.etablissement_id AND af.agent_id = ag.id
                           AND af.annule_le IS NULL AND af.du <= $3 AND (af.au IS NULL OR af.au >= $3)
                      JOIN ent_fonction f ON f.id = af.fonction_id
                     WHERE ag.etablissement_id = se.etablissement_id AND ag.personne_id = se.personne_id
                       AND f.famille = 'enseignement'))
           FROM ent_sortie_encadrant se
          WHERE se.etablissement_id = $1 AND se.sortie_id = $2 AND se.role IN ('responsable', 'encadrant')",
    )
    .bind(etab)
    .bind(s.id)
    .bind(jour_depart(s))
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((
        eleves.max(0) as u32,
        adultes.max(0) as u32,
        enseignants.max(0) as u32,
    ))
}

async fn historique_ien(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<IenLigne>, EntDbError> {
    sqlx::query_as::<_, IenLigne>(
        "SELECT id, evenement, le, reference, cree_le FROM ent_sortie_ien_suivi
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le DESC, id LIMIT 100",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Derniers faits connus : dernier dépôt, dernière réponse (la plus récente fait foi).
fn suivi_de(h: &[IenLigne]) -> SuiviIen {
    SuiviIen {
        depose_le: h.iter().find(|l| l.evenement == "depose").map(|l| l.le),
        reponse: h
            .iter()
            .find(|l| l.evenement != "depose")
            .map(|l| (l.evenement == "reponse_favorable", l.le)),
    }
}

async fn historique_dsden(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<TransmissionDsdenLigne>, EntDbError> {
    sqlx::query_as::<_, TransmissionDsdenLigne>(
        "SELECT id, transmise_le, reference, cree_le FROM ent_sortie_dsden_transmission
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le DESC, id LIMIT 100",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Le premier degré s'applique-t-il ? Réglage forcé, sinon profil d'établissement : degré « premier » seul ; si l'établissement
/// accueille aussi le second degré, seulement quand les élèves de la sortie sont dans des classes d'école (niveau PS à CM2).
async fn applicable(
    conn: &mut PgConnection,
    etab: Uuid,
    reglage: &Reglage,
    rangs: &[u8],
) -> Result<bool, EntDbError> {
    match reglage.application.as_str() {
        "oui" => return Ok(true),
        "non" => return Ok(false),
        _ => {}
    }
    let degres: Option<Vec<String>> = sqlx::query_scalar(
        "SELECT degres FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let Some(degres) = degres else {
        return Ok(false);
    };
    let premier = degres.iter().any(|d| d == "premier");
    let second = degres.iter().any(|d| d == "second" || d == "post_bac");
    Ok(premier && (!second || !rangs.is_empty()))
}

async fn evaluer_encadrement_sortie(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
    rangs: &[u8],
) -> Result<Encadrement, EntDbError> {
    let c3 = cycle3(conn, etab, s.id).await?;
    let (eleves, adultes, enseignants) = effectifs(conn, etab, s).await?;
    let nuitee = s.forme == "voyage";
    let exception = exception_proximite(&s.destination, nuitee, s.debut, s.fin);
    Ok(evaluer_encadrement(
        rangs,
        c3,
        nuitee,
        eleves,
        adultes,
        enseignants,
        exception,
    ))
}

// ───────────────────────── Gardes ─────────────────────────

async fn avertir(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
    message: &str,
) -> Result<(), EntDbError> {
    journaliser(
        conn,
        a,
        s.id,
        Fait {
            champ: Some("premier_degre"),
            apres: Some(message.to_string()),
            ..Fait::simple("premier_degre_avertissement")
        },
    )
    .await
}

/// Taux d'encadrement du premier degré : appelée à la confirmation de la liste (et à l'autorisation d'une sortie dont la liste est
/// déjà confirmée), donc avant `prete`. Bloquant, sauf réglage « avertissement » ou exception de proximité.
pub(crate) async fn exiger_encadrement(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    let reglage = lire_reglage(conn, a.etablissement_id).await?;
    let rangs = rangs_participants(conn, a.etablissement_id, s).await?;
    if !applicable(conn, a.etablissement_id, &reglage, &rangs).await? {
        return Ok(());
    }
    let enc = evaluer_encadrement_sortie(conn, a.etablissement_id, s, &rangs).await?;
    if enc.conforme() {
        return Ok(());
    }
    if enc.bloque(reglage.taux_bloquant) {
        return Err(EntDbError::ConflitDossierDetail(enc.message()));
    }
    avertir(conn, a, s, &enc.message()).await
}

/// Délai du directeur (sortie sans nuitée) et réponse de l'IEN (voyage) : appelée à l'autorisation.
pub(crate) async fn exiger_a_l_autorisation(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    let reglage = lire_reglage(conn, a.etablissement_id).await?;
    let rangs = rangs_participants(conn, a.etablissement_id, s).await?;
    if !applicable(conn, a.etablissement_id, &reglage, &rangs).await? {
        return Ok(());
    }
    let aujourdhui = domain_eleve::horloge::jour_paris();
    let depart = jour_depart(s);
    if s.forme == "voyage" {
        let h = historique_ien(conn, a.etablissement_id, s.id).await?;
        let ev = evaluer_ien(aujourdhui, depart, &s.destination, suivi_de(&h));
        if ev.ecarts.is_empty() {
            return Ok(());
        }
        if ev.bloque(reglage.ien_reponse_bloquante) {
            return Err(EntDbError::ConflitDossierDetail(ev.message()));
        }
        return avertir(conn, a, s, &ev.message()).await;
    }
    let d = delai_directeur(aujourdhui, depart, &s.destination);
    if d.conforme {
        return Ok(());
    }
    let message = format!(
        "Premier degré : une sortie sans nuitée s'autorise au moins {} jours avant le départ (il en reste {}).",
        d.minimum_jours, d.jours_restants
    );
    if reglage.delai_bloquant {
        return Err(EntDbError::ConflitDossierDetail(message));
    }
    avertir(conn, a, s, &message).await
}

// ───────────────────────── Commandes et lectures ─────────────────────────

fn libelle_role(r: &str) -> &'static str {
    match r {
        "responsable" => "responsable de la sortie",
        "encadrant" => "encadrant",
        "non_compte" => "accompagnant non compté",
        _ => "intervenant",
    }
}

fn libelle_etape(t: &str) -> &'static str {
    match t {
        "depart" => "Départ",
        "depot" => "Dépôt",
        "reprise" => "Reprise",
        "visite" => "Visite",
        "hebergement" => "Hébergement",
        "retour" => "Retour",
        "reunion" => "Réunion",
        _ => "Étape",
    }
}

fn paris(t: DateTime<Utc>) -> String {
    (t + Duration::hours(domain_eleve::horloge::decalage_paris_heures(t)))
        .format("%d/%m/%Y %H:%M")
        .to_string()
}

fn identite(nom: &str, prenom: Option<&str>) -> String {
    format!("{} {}", nom.trim(), prenom.unwrap_or("").trim())
        .trim()
        .to_string()
}

impl PgEnt {
    /// Réglage d'établissement du premier degré (direction).
    pub async fn voyage_premier_degre_reglage_lire(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Reglage, EntDbError> {
        self.voyages_exiger(a, Action::VoyagesValider).await?;
        let mut t = tx(self, a).await?;
        let r = lire_reglage(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn voyage_premier_degre_reglage_ecrire(
        &self,
        a: &Acteur<'_>,
        saisie: Reglage,
    ) -> Result<Reglage, EntDbError> {
        self.voyages_exiger(a, Action::VoyagesValider).await?;
        if !matches!(saisie.application.as_str(), "auto" | "oui" | "non") {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_sortie_premier_degre_reglage
                 (id, etablissement_id, application, taux_bloquant, delai_bloquant, ien_reponse_bloquante, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id) DO UPDATE SET application = EXCLUDED.application,
                 taux_bloquant = EXCLUDED.taux_bloquant, delai_bloquant = EXCLUDED.delai_bloquant,
                 ien_reponse_bloquante = EXCLUDED.ien_reponse_bloquante, modifie_le = now(),
                 modifie_par_user_id = EXCLUDED.modifie_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(&saisie.application)
        .bind(saisie.taux_bloquant)
        .bind(saisie.delai_bloquant)
        .bind(saisie.ien_reponse_bloquante)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let r = lire_reglage(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Calcul complet pour une sortie : taux, délais, suivi de l'IEN, transmissions (porteur, direction).
    pub async fn voyage_premier_degre_etat(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<PremierDegreEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.a(Action::VoyagesValider) || acces.a(Action::VoyagesAutoriser))
        {
            return Err(interdit());
        }
        let etab = a.etablissement_id;
        let reglage = lire_reglage(&mut t, etab).await?;
        let rangs = rangs_participants(&mut t, etab, &s).await?;
        let applicable = applicable(&mut t, etab, &reglage, &rangs).await?;
        let ien_historique = historique_ien(&mut t, etab, id).await?;
        let transmissions_dsden = historique_dsden(&mut t, etab, id).await?;
        let c3 = cycle3(&mut t, etab, id).await?;
        let (encadrement, delai, ien) = if applicable {
            let enc = evaluer_encadrement_sortie(&mut t, etab, &s, &rangs).await?;
            let aujourdhui = domain_eleve::horloge::jour_paris();
            if s.forme == "voyage" {
                let ev = evaluer_ien(
                    aujourdhui,
                    jour_depart(&s),
                    &s.destination,
                    suivi_de(&ien_historique),
                );
                (Some(enc), None, Some(ev))
            } else {
                (
                    Some(enc),
                    Some(delai_directeur(aujourdhui, jour_depart(&s), &s.destination)),
                    None,
                )
            }
        } else {
            (None, None, None)
        };
        let destination_a_corriger = (s.destination == "etranger"
            && s.pays.as_deref().is_some_and(est_pays_frontalier))
        .then_some("frontalier");
        t.commit().await.map_err(db)?;
        Ok(PremierDegreEtat {
            applicable,
            reglage,
            ecole_college_cycle3: c3,
            encadrement,
            delai_directeur: delai,
            ien,
            ien_historique,
            transmissions_dsden,
            destination_a_corriger,
        })
    }

    /// Déclare (ou retire) « sortie école-collège du cycle 3 » : taux de l'élémentaire. Porteur ou direction.
    pub async fn voyage_premier_degre_cycle3(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        oui: bool,
    ) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.gere(Action::VoyagesModifier) || acces.a(Action::VoyagesValider)) {
            return Err(interdit());
        }
        if ETATS_FIGES.contains(&s.etat.as_str()) {
            return Err(refus(RefusMetier::Conflit, "La sortie ne se modifie plus."));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_premier_degre (id, etablissement_id, sortie_id, ecole_college_cycle3, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (sortie_id) DO UPDATE SET ecole_college_cycle3 = EXCLUDED.ecole_college_cycle3,
                 modifie_le = now(), modifie_par_user_id = EXCLUDED.modifie_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(oui)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some("ecole_college_cycle3"),
                apres: Some((if oui { "oui" } else { "non" }).to_string()),
                ..Fait::simple("premier_degre_cycle3")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Suivi de l'IEN : dépôt du dossier ou réponse, saisi par la direction (ajout seul ; une correction est une nouvelle ligne).
    pub async fn voyage_ien_suivi_ajouter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: IenSaisie,
    ) -> Result<Vec<IenLigne>, EntDbError> {
        if !matches!(
            saisie.evenement.as_str(),
            "depose" | "reponse_favorable" | "reponse_defavorable"
        ) {
            return Err(invalide());
        }
        let reference = texte_opt(saisie.reference.as_deref(), 60)?;
        if saisie.le > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Invalide,
                "Le fait saisi n'est pas daté dans le futur.",
            ));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        if s.forme != "voyage" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le suivi de l'IEN concerne les voyages avec nuitées.",
            ));
        }
        if matches!(s.etat.as_str(), "rentree" | "close" | "refusee" | "annulee") {
            return Err(refus(RefusMetier::Conflit, "La sortie ne se modifie plus."));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_ien_suivi (id, etablissement_id, sortie_id, evenement, le, reference, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.evenement)
        .bind(saisie.le)
        .bind(&reference)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some("ien"),
                apres: Some(format!("{} le {}", saisie.evenement, saisie.le)),
                ..Fait::simple("ien_suivi_ajoute")
            },
        )
        .await?;
        let h = historique_ien(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(h)
    }

    /// Note d'organisation pour la DSDEN (PDF) : faits de la sortie lus en base, **rien n'est conservé** (régénérable).
    /// Direction seule (`voyages.valider`). Chaque génération est journalisée (nombre d'élèves, aucun nom).
    pub async fn voyage_note_organisation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        if !ETATS_NOTE.contains(&s.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "La note d'organisation se produit une fois le dossier prêt à autoriser.",
            ));
        }
        let etab = a.etablissement_id;
        let jour = jour_depart(&s);
        let nom_etab = nom_etablissement(&mut t, etab).await?;

        let adultes: Vec<(String, Option<String>, Option<String>, String, Option<String>)> = sqlx::query_as(
            "SELECT p.nom, p.prenom, p.telephone, se.role,
                    (SELECT f.libelle FROM ent_agent ag
                       JOIN ent_agent_fonction af ON af.etablissement_id = ag.etablissement_id AND af.agent_id = ag.id
                            AND af.annule_le IS NULL AND af.du <= $3 AND (af.au IS NULL OR af.au >= $3)
                       JOIN ent_fonction f ON f.id = af.fonction_id
                      WHERE ag.etablissement_id = se.etablissement_id AND ag.personne_id = se.personne_id
                      ORDER BY af.principale DESC LIMIT 1)
               FROM ent_sortie_encadrant se
               JOIN ent_personne p ON p.etablissement_id = se.etablissement_id AND p.id = se.personne_id
              WHERE se.etablissement_id = $1 AND se.sortie_id = $2 ORDER BY p.nom, p.prenom LIMIT $4",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .bind(ADULTES_MAX)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;

        let etapes: Vec<(String, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>)> =
            sqlx::query_as(
                "SELECT type, debut, fin, lieu FROM ent_sortie_etape
              WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY ordre LIMIT 200",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;

        let eleves: Vec<(String, Option<String>, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT e.nom, e.prenom, e.date_naissance,
                    (SELECT pe.telephone FROM ent_eleve_lien_actif l
                       JOIN ent_personne pe ON pe.etablissement_id = l.etablissement_id AND pe.id = l.personne_id
                      WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
                        AND pe.telephone IS NOT NULL AND btrim(pe.telephone) <> ''
                      ORDER BY l.autorite_parentale DESC, pe.nom, pe.id LIMIT 1)
               FROM ent_sortie_participant p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.sortie_id = $2 AND p.etat IN ('inscrit', 'pret', 'bloque')
              ORDER BY e.nom, e.prenom LIMIT $3",
        )
        .bind(etab)
        .bind(id)
        .bind(ELEVES_MAX)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;

        let a_completer = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let dest = s
            .destination_libelle
            .clone()
            .unwrap_or_else(|| "destination à préciser".into());
        let mut blocs = vec![
            Bloc::Titre("Note d'organisation".into()),
            Bloc::Paragraphe(format!("{nom_etab} — {} ({})", s.titre, s.reference)),
            Bloc::Espace,
            Bloc::Ligne {
                gauche: "Dates".into(),
                droite: format!("du {} au {}", paris(s.debut), paris(s.fin)),
                gras: false,
            },
            Bloc::Ligne {
                gauche: "Destination".into(),
                droite: dest,
                gras: false,
            },
            Bloc::Ligne {
                gauche: "Élèves".into(),
                droite: eleves.len().to_string(),
                gras: false,
            },
            Bloc::Espace,
            Bloc::SousTitre("Accompagnateurs et téléphone d'urgence".into()),
        ];
        for (nom, prenom, tel, role, fonction) in &adultes {
            let fonction = fonction
                .clone()
                .unwrap_or_else(|| libelle_role(role).to_string());
            blocs.push(Bloc::Ligne {
                gauche: format!("{} — {}", identite(nom, prenom.as_deref()), fonction),
                droite: a_completer(tel).unwrap_or_else(|| "téléphone à renseigner".into()),
                gras: false,
            });
        }
        if adultes.is_empty() {
            blocs.push(Bloc::Paragraphe(
                "Aucun accompagnateur n'est encore désigné.".into(),
            ));
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::SousTitre("Déplacements prévus".into()));
        for (type_, debut, fin, lieu) in &etapes {
            let horaire = match fin {
                Some(f) => format!("{} — {}", paris(*debut), paris(*f)),
                None => paris(*debut),
            };
            blocs.push(Bloc::Ligne {
                gauche: format!("{} — {}", libelle_etape(type_), horaire),
                droite: a_completer(lieu).unwrap_or_default(),
                gras: false,
            });
        }
        if etapes.is_empty() {
            blocs.push(Bloc::Paragraphe(
                "Aucun déplacement n'est encore programmé.".into(),
            ));
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::SousTitre(
            "Élèves (date de naissance et téléphone d'un responsable)".into(),
        ));
        for (nom, prenom, naissance, tel) in &eleves {
            blocs.push(Bloc::Paragraphe(format!(
                "{} — né(e) le {} — responsable : {}",
                identite(nom, prenom.as_deref()),
                naissance.map_or_else(
                    || "date à renseigner".to_string(),
                    |d| d.format("%d/%m/%Y").to_string()
                ),
                a_completer(tel).unwrap_or_else(|| "téléphone à renseigner".into())
            )));
        }
        if eleves.is_empty() {
            blocs.push(Bloc::Paragraphe("Aucun élève n'est encore inscrit.".into()));
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::Paragraphe(
            "Le directeur ou le chef d'établissement".into(),
        ));
        let pdf = rendre(
            &format!("ScolIA — note d'organisation — {}", s.reference),
            &blocs,
        );

        // Journal sans nom : seulement les effectifs. Le document n'est pas conservé.
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some("note_organisation"),
                apres: Some(format!(
                    "{} élève(s), {} adulte(s)",
                    eleves.len(),
                    adultes.len()
                )),
                ..Fait::simple("note_organisation_generee")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        let nom_fichier = format!("note-organisation-{}.pdf", s.reference);
        Ok((nom_fichier, pdf))
    }

    /// Pose la trace « note d'organisation transmise à la DSDEN le … » (geste humain, ajout seul). Rien n'est envoyé.
    pub async fn voyage_dsden_transmission_poser(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: TransmissionDsdenSaisie,
    ) -> Result<Vec<TransmissionDsdenLigne>, EntDbError> {
        let reference = texte_opt(saisie.reference.as_deref(), 60)?;
        if saisie.transmise_le > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Invalide,
                "La transmission n'est pas datée dans le futur.",
            ));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        if !ETATS_NOTE.contains(&s.etat.as_str()) && s.etat != "rentree" {
            return Err(refus(
                RefusMetier::Conflit,
                "La transmission se note une fois le dossier prêt à autoriser.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_dsden_transmission (id, etablissement_id, sortie_id, transmise_le, reference, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.transmise_le)
        .bind(&reference)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                champ: Some("dsden"),
                apres: Some(format!(
                    "note d'organisation transmise le {}",
                    saisie.transmise_le
                )),
                ..Fait::simple("note_organisation_transmise")
            },
        )
        .await?;
        let h = historique_dsden(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(h)
    }
}
