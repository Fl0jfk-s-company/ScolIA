//! Socle 31, lots AU4 à AU7 : ce que l'établissement fait de ses règles (`regles_auto*.rs` pour le moteur) : recettes,
//! simulation à blanc, passage quotidien, journal, suspension, gel général et exclusion d'un élève à la main.
//! Rien ne tourne sans qu'une règle ait été créée par l'établissement et validée par une seconde personne.

use std::collections::{HashMap, HashSet};

use chrono::{Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::regles::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::regles_auto::*;
use crate::regles_auto_db::charger_regle;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

struct Recette {
    code: &'static str,
    titre: &'static str,
    description: &'static str,
    declencheur: &'static str,
    fait: &'static str,
    seuil: i64,
    jours: u16,
    tache: &'static str,
}

const RECETTES: &[Recette] = &[
    Recette {
        code: "retards_repetes",
        titre: "Retards répétés",
        description: "Quand un élève cumule des retards, une tâche demande d'en parler avec lui.",
        declencheur: "vs.retard_enregistre",
        fait: "vs.retards_n_jours",
        seuil: 3,
        jours: 7,
        tache: "Échanger avec l'élève sur ses retards",
    },
    Recette {
        code: "absences_repetees",
        titre: "Absences répétées",
        description: "Quand un élève cumule des absences, une tâche demande de prendre contact avec la famille.",
        declencheur: "vs.absence_enregistree",
        fait: "vs.absences_n_jours",
        seuil: 3,
        jours: 14,
        tache: "Prendre contact avec la famille au sujet des absences",
    },
    Recette {
        code: "travaux_non_rendus",
        titre: "Travaux non rendus",
        description: "Quand un élève cumule des travaux notés « non rendu » au cahier de textes, une tâche demande de faire le point avec lui.",
        declencheur: "calendrier.jour_ouvre",
        fait: "cdt.travaux_non_rendus_n_jours",
        seuil: 3,
        jours: 14,
        tache: "Faire le point avec l'élève sur les travaux non rendus",
    },
];

/// Jours passés rejoués par la simulation.
const JOURS_SIMULES: i64 = 28;

/// La règle en français, à partir de sa seule structure.
pub(crate) fn phrase(r: &Regle) -> String {
    let conditions = r
        .conditions
        .iter()
        .map(|c| {
            let libelle = fait_declare(&c.fait)
                .map_or(c.fait.as_str(), |d| d.libelle)
                .to_lowercase()
                .replace(" sur la fenêtre", "");
            let fenetre = c
                .fenetre_jours
                .map(|n| format!(" sur {n} jours"))
                .unwrap_or_default();
            let comparaison = match c.operateur {
                Operateur::SupEgal => "au moins ",
                Operateur::Sup => "plus de ",
                Operateur::InfEgal => "au plus ",
                Operateur::Inf => "moins de ",
                Operateur::Different => "autre que ",
                Operateur::Egal => "",
            };
            format!("{libelle}{fenetre} : {comparaison}{}", c.valeur.texte())
        })
        .collect::<Vec<_>>()
        .join(" et ");
    let population = match &r.population {
        Population::Tous => "tous les élèves".to_string(),
        Population::Niveau(n) => format!("le niveau {n}"),
        Population::Regime(n) => format!("le régime {n}"),
        Population::Internes => "les internes".to_string(),
    };
    let effets = r
        .effets
        .iter()
        .map(|e| format!("une tâche « {} » pour la direction", e.titre))
        .collect::<Vec<_>>()
        .join(", ");
    let periode = match r.une_fois_par {
        PeriodeLimite::Jour => "jour",
        PeriodeLimite::Semaine => "semaine",
        PeriodeLimite::Mois => "mois",
    };
    let si = if conditions.is_empty() {
        String::new()
    } else {
        format!(", si {conditions}")
    };
    format!("Pour {population}{si} : créer {effets}. Au plus une fois par élève et par {periode} ; ce qui a déjà donné une tâche n'est pas recompté.")
}

/// Les élèves présents au `jour` avec, pour chacun, les faits que la règle lit. `deja` : jour où la règle a déjà agi pour
/// l'élève ; ce qui date de ce jour ou d'avant a déjà donné une tâche et n'est pas recompté (sinon les mêmes retards
/// rouvriraient une tâche à chaque période tant qu'ils restent dans la fenêtre).
pub(crate) async fn faits_du_jour(
    conn: &mut PgConnection,
    etab: Uuid,
    regle: &Regle,
    jour: NaiveDate,
    deja: &HashMap<Uuid, NaiveDate>,
) -> Result<Vec<(Uuid, FaitsEnMemoire)>, EntDbError> {
    let eleves = sqlx::query(
        "SELECT e.id, e.regime,
                (SELECT coalesce(n.code, c.niveau) FROM ent_affectation a
                   JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                   LEFT JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
                  WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                    AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
                  LIMIT 1) AS niveau
           FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
            AND (e.date_entree IS NULL OR e.date_entree <= $2)
            AND (e.date_sortie IS NULL OR e.date_sortie > $2)",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut faits: Vec<(Uuid, FaitsEnMemoire)> = eleves
        .iter()
        .map(|r| {
            let mut f = FaitsEnMemoire::default();
            if let Some(n) = r.get::<Option<String>, _>("niveau") {
                f = f.avec("eleve.niveau", None, Valeur::Code(n));
            }
            if let Some(g) = r.get::<Option<String>, _>("regime") {
                f = f.avec(
                    "eleve.interne",
                    None,
                    Valeur::Booleen(g.to_lowercase().starts_with("intern")),
                );
                f = f.avec("eleve.regime", None, Valeur::Code(g));
            }
            (r.get::<Uuid, _>("id"), f)
        })
        .collect();
    for c in &regle.conditions {
        let Some(n) = c.fenetre_jours else { continue };
        let requete = match c.fait.as_str() {
            // Deux sources : l'appel et les billets d'entrée (hors annulés et hors retards de car). Le même retard peut
            // être dans les deux : on garde, par jour, la plus élevée des deux.
            "vs.retards_n_jours" => {
                "SELECT eleve_id, jour, max(n) FROM (
                    SELECT eleve_id, jour, count(*) AS n FROM ent_retard
                     WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 GROUP BY eleve_id, jour
                    UNION ALL
                    SELECT eleve_id, jour, count(*) AS n FROM ent_asd_retard
                     WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND compte AND annule_le IS NULL GROUP BY eleve_id, jour
                 ) t GROUP BY eleve_id, jour"
            }
            "vs.absences_n_jours" => {
                "SELECT eleve_id, debut, count(*) FROM ent_absence WHERE etablissement_id = $1 AND debut BETWEEN $2 AND $3
                   AND statut <> 'annulee_present' GROUP BY eleve_id, debut"
            }
            // Le dernier constat de chaque travail fait foi : un « non rendu » corrigé ensuite ne compte plus.
            "cdt.travaux_non_rendus_n_jours" => {
                "SELECT eleve_id, ent_aujourdhui_etab($1, cree_le), count(*) FROM (
                    SELECT DISTINCT ON (travail_id, eleve_id) eleve_id, statut, cree_le FROM ent_cdt_statut
                     WHERE etablissement_id = $1 ORDER BY travail_id, eleve_id, cree_le DESC, id DESC
                 ) t WHERE statut = 'non_rendu' AND ent_aujourdhui_etab($1, cree_le) BETWEEN $2 AND $3 GROUP BY 1, 2"
            }
            _ => continue,
        };
        let lignes: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(requete)
            .bind(etab)
            .bind(jour - Duration::days(i64::from(n) - 1))
            .bind(jour)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        let mut par_eleve: HashMap<Uuid, i64> = HashMap::new();
        for (eleve, le, n) in lignes {
            if deja.get(&eleve).is_none_or(|d| le > *d) {
                *par_eleve.entry(eleve).or_default() += n;
            }
        }
        for (id, f) in &mut faits {
            let v = Valeur::Entier(par_eleve.get(id).copied().unwrap_or(0));
            f.0.insert((c.fait.clone(), c.fenetre_jours), v);
        }
    }
    Ok(faits)
}

/// Dernier jour (heure de l'établissement) où la version a agi, par élève.
async fn derniers_effets(
    conn: &mut PgConnection,
    etab: Uuid,
    version: Uuid,
) -> Result<HashMap<Uuid, NaiveDate>, EntDbError> {
    let l: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT cible_id, max(ent_aujourdhui_etab(etablissement_id, cree_le)) FROM ent_auto_regle_execution
          WHERE etablissement_id = $1 AND version_id = $2 AND resultat = 'effets_produits' AND cree_le >= now() - interval '367 days'
          GROUP BY cible_id",
    )
    .bind(etab)
    .bind(version)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

/// Élèves mis à part d'une règle à la date.
async fn exclus(
    conn: &mut PgConnection,
    etab: Uuid,
    regle: Uuid,
    jour: NaiveDate,
) -> Result<HashSet<Uuid>, EntDbError> {
    let l: Vec<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_auto_regle_exclusion WHERE etablissement_id = $1 AND regle_id = $2 AND (jusqu_au IS NULL OR jusqu_au >= $3)",
    )
    .bind(etab)
    .bind(regle)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

async fn gel_en_cours(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Option<GelReglesDto>, EntDbError> {
    let l: Option<(String, NaiveDate, bool, bool, bool)> = sqlx::query_as(
        "SELECT motif, jusqu_au, gel_relances, gel_rappels, gel_resumes FROM ent_auto_gel
          WHERE etablissement_id = $1 AND leve_le IS NULL AND jusqu_au >= $2 ORDER BY jusqu_au DESC LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.map(
        |(motif, jusqu_au, relances, rappels, resumes)| GelReglesDto {
            motif,
            jusqu_au,
            relances,
            rappels,
            resumes,
        },
    ))
}

/// Famille d'un envoi automatique, pour la suspension générale : `relances`, `rappels`, `resumes`, ou aucune (tout le
/// reste part toujours).
const FAMILLE_ENVOI: &str =
    "CASE WHEN e.kind LIKE '%relance%' OR e.kind = 'cdi.pret_en_retard' THEN 'relances'
      WHEN e.kind LIKE '%rappel%' THEN 'rappels'
      WHEN e.kind LIKE '%resume%' OR e.kind = 'bilan_cycle' THEN 'resumes' END";

/// Met de côté (`retenu`) les envois échus que la suspension en cours couvre. Appelé avant chaque passage d'envoi.
pub(crate) async fn retenir_envois_geles(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: chrono::DateTime<Utc>,
) -> Result<u64, EntDbError> {
    let r = sqlx::query(&format!(
        "UPDATE ent_notification_envoi e SET statut = 'retenu', motif = 'gel_general'
          WHERE e.etablissement_id = $1 AND e.statut = 'en_attente' AND e.planifie_pour <= $2
            AND EXISTS (SELECT 1 FROM ent_auto_gel g
                         WHERE g.etablissement_id = e.etablissement_id AND g.leve_le IS NULL
                           AND g.jusqu_au >= ent_aujourdhui_etab($1)
                           AND (g.gel_relances AND ({FAMILLE_ENVOI}) = 'relances'
                             OR g.gel_rappels AND ({FAMILLE_ENVOI}) = 'rappels'
                             OR g.gel_resumes AND ({FAMILLE_ENVOI}) = 'resumes'))"
    ))
    .bind(etab)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.rows_affected())
}

async fn envois_retenus(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<EnvoisRetenusDto, EntDbError> {
    let (relances, rappels, resumes): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*) FILTER (WHERE ({FAMILLE_ENVOI}) = 'relances'),
                count(*) FILTER (WHERE ({FAMILLE_ENVOI}) = 'rappels'),
                count(*) FILTER (WHERE ({FAMILLE_ENVOI}) = 'resumes')
           FROM ent_notification_envoi e WHERE e.etablissement_id = $1 AND e.statut = 'retenu'"
    ))
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(EnvoisRetenusDto {
        relances,
        rappels,
        resumes,
    })
}

async fn noms(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, EntDbError> {
    let l: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
    )
    .bind(etab)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, p, n)| (id, format!("{p} {n}")))
        .collect())
}

impl PgEnt {
    pub async fn regles_page(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PageReglesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesLire)
            .await?;
        let peut_creer = self
            .a_action_etablissement(etab, actor, role, Action::AutomatismesCreer)
            .await?;
        let peut_valider = self
            .a_action_etablissement(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Une règle montre sa version active ou suspendue, sinon son dernier brouillon.
        let lignes = sqlx::query(
            "SELECT DISTINCT ON (r.id) r.id, r.titre, r.cree_le, v.id AS version_id, v.etat, v.redige_par,
                    (SELECT count(*) FROM ent_auto_regle_execution x
                       JOIN ent_auto_regle_version xv ON xv.etablissement_id = x.etablissement_id AND xv.id = x.version_id
                      WHERE x.etablissement_id = r.etablissement_id AND xv.regle_id = r.id AND x.resultat = 'effets_produits'
                        AND x.cree_le >= now() - interval '30 days') AS effets,
                    (SELECT count(*) FROM ent_auto_regle_execution x
                       JOIN ent_auto_regle_version xv ON xv.etablissement_id = x.etablissement_id AND xv.id = x.version_id
                       JOIN ent_afaire t ON t.etablissement_id = x.etablissement_id AND t.nature_code = 'regles.tache' AND t.objet_id = x.id
                      WHERE x.etablissement_id = r.etablissement_id AND xv.regle_id = r.id AND t.etat = 'faite'
                        AND x.cree_le >= now() - interval '30 days') AS faites
               FROM ent_auto_regle r
               JOIN ent_auto_regle_version v ON v.etablissement_id = r.etablissement_id AND v.regle_id = r.id AND v.etat <> 'archivee'
              WHERE r.etablissement_id = $1
              ORDER BY r.id, (v.etat <> 'brouillon') DESC, v.numero DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut regles = Vec::new();
        for l in lignes {
            let version_id: Uuid = l.get("version_id");
            let (regle, etat, _) = charger_regle(&mut tx, etab, version_id).await?;
            regles.push((
                l.get::<chrono::DateTime<Utc>, _>("cree_le"),
                RegleDto {
                    id: l.get("id"),
                    version_id,
                    titre: l.get("titre"),
                    etat,
                    phrase: phrase(&regle),
                    redigee_par_moi: l.get::<Uuid, _>("redige_par") == actor,
                    effets_30_jours: l.get("effets"),
                    faites_30_jours: l.get("faites"),
                },
            ));
        }
        regles.sort_by_key(|a| std::cmp::Reverse(a.0));
        let gel = gel_en_cours(&mut tx, etab, jour).await?;
        let retenus = envois_retenus(&mut tx, etab).await?;
        let niveaux: Vec<String> = sqlx::query_scalar("SELECT code FROM (SELECT code, ordre::int AS rang FROM ent_niveau WHERE etablissement_id = $1 AND actif
             UNION ALL SELECT niveau, 100000 FROM ent_classe WHERE etablissement_id = $1 AND niveau_id IS NULL AND archivee_le IS NULL AND niveau IS NOT NULL) t
             GROUP BY code ORDER BY min(rang), code")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PageReglesDto {
            recettes: RECETTES
                .iter()
                .map(|r| RecetteRegleDto {
                    code: r.code.into(),
                    titre: r.titre.into(),
                    description: r.description.into(),
                    seuil_defaut: r.seuil,
                    jours_defaut: r.jours,
                })
                .collect(),
            niveaux,
            regles: regles.into_iter().map(|r| r.1).collect(),
            gel,
            retenus,
            peut_creer,
            peut_valider,
        })
    }

    /// Crée un brouillon à partir d'une recette. Il ne fait rien tant qu'une autre personne ne l'a pas validé.
    pub async fn regle_depuis_recette(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &NouvelleRegleBody,
    ) -> Result<Uuid, EntDbError> {
        let r = RECETTES
            .iter()
            .find(|r| r.code == b.recette)
            .ok_or_else(introuvable)?;
        if !(1..=1000).contains(&b.seuil) || !(1..=366).contains(&b.jours) {
            return Err(invalide("Seuil de 1 à 1000, période de 1 à 366 jours."));
        }
        // Le code exact du niveau : une règle sur un niveau inconnu ne s'appliquerait jamais, sans que personne le voie.
        let niveau: Option<String> = match b
            .niveau
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            None => None,
            Some(n) => {
                self.exiger_personnels(etab, actor, role, Action::AutomatismesCreer)
                    .await?;
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let code: Option<String> = sqlx::query_scalar(
                    "SELECT code FROM (SELECT code FROM ent_niveau WHERE etablissement_id = $1
                       UNION SELECT niveau FROM ent_classe WHERE etablissement_id = $1 AND niveau_id IS NULL AND niveau IS NOT NULL) t
                      WHERE upper(code) = upper($2) ORDER BY (code = $2) DESC LIMIT 1",
                )
                .bind(etab)
                .bind(n)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(code.ok_or_else(|| invalide("Niveau inconnu dans l'établissement."))?)
            }
        };
        let effet = match b.effet.as_deref() {
            None | Some("") | Some("tache") => CodeEffet::TacheCreer,
            Some("information") => CodeEffet::InformationInterne,
            Some(_) => return Err(invalide("Effet inconnu.")),
        };
        let titre_effet = b
            .titre
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(r.tache);
        let mut conditions = vec![Condition {
            fait: r.fait.into(),
            operateur: Operateur::SupEgal,
            valeur: Valeur::Entier(b.seuil),
            fenetre_jours: Some(b.jours),
        }];
        if let Some(c) = &b.et_aussi {
            let autre = RECETTES
                .iter()
                .find(|x| x.code == c.recette && x.code != r.code)
                .ok_or_else(|| invalide("Seconde condition inconnue."))?;
            if !(1..=1000).contains(&c.seuil) || !(1..=366).contains(&c.jours) {
                return Err(invalide("Seuil de 1 à 1000, période de 1 à 366 jours."));
            }
            conditions.push(Condition {
                fait: autre.fait.into(),
                operateur: Operateur::SupEgal,
                valeur: Valeur::Entier(c.seuil),
                fenetre_jours: Some(c.jours),
            });
        }
        let regle = Regle {
            declencheur: r.declencheur.into(),
            population: niveau.clone().map_or(Population::Tous, Population::Niveau),
            conditions,
            au_moins: None,
            jours_ouvres_seulement: true,
            effets: vec![Effet {
                code: effet,
                destinataire: DestinataireRegle::Direction,
                titre: titre_effet.into(),
                echeance_jours: (effet == CodeEffet::TacheCreer).then_some(7),
            }],
            une_fois_par: PeriodeLimite::Semaine,
            plafond_jour: PLAFOND_JOUR_DEFAUT,
        };
        let titre = match &niveau {
            Some(n) => format!("{} ({n})", r.titre),
            None => r.titre.to_string(),
        };
        Ok(self
            .creer_regle_for_actor(etab, actor, role, &titre, &regle)
            .await?
            .0)
    }

    /// Rejoue la version sur les quatre dernières semaines, sans rien écrire.
    pub async fn regle_simuler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<SimulationRegleDto, EntDbError> {
        if !self
            .a_action_etablissement(etab, actor, role, Action::AutomatismesCreer)
            .await?
            && !self
                .a_action_etablissement(etab, actor, role, Action::AutomatismesValider)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (regle, _, regle_id) = charger_regle(&mut tx, etab, version).await?;
        let mut faites: HashSet<(Uuid, String)> = HashSet::new();
        let mut derniers: HashMap<Uuid, NaiveDate> = HashMap::new();
        let mut par_eleve: HashMap<Uuid, u32> = HashMap::new();
        let (mut total, mut pic) = (0u32, 0u32);
        for recul in (0..JOURS_SIMULES).rev() {
            let jour = aujourdhui - Duration::days(recul);
            let ouvre = crate::discipline_d2::est_ouvre(jour)
                && crate::assiduite_as6::jour_de_cours(&mut tx, etab, jour).await?;
            if regle.jours_ouvres_seulement && !ouvre {
                continue;
            }
            let hors = exclus(&mut tx, etab, regle_id, jour).await?;
            let mut du_jour = 0u32;
            for (eleve, faits) in faits_du_jour(&mut tx, etab, &regle, jour, &derniers).await? {
                if hors.contains(&eleve) {
                    continue;
                }
                let periode = regle.une_fois_par.cle(jour);
                let d = evaluer(
                    &regle,
                    &Contexte {
                        declencheur: &regle.declencheur,
                        jour,
                        jour_ouvre: ouvre,
                        gel: false,
                        deja_fait_periode: faites.contains(&(eleve, periode.clone())),
                        effets_du_jour: du_jour,
                        faits: &faits,
                    },
                );
                if d.resultat == Resultat::EffetsProduits {
                    faites.insert((eleve, periode));
                    derniers.insert(eleve, jour);
                    du_jour += regle.effets.len() as u32;
                    *par_eleve.entry(eleve).or_default() += 1;
                }
            }
            total += du_jour;
            pic = pic.max(du_jour);
        }
        let ids: Vec<Uuid> = par_eleve.keys().copied().collect();
        let noms = noms(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;
        let mut eleves: Vec<EleveSimuleDto> = par_eleve
            .into_iter()
            .map(|(id, fois)| EleveSimuleDto {
                eleve_id: id,
                nom: noms.get(&id).cloned().unwrap_or_default(),
                fois,
            })
            .collect();
        // Fiches cachées à cette personne : comptées, jamais nommées.
        self.retirer_eleves_caches(etab, actor, role, &mut eleves, |e| e.eleve_id)
            .await?;
        eleves.sort_by(|a, b| b.fois.cmp(&a.fois).then_with(|| a.nom.cmp(&b.nom)));
        let mut avertissements = Vec::new();
        if total > 20 * JOURS_SIMULES as u32 * 5 / 7 {
            avertissements.push(
                "Plus de 20 tâches par jour de classe en moyenne : relevez le seuil.".to_string(),
            );
        }
        if total == 0 {
            avertissements.push(
                "Aucune tâche sur quatre semaines : vérifiez le seuil ou la période.".to_string(),
            );
        }
        Ok(SimulationRegleDto {
            jours: JOURS_SIMULES as u32,
            taches: total,
            eleves,
            pic_par_jour: pic,
            avertissements,
        })
    }

    /// Suspend ou reprend une règle active (la validation d'origine reste).
    pub async fn regle_suspendre(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
        suspendre: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let (depuis, vers) = if suspendre {
            ("active", "suspendue")
        } else {
            ("suspendue", "active")
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_auto_regle_version SET etat = $4 WHERE etablissement_id = $1 AND id = $2 AND etat = $3")
            .bind(etab)
            .bind(version)
            .bind(depuis)
            .bind(vers)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("La règle n'est pas dans l'état attendu."));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retire une règle : ses versions sont archivées, son journal reste.
    pub async fn regle_archiver(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regle: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesCreer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_auto_regle_version SET etat = 'archivee' WHERE etablissement_id = $1 AND regle_id = $2 AND etat <> 'archivee'")
            .bind(etab)
            .bind(regle)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce que la règle a réellement produit (200 dernières tâches), avec le « pourquoi ».
    pub async fn regle_journal(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regle: Uuid,
    ) -> Result<Vec<ExecutionRegleDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, chrono::DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT x.cible_id, x.cree_le, x.pourquoi FROM ent_auto_regle_execution x
               JOIN ent_auto_regle_version v ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
              WHERE x.etablissement_id = $1 AND v.regle_id = $2 AND x.resultat = 'effets_produits'
              ORDER BY x.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(regle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let noms = noms(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;
        let mut lignes: Vec<ExecutionRegleDto> = l
            .into_iter()
            .map(|(eleve_id, le, pourquoi)| ExecutionRegleDto {
                eleve_id,
                nom: noms.get(&eleve_id).cloned().unwrap_or_default(),
                le,
                pourquoi,
            })
            .collect();
        self.retirer_eleves_caches(etab, actor, role, &mut lignes, |x| x.eleve_id)
            .await?;
        Ok(lignes)
    }

    pub async fn regle_exclusions(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regle: Uuid,
    ) -> Result<Vec<ExclusionRegleDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT eleve_id, jusqu_au FROM ent_auto_regle_exclusion WHERE etablissement_id = $1 AND regle_id = $2 ORDER BY ajoute_le DESC",
        )
        .bind(etab)
        .bind(regle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let noms = noms(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;
        let mut lignes: Vec<ExclusionRegleDto> = l
            .into_iter()
            .map(|(eleve_id, jusqu_au)| ExclusionRegleDto {
                eleve_id,
                nom: noms.get(&eleve_id).cloned().unwrap_or_default(),
                jusqu_au,
            })
            .collect();
        self.retirer_eleves_caches(etab, actor, role, &mut lignes, |x| x.eleve_id)
            .await?;
        Ok(lignes)
    }

    /// Met un élève à part d'une règle (correction à la main), ou le remet (`exclure = false`).
    pub async fn regle_exclure(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regle: Uuid,
        eleve: Uuid,
        jusqu_au: Option<NaiveDate>,
        exclure: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let connus: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_auto_regle WHERE etablissement_id = $1 AND id = $2)
                AND EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $3)",
        )
        .bind(etab)
        .bind(regle)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !connus {
            return Err(introuvable());
        }
        if exclure {
            sqlx::query(
                "INSERT INTO ent_auto_regle_exclusion (id, etablissement_id, regle_id, eleve_id, jusqu_au, ajoute_par) VALUES ($1,$2,$3,$4,$5,$6)
                 ON CONFLICT (etablissement_id, regle_id, eleve_id) DO UPDATE SET jusqu_au = EXCLUDED.jusqu_au, ajoute_par = EXCLUDED.ajoute_par, ajoute_le = now()",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(regle)
            .bind(eleve)
            .bind(jusqu_au)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        } else {
            sqlx::query("DELETE FROM ent_auto_regle_exclusion WHERE etablissement_id = $1 AND regle_id = $2 AND eleve_id = $3")
                .bind(etab)
                .bind(regle)
                .bind(eleve)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Suspend toutes les règles pour `jours` jours (14 au plus), ou lève la suspension (`None`).
    pub async fn regles_geler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        gel: Option<&GelReglesBody>,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_auto_gel SET leve_le = now(), leve_par = $2 WHERE etablissement_id = $1 AND leve_le IS NULL")
            .bind(etab)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        if let Some(g) = gel {
            if !(1..=14).contains(&g.jours)
                || !["deuil", "evenement_grave", "greve", "fermeture", "autre"]
                    .contains(&g.motif.as_str())
            {
                return Err(invalide("Motif de la liste et durée de 1 à 14 jours."));
            }
            sqlx::query(
                "INSERT INTO ent_auto_gel (id, etablissement_id, motif, jusqu_au, pose_par, gel_relances, gel_rappels, gel_resumes)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(&g.motif)
                .bind(jour + Duration::days(i64::from(g.jours) - 1))
                .bind(actor)
                .bind(g.relances)
                .bind(g.rappels)
                .bind(g.resumes)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Décide du sort des envois retenus : `liberer` (ils repartent au prochain passage) ou `abandonner`. Refusé tant
    /// que la suspension est en cours, sauf pour les abandonner.
    pub async fn regles_envois_retenus(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        liberer: bool,
    ) -> Result<u64, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if liberer && gel_en_cours(&mut tx, etab, jour).await?.is_some() {
            return Err(conflit(
                "La suspension est en cours : levez-la avant de libérer les envois.",
            ));
        }
        let statut = if liberer { "en_attente" } else { "annule" };
        let r = sqlx::query(
            "UPDATE ent_notification_envoi SET statut = $2, motif = CASE WHEN $2 = 'annule' THEN 'gel_abandonne' END
              WHERE etablissement_id = $1 AND statut = 'retenu'",
        )
        .bind(etab)
        .bind(statut)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(r.rows_affected())
    }

    pub async fn regles_balayer_partout(&self) -> Result<usize, EntDbError> {
        let etabs =
            etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("regles_balayage"))
                .await?;
        let mut n = 0;
        for etab in etabs {
            match self.regles_balayer(etab).await {
                Ok(k) => n += k,
                Err(e) => tracing::warn!(error = %e, "règles : passage non fait"),
            }
        }
        Ok(n)
    }

    /// Passage d'un établissement (toutes les heures) : chaque règle **active** est évaluée pour chaque élève présent. Seuls les
    /// élèves qui remplissent les conditions passent par le moteur (et donc au journal). Rend le nombre de tâches créées.
    pub async fn regles_balayer(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        self.regles_balayer_au(etab, jour).await
    }

    pub(crate) async fn regles_balayer_au(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let versions: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_auto_regle_version WHERE etablissement_id = $1 AND etat = 'active'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if versions.is_empty() || gel_en_cours(&mut tx, etab, jour).await?.is_some() {
            return Ok(0);
        }
        let ouvre = crate::discipline_d2::est_ouvre(jour)
            && crate::assiduite_as6::jour_de_cours(&mut tx, etab, jour).await?;
        let mut a_executer = Vec::new();
        for v in versions {
            let (regle, _, regle_id) = charger_regle(&mut tx, etab, v).await?;
            if regle.jours_ouvres_seulement && !ouvre {
                continue;
            }
            let hors = exclus(&mut tx, etab, regle_id, jour).await?;
            let derniers = derniers_effets(&mut tx, etab, v).await?;
            for (eleve, faits) in faits_du_jour(&mut tx, etab, &regle, jour, &derniers).await? {
                let d = evaluer(
                    &regle,
                    &Contexte {
                        declencheur: &regle.declencheur,
                        jour,
                        jour_ouvre: ouvre,
                        gel: false,
                        deja_fait_periode: false,
                        effets_du_jour: 0,
                        faits: &faits,
                    },
                );
                if d.resultat == Resultat::EffetsProduits && !hors.contains(&eleve) {
                    a_executer.push((v, eleve, regle.declencheur.clone(), faits));
                }
            }
        }
        // Déjà produit cette période : le moteur le verrait aussi, mais on évite d'écrire une ligne « déjà fait » par jour.
        let faites: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT version_id, cible_id, periode_cle FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND resultat = 'effets_produits' AND cree_le >= now() - interval '40 days'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let faites: HashSet<(Uuid, Uuid, String)> = faites.into_iter().collect();
        let mut periodes = HashMap::new();
        for (v, ..) in &a_executer {
            if !periodes.contains_key(v) {
                periodes.insert(
                    *v,
                    charger_regle(&mut tx, etab, *v)
                        .await?
                        .0
                        .une_fois_par
                        .cle(jour),
                );
            }
        }
        tx.commit().await.map_err(db)?;
        let mut creees = 0;
        // Plafond du jour atteint : une seule ligne au journal par passage, pas une par élève restant.
        let mut pleines: HashSet<Uuid> = HashSet::new();
        for (v, eleve, declencheur, faits) in a_executer {
            if pleines.contains(&v) || faites.contains(&(v, eleve, periodes[&v].clone())) {
                continue;
            }
            let e = self
                .executer_regle(etab, v, eleve, &declencheur, jour, ouvre, false, &faits)
                .await?;
            if e.decision.resultat == Resultat::Plafond {
                pleines.insert(v);
            }
            creees += e.taches_creees;
        }
        Ok(creees)
    }
}
