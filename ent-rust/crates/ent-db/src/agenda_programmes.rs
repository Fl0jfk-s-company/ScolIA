//! Programmes d'interventions par classe (socle 19, lot AG6b, `19_AGENDA_RDV.md` §12.2) : EVARS,
//! prévention, citoyenneté. Personnel seulement.
//!
//! Droits : `agenda.programmes.lire` pour voir et se positionner ; `agenda.programmes.parametrer` pour créer,
//! désigner les responsables et décrire les séances ; gérer un programme = en être responsable (ou paramétrer).
//! Un seul positionnement actif par séance et par classe ; un refus ou un retrait la libère.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use chrono::{NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda_programmes::*;
use ent_types::agenda_sessions::OptionLibelle;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::agenda::nettoyer;
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

mod export;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn est_famille(role: &str) -> bool {
    matches!(role, "parent" | "eleve")
}

fn texte_libre(
    t: Option<&str>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if t.chars().count() <= max => Ok(Some(t.to_string())),
        Some(_) => Err(invalide(msg)),
    }
}

/// L'intervenant désigné respecte-t-il la contrainte de la séance ? `role` : rôle du compte, absent
/// pour un intervenant extérieur.
pub fn contrainte_respectee(contrainte: &str, role: Option<&str>) -> bool {
    match (contrainte, role) {
        ("exterieur", None) => true,
        ("sante_social", Some(r)) => matches!(r, "psy" | "infirmerie"),
        ("libre", Some(r)) => !est_famille(r),
        _ => false,
    }
}

fn creneau_valide(s: &SaisiePositionnement) -> Result<(), EntDbError> {
    match (s.heure_debut, s.heure_fin) {
        (None, None) => Ok(()),
        (Some(d), Some(f)) if f > d && s.jour.is_some() => Ok(()),
        _ => Err(invalide(
            "créneau : un jour, une heure de début et une heure de fin qui la suit",
        )),
    }
}

async fn est_responsable(
    conn: &mut PgConnection,
    etab: Uuid,
    programme: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    let (r,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_agenda_programme_resp
          WHERE etablissement_id = $1 AND programme_id = $2 AND user_id = $3)",
    )
    .bind(etab)
    .bind(programme)
    .bind(user)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r)
}

async fn role_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<String, EntDbError> {
    let role: Option<(String,)> = sqlx::query_as(
        "SELECT role FROM ent_membership
          WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert' AND role NOT IN ('parent', 'eleve')
          LIMIT 1",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    role.map(|(r,)| r)
        .ok_or_else(|| invalide("seuls des comptes du personnel peuvent être désignés"))
}

async fn fait(
    conn: &mut PgConnection,
    etab: Uuid,
    positionnement: Uuid,
    fait: &str,
    par: Uuid,
    commentaire: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_agenda_positionnement_fait
            (id, etablissement_id, positionnement_id, fait, par_user_id, commentaire)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(positionnement)
    .bind(fait)
    .bind(par)
    .bind(commentaire)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Avise les responsables du programme (jamais l'auteur du geste).
async fn prevenir_responsables(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    acteur: Uuid,
    positionnement: Uuid,
    programme: Uuid,
    corps: &str,
) -> Result<(), EntDbError> {
    let responsables: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM ent_agenda_programme_resp WHERE etablissement_id = $1 AND programme_id = $2",
    )
    .bind(etab)
    .bind(programme)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    for (u,) in responsables {
        prevenir(tx, etab, acteur, positionnement, u, corps).await?;
    }
    Ok(())
}

async fn prevenir(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    acteur: Uuid,
    positionnement: Uuid,
    destinataire: Uuid,
    corps: &str,
) -> Result<(), EntDbError> {
    if destinataire == acteur {
        return Ok(());
    }
    let evt = tx
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: "agenda.programme_positionnement".to_string(),
            aggregate: AggregateKind::AgendaEvenement,
            aggregate_id: positionnement,
            eleve_id: None,
            payload: json!({ "positionnement_id": positionnement }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
    notifier_personne(
        tx,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: destinataire,
            kind: "programme_intervention",
            titre: "Programme d'interventions",
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "evenement",
            source_id: positionnement,
            cle_dedup: format!("programme:{positionnement}:{}", evt.id),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        evt.id,
        Utc::now(),
    )
    .await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
struct Positionnement {
    programme_id: Uuid,
    theme: String,
    intervenant_user_id: Option<Uuid>,
    propose_par_user_id: Uuid,
    statut: String,
    jour: Option<NaiveDate>,
    heure_debut: Option<NaiveTime>,
    heure_fin: Option<NaiveTime>,
}

async fn charger_positionnement(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Positionnement, EntDbError> {
    sqlx::query_as(
        "SELECT s.programme_id, s.theme, p.intervenant_user_id,
                p.propose_par_user_id, p.statut, p.jour, p.heure_debut, p.heure_fin
           FROM ent_agenda_positionnement p
           JOIN ent_agenda_seance_type s
             ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_type_id
          WHERE p.etablissement_id = $1 AND p.id = $2 FOR UPDATE OF p",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    async fn exiger_programmes_lire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_action_etab(etab, user, role, Action::AgendaProgrammesLire)
            .await
    }

    async fn parametre_programmes(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, user, role, Action::AgendaProgrammesParametrer)
            .await
    }

    pub async fn programmes_lister(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ListeProgrammes, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        let peut_parametrer = self.parametre_programmes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let programmes: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT p.id, p.intitule, EXISTS (SELECT 1 FROM ent_agenda_programme_resp r
                      WHERE r.etablissement_id = $1 AND r.programme_id = p.id AND r.user_id = $2)
               FROM ent_agenda_programme p WHERE p.etablissement_id = $1 ORDER BY p.intitule LIMIT 200",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let miens: Vec<(Uuid, String, String, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT g.id, g.intitule, s.theme, c.libelle, p.statut, p.jour
               FROM ent_agenda_positionnement p
               JOIN ent_agenda_seance_type s
                 ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_type_id
               JOIN ent_agenda_programme g
                 ON g.etablissement_id = s.etablissement_id AND g.id = s.programme_id
               JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.id = p.classe_id
              WHERE p.etablissement_id = $1 AND p.intervenant_user_id = $2 AND p.statut <> 'retire'
              ORDER BY p.jour NULLS LAST, c.libelle LIMIT 200",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ListeProgrammes {
            programmes: programmes
                .into_iter()
                .map(|(id, intitule, resp)| ProgrammeResume {
                    id,
                    intitule,
                    je_gere: resp || peut_parametrer,
                })
                .collect(),
            peut_parametrer,
            mes_positionnements: miens
                .into_iter()
                .map(|m| MonPositionnement {
                    programme_id: m.0,
                    programme: m.1,
                    theme: m.2,
                    classe: m.3,
                    statut: m.4,
                    jour: m.5,
                })
                .collect(),
        })
    }

    pub async fn programme_lire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        let je_parametre = self.parametre_programmes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (intitule,): (String,) = sqlx::query_as(
            "SELECT intitule FROM ent_agenda_programme WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let je_gere = je_parametre || est_responsable(&mut tx, etab, id, user).await?;
        let responsables: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT r.user_id, u.display_name FROM ent_agenda_programme_resp r
               LEFT JOIN ent_user u ON u.id = r.user_id
              WHERE r.etablissement_id = $1 AND r.programme_id = $2 ORDER BY u.display_name",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let niveaux: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_niveau WHERE etablissement_id = $1 ORDER BY ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let seances: Vec<(Uuid, Uuid, String, i16, String, String)> = sqlx::query_as(
            "SELECT s.id, s.niveau_id, n.libelle, s.rang, s.theme, s.contrainte
               FROM ent_agenda_seance_type s
               JOIN ent_niveau n ON n.etablissement_id = s.etablissement_id AND n.id = s.niveau_id
              WHERE s.etablissement_id = $1 AND s.programme_id = $2 AND s.actif ORDER BY n.ordre, n.libelle, s.rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT c.id, c.libelle, c.niveau_id FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND a.courante AND c.niveau_id IN (
                    SELECT niveau_id FROM ent_agenda_seance_type
                     WHERE etablissement_id = $1 AND programme_id = $2 AND actif)
              ORDER BY c.libelle",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let positionnements: Vec<(
            Uuid,
            Uuid,
            Uuid,
            Option<Uuid>,
            Option<String>,
            Uuid,
            Option<String>,
            Option<NaiveDate>,
            Option<NaiveTime>,
            Option<NaiveTime>,
            Option<String>,
            String,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT p.id, p.seance_type_id, p.classe_id, p.intervenant_user_id,
                    COALESCE(p.intervenant_externe, u.display_name), p.propose_par_user_id,
                    p.idee, p.jour, p.heure_debut, p.heure_fin, p.lieu, p.statut, p.commentaire
               FROM ent_agenda_positionnement p
               JOIN ent_agenda_seance_type s
                 ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_type_id
               LEFT JOIN ent_user u ON u.id = p.intervenant_user_id
              WHERE p.etablissement_id = $1 AND s.programme_id = $2 AND s.actif AND p.statut <> 'retire'
              ORDER BY p.created_at",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let couverture = classes
            .iter()
            .map(|(classe_id, libelle, niveau)| {
                let attendues: Vec<Uuid> = seances
                    .iter()
                    .filter(|s| s.1 == *niveau)
                    .map(|s| s.0)
                    .collect();
                let compte = |statuts: &[&str]| {
                    positionnements
                        .iter()
                        .filter(|p| {
                            p.2 == *classe_id
                                && attendues.contains(&p.1)
                                && statuts.contains(&p.11.as_str())
                        })
                        .count()
                };
                CouvertureClasse {
                    classe_id: *classe_id,
                    classe: libelle.clone(),
                    validees: compte(&["valide"]),
                    en_cours: compte(&["propose", "modifications_demandees"]),
                    attendues: attendues.len(),
                }
            })
            .collect();
        Ok(ProgrammeDetail {
            id,
            intitule,
            je_parametre,
            je_gere,
            responsables: responsables
                .into_iter()
                .map(|(id, n)| OptionLibelle {
                    id,
                    libelle: n.unwrap_or_else(|| "(sans nom)".to_string()),
                })
                .collect(),
            niveaux: niveaux
                .into_iter()
                .map(|(id, libelle)| OptionLibelle { id, libelle })
                .collect(),
            seances: seances
                .iter()
                .map(|s| SeanceType {
                    id: s.0,
                    niveau_id: s.1,
                    niveau: s.2.clone(),
                    rang: s.3,
                    theme: s.4.clone(),
                    contrainte: s.5.clone(),
                })
                .collect(),
            classes: classes
                .into_iter()
                .map(|(id, libelle, niveau_id)| ClasseProgramme {
                    id,
                    libelle,
                    niveau_id,
                })
                .collect(),
            positionnements: positionnements
                .into_iter()
                .map(|p| {
                    let soi = p.3 == Some(user) || p.5 == user;
                    PositionnementVue {
                        id: p.0,
                        seance_id: p.1,
                        classe_id: p.2,
                        intervenant_nom: p.4.unwrap_or_else(|| "(sans nom)".to_string()),
                        idee: p.6,
                        jour: p.7,
                        heure_debut: p.8,
                        heure_fin: p.9,
                        lieu: p.10,
                        je_peux_modifier: p.11 != "refuse" && (soi || je_gere),
                        je_peux_retirer: p.11 != "refuse" && (soi || je_gere),
                        statut: p.11,
                        commentaire: p.12,
                    }
                })
                .collect(),
            couverture,
        })
    }

    pub async fn programme_creer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouveauProgramme,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        if !self.parametre_programmes(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let intitule = nettoyer(&n.intitule, 160, "intitulé : 1 à 160 caractères")?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_agenda_programme (id, etablissement_id, intitule) VALUES ($1,$2,$3)",
        )
        .bind(id)
        .bind(etab)
        .bind(intitule)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, id).await
    }

    pub async fn programme_responsables(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        r: ResponsablesProgramme,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.programme_lire(etab, user, role, id).await?;
        if !self.parametre_programmes(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        if r.user_ids.len() > 20 {
            return Err(invalide("20 responsables au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("DELETE FROM ent_agenda_programme_resp WHERE etablissement_id = $1 AND programme_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for u in &r.user_ids {
            role_personnel(&mut tx, etab, *u).await?;
            sqlx::query(
                "INSERT INTO ent_agenda_programme_resp (etablissement_id, programme_id, user_id)
                 VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(u)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, id).await
    }

    pub async fn programme_seance_ajouter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        n: NouvelleSeanceType,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.programme_lire(etab, user, role, id).await?;
        if !self.parametre_programmes(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let theme = nettoyer(&n.theme, 200, "thème : 1 à 200 caractères")?;
        if !(1..=20).contains(&n.rang) {
            return Err(invalide("rang : 1 à 20"));
        }
        if !CONTRAINTES_SEANCE.iter().any(|(c, _)| *c == n.contrainte) {
            return Err(invalide("contrainte d'intervenant inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (niveau,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(n.niveau_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !niveau {
            return Err(invalide("niveau inconnu"));
        }
        let r = sqlx::query(
            "INSERT INTO ent_agenda_seance_type
                (id, etablissement_id, programme_id, niveau_id, rang, theme, contrainte)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(n.niveau_id)
        .bind(n.rang)
        .bind(theme)
        .bind(&n.contrainte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("ce niveau a déjà une séance à ce rang"));
        }
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, id).await
    }

    /// Corriger une séance type. Le niveau est figé dès qu'un positionnement existe, et une nouvelle
    /// contrainte doit convenir aux intervenants déjà positionnés.
    pub async fn programme_seance_modifier(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        seance: Uuid,
        n: NouvelleSeanceType,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        if !self.parametre_programmes(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let theme = nettoyer(&n.theme, 200, "thème : 1 à 200 caractères")?;
        if !(1..=20).contains(&n.rang) {
            return Err(invalide("rang : 1 à 20"));
        }
        if !CONTRAINTES_SEANCE.iter().any(|(c, _)| *c == n.contrainte) {
            return Err(invalide("contrainte d'intervenant inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (programme, niveau, contrainte): (Uuid, Uuid, String) = sqlx::query_as(
            "SELECT programme_id, niveau_id, contrainte FROM ent_agenda_seance_type
              WHERE etablissement_id = $1 AND id = $2 AND actif FOR UPDATE",
        )
        .bind(etab)
        .bind(seance)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let positionnes: Vec<(Option<Uuid>, String)> = sqlx::query_as(
            "SELECT intervenant_user_id, statut FROM ent_agenda_positionnement
              WHERE etablissement_id = $1 AND seance_type_id = $2",
        )
        .bind(etab)
        .bind(seance)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if n.niveau_id != niveau {
            if !positionnes.is_empty() {
                return Err(conflit(
                    "des interventions existent : le niveau ne change plus",
                ));
            }
            let (connu,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(n.niveau_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !connu {
                return Err(invalide("niveau inconnu"));
            }
        }
        for (intervenant, statut) in &positionnes {
            if contrainte == n.contrainte || statut == "refuse" || statut == "retire" {
                continue;
            }
            let role_intervenant = match intervenant {
                Some(u) => Some(role_personnel(&mut tx, etab, *u).await?),
                None => None,
            };
            if !contrainte_respectee(&n.contrainte, role_intervenant.as_deref()) {
                return Err(conflit(
                    "un intervenant déjà positionné ne respecte pas cette contrainte",
                ));
            }
        }
        let (pris,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_agenda_seance_type
              WHERE etablissement_id = $1 AND programme_id = $2 AND niveau_id = $3 AND rang = $4
                AND actif AND id <> $5)",
        )
        .bind(etab)
        .bind(programme)
        .bind(n.niveau_id)
        .bind(n.rang)
        .bind(seance)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if pris {
            return Err(conflit("ce niveau a déjà une séance à ce rang"));
        }
        sqlx::query(
            "UPDATE ent_agenda_seance_type SET niveau_id = $3, rang = $4, theme = $5, contrainte = $6
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance)
        .bind(n.niveau_id)
        .bind(n.rang)
        .bind(theme)
        .bind(&n.contrainte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, programme).await
    }

    /// Supprimer une séance type : refusé tant qu'une intervention est active ; avec un historique
    /// (refus, retrait) elle est désactivée, sinon effacée.
    pub async fn programme_seance_supprimer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        seance: Uuid,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        if !self.parametre_programmes(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (programme,): (Uuid,) = sqlx::query_as(
            "SELECT programme_id FROM ent_agenda_seance_type
              WHERE etablissement_id = $1 AND id = $2 AND actif FOR UPDATE",
        )
        .bind(etab)
        .bind(seance)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (historique, actifs): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE statut NOT IN ('refuse', 'retire'))
               FROM ent_agenda_positionnement WHERE etablissement_id = $1 AND seance_type_id = $2",
        )
        .bind(etab)
        .bind(seance)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actifs > 0 {
            return Err(conflit(
                "retirez d'abord les interventions prévues sur cette séance",
            ));
        }
        let sql = if historique > 0 {
            "UPDATE ent_agenda_seance_type SET actif = false WHERE etablissement_id = $1 AND id = $2"
        } else {
            "DELETE FROM ent_agenda_seance_type WHERE etablissement_id = $1 AND id = $2"
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(seance)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, programme).await
    }

    /// Se positionner (ou, pour un responsable, positionner un autre : validé d'emblée).
    pub async fn programme_positionner(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        seance: Uuid,
        n: SaisiePositionnement,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        creneau_valide(&n)?;
        let idee = texte_libre(
            n.idee.as_deref(),
            2000,
            "idée de séance : 2000 caractères au plus",
        )?;
        let lieu = texte_libre(n.lieu.as_deref(), 160, "lieu : 160 caractères au plus")?;
        let externe = texte_libre(
            n.intervenant_externe.as_deref(),
            160,
            "intervenant : 160 caractères au plus",
        )?;
        let classe = n
            .classe_id
            .ok_or_else(|| invalide("choisissez la classe"))?;
        let parametre = self.parametre_programmes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (programme, niveau, contrainte, theme): (Uuid, Uuid, String, String) = sqlx::query_as(
            "SELECT programme_id, niveau_id, contrainte, theme FROM ent_agenda_seance_type
              WHERE etablissement_id = $1 AND id = $2 AND actif FOR SHARE",
        )
        .bind(etab)
        .bind(seance)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let gere = parametre || est_responsable(&mut tx, etab, programme, user).await?;
        let (classe_ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.id = $2 AND c.niveau_id = $3 AND a.courante)",
        )
        .bind(etab)
        .bind(classe)
        .bind(niveau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !classe_ok {
            return Err(invalide("cette classe n'est pas du niveau de la séance"));
        }
        let intervenant = if externe.is_some() {
            None
        } else {
            Some(n.intervenant_user_id.unwrap_or(user))
        };
        // Positionner un collègue ou un extérieur est réservé aux responsables du programme.
        if intervenant != Some(user) && !gere {
            return Err(EntDbError::Forbidden);
        }
        let role_intervenant = match intervenant {
            Some(u) => Some(role_personnel(&mut tx, etab, u).await?),
            None => None,
        };
        if !contrainte_respectee(&contrainte, role_intervenant.as_deref()) {
            return Err(invalide(
                "cet intervenant ne respecte pas la contrainte de la séance",
            ));
        }
        let statut = if gere { "valide" } else { "propose" };
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_agenda_positionnement
                (id, etablissement_id, seance_type_id, classe_id, intervenant_user_id, intervenant_externe,
                 propose_par_user_id, idee, jour, heure_debut, heure_fin, lieu, statut)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(seance)
        .bind(classe)
        .bind(intervenant)
        .bind(externe)
        .bind(user)
        .bind(idee)
        .bind(n.jour)
        .bind(n.heure_debut)
        .bind(n.heure_fin)
        .bind(lieu)
        .bind(statut)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit(
                "cette classe a déjà un intervenant pour cette séance",
            ));
        }
        fait(&mut tx, etab, id, "propose", user, None).await?;
        if gere {
            fait(&mut tx, etab, id, "valide", user, None).await?;
            if let Some(u) = intervenant {
                let corps = format!("Vous êtes positionné sur la séance « {theme} ». Ouvrez « Programmes d'interventions ».");
                prevenir(&mut tx, etab, user, id, u, &corps).await?;
            }
        } else {
            let corps = format!("Une proposition attend votre décision : « {theme} ».");
            prevenir_responsables(&mut tx, etab, user, id, programme, &corps).await?;
        }
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, programme).await
    }

    /// Réviser l'idée (avant validation) ou fixer la date et le lieu. La classe et l'intervenant ne changent pas.
    pub async fn programme_reviser(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        n: SaisiePositionnement,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        creneau_valide(&n)?;
        let idee = texte_libre(
            n.idee.as_deref(),
            2000,
            "idée de séance : 2000 caractères au plus",
        )?;
        let lieu = texte_libre(n.lieu.as_deref(), 160, "lieu : 160 caractères au plus")?;
        let parametre = self.parametre_programmes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = charger_positionnement(&mut tx, etab, id).await?;
        let gere = parametre || est_responsable(&mut tx, etab, p.programme_id, user).await?;
        if !gere && p.intervenant_user_id != Some(user) && p.propose_par_user_id != user {
            return Err(EntDbError::Forbidden);
        }
        if p.statut == "refuse" || p.statut == "retire" {
            return Err(conflit("ce positionnement n'est plus actif"));
        }
        // Après validation, seuls la date et le lieu bougent (idée figée).
        let statut = if p.statut == "modifications_demandees" {
            "propose"
        } else {
            p.statut.as_str()
        };
        sqlx::query(
            "UPDATE ent_agenda_positionnement
                SET idee = CASE WHEN statut = 'valide' THEN idee ELSE $3 END,
                    jour = $4, heure_debut = $5, heure_fin = $6, lieu = $7, statut = $8
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(idee)
        .bind(n.jour)
        .bind(n.heure_debut)
        .bind(n.heure_fin)
        .bind(lieu)
        .bind(statut)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, etab, id, "revise", user, None).await?;
        // Geste de l'intervenant (ou du proposant) : les responsables le savent.
        if !gere || p.intervenant_user_id == Some(user) {
            let date_changee =
                (p.jour, p.heure_debut, p.heure_fin) != (n.jour, n.heure_debut, n.heure_fin);
            let corps = if p.statut == "modifications_demandees" {
                Some(format!(
                    "Une proposition modifiée attend votre décision : « {} ».",
                    p.theme
                ))
            } else if p.statut == "valide" && date_changee {
                Some(format!(
                    "La date d'une séance validée a été modifiée : « {} ».",
                    p.theme
                ))
            } else {
                None
            };
            if let Some(corps) = corps {
                prevenir_responsables(&mut tx, etab, user, id, p.programme_id, &corps).await?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, p.programme_id).await
    }

    pub async fn programme_decider(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        d: DecisionPositionnement,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        if !matches!(
            d.decision.as_str(),
            "valide" | "modifications_demandees" | "refuse"
        ) {
            return Err(invalide("décision inconnue"));
        }
        let commentaire = texte_libre(
            d.commentaire.as_deref(),
            500,
            "commentaire : 500 caractères au plus",
        )?;
        if d.decision != "valide" && commentaire.is_none() {
            return Err(invalide("un commentaire est obligatoire"));
        }
        let parametre = self.parametre_programmes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = charger_positionnement(&mut tx, etab, id).await?;
        if !parametre && !est_responsable(&mut tx, etab, p.programme_id, user).await? {
            return Err(EntDbError::Forbidden);
        }
        if p.statut != "propose" && p.statut != "modifications_demandees" {
            return Err(conflit("cette proposition est déjà tranchée"));
        }
        sqlx::query(
            "UPDATE ent_agenda_positionnement SET statut = $3, commentaire = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&d.decision)
        .bind(&commentaire)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, etab, id, &d.decision, user, commentaire.as_deref()).await?;
        let verdict = match d.decision.as_str() {
            "valide" => "est validée",
            "refuse" => "est refusée",
            _ => "est à modifier",
        };
        let corps = format!("Votre proposition « {} » {verdict}.", p.theme);
        let dest = p.intervenant_user_id.unwrap_or(p.propose_par_user_id);
        prevenir(&mut tx, etab, user, id, dest, &corps).await?;
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, p.programme_id).await
    }

    pub async fn programme_retirer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        r: RetraitPositionnement,
    ) -> Result<ProgrammeDetail, EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        let motif = nettoyer(&r.motif, 500, "motif obligatoire (500 caractères au plus)")?;
        let parametre = self.parametre_programmes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = charger_positionnement(&mut tx, etab, id).await?;
        let gere = parametre || est_responsable(&mut tx, etab, p.programme_id, user).await?;
        if !gere && p.intervenant_user_id != Some(user) && p.propose_par_user_id != user {
            return Err(EntDbError::Forbidden);
        }
        if p.statut == "refuse" || p.statut == "retire" {
            return Err(conflit("ce positionnement n'est plus actif"));
        }
        sqlx::query(
            "UPDATE ent_agenda_positionnement SET statut = 'retire', commentaire = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, etab, id, "retire", user, Some(&motif)).await?;
        if let Some(u) = p.intervenant_user_id {
            let corps = format!(
                "Le positionnement sur « {} » est retiré : {motif}.",
                p.theme
            );
            prevenir(&mut tx, etab, user, id, u, &corps).await?;
        }
        if p.statut == "valide" && (!gere || p.intervenant_user_id == Some(user)) {
            let corps = format!(
                "Une séance validée est retirée : « {} ». Motif : {motif}.",
                p.theme
            );
            prevenir_responsables(&mut tx, etab, user, id, p.programme_id, &corps).await?;
        }
        tx.commit().await.map_err(db)?;
        self.programme_lire(etab, user, role, p.programme_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contraintes_d_intervenant() {
        assert!(contrainte_respectee("libre", Some("prof")));
        assert!(!contrainte_respectee("libre", Some("parent")));
        assert!(!contrainte_respectee("libre", None));
        assert!(contrainte_respectee("sante_social", Some("psy")));
        assert!(!contrainte_respectee("sante_social", Some("prof")));
        assert!(contrainte_respectee("exterieur", None));
        assert!(!contrainte_respectee("exterieur", Some("prof")));
    }
}
