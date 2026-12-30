//! Socle 28, lot MS7 : l'année de doublon. Un tableau de l'outil officiel est comparé à ScolIA ; seuls les écarts et la mesure sont
//! gardés, jamais le tableau. ScolIA ne corrige rien d'elle-même : chaque écart se décide.

use crate::internat_nuit::{conflit, db, refus};
use crate::portes::journal_mes;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::doublon::*;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

/// Élèves comparés au plus pour les moyennes : chacune est calculée par le moteur de notes.
const MOYENNES_MAX: usize = 400;

/// Les avis aux familles d'un module en doublon ou en suivi restent à l'outil officiel tant que la direction ne les a pas confiés à
/// ScolIA (R-MSE9). Seule la vie scolaire avise aujourd'hui les familles seule ; un module en usage réel avise toujours.
pub(crate) async fn avis_familles_confies_ailleurs(
    conn: &mut PgConnection,
    etab: Uuid,
    nature: &str,
) -> Result<bool, sqlx::Error> {
    let destinee_aux_familles = nature.starts_with("vie_scolaire.")
        && crate::ntf::catalogue::NATURES
            .iter()
            .any(|n| n.code == nature && n.sujet == crate::ntf::contrat::TypeSujet::Eleve);
    if !destinee_aux_familles {
        return Ok(false);
    }
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM mes_module WHERE etablissement_id = $1 AND module_code = 'assiduite'
                           AND regime <> 'officiel' AND NOT avise_familles)",
    )
    .bind(etab)
    .fetch_one(conn)
    .await
}

async fn effectifs(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<LigneScolia>, EntDbError> {
    let l: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT c.id, coalesce(nullif(btrim(c.libelle), ''), c.code),
                (SELECT count(*) FROM ent_affectation a
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                  WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                    AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
                    AND (e.date_sortie IS NULL OR e.date_sortie > $2))
           FROM ent_classe c JOIN ent_annee_scolaire an ON an.etablissement_id = c.etablissement_id AND an.id = c.annee_id
          WHERE c.etablissement_id = $1 AND $2 BETWEEN an.date_debut AND an.date_fin",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle, n)| LigneScolia {
            id,
            ine: None,
            libelle,
            valeurs: vec![Some(n)],
        })
        .collect())
}

/// Élèves présents au moins un jour de la période, avec leur état civil : c'est lui que porte l'outil officiel.
async fn eleves(
    conn: &mut PgConnection,
    etab: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<(Uuid, Option<String>, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT e.id, upper(nullif(btrim(e.ine), '')), e.nom || ' ' || e.prenom
           FROM ent_eleve e JOIN ent_affectation a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
          WHERE e.etablissement_id = $1 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $2)",
    )
    .bind(etab)
    .bind(du)
    .bind(au)
    .fetch_all(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    pub async fn doublon(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<DoublonVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            String,
            NaiveDate,
            NaiveDate,
            NaiveDate,
            i32,
            i32,
            i64,
            DateTime<Utc>,
            String,
        );
        let depots: Vec<L> = sqlx::query_as(
            "SELECT d.id, d.domaine, d.periode_debut, d.periode_fin, d.semaine, d.elements, d.concordants,
                    (SELECT count(*) FROM rep_doublon_ecart e WHERE e.etablissement_id = d.etablissement_id AND e.depot_id = d.id
                        AND e.etat = 'ouvert'),
                    d.depose_le, coalesce(nullif(btrim(u.display_name), ''), u.email)
               FROM rep_doublon_depot d JOIN ent_user u ON u.id = d.depose_par
              WHERE d.etablissement_id = $1 ORDER BY d.depose_le DESC, d.id LIMIT 150",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let periodes: Vec<(Uuid, String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT p.id, p.libelle, p.date_debut, p.date_fin FROM ent_periode p
               JOIN ent_annee_scolaire a ON a.etablissement_id = p.etablissement_id AND a.id = p.annee_id
              WHERE p.etablissement_id = $1 AND a.courante ORDER BY p.date_debut, p.libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let m: Option<(String, bool)> =
            sqlx::query_as("SELECT regime, avise_familles FROM mes_module WHERE etablissement_id = $1 AND module_code = 'assiduite'")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (regime, avise) = m.unwrap_or_else(|| ("officiel".into(), false));
        Ok(DoublonVue {
            depots: depots
                .into_iter()
                .map(
                    |(
                        id,
                        domaine,
                        periode_debut,
                        periode_fin,
                        semaine,
                        elements,
                        concordants,
                        ecarts_ouverts,
                        depose_le,
                        depose_par,
                    )| DepotVue {
                        id,
                        domaine,
                        periode_debut,
                        periode_fin,
                        semaine,
                        elements,
                        concordants,
                        ecarts_ouverts,
                        depose_le,
                        depose_par,
                    },
                )
                .collect(),
            periodes: periodes
                .into_iter()
                .map(|(id, libelle, debut, fin)| PeriodeDoublon {
                    id,
                    libelle,
                    debut,
                    fin,
                })
                .collect(),
            scolia_avise: regime == "officiel" || avise,
            regime_absences: regime,
        })
    }

    /// Compare un tableau de l'outil officiel, déjà lu par `lire_tableau`. Ses lignes ne sont jamais écrites, sauf celles sans
    /// correspondance, comme écart.
    pub async fn doublon_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &DeposerDoublon,
        officiel: &[LigneOfficielle],
    ) -> Result<Uuid, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        if b.periode_fin < b.periode_debut || (b.periode_fin - b.periode_debut).num_days() > 366 {
            return Err(refus("la période va d'un jour à un an, dans l'ordre"));
        }
        if b.periode_debut > domain_eleve::horloge::jour_paris() + Duration::days(1) {
            return Err(refus("la période n'a pas commencé"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let scolia = match b.domaine.as_str() {
            "effectifs" => effectifs(&mut tx, etab, b.periode_fin).await?,
            "absences" => {
                let liste = eleves(&mut tx, etab, b.periode_debut, b.periode_fin).await?;
                tx.commit().await.map_err(db)?;
                let mut n: HashMap<Uuid, (i64, i64)> = HashMap::new();
                for d in self
                    .calculer_demi_journees(etab, None, b.periode_debut, b.periode_fin)
                    .await?
                {
                    if d.compte && d.jour >= b.periode_debut && d.jour <= b.periode_fin {
                        let x = n.entry(d.eleve_id).or_default();
                        x.0 += 1;
                        x.1 += i64::from(d.non_justifiee);
                    }
                }
                tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                liste
                    .into_iter()
                    .map(|(id, ine, libelle)| {
                        let (a, i) = n.get(&id).copied().unwrap_or_default();
                        LigneScolia {
                            id,
                            ine,
                            libelle,
                            valeurs: vec![Some(a), Some(i)],
                        }
                    })
                    .collect()
            }
            "retards" => {
                let comptes: Vec<(Uuid, i64)> = sqlx::query_as(
                    "SELECT eleve_id, count(*)::bigint FROM ent_retard
                      WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 GROUP BY eleve_id",
                )
                .bind(etab)
                .bind(b.periode_debut)
                .bind(b.periode_fin)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let n: HashMap<Uuid, i64> = comptes.into_iter().collect();
                eleves(&mut tx, etab, b.periode_debut, b.periode_fin)
                    .await?
                    .into_iter()
                    .map(|(id, ine, libelle)| LigneScolia {
                        id,
                        ine,
                        libelle,
                        valeurs: vec![Some(n.get(&id).copied().unwrap_or(0))],
                    })
                    .collect()
            }
            "moyennes" => {
                let periode = b
                    .periode_id
                    .ok_or(refus("choisissez la période de notes"))?;
                if officiel.len() > MOYENNES_MAX {
                    return Err(refus(
                        "400 élèves au plus par tableau de moyennes : déposez un niveau à la fois",
                    ));
                }
                let mut out = Vec::with_capacity(officiel.len());
                let voulus: std::collections::HashSet<String> =
                    officiel.iter().map(|o| cle_nom(&o.libelle)).collect();
                let ines: std::collections::HashSet<&str> =
                    officiel.iter().filter_map(|o| o.ine.as_deref()).collect();
                for (id, ine, libelle) in
                    eleves(&mut tx, etab, b.periode_debut, b.periode_fin).await?
                {
                    // Seuls les élèves du tableau sont calculés : un niveau à la fois ne fait pas apparaître les autres.
                    if !ine.as_deref().is_some_and(|x| ines.contains(x))
                        && !voulus.contains(&cle_nom(&libelle))
                    {
                        continue;
                    }
                    let m = crate::evaluations_v1::moyennes_tx(&mut tx, etab, id, periode, false)
                        .await?;
                    out.push(LigneScolia {
                        id,
                        ine,
                        libelle,
                        valeurs: vec![m.generale.affichee_m.map(|x| (x + 5) / 10)],
                    });
                }
                out
            }
            _ => return Err(refus("comparaison inconnue")),
        };
        let r = comparer(&b.domaine, &scolia, officiel);
        if r.ecarts.len() > ECARTS_MAX {
            return Err(conflit(
                "plus de 2 000 écarts : ce tableau ne correspond sans doute pas à cette période",
            ));
        }
        let id = Uuid::new_v4();
        let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let lundi =
            aujourdhui - Duration::days(i64::from(aujourdhui.weekday().num_days_from_monday()));
        sqlx::query(
            "INSERT INTO rep_doublon_depot (id, etablissement_id, domaine, periode_debut, periode_fin, semaine, elements, concordants, depose_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.domaine)
        .bind(b.periode_debut)
        .bind(b.periode_fin)
        .bind(lundi)
        .bind(r.elements as i32)
        .bind(r.concordants as i32)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for e in &r.ecarts {
            let (eleve, classe) = if b.domaine == "effectifs" {
                (None, e.sujet)
            } else {
                (e.sujet, None)
            };
            sqlx::query(
                "INSERT INTO rep_doublon_ecart (id, etablissement_id, depot_id, eleve_id, classe_id, libelle_officiel, indicateur,
                                                valeur_scolia, valeur_officiel, nature)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(classe)
            .bind(&e.libelle_officiel)
            .bind(e.indicateur)
            .bind(&e.scolia)
            .bind(&e.officiel)
            .bind(e.nature)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "doublon",
            &format!(
                "{} comparés à l'outil officiel : {} concordants sur {}",
                titre_domaine(&b.domaine),
                r.concordants,
                r.elements
            ),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn doublon_ecarts(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        depot: Uuid,
    ) -> Result<Vec<EcartVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            String,
            Option<Uuid>,
            String,
            Option<String>,
            Option<String>,
            String,
            String,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT x.id, coalesce(e.nom || ' ' || e.prenom, nullif(btrim(c.libelle), ''), c.code, x.libelle_officiel, 'Sans nom'), x.eleve_id,
                    x.indicateur, x.valeur_scolia, x.valeur_officiel, x.nature, x.etat, x.explication
               FROM rep_doublon_ecart x
               LEFT JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
               LEFT JOIN ent_classe c ON c.etablissement_id = x.etablissement_id AND c.id = x.classe_id
              WHERE x.etablissement_id = $1 AND x.depot_id = $2
              ORDER BY x.etat <> 'ouvert', 2, x.indicateur, x.id",
        )
        .bind(etab)
        .bind(depot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Un élève que la personne ne peut pas voir reste compté, sans nom ni valeur.
        let mut caches = std::collections::HashSet::new();
        for e in l
            .iter()
            .filter_map(|x| x.2)
            .collect::<std::collections::HashSet<_>>()
        {
            match self.exiger_eleve_visible(etab, acteur, role, e).await {
                Ok(()) => {}
                Err(EntDbError::Domain(_) | EntDbError::Forbidden) => {
                    caches.insert(e);
                }
                Err(e) => return Err(e),
            }
        }
        let l = l.into_iter().map(|mut x| {
            if x.2.is_some_and(|e| caches.contains(&e)) {
                (x.1, x.2, x.4, x.5, x.8) = ("Élève protégé".into(), None, None, None, None);
            }
            x
        });
        Ok(l.map(
            |(
                id,
                sujet,
                eleve_id,
                indicateur,
                valeur_scolia,
                valeur_officiel,
                nature,
                etat,
                explication,
            )| EcartVue {
                id,
                sujet,
                eleve_id,
                indicateur,
                valeur_scolia,
                valeur_officiel,
                nature,
                etat,
                explication,
            },
        )
        .collect())
    }

    /// Expliquer, signaler à l'équipe ScolIA ou rouvrir un écart. Le signalement ne porte ni nom ni valeur d'élève.
    pub async fn doublon_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ecart: Uuid,
        b: &TraiterEcart,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        let texte = b
            .explication
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if texte.is_some_and(|t| !(3..=500).contains(&t.chars().count())) {
            return Err(refus("l'explication tient en 3 à 500 caractères"));
        }
        if !["explique", "signale", "ouvert"].contains(&b.etat.as_str()) {
            return Err(refus("état inconnu"));
        }
        if b.etat == "explique" && texte.is_none() {
            return Err(refus("dites en une phrase d'où vient l'écart"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant: Option<(String, String, String, String)> = sqlx::query_as(
            "SELECT x.etat, x.indicateur, x.nature, d.domaine FROM rep_doublon_ecart x
               JOIN rep_doublon_depot d ON d.etablissement_id = x.etablissement_id AND d.id = x.depot_id
              WHERE x.etablissement_id = $1 AND x.id = $2 FOR UPDATE OF x",
        )
        .bind(etab)
        .bind(ecart)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, indicateur, nature, domaine) =
            avant.ok_or(domain_eleve::DomainError::NotFound)?;
        if etat == b.etat && b.etat == "signale" {
            return Err(conflit("cet écart est déjà signalé"));
        }
        let ferme = b.etat != "ouvert";
        sqlx::query(
            "UPDATE rep_doublon_ecart SET etat = $3, explication = CASE WHEN $4 THEN coalesce($5, explication) END,
                    traite_par = CASE WHEN $4 THEN $6::uuid END, traite_le = CASE WHEN $4 THEN now() END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ecart)
        .bind(&b.etat)
        .bind(ferme)
        .bind(texte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if b.etat == "signale" {
            sqlx::query(
                "INSERT INTO mes_retour (id, etablissement_id, auteur_user_id, nature, ecran_code, version, texte)
                 VALUES ($1,$2,$3,'ecart_doublon','direction/doublon',$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(acteur)
            .bind(env!("CARGO_PKG_VERSION"))
            .bind(format!(
                "Écart avec l'outil officiel. {} : {} ({}). Référence {}.",
                titre_domaine(&domaine),
                libelle_indicateur(&indicateur).to_lowercase(),
                libelle_ecart(&nature).to_lowercase(),
                &ecart.simple().to_string()[..8]
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Un professeur compare ses propres moyennes à celles de l'autre logiciel : un cours où il saisit, une période (MSE-206). Rien
    /// n'est gardé, ni le tableau ni le résultat ; personne d'autre n'en est averti.
    pub async fn doublon_mes_notes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cours: Uuid,
        periode: Uuid,
        officiel: &[LigneOfficielle],
    ) -> Result<MesNotesComparees, EntDbError> {
        // Casquette de parent : les droits du professeur ne suivent pas.
        if !ent_auth::Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Jour de référence : aujourd'hui pendant la période, sinon son dernier (ou premier) jour.
        let jour: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT least(greatest(ent_aujourdhui_etab($1), p.date_debut), p.date_fin) FROM ent_periode p
              WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let jour = jour.ok_or(domain_eleve::DomainError::NotFound)?;
        let matiere: Option<Uuid> = sqlx::query_scalar(
            "SELECT coalesce(c.matiere_id, c.id) FROM ent_cours c
              WHERE c.etablissement_id = $1 AND c.id = $2 AND ent_prof_sur_cours($1, c.id, $3, $4, true)",
        )
        .bind(etab)
        .bind(cours)
        .bind(acteur)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let matiere = matiere.ok_or(EntDbError::Forbidden)?;
        let liste: Vec<(Uuid, Option<String>, String)> = sqlx::query_as(
            "SELECT e.id, upper(nullif(btrim(e.ine), '')), e.nom || ' ' || e.prenom FROM ent_public_cours_jour($1, $2, $3) x
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id ORDER BY 3, 1",
        )
        .bind(etab)
        .bind(jour)
        .bind(cours)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut scolia = Vec::with_capacity(liste.len());
        for (id, ine, libelle) in liste {
            let m = crate::evaluations_v1::moyennes_tx(&mut tx, etab, id, periode, false).await?;
            let x = m
                .matieres
                .iter()
                .find(|x| x.matiere_id == matiere)
                .and_then(|x| x.moyenne.affichee_m);
            scolia.push(LigneScolia {
                id,
                ine,
                libelle,
                valeurs: vec![x.map(|x| (x + 5) / 10)],
            });
        }
        let r = comparer("moyennes", &scolia, officiel);
        let nom = |id: Option<Uuid>| {
            id.and_then(|i| scolia.iter().find(|l| l.id == i))
                .map(|l| l.libelle.clone())
        };
        Ok(MesNotesComparees {
            elements: r.elements as i64,
            concordants: r.concordants as i64,
            ecarts: r
                .ecarts
                .iter()
                .map(|e| EcartMesNotes {
                    eleve: nom(e.sujet)
                        .or_else(|| e.libelle_officiel.clone())
                        .unwrap_or_default(),
                    valeur_scolia: e.scolia.clone(),
                    valeur_officiel: e.officiel.clone(),
                    nature: e.nature.into(),
                })
                .collect(),
        })
    }
}
