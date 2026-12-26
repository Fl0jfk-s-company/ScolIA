//! Anniversaires du jour et de la semaine. **Aucune date de naissance ni âge ne sort** : des noms, rangés par jour.
//! Personnel : jour et mois seulement, donnés par l'agent ou saisis par qui gère les personnels. Élèves : date de
//! naissance exacte et non contestée ; un élève protégé n'apparaît jamais, quel que soit le lecteur.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use domain_eleve::anniversaire::{jour_mois_valide, jours_fetes, lire_jour_mois, semaine};
use ent_auth::{Action, Role};
use ent_types::anniversaires::*;
use uuid::Uuid;

use crate::personnels::{db, introuvable, invalide};
use crate::personnels_import::{cellules, sans_accents};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;

/// Un tableau collé plus long n'est pas la liste du personnel d'un établissement.
const LIGNES_IMPORT_MAX: usize = 1000;

const AGENT_PRESENT: &str = "a.fusionne_dans_agent_id IS NULL AND p.fusionnee_dans IS NULL";

impl PgEnt {
    /// Droit de lire des élèves (celui du trombinoscope) et périmètre : `None` = aucun élève, `Some(None)` = tous.
    async fn anniversaires_perimetre_eleves(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tout_le_personnel: bool,
    ) -> Result<Option<Option<HashSet<Uuid>>>, EntDbError> {
        let lit_des_eleves = Role::parse(role).is_some_and(|r| {
            PgEnt::role_can_manage_eleves(role) || r.can_read_all_eleves() || r.can_faire_appel()
        });
        if !lit_des_eleves {
            return Ok(None);
        }
        if tout_le_personnel {
            return Ok(Some(None));
        }
        Ok(Some(
            self.eleves_suivis_restreints(etab, acteur, role).await?,
        ))
    }

    /// `du` absent = aujourd'hui (jour de l'établissement) ; `jours` de 1 à 7.
    pub async fn anniversaires_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: Option<NaiveDate>,
        jours: u32,
    ) -> Result<AnniversairesDto, EntDbError> {
        self.exiger_personnels(etab, acteur, role, Action::PersonnelsAnnuaire)
            .await?;
        if !(1..=7).contains(&jours) {
            return Err(invalide("Demandez de un à sept jours."));
        }
        let du = match du {
            Some(d) if (1900..=2200).contains(&d.year()) => d,
            Some(_) => return Err(invalide("Date illisible.")),
            None => self.aujourdhui_etablissement(etab).await?,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let montrer_eleves = structure::booleen(&mut tx, etab, "anniversaires.eleves").await?;
        let montrer_personnel =
            structure::booleen(&mut tx, etab, "anniversaires.personnel").await?;
        let tout =
            structure::booleen(&mut tx, etab, "anniversaires.eleves_tout_le_personnel").await?;
        tx.commit().await.map_err(db)?;
        let perimetre = if montrer_eleves {
            self.anniversaires_perimetre_eleves(etab, acteur, role, tout)
                .await?
        } else {
            None
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut sortie = Vec::new();
        for date in semaine(du).into_iter().take(jours as usize) {
            let (mois, jour): (Vec<i32>, Vec<i32>) = jours_fetes(date)
                .into_iter()
                .map(|(m, j)| (m as i32, j as i32))
                .unzip();
            let mut eleves = Vec::new();
            if let Some(perimetre) = &perimetre {
                let l: Vec<(Uuid, String, String, String)> = sqlx::query_as(
                    "SELECT e.id, e.prenom, e.nom, p.valeur
                       FROM ent_eleve e
                       JOIN ent_eleve_periode p ON p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id
                            AND p.kind = 'classe' AND p.date_debut <= $2 AND (p.date_fin IS NULL OR p.date_fin >= $2)
                      WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                        AND (e.date_entree IS NULL OR e.date_entree <= $2)
                        AND (e.date_sortie IS NULL OR e.date_sortie > $2)
                        AND COALESCE(e.date_naissance_precision, 'jour') = 'jour'
                        AND COALESCE(e.date_naissance_statut, 'declaree') <> 'contestee'
                        AND (extract(month FROM e.date_naissance)::int, extract(day FROM e.date_naissance)::int)
                            IN (SELECT * FROM unnest($3::int[], $4::int[]))
                        AND NOT ent_eleve_confidentiel($1, e.id)
                        AND NOT EXISTS (SELECT 1 FROM ent_anniversaire_retrait r
                                         WHERE r.etablissement_id = e.etablissement_id AND r.eleve_id = e.id)
                      ORDER BY p.valeur, e.nom, e.prenom",
                )
                .bind(etab)
                .bind(date)
                .bind(&mois)
                .bind(&jour)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let mut vus = HashSet::new();
                for (id, prenom, nom, classe) in l {
                    if perimetre.as_ref().is_none_or(|ids| ids.contains(&id)) && vus.insert(id) {
                        eleves.push(FeteEleveDto {
                            prenom,
                            nom,
                            classe,
                        });
                    }
                }
            }
            let mut personnels = Vec::new();
            if montrer_personnel {
                let l: Vec<(String, String, Option<String>)> = sqlx::query_as(&format!(
                    "SELECT COALESCE(p.prenom, ''), p.nom, f.libelle
                       FROM ent_agent_anniversaire b
                       JOIN ent_agent a ON a.etablissement_id = b.etablissement_id AND a.id = b.agent_id
                       JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                       LEFT JOIN LATERAL (
                            SELECT fo.libelle FROM ent_agent_fonction af JOIN ent_fonction fo ON fo.id = af.fonction_id
                             WHERE af.etablissement_id = a.etablissement_id AND af.agent_id = a.id AND af.principale
                               AND af.annule_le IS NULL AND af.du <= $2 AND (af.au IS NULL OR af.au >= $2)
                             LIMIT 1) f ON true
                      WHERE b.etablissement_id = $1 AND {AGENT_PRESENT} AND NOT a.identite_restreinte
                        AND ent_agent_etat(a.etablissement_id, a.id, $2) = 'actif'
                        AND (b.mois::int, b.jour::int) IN (SELECT * FROM unnest($3::int[], $4::int[]))
                        AND NOT EXISTS (SELECT 1 FROM ent_anniversaire_retrait r
                                         WHERE r.etablissement_id = a.etablissement_id AND r.agent_id = a.id)
                      ORDER BY lower(p.nom), lower(COALESCE(p.prenom, ''))"
                ))
                .bind(etab)
                .bind(date)
                .bind(&mois)
                .bind(&jour)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                personnels = l
                    .into_iter()
                    .map(|(prenom, nom, fonction)| FetePersonnelDto {
                        prenom,
                        nom,
                        fonction,
                    })
                    .collect();
            }
            sortie.push(FetesJourDto {
                date,
                eleves,
                personnels,
            });
        }
        Ok(AnniversairesDto { jours: sortie })
    }

    /// La fiche agent du compte appelant (personnel seulement).
    async fn anniversaires_mon_agent(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_personnels(etab, acteur, role, Action::PersonnelsAnnuaire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT a.id FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND p.user_id = $2 AND {AGENT_PRESENT}"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        agent.ok_or_else(introuvable)
    }

    async fn anniversaire_de_l_agent(
        &self,
        etab: Uuid,
        agent: Uuid,
    ) -> Result<MonAnniversaireDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(i16, i16)> =
            sqlx::query_as("SELECT jour, mois FROM ent_agent_anniversaire WHERE etablissement_id = $1 AND agent_id = $2")
                .bind(etab)
                .bind(agent)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let masque: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_anniversaire_retrait WHERE etablissement_id = $1 AND agent_id = $2)",
        )
        .bind(etab)
        .bind(agent)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(MonAnniversaireDto {
            jour: l.map(|x| x.0 as u32),
            mois: l.map(|x| x.1 as u32),
            masque,
        })
    }

    pub async fn mon_anniversaire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<MonAnniversaireDto, EntDbError> {
        let agent = self.anniversaires_mon_agent(etab, acteur, role).await?;
        self.anniversaire_de_l_agent(etab, agent).await
    }

    /// `agent = None` : le mien. `date = None` : effacer.
    pub async fn regler_anniversaire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        agent: Option<Uuid>,
        date: Option<JourMoisBody>,
    ) -> Result<MonAnniversaireDto, EntDbError> {
        let agent = match agent {
            None => self.anniversaires_mon_agent(etab, acteur, role).await?,
            Some(a) => {
                self.exiger_personnels(etab, acteur, role, Action::PersonnelsGerer)
                    .await?;
                self.anniversaires_agent_existe(etab, a).await?;
                a
            }
        };
        if let Some(d) = date {
            if !jour_mois_valide(d.jour, d.mois) {
                return Err(invalide("Ce jour n'existe pas."));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match date {
            Some(d) => {
                ecrire(&mut tx, etab, agent, d.jour, d.mois, acteur).await?;
            }
            None => {
                sqlx::query("DELETE FROM ent_agent_anniversaire WHERE etablissement_id = $1 AND agent_id = $2")
                    .bind(etab)
                    .bind(agent)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.anniversaire_de_l_agent(etab, agent).await
    }

    async fn anniversaires_agent_existe(&self, etab: Uuid, agent: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let vu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(agent)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        vu.then_some(()).ok_or_else(introuvable)
    }

    /// Droit sur le retrait : élève = scolarité ; agent = soi-même ou qui gère les personnels.
    async fn anniversaires_exiger_retrait(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: bool,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if eleve {
            if !self
                .a_action_etablissement(etab, acteur, role, Action::ElevesScolariteGerer)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let vu: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            return vu.then_some(()).ok_or_else(introuvable);
        }
        if self.anniversaires_mon_agent(etab, acteur, role).await.ok() == Some(id) {
            return Ok(());
        }
        self.exiger_personnels(etab, acteur, role, Action::PersonnelsGerer)
            .await?;
        self.anniversaires_agent_existe(etab, id).await
    }

    /// `retirer = None` : lecture seule de l'état.
    pub async fn retrait_anniversaire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: bool,
        id: Uuid,
        retirer: Option<bool>,
    ) -> Result<RetraitAnniversaireDto, EntDbError> {
        self.anniversaires_exiger_retrait(etab, acteur, role, eleve, id)
            .await?;
        let colonne = if eleve { "eleve_id" } else { "agent_id" };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match retirer {
            Some(true) => {
                sqlx::query(&format!(
                    "INSERT INTO ent_anniversaire_retrait (etablissement_id, {colonne}, demande_par)
                     VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"
                ))
                .bind(etab)
                .bind(id)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            Some(false) => {
                sqlx::query(&format!("DELETE FROM ent_anniversaire_retrait WHERE etablissement_id = $1 AND {colonne} = $2"))
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            None => {}
        }
        let retire: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM ent_anniversaire_retrait WHERE etablissement_id = $1 AND {colonne} = $2)"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RetraitAnniversaireDto { retire })
    }

    /// Rapprochement par nom et prénom ; un homonyme n'est jamais deviné.
    pub async fn importer_anniversaires_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &ImportAnniversairesBody,
    ) -> Result<ImportAnniversairesResultat, EntDbError> {
        self.exiger_personnels(etab, acteur, role, Action::PersonnelsGerer)
            .await?;
        let lignes: Vec<(usize, &str)> = body
            .contenu
            .trim_start_matches('\u{feff}')
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
            .collect();
        if lignes.is_empty() {
            return Err(invalide("Collez le tableau : Nom ; Prénom ; JJ/MM."));
        }
        if lignes.len() > LIGNES_IMPORT_MAX {
            return Err(invalide("1000 lignes au plus."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agents: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(&format!(
            "SELECT a.id, p.nom, p.prenom FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND {AGENT_PRESENT}"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let cle = |nom: &str, prenom: &str| (sans_accents(nom.trim()), sans_accents(prenom.trim()));
        let mut index: HashMap<(String, String), Vec<(Uuid, String)>> = HashMap::new();
        for (id, nom, prenom) in agents {
            let prenom = prenom.unwrap_or_default();
            index
                .entry(cle(&nom, &prenom))
                .or_default()
                .push((id, format!("{prenom} {nom}").trim().to_string()));
        }
        let mut r = ImportAnniversairesResultat::default();
        let mut vus = HashSet::new();
        for (rang, (no, ligne)) in lignes.iter().enumerate() {
            let sep = ['\t', ';', ',']
                .into_iter()
                .find(|s| ligne.contains(*s))
                .unwrap_or(';');
            let c = cellules(ligne, sep);
            let (nom, prenom, date) = (
                c.first().map(String::as_str).unwrap_or(""),
                c.get(1).map(String::as_str).unwrap_or(""),
                c.get(2).map(String::as_str).unwrap_or(""),
            );
            let Some((jour, mois)) = lire_jour_mois(date) else {
                // Une première ligne de titres est ignorée sans bruit.
                if !(rang == 0 && sans_accents(ligne).contains("nom")) {
                    r.refusees.push(format!(
                        "Ligne {} : date illisible (attendu JJ/MM).",
                        no + 1
                    ));
                }
                continue;
            };
            match index.get(&cle(nom, prenom)).map(Vec::as_slice) {
                Some([(id, affiche)]) if vus.insert(*id) => {
                    r.reconnus.push(LigneImportAnniversaireDto {
                        agent_id: *id,
                        nom: affiche.clone(),
                        jour,
                        mois,
                    });
                }
                Some([_]) => r.refusees.push(format!(
                    "Ligne {} : cette personne figure déjà plus haut.",
                    no + 1
                )),
                Some(_) => r.refusees.push(format!(
                    "Ligne {} : plusieurs personnes portent ce nom ; saisissez-la à la main.",
                    no + 1
                )),
                None => r.refusees.push(format!(
                    "Ligne {} : personne inconnue parmi le personnel.",
                    no + 1
                )),
            }
        }
        if body.confirmer {
            for l in &r.reconnus {
                ecrire(&mut tx, etab, l.agent_id, l.jour, l.mois, acteur).await?;
            }
            tx.commit().await.map_err(db)?;
            r.enregistre = true;
        }
        Ok(r)
    }
}

async fn ecrire(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    agent: Uuid,
    jour: u32,
    mois: u32,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_agent_anniversaire (etablissement_id, agent_id, jour, mois, saisi_par)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (etablissement_id, agent_id)
         DO UPDATE SET jour = EXCLUDED.jour, mois = EXCLUDED.mois, saisi_par = EXCLUDED.saisi_par, maj_le = now()",
    )
    .bind(etab)
    .bind(agent)
    .bind(jour as i16)
    .bind(mois as i16)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}
