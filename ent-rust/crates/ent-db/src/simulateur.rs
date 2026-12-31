//! Simulateur d'effectifs et de moyens (I-024). Le point de départ est tiré de la base puis **figé** dans le scénario ;
//! le résultat est recalculé à chaque lecture (`domain_eleve::simulateur`). Aucun nom ni identifiant d'élève ou de
//! professeur n'est enregistré ni rendu. Lire : `pilotage.lire` ; écrire : `pilotage.parametrer` ; l'argent demande en
//! plus un droit financier.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use domain_eleve::simulateur::{
    arrondi, estimation, simuler, Ajustement, Budget, Cellule, Erreur, Genre, Niveau,
};
use ent_auth::Action;
use ent_types::simulateur::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::personnels::{conflit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const SCENARIOS_ACTIFS_MAX: i64 = 50;
const AJUSTEMENTS_MAX: usize = 200;
/// En dessous, les taux d'un niveau ne veulent rien dire : hypothèse par défaut, affichée comme telle.
const EFFECTIF_MIN_HISTORIQUE: i64 = 10;
const ELEVES_PAR_DIVISION_DEFAUT: i64 = 30;

/// Inscriptions qui comptent (les prévues et les annulées non).
const INSCRITS: &str = "i.etat IN ('confirmee', 'en_cours', 'terminee')";

struct Depart {
    dto: SimDepartDto,
    /// (niveau, matière, centièmes d'heure hebdomadaire).
    matieres: Vec<(Uuid, String, i64)>,
}

/// Répartit `total` au prorata de `parts`, sans perdre de centième (le reste va à la plus grosse part).
fn prorata(total: i64, parts: &[(Uuid, i64)]) -> Vec<(Uuid, i64)> {
    let somme: i64 = parts.iter().map(|p| p.1).sum();
    if somme <= 0 {
        return Vec::new();
    }
    let mut v: Vec<(Uuid, i64)> = parts
        .iter()
        .map(|(id, n)| (*id, total * n / somme))
        .collect();
    let reste = total - v.iter().map(|p| p.1).sum::<i64>();
    if let Some(grosse) = (0..parts.len()).max_by_key(|i| parts[*i].1) {
        v[grosse].1 += reste;
    }
    v
}

async fn niveaux_des_eleves(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<HashMap<Uuid, Option<Uuid>>, EntDbError> {
    let l: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(&format!(
        "SELECT i.eleve_id, i.niveau_id FROM ent_eleve_inscription i
           JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id AND e.fusionne_dans IS NULL
          WHERE i.etablissement_id = $1 AND i.annee_id = $2 AND {INSCRITS}"
    ))
    .bind(etab)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

#[derive(Default, Clone, Copy)]
struct Flux {
    source: i64,
    montes: i64,
    redoublants: i64,
    entrants: i64,
}

async fn depart_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    jour: NaiveDate,
) -> Result<Depart, EntDbError> {
    let l: Option<(String, NaiveDate, NaiveDate)> =
        sqlx::query_as("SELECT libelle, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(annee)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let (annee_libelle, debut, fin) = l.ok_or_else(introuvable)?;
    let repere = jour.clamp(debut, fin);

    let codes: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, code FROM ent_niveau WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    let filiere = |id: &Uuid| codes.get(id).map_or("", |c| crate::referentiel_structure::filiere_postbac(c));
    let niveaux: Vec<(Uuid, String, i16, Option<i16>)> = sqlx::query_as(
        "SELECT id, libelle, ordre, cycle FROM ent_niveau WHERE etablissement_id = $1 AND actif ORDER BY ordre, libelle, id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;

    let effectifs: HashMap<Uuid, i64> = sqlx::query_as::<_, (Uuid, i64)>(&format!(
        "SELECT i.niveau_id, count(DISTINCT i.eleve_id) FROM ent_eleve_inscription i
           JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id AND e.fusionne_dans IS NULL
          WHERE i.etablissement_id = $1 AND i.annee_id = $2 AND i.niveau_id IS NOT NULL AND {INSCRITS}
            AND (i.date_fin IS NULL OR i.date_fin >= $3)
          GROUP BY i.niveau_id"
    ))
    .bind(etab)
    .bind(annee)
    .bind(repere)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .collect();

    let classes: Vec<(Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT niveau_id, count(*) FROM ent_classe
          WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL GROUP BY niveau_id",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let classes_sans_niveau = classes.iter().filter(|c| c.0.is_none()).map(|c| c.1).sum();
    let divisions: HashMap<Uuid, i64> = classes
        .into_iter()
        .filter_map(|(n, c)| n.map(|n| (n, c)))
        .collect();

    // Services ouverts (heures du service, à défaut celles de son cours, moitié pour une semaine sur deux) : niveau de la classe (ou de la classe du groupe) ; sinon le groupe interclasse, au prorata.
    let services: Vec<(Option<Uuid>, Option<Uuid>, Option<i64>, String)> = sqlx::query_as(
        "SELECT COALESCE(c.niveau_id, cg.niveau_id),
                CASE WHEN s.groupe_id IS NOT NULL AND g.classe_id IS NULL THEN s.groupe_id END,
                (COALESCE(s.heures_hebdo, co.heures_hebdo * CASE WHEN co.semaines IN ('A', 'B') THEN 0.5 ELSE 1 END) * 100)::bigint,
                left(COALESCE(NULLIF(btrim(m.libelle), ''), NULLIF(btrim(s.matiere_libelle), ''), 'Sans matière'), 200)
           FROM ent_service_enseignement s
           LEFT JOIN ent_cours co ON co.etablissement_id = s.etablissement_id AND co.id = s.cours_id
           LEFT JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
           LEFT JOIN ent_groupe g ON g.etablissement_id = s.etablissement_id AND g.id = s.groupe_id
           LEFT JOIN ent_classe cg ON cg.etablissement_id = g.etablissement_id AND cg.id = g.classe_id
           LEFT JOIN ent_matiere m ON m.etablissement_id = s.etablissement_id AND m.id = s.matiere_id
          WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat = 'ouvert'",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let membres: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(&format!(
        "SELECT a.groupe_id, i.niveau_id, count(DISTINCT a.eleve_id) FROM ent_affectation a
           JOIN ent_eleve_inscription i ON i.etablissement_id = a.etablissement_id AND i.eleve_id = a.eleve_id
                AND i.annee_id = a.annee_id AND {INSCRITS}
          WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND a.groupe_id IS NOT NULL AND i.niveau_id IS NOT NULL
            AND (a.date_fin IS NULL OR a.date_fin >= $3)
          GROUP BY a.groupe_id, i.niveau_id ORDER BY a.groupe_id, i.niveau_id"
    ))
    .bind(etab)
    .bind(annee)
    .bind(repere)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut groupes: HashMap<Uuid, Vec<(Uuid, i64)>> = HashMap::new();
    for (g, n, c) in membres {
        groupes.entry(g).or_default().push((n, c));
    }
    let mut services_sans_heures = 0;
    let mut matieres: BTreeMap<(Uuid, String), i64> = BTreeMap::new();
    for (niveau, groupe, heures, matiere) in services {
        let Some(h) = heures else {
            services_sans_heures += 1;
            continue;
        };
        let parts = match (niveau, groupe) {
            (Some(n), _) => vec![(n, h)],
            (None, Some(g)) => prorata(h, groupes.get(&g).map(Vec::as_slice).unwrap_or_default()),
            (None, None) => Vec::new(),
        };
        for (n, h) in parts {
            *matieres.entry((n, matiere.clone())).or_default() += h;
        }
    }

    // Historique : trois couples d'années consécutives au plus, jusqu'à l'année de base.
    let mut annees: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND date_debut <= $2 ORDER BY date_debut DESC LIMIT 4",
    )
    .bind(etab)
    .bind(debut)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    annees.reverse();
    let mut cartes = Vec::with_capacity(annees.len());
    for a in &annees {
        cartes.push(niveaux_des_eleves(conn, etab, *a).await?);
    }

    let retenus: Vec<&(Uuid, String, i16, Option<i16>)> = niveaux
        .iter()
        .filter(|n| effectifs.contains_key(&n.0) || divisions.contains_key(&n.0))
        .collect();
    // On ne monte pas de la Terminale vers un BTS ou une prépa, ni d'une filière post-bac à l'autre.
    let suivant = |id: Uuid, ordre: i16| retenus.iter().find(|n| n.2 > ordre && filiere(&n.0) == filiere(&id)).map(|n| n.0);
    let mut flux: HashMap<Uuid, Flux> = HashMap::new();
    let mut couples = 0;
    for p in cartes.windows(2) {
        let (avant, apres) = (&p[0], &p[1]);
        if avant.is_empty() || apres.is_empty() {
            continue;
        }
        couples += 1;
        for n in &retenus {
            let f = flux.entry(n.0).or_default();
            let cible = suivant(n.0, n.2);
            for (eleve, _) in avant.iter().filter(|(_, niveau)| **niveau == Some(n.0)) {
                f.source += 1;
                match apres.get(eleve) {
                    Some(Some(x)) if *x == n.0 => f.redoublants += 1,
                    Some(Some(x)) if Some(*x) == cible => f.montes += 1,
                    _ => {}
                }
            }
            f.entrants += apres
                .iter()
                .filter(|(e, niveau)| **niveau == Some(n.0) && !avant.contains_key(e))
                .count() as i64;
        }
    }

    let sortie = retenus
        .iter()
        .map(|n| {
            let effectif = effectifs.get(&n.0).copied().unwrap_or(0);
            let div = divisions.get(&n.0).copied().unwrap_or(0);
            let heures: i64 = matieres
                .iter()
                .filter(|((id, _), _)| *id == n.0)
                .map(|(_, h)| h)
                .sum();
            let f = flux.get(&n.0).copied().unwrap_or_default();
            let premier_du_cycle = retenus
                .iter()
                .find(|x| x.3 == n.3 && filiere(&x.0) == filiere(&n.0))
                .is_some_and(|x| x.0 == n.0);
            let (montee, redoublement, entrants, origine) =
                if couples > 0 && f.source >= EFFECTIF_MIN_HISTORIQUE {
                    let taux = |x: i64| (x * 10_000 + f.source / 2) / f.source;
                    let r = taux(f.redoublants);
                    let m = taux(f.montes).min(10_000 - r);
                    (m, r, (f.entrants + couples / 2) / couples, "calculee")
                } else {
                    // « Si rien ne change » garde la taille des entrées : n'entrent de l'extérieur que les élèves
                    // que le niveau précédent ne fournit pas. Compter tout l'effectif en plus le doublerait.
                    let fournis: Option<i64> = retenus
                        .iter()
                        .find(|x| suivant(x.0, x.2) == Some(n.0))
                        .map(|x| effectifs.get(&x.0).copied().unwrap_or(0));
                    let entrants = match fournis {
                        None => effectif,
                        Some(f) if premier_du_cycle => (effectif - f).max(0),
                        Some(_) => 0,
                    };
                    (10_000, 0, entrants, "defaut")
                };
            SimNiveauDto {
                niveau_id: n.0,
                libelle: n.1.clone(),
                effectif_base: effectif,
                divisions_base: div,
                heures_base_centiemes: heures,
                niveau_suivant_id: suivant(n.0, n.2),
                taux_montee_bp: montee,
                taux_redoublement_bp: redoublement,
                entrants_annuels: entrants,
                eleves_par_division: ELEVES_PAR_DIVISION_DEFAUT,
                heures_par_division_centiemes: if div > 0 { (heures + div / 2) / div } else { 0 },
                origine: origine.to_string(),
            }
        })
        .collect::<Vec<_>>();
    let ids: Vec<Uuid> = sortie.iter().map(|n| n.niveau_id).collect();
    Ok(Depart {
        dto: SimDepartDto {
            annee_id: annee,
            annee_libelle,
            niveaux: sortie,
            services_sans_heures,
            classes_sans_niveau,
        },
        matieres: matieres
            .into_iter()
            .filter(|((n, _), _)| ids.contains(n))
            .map(|((n, m), h)| (n, m, h))
            .collect(),
    })
}

fn domaine(n: &SimNiveauDto) -> Niveau {
    Niveau {
        id: n.niveau_id,
        suivant: n.niveau_suivant_id,
        effectif_base: n.effectif_base,
        divisions_base: n.divisions_base,
        heures_base: n.heures_base_centiemes,
        montee_bp: n.taux_montee_bp,
        redoublement_bp: n.taux_redoublement_bp,
        entrants: n.entrants_annuels,
        eleves_par_division: n.eleves_par_division,
        heures_par_division: n.heures_par_division_centiemes,
    }
}

fn genre(g: &str) -> Option<Genre> {
    match g {
        "eleves" => Some(Genre::Eleves),
        "divisions" => Some(Genre::Divisions),
        "heures" => Some(Genre::Heures),
        _ => None,
    }
}

fn cellule(c: Cellule) -> SimCelluleDto {
    SimCelluleDto {
        effectif: arrondi(c.effectif_milli),
        divisions: c.divisions,
        heures_centiemes: c.heures,
    }
}

/// Division arrondie au plus proche, signe compris.
fn divise(a: i64, b: i64) -> i64 {
    (a + a.signum() * b / 2) / b
}

fn refus_flux(e: Erreur) -> EntDbError {
    invalide(match e {
        Erreur::CycleDansLesFlux => {
            "Les montées forment une boucle : un niveau ne peut pas revenir à un niveau antérieur."
        }
        Erreur::NiveauInconnu => "Le niveau suivant doit faire partie du scénario.",
    })
}

impl PgEnt {
    async fn simulateur_droits(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .a_action_etablissement(etab, acteur, role, Action::FacturationPilotage)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::ComptabiliteLire)
                .await?)
    }

    async fn simulateur_annee(&self, etab: Uuid, annee: Option<Uuid>) -> Result<Uuid, EntDbError> {
        if let Some(a) = annee {
            return Ok(a);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        a.ok_or_else(|| invalide("Aucune année scolaire courante : choisissez l'année de départ."))
    }

    pub async fn simulateur_depart_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<SimDepartDto, EntDbError> {
        self.simulateur_droits(etab, acteur, role, Action::PilotageLire)
            .await?;
        let annee = self.simulateur_annee(etab, annee).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(depart_tx(&mut tx, etab, annee, jour).await?.dto)
    }

    pub async fn simulateur_scenarios_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SimScenarioResume>, EntDbError> {
        self.simulateur_droits(etab, acteur, role, Action::PilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, i16, bool, bool, i32)> = sqlx::query_as(
            "SELECT s.id, s.libelle, a.libelle, s.horizon, s.reference, s.archive_le IS NOT NULL, s.version
               FROM ent_sim_scenario s
               JOIN ent_annee_scolaire a ON a.etablissement_id = s.etablissement_id AND a.id = s.annee_base_id
              WHERE s.etablissement_id = $1
              ORDER BY (s.archive_le IS NOT NULL), NOT s.reference, s.cree_le, s.id
              LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, libelle, annee_libelle, horizon, reference, archive, version)| {
                    SimScenarioResume {
                        id,
                        libelle,
                        annee_libelle,
                        horizon: horizon as u32,
                        reference,
                        archive,
                        version,
                    }
                },
            )
            .collect())
    }

    pub async fn simulateur_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &CreerScenarioBody,
    ) -> Result<SimScenarioDto, EntDbError> {
        self.simulateur_droits(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let libelle = libelle_valide(&body.libelle)?;
        let horizon = body.horizon.unwrap_or(5);
        if !(3..=5).contains(&horizon) {
            return Err(invalide("L'horizon va de trois à cinq ans."));
        }
        let annee = self.simulateur_annee(etab, body.annee_id).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        place_libre(&mut tx, etab).await?;
        let depart = depart_tx(&mut tx, etab, annee, jour).await?;
        if depart.dto.niveaux.is_empty() {
            return Err(invalide(
                "Aucun niveau avec des élèves ou des classes pour cette année : rien à projeter.",
            ));
        }
        verifier_niveaux(&depart.dto.niveaux)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sim_scenario (id, etablissement_id, libelle, annee_base_id, horizon, reference,
                    services_sans_heures, classes_sans_niveau, cree_par)
             VALUES ($1, $2, $3, $4, $5,
                    NOT EXISTS (SELECT 1 FROM ent_sim_scenario WHERE etablissement_id = $2 AND reference AND archive_le IS NULL),
                    $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(&libelle)
        .bind(annee)
        .bind(horizon as i16)
        .bind(depart.dto.services_sans_heures as i32)
        .bind(depart.dto.classes_sans_niveau as i32)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (rang, n) in depart.dto.niveaux.iter().enumerate() {
            ecrire_niveau(&mut tx, etab, id, rang as i16, n).await?;
        }
        for (niveau, matiere, heures) in &depart.matieres {
            sqlx::query(
                "INSERT INTO ent_sim_matiere (etablissement_id, scenario_id, niveau_id, matiere, heures_centiemes)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(etab)
            .bind(id)
            .bind(niveau)
            .bind(matiere)
            .bind(*heures as i32)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.simulateur_scenario_for_actor(etab, acteur, role, id)
            .await
    }

    pub async fn simulateur_scenario_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SimScenarioDto, EntDbError> {
        let argent_visible = self
            .simulateur_droits(etab, acteur, role, Action::PilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<(String, String, i16, bool, bool, i32, String, i16, i16, i32, i32)> = sqlx::query_as(
            "SELECT s.libelle, a.libelle, s.horizon, s.reference, s.archive_le IS NOT NULL, s.version, s.note,
                    s.heures_poste, s.marge_heures_pct, s.services_sans_heures, s.classes_sans_niveau
               FROM ent_sim_scenario s
               JOIN ent_annee_scolaire a ON a.etablissement_id = s.etablissement_id AND a.id = s.annee_base_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (
            libelle,
            annee_libelle,
            horizon,
            reference,
            archive,
            version,
            note,
            heures_poste,
            marge,
            sans_heures,
            sans_niveau,
        ) = s.ok_or_else(introuvable)?;
        let niveaux = lire_niveaux(&mut tx, etab, id).await?;
        let aj: Vec<(i16, Uuid, String, i32, String)> = sqlx::query_as(
            "SELECT annee_rang, niveau_id, genre, valeur, libelle FROM ent_sim_ajustement
              WHERE etablissement_id = $1 AND scenario_id = $2 ORDER BY annee_rang, niveau_id, genre, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ajustements: Vec<SimAjustementDto> = aj
            .into_iter()
            .map(
                |(rang, niveau_id, genre, valeur, libelle)| SimAjustementDto {
                    annee_rang: rang as u32,
                    niveau_id,
                    genre,
                    valeur: i64::from(valeur),
                    libelle,
                },
            )
            .collect();
        let budget = if argent_visible {
            sqlx::query_as::<_, (i64, i64, i64, i16)>(
                "SELECT recette_par_eleve_centimes, cout_par_division_centimes, cout_heure_annuelle_centimes, evolution_pct
                   FROM ent_sim_budget WHERE etablissement_id = $1 AND scenario_id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .map(|(r, d, h, e)| SimBudgetDto {
                recette_par_eleve_centimes: r,
                cout_par_division_centimes: d,
                cout_heure_annuelle_centimes: h,
                evolution_pct: i64::from(e),
            })
        } else {
            None
        };
        let mat: Vec<(Uuid, String, i32)> = sqlx::query_as(
            "SELECT niveau_id, matiere, heures_centiemes FROM ent_sim_matiere WHERE etablissement_id = $1 AND scenario_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);

        let dom: Vec<Niveau> = niveaux.iter().map(domaine).collect();
        let aj_dom: Vec<Ajustement> = ajustements
            .iter()
            .filter_map(|a| {
                Some(Ajustement {
                    rang: a.annee_rang,
                    niveau: a.niveau_id,
                    genre: genre(&a.genre)?,
                    valeur: a.valeur,
                })
            })
            .collect();
        let r = simuler(&dom, &aj_dom, horizon as u32, i64::from(marge)).map_err(refus_flux)?;
        let base = r.total(0);
        let hp = i64::from(heures_poste);
        let annees = (0..r.annees.len())
            .map(|a| {
                let t = r.total(a);
                SimAnneeDto {
                    rang: a as u32,
                    niveaux: r.annees[a].iter().copied().map(cellule).collect(),
                    total: cellule(t),
                    ecart_divisions: t.divisions - base.divisions,
                    ecart_heures_centiemes: t.heures - base.heures,
                    ecart_postes_centiemes: divise(t.heures - base.heures, hp),
                    estimation_centimes: budget.map(|b| {
                        let b = Budget {
                            recette_par_eleve: b.recette_par_eleve_centimes,
                            cout_par_division: b.cout_par_division_centimes,
                            cout_heure_annuelle: b.cout_heure_annuelle_centimes,
                            evolution_pct: b.evolution_pct,
                        };
                        estimation(t, b, a as u32)
                    }),
                }
            })
            .collect::<Vec<_>>();
        // Par matière : heures actuelles par division × divisions projetées la dernière année.
        let dernier = r.annees.len() - 1;
        let mut matieres: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for (niveau, matiere, heures) in mat {
            let e = matieres.entry(matiere).or_default();
            e.0 += i64::from(heures);
            if let Some(i) = niveaux.iter().position(|n| n.niveau_id == niveau) {
                if niveaux[i].divisions_base > 0 {
                    e.1 += divise(
                        i64::from(heures)
                            * r.annees[dernier][i].divisions
                            * (100 + i64::from(marge)),
                        niveaux[i].divisions_base * 100,
                    );
                }
            }
        }
        Ok(SimScenarioDto {
            resume: SimScenarioResume {
                id,
                libelle,
                annee_libelle,
                horizon: horizon as u32,
                reference,
                archive,
                version,
            },
            note,
            heures_poste: hp,
            marge_heures_pct: i64::from(marge),
            niveaux,
            ajustements,
            budget,
            argent_visible,
            annees,
            matieres: matieres
                .into_iter()
                .map(|(matiere, (actuel, projete))| SimMatiereDto {
                    matiere,
                    heures_actuelles_centiemes: actuel,
                    heures_projetees_centiemes: projete,
                    ecart_postes_centiemes: divise(projete - actuel, hp),
                })
                .collect(),
            services_sans_heures: i64::from(sans_heures),
            classes_sans_niveau: i64::from(sans_niveau),
        })
    }

    /// Remplace hypothèses, ajustements et argent. Le point de départ (effectifs, divisions, heures) ne change pas.
    pub async fn simulateur_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        body: &ModifierScenarioBody,
    ) -> Result<SimScenarioDto, EntDbError> {
        let argent = self
            .simulateur_droits(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let libelle = libelle_valide(&body.libelle)?;
        if body.note.chars().count() > 2000
            || !(3..=5).contains(&body.horizon)
            || !(1..=40).contains(&body.heures_poste)
            || !(-50..=100).contains(&body.marge_heures_pct)
        {
            return Err(invalide(
                "Réglage hors limites (horizon 3 à 5, heures par poste 1 à 40, marge -50 à 100 %).",
            ));
        }
        if body.budget.is_some() && !argent {
            return Err(EntDbError::Forbidden);
        }
        if let Some(b) = body.budget {
            if !(0..=100_000_000).contains(&b.recette_par_eleve_centimes)
                || !(0..=10_000_000_000).contains(&b.cout_par_division_centimes)
                || !(0..=100_000_000).contains(&b.cout_heure_annuelle_centimes)
                || !(-20..=20).contains(&b.evolution_pct)
            {
                return Err(invalide("Montant hors limites."));
            }
        }
        if body.ajustements.len() > AJUSTEMENTS_MAX {
            return Err(invalide("200 ajustements au plus."));
        }
        for a in &body.ajustements {
            if genre(&a.genre).is_none()
                || !(1..=5).contains(&a.annee_rang)
                || !(-10_000..=10_000).contains(&a.valeur)
                || a.libelle.chars().count() > 160
                || !body.niveaux.iter().any(|n| n.niveau_id == a.niveau_id)
            {
                return Err(invalide("Ajustement incomplet ou hors limites."));
            }
        }
        verifier_niveaux(&body.niveaux)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version: Option<(i32, bool)> = sqlx::query_as(
            "SELECT version, archive_le IS NOT NULL FROM ent_sim_scenario WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (version, archive) = version.ok_or_else(introuvable)?;
        if version != body.version {
            return Err(conflit("Ce scénario a changé entre-temps : rechargez-le."));
        }
        if archive {
            return Err(conflit("Ce scénario est archivé."));
        }
        let anciens = lire_niveaux(&mut tx, etab, id).await?;
        if anciens.len() != body.niveaux.len()
            || !anciens
                .iter()
                .all(|a| body.niveaux.iter().any(|n| n.niveau_id == a.niveau_id))
        {
            return Err(invalide(
                "Les niveaux d'un scénario ne changent pas : créez-en un nouveau.",
            ));
        }
        if body.reference {
            sqlx::query("UPDATE ent_sim_scenario SET reference = false WHERE etablissement_id = $1 AND id <> $2 AND reference")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_sim_scenario SET libelle = $3, note = $4, horizon = $5, reference = $6, heures_poste = $7,
                    marge_heures_pct = $8, version = version + 1, maj_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&libelle)
        .bind(&body.note)
        .bind(body.horizon as i16)
        .bind(body.reference)
        .bind(body.heures_poste as i16)
        .bind(body.marge_heures_pct as i16)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_sim_ajustement WHERE etablissement_id = $1 AND scenario_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for n in &body.niveaux {
            let Some(ancien) = anciens.iter().find(|a| a.niveau_id == n.niveau_id) else {
                continue;
            };
            let changee = ancien.niveau_suivant_id != n.niveau_suivant_id
                || ancien.taux_montee_bp != n.taux_montee_bp
                || ancien.taux_redoublement_bp != n.taux_redoublement_bp
                || ancien.entrants_annuels != n.entrants_annuels
                || ancien.eleves_par_division != n.eleves_par_division
                || ancien.heures_par_division_centiemes != n.heures_par_division_centiemes;
            sqlx::query(
                "UPDATE ent_sim_niveau SET niveau_suivant_id = $4, taux_montee_bp = $5, taux_redoublement_bp = $6,
                        entrants_annuels = $7, eleves_par_division = $8, heures_par_division_centiemes = $9,
                        origine = CASE WHEN $10 THEN 'saisie' ELSE origine END
                  WHERE etablissement_id = $1 AND scenario_id = $2 AND niveau_id = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(n.niveau_id)
            .bind(n.niveau_suivant_id)
            .bind(n.taux_montee_bp as i32)
            .bind(n.taux_redoublement_bp as i32)
            .bind(n.entrants_annuels as i32)
            .bind(n.eleves_par_division as i16)
            .bind(n.heures_par_division_centiemes as i32)
            .bind(changee)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for a in &body.ajustements {
            sqlx::query(
                "INSERT INTO ent_sim_ajustement (id, etablissement_id, scenario_id, annee_rang, niveau_id, genre, valeur, libelle)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(a.annee_rang as i16)
            .bind(a.niveau_id)
            .bind(&a.genre)
            .bind(a.valeur as i32)
            .bind(a.libelle.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Sans le droit financier, l'argent saisi par un autre reste tel quel.
        if argent {
            sqlx::query(
                "DELETE FROM ent_sim_budget WHERE etablissement_id = $1 AND scenario_id = $2",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(b) = body.budget {
                sqlx::query(
                    "INSERT INTO ent_sim_budget (etablissement_id, scenario_id, recette_par_eleve_centimes,
                            cout_par_division_centimes, cout_heure_annuelle_centimes, evolution_pct)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(etab)
                .bind(id)
                .bind(b.recette_par_eleve_centimes)
                .bind(b.cout_par_division_centimes)
                .bind(b.cout_heure_annuelle_centimes)
                .bind(b.evolution_pct as i16)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.simulateur_scenario_for_actor(etab, acteur, role, id)
            .await
    }

    pub async fn simulateur_dupliquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SimScenarioDto, EntDbError> {
        self.simulateur_droits(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        place_libre(&mut tx, etab).await?;
        let copie = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_sim_scenario (id, etablissement_id, libelle, annee_base_id, horizon, note, heures_poste,
                    marge_heures_pct, services_sans_heures, classes_sans_niveau, cree_par)
             SELECT $3, etablissement_id, left(libelle, 110) || ' (copie)', annee_base_id, horizon, note, heures_poste,
                    marge_heures_pct, services_sans_heures, classes_sans_niveau, $4
               FROM ent_sim_scenario WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(copie)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        for sql in [
            "INSERT INTO ent_sim_niveau SELECT etablissement_id, $3, niveau_id, rang, effectif_base, divisions_base,
                    heures_base_centiemes, niveau_suivant_id, taux_montee_bp, taux_redoublement_bp, entrants_annuels,
                    eleves_par_division, heures_par_division_centiemes, origine
               FROM ent_sim_niveau WHERE etablissement_id = $1 AND scenario_id = $2",
            "INSERT INTO ent_sim_matiere SELECT etablissement_id, $3, niveau_id, matiere, heures_centiemes
               FROM ent_sim_matiere WHERE etablissement_id = $1 AND scenario_id = $2",
            "INSERT INTO ent_sim_ajustement SELECT gen_random_uuid(), etablissement_id, $3, annee_rang, niveau_id, genre,
                    valeur, libelle FROM ent_sim_ajustement WHERE etablissement_id = $1 AND scenario_id = $2",
            "INSERT INTO ent_sim_budget SELECT etablissement_id, $3, recette_par_eleve_centimes, cout_par_division_centimes,
                    cout_heure_annuelle_centimes, evolution_pct
               FROM ent_sim_budget WHERE etablissement_id = $1 AND scenario_id = $2",
        ] {
            sqlx::query(sql).bind(etab).bind(id).bind(copie).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.simulateur_scenario_for_actor(etab, acteur, role, copie)
            .await
    }

    pub async fn simulateur_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<SimScenarioResume>, EntDbError> {
        self.simulateur_droits(etab, acteur, role, Action::PilotageParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_sim_scenario SET archive_le = COALESCE(archive_le, now()), reference = false, version = version + 1,
                    maj_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        self.simulateur_scenarios_for_actor(etab, acteur, role)
            .await
    }

    pub async fn simulateur_comparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<Vec<SimScenarioDto>, EntDbError> {
        if ids.is_empty() || ids.len() > 3 {
            self.simulateur_droits(etab, acteur, role, Action::PilotageLire)
                .await?;
            return Err(invalide("Comparez un à trois scénarios."));
        }
        let mut v = Vec::with_capacity(ids.len());
        for id in ids {
            v.push(
                self.simulateur_scenario_for_actor(etab, acteur, role, *id)
                    .await?,
            );
        }
        Ok(v)
    }

    /// Tableau niveaux × années, sans argent : le fichier circule plus loin que l'écran.
    pub async fn simulateur_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let s = self
            .simulateur_scenario_for_actor(etab, acteur, role, id)
            .await?;
        let cellule = |t: &str| {
            let t = t.replace('"', "\"\"");
            let t = if t.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                format!("'{t}")
            } else {
                t
            };
            format!("\"{t}\"")
        };
        let heures = |c: i64| format!("{},{:02}", c / 100, c % 100);
        let mut out =
            String::from("\u{feff}Niveau;Année;Élèves;Divisions;Heures hebdomadaires\r\n");
        for a in &s.annees {
            let an = if a.rang == 0 {
                s.resume.annee_libelle.clone()
            } else {
                format!("Année +{}", a.rang)
            };
            for (n, c) in s.niveaux.iter().zip(&a.niveaux) {
                out.push_str(&format!(
                    "{};{};{};{};{}\r\n",
                    cellule(&n.libelle),
                    cellule(&an),
                    c.effectif,
                    c.divisions,
                    heures(c.heures_centiemes)
                ));
            }
        }
        Ok(out)
    }
}

fn libelle_valide(l: &str) -> Result<String, EntDbError> {
    let l = l.trim();
    if l.is_empty() || l.chars().count() > 120 {
        return Err(invalide(
            "Donnez un nom au scénario (120 caractères au plus).",
        ));
    }
    Ok(l.to_string())
}

/// Bornes, somme des taux et absence de boucle.
fn verifier_niveaux(n: &[SimNiveauDto]) -> Result<(), EntDbError> {
    for x in n {
        if !(0..=10_000).contains(&x.taux_montee_bp)
            || !(0..=10_000).contains(&x.taux_redoublement_bp)
            || x.taux_montee_bp + x.taux_redoublement_bp > 10_000
        {
            return Err(invalide(
                "Montées et redoublements ne dépassent pas 100 % ensemble.",
            ));
        }
        if !(0..=100_000).contains(&x.entrants_annuels)
            || !(1..=100).contains(&x.eleves_par_division)
            || !(0..=100_000).contains(&x.heures_par_division_centiemes)
        {
            return Err(invalide(
                "Hypothèse hors limites (entrants, élèves ou heures par division).",
            ));
        }
    }
    domain_eleve::simulateur::verifier_flux(&n.iter().map(domaine).collect::<Vec<_>>())
        .map_err(refus_flux)
}

async fn place_libre(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('ent_sim_scenario:' || $1::text, 0))",
    )
    .bind(etab)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sim_scenario WHERE etablissement_id = $1 AND archive_le IS NULL",
    )
    .bind(etab)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if n >= SCENARIOS_ACTIFS_MAX {
        return Err(conflit("50 scénarios actifs au plus : archivez-en un."));
    }
    Ok(())
}

async fn ecrire_niveau(
    conn: &mut PgConnection,
    etab: Uuid,
    scenario: Uuid,
    rang: i16,
    n: &SimNiveauDto,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_sim_niveau (etablissement_id, scenario_id, niveau_id, rang, effectif_base, divisions_base,
                heures_base_centiemes, niveau_suivant_id, taux_montee_bp, taux_redoublement_bp, entrants_annuels,
                eleves_par_division, heures_par_division_centiemes, origine)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(etab)
    .bind(scenario)
    .bind(n.niveau_id)
    .bind(rang)
    .bind(n.effectif_base as i32)
    .bind(n.divisions_base as i32)
    .bind(n.heures_base_centiemes as i32)
    .bind(n.niveau_suivant_id)
    .bind(n.taux_montee_bp as i32)
    .bind(n.taux_redoublement_bp as i32)
    .bind(n.entrants_annuels as i32)
    .bind(n.eleves_par_division as i16)
    .bind(n.heures_par_division_centiemes as i32)
    .bind(&n.origine)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn lire_niveaux(
    conn: &mut PgConnection,
    etab: Uuid,
    scenario: Uuid,
) -> Result<Vec<SimNiveauDto>, EntDbError> {
    let l: Vec<(Uuid, String, i32, i32, i32, Option<Uuid>, i32, i32, i32, i16, i32, String)> = sqlx::query_as(
        "SELECT s.niveau_id, n.libelle, s.effectif_base, s.divisions_base, s.heures_base_centiemes, s.niveau_suivant_id,
                s.taux_montee_bp, s.taux_redoublement_bp, s.entrants_annuels, s.eleves_par_division,
                s.heures_par_division_centiemes, s.origine
           FROM ent_sim_niveau s JOIN ent_niveau n ON n.etablissement_id = s.etablissement_id AND n.id = s.niveau_id
          WHERE s.etablissement_id = $1 AND s.scenario_id = $2 ORDER BY s.rang",
    )
    .bind(etab)
    .bind(scenario)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|x| SimNiveauDto {
            niveau_id: x.0,
            libelle: x.1,
            effectif_base: i64::from(x.2),
            divisions_base: i64::from(x.3),
            heures_base_centiemes: i64::from(x.4),
            niveau_suivant_id: x.5,
            taux_montee_bp: i64::from(x.6),
            taux_redoublement_bp: i64::from(x.7),
            entrants_annuels: i64::from(x.8),
            eleves_par_division: i64::from(x.9),
            heures_par_division_centiemes: i64::from(x.10),
            origine: x.11,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prorata_ne_perd_aucun_centieme() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(prorata(300, &[(a, 1), (b, 2)]), [(a, 100), (b, 200)]);
        assert_eq!(prorata(100, &[(a, 1), (b, 2)]), [(a, 33), (b, 67)]);
        assert!(prorata(100, &[]).is_empty());
        assert_eq!((divise(-50, 18), divise(50, 18), divise(0, 18)), (-3, 3, 0));
    }
}
