//! Socle 30 (assistant IA), lot CH4a : exécution d'une tâche **dans la requête**, porte de décision d'abord, orchestrateur pur ensuite, journal
//! de l'IA à chaque demande (refus compris). Les deux premières tâches sont déterministes (`assistant.etat`, `assistant.journal`) : elles
//! tournent même si le modèle est coupé, plafonné ou absent (R-CH25). Le fournisseur est nul tant que le lot CH8 n'a pas branché d'adaptateur.

use crate::ia_journal::{
    ia_journal_ecrire, AlerteIa, CapaciteJournal, DecisionJournal, EntreeJournal,
};
use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_ia::fournisseur::FournisseurNul;
use ent_ia::orchestrateur::{executer_tache, AlerteOrchestrateur, Entree, Origine, VueLue};
use ent_ia::{Profil, Refus, Sensibilite};
use uuid::Uuid;

/// Réponse d'une tâche, sans aucun identifiant interne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReponseTache {
    pub texte: String,
    pub avec_modele: bool,
    pub partielle: bool,
}

fn refus_journal(r: Refus) -> DecisionJournal {
    match r {
        Refus::IaDesactivee => DecisionJournal::Coupe,
        Refus::DroitAbsent(_) | Refus::ProfilNonPrevu | Refus::TacheFermee => {
            DecisionJournal::RefuseDroit
        }
        Refus::ModeleIndisponible => DecisionJournal::Indisponible,
    }
}

impl PgEnt {
    /// Exécute une tâche pour la personne. Tout refus rend le **même** `Forbidden` neutre (on ne dit pas pourquoi), après avoir écrit une ligne
    /// de journal. Le texte de la demande n'existe pas : une tâche typée n'a pas de question libre.
    pub async fn ia_tache_executer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
    ) -> Result<ReponseTache, EntDbError> {
        let tache = ent_ia::tache(tache_code).ok_or(EntDbError::Forbidden)?;
        let profil = if matches!(role, "parent" | "eleve") {
            Profil::Responsable
        } else {
            Profil::Personnel
        };
        let decision = self
            .ia_decider(etab, acteur, role, profil, tache.code)
            .await?;
        let decision = match decision {
            Ok(d) => d,
            Err(r) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                ia_journal_ecrire(
                    &mut tx,
                    etab,
                    &EntreeJournal::simple(acteur, profil, tache.code, refus_journal(r)),
                )
                .await?;
                tx.commit().await.map_err(db)?;
                return Err(EntDbError::Forbidden);
            }
        };
        let debut = std::time::Instant::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut lectures = Vec::new();
        let mut capacites = Vec::new();
        for id in tache.capacites {
            let (texte, nb) = match *id {
                "assistant.etat.lire" => lire_etat(&mut tx, etab, profil).await?,
                "assistant.journal.resumer" => resumer_journal(&mut tx, etab).await?,
                // CH6a : même périmètre que les écrans (`classes_dans_perimetre`), jamais celui du modèle.
                "structure.classe.lire" => {
                    let perimetre = self.classes_dans_perimetre(etab, acteur, role).await?;
                    lire_classes(&mut tx, etab, perimetre).await?
                }
                _ => return Err(EntDbError::Forbidden),
            };
            capacites.push(CapaciteJournal {
                capacite_id: id,
                decision: DecisionJournal::Autorise,
                nb_resultats: nb,
                cible: None,
            });
            lectures.push(VueLue {
                capacite_id: id,
                texte,
                non_fiable: false,
            });
        }
        let nonce = Uuid::new_v4().simple().to_string();
        let sortie = executer_tache(
            &Entree {
                tache,
                mode: decision.mode,
                lectures: &lectures,
                jetons_connus: &[],
                nonce: &nonce,
            },
            &FournisseurNul,
        );
        let mut e = EntreeJournal::simple(
            acteur,
            profil,
            tache.code,
            if sortie.partielle {
                DecisionJournal::Partielle
            } else {
                DecisionJournal::Autorise
            },
        );
        e.avec_modele = sortie.origine == Origine::Modele;
        e.jetons_entree = sortie.jetons_entree;
        e.jetons_sortie = sortie.jetons_sortie;
        e.duree_ms = u32::try_from(debut.elapsed().as_millis()).unwrap_or(u32::MAX);
        e.capacites = capacites;
        e.donnees = vec![(Sensibilite::C0, lectures.len() as u32)];
        e.alertes = sortie
            .alertes
            .iter()
            .map(|a| match a {
                AlerteOrchestrateur::InjectionSuspectee => AlerteIa::InjectionSuspectee,
                AlerteOrchestrateur::SortieRejetee => AlerteIa::SortieRejetee,
                AlerteOrchestrateur::BudgetDepasse => AlerteIa::BudgetDepasse,
                AlerteOrchestrateur::FournisseurIndisponible => AlerteIa::FournisseurIndisponible,
            })
            .collect();
        ia_journal_ecrire(&mut tx, etab, &e).await?;
        tx.commit().await.map_err(db)?;
        Ok(ReponseTache {
            texte: sortie.texte,
            avec_modele: e.avec_modele,
            partielle: sortie.partielle,
        })
    }
}

async fn lire_etat(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    profil: Profil,
) -> Result<(String, u32), EntDbError> {
    let actif: Option<bool> =
        sqlx::query_scalar("SELECT actif FROM ent_ia_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let ouvertes: Vec<String> = sqlx::query_scalar(
        "SELECT tache_code FROM ent_ia_tache_ouverte WHERE etablissement_id = $1 AND profil = $2 AND ouverte ORDER BY tache_code",
    )
    .bind(etab)
    .bind(profil.code())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ouvertes: Vec<String> = ouvertes
        .into_iter()
        .filter(|c| ent_ia::tache(c).is_some())
        .collect();
    let etat = if actif == Some(true) {
        "L'assistant est actif dans votre établissement."
    } else {
        "L'assistant est coupé dans votre établissement."
    };
    let texte = if ouvertes.is_empty() {
        format!("{etat} Aucune tâche supplémentaire n'est ouverte pour votre profil : seules les tâches sans modèle sont disponibles.")
    } else {
        format!(
            "{etat} Tâches ouvertes pour votre profil : {}.",
            ouvertes.join(", ")
        )
    };
    Ok((texte, 1))
}

async fn resumer_journal(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
) -> Result<(String, u32), EntDbError> {
    let lignes: Vec<(String, bool, i64)> = sqlx::query_as(
        "SELECT tache_code, avec_modele, count(*) FROM ent_ia_journal
          WHERE etablissement_id = $1 AND created_at >= now() - interval '7 days'
          GROUP BY tache_code, avec_modele ORDER BY tache_code, avec_modele",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let refus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ia_journal WHERE etablissement_id = $1 AND created_at >= now() - interval '7 days' AND decision <> 'autorise'",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if lignes.is_empty() {
        return Ok((
            "Aucune demande à l'assistant sur les 7 derniers jours.".to_owned(),
            0,
        ));
    }
    let total: i64 = lignes.iter().map(|(_, _, n)| n).sum();
    let detail: Vec<String> = lignes
        .iter()
        .map(|(t, m, n)| {
            format!(
                "{t} : {n} ({})",
                if *m { "avec modèle" } else { "sans modèle" }
            )
        })
        .collect();
    Ok((format!("Sur les 7 derniers jours : {total} demande(s), dont {refus} refusée(s) ou coupée(s). {}.", detail.join(" ; ")), lignes.len() as u32))
}

/// Classes et effectifs (socle 5), **dans le périmètre de la personne** : `None` = aucune restriction, sinon seulement ces classes.
/// Aucune liste nominative. Volume borné par le registre (100).
async fn lire_classes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    perimetre: Option<std::collections::HashSet<String>>,
) -> Result<(String, u32), EntDbError> {
    let mut lignes: Vec<(String, i64)> = sqlx::query_as(
        "SELECT classe, count(*)::bigint FROM ent_eleve
          WHERE etablissement_id = $1 AND classe IS NOT NULL
          GROUP BY classe ORDER BY classe LIMIT 500",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(p) = &perimetre {
        lignes.retain(|(c, _)| p.contains(c));
    }
    lignes.truncate(100);
    if lignes.is_empty() {
        return Ok(("Aucune classe dans votre périmètre.".to_owned(), 0));
    }
    let detail: Vec<String> = lignes.iter().map(|(c, n)| format!("{c} : {n} élève(s)")).collect();
    Ok((format!("Classes de votre périmètre : {}.", detail.join(" ; ")), lignes.len() as u32))
}
