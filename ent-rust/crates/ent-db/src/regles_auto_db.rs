//! Socle 31, lot AU3a : persistance et exécution des règles de l'établissement (`regles_auto.rs` pour la partie pure).
//! Rédiger demande `automatismes.creer`, valider `automatismes.valider` et **une autre personne** que le rédacteur
//! (quatre yeux, R-AU14 : contrainte en base aussi). L'exécution est faite par le système : une règle ne s'exécute que si
//! sa version est active ; chaque passage écrit une ligne au journal (ajout seul) ; les effets sont produits dans la même
//! transaction que la ligne de journal, donc un rejeu ne produit rien de plus (clé `(version, cible, période)`).

use crate::afaire::{ouvrir_tache, Destinataire, OuvertureTache, Var};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::regles_auto::*;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Duration, NaiveDate, Utc};
use ent_auth::Action;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Charge la définition d'une version (conditions et effets dans l'ordre de rédaction).
pub(crate) async fn charger_regle(
    conn: &mut PgConnection,
    etab: Uuid,
    version: Uuid,
) -> Result<(Regle, String, Uuid), EntDbError> {
    let v = sqlx::query(
        "SELECT regle_id, etat, declencheur_code, population_type, population_valeur, au_moins, jours_ouvres_seulement, une_fois_par, plafond_jour
           FROM ent_auto_regle_version WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(version)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let population = Population::depuis(
        &v.get::<String, _>("population_type"),
        v.get::<Option<String>, _>("population_valeur").as_deref(),
    )
    .ok_or_else(|| invalide("Population invalide."))?;
    let rows = sqlx::query(
        "SELECT fait_code, operateur, type_valeur, valeur_entier, valeur_booleen, valeur_code, fenetre_jours
           FROM ent_auto_regle_condition WHERE etablissement_id = $1 AND version_id = $2 ORDER BY rang",
    )
    .bind(etab)
    .bind(version)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut conditions = Vec::new();
    for r in rows {
        let valeur = match r.get::<String, _>("type_valeur").as_str() {
            "entier" => Valeur::Entier(r.get::<Option<i64>, _>("valeur_entier").unwrap_or(0)),
            "booleen" => {
                Valeur::Booleen(r.get::<Option<bool>, _>("valeur_booleen").unwrap_or(false))
            }
            _ => Valeur::Code(
                r.get::<Option<String>, _>("valeur_code")
                    .unwrap_or_default(),
            ),
        };
        conditions.push(Condition {
            fait: r.get("fait_code"),
            operateur: Operateur::depuis_code(&r.get::<String, _>("operateur"))
                .ok_or_else(|| invalide("Opérateur invalide."))?,
            valeur,
            fenetre_jours: r.get::<Option<i16>, _>("fenetre_jours").map(|n| n as u16),
        });
    }
    let rows = sqlx::query(
        "SELECT effet_code, destinataire_type, destinataire_compte_id, titre, echeance_jours
           FROM ent_auto_regle_effet WHERE etablissement_id = $1 AND version_id = $2 ORDER BY rang",
    )
    .bind(etab)
    .bind(version)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut effets = Vec::new();
    for r in rows {
        effets.push(Effet {
            code: CodeEffet::depuis_code(&r.get::<String, _>("effet_code"))
                .ok_or_else(|| invalide("Effet invalide."))?,
            destinataire: DestinataireRegle::depuis(
                &r.get::<String, _>("destinataire_type"),
                r.get("destinataire_compte_id"),
            )
            .ok_or_else(|| invalide("Destinataire invalide."))?,
            titre: r.get("titre"),
            echeance_jours: r.get::<Option<i16>, _>("echeance_jours").map(|n| n as u16),
        });
    }
    let regle = Regle {
        declencheur: v.get("declencheur_code"),
        population,
        conditions,
        au_moins: v.get::<Option<i16>, _>("au_moins").map(|n| n as u8),
        jours_ouvres_seulement: v.get("jours_ouvres_seulement"),
        effets,
        une_fois_par: PeriodeLimite::depuis_code(&v.get::<String, _>("une_fois_par"))
            .ok_or_else(|| invalide("Période invalide."))?,
        plafond_jour: v.get::<i32, _>("plafond_jour") as u32,
    };
    Ok((regle, v.get("etat"), v.get("regle_id")))
}

fn valeur_colonnes(v: &Valeur) -> (&'static str, Option<i64>, Option<bool>, Option<String>) {
    match v {
        Valeur::Entier(n) => ("entier", Some(*n), None, None),
        Valeur::Booleen(b) => ("booleen", None, Some(*b), None),
        Valeur::Code(c) => ("code", None, None, Some(c.clone())),
    }
}

/// Résultat de l'exécution d'une règle sur une cible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Execution {
    pub id: Uuid,
    pub decision: Decision,
    /// Effets sautés (destinataire sans droit) : journalisés, jamais produits.
    pub effets_sautes: usize,
    pub taches_creees: usize,
}

impl PgEnt {
    /// Rédige une règle : nouvelle règle et version 1 en brouillon. Toutes les fautes sont renvoyées d'un coup.
    pub async fn creer_regle_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        titre: &str,
        regle: &Regle,
    ) -> Result<(Uuid, Uuid), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesCreer)
            .await?;
        let titre = titre.trim();
        if titre.is_empty() || titre.chars().count() > 120 {
            return Err(invalide("Titre de la règle : de 1 à 120 caractères."));
        }
        if valider(regle).is_err() {
            return Err(invalide(
                "La règle n'est pas valide : voir la liste des fautes.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (regle_id, version_id) = (Uuid::new_v4(), Uuid::new_v4());
        sqlx::query("INSERT INTO ent_auto_regle (id, etablissement_id, titre, proprietaire_id) VALUES ($1, $2, $3, $4)")
            .bind(regle_id).bind(etab).bind(titre).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        inserer_version(&mut tx, etab, regle_id, version_id, 1, actor, regle).await?;
        tx.commit().await.map_err(db)?;
        Ok((regle_id, version_id))
    }

    /// Valide (active) une version en brouillon. Le valideur n'est pas le rédacteur ; la version active précédente est
    /// archivée. Les effets nominatifs doivent viser un compte du personnel de l'établissement.
    pub async fn valider_version_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (regle, etat, regle_id) = charger_regle(&mut tx, etab, version).await?;
        let redige_par: Uuid = sqlx::query_scalar(
            "SELECT redige_par FROM ent_auto_regle_version WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(version)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if etat != "brouillon" {
            return Err(conflit("Seule une version en brouillon se valide."));
        }
        if crate::individu::meme_individu(&mut tx, etab, redige_par, actor).await? {
            return Err(conflit(
                "La règle doit être validée par une autre personne que son rédacteur.",
            ));
        }
        if valider(&regle).is_err() {
            return Err(invalide("La règle n'est plus valide."));
        }
        for e in &regle.effets {
            if let Some(c) = e.destinataire.compte() {
                if !compte_du_personnel(&mut tx, etab, c).await? {
                    return Err(invalide("Un destinataire nommé n'est pas un membre du personnel de l'établissement."));
                }
            }
        }
        sqlx::query("UPDATE ent_auto_regle_version SET etat = 'archivee' WHERE etablissement_id = $1 AND regle_id = $2 AND etat = 'active'")
            .bind(etab).bind(regle_id).execute(&mut *tx).await.map_err(ecriture)?;
        sqlx::query("UPDATE ent_auto_regle_version SET etat = 'active', valide_par = $3, valide_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(version).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Exécute une version **active** pour une cible (contexte système, lecture seule des faits par `faits`). Écrit le
    /// journal et produit les effets dans la même transaction ; un rejeu dans la même période ne produit rien.
    #[allow(clippy::too_many_arguments)]
    pub async fn executer_regle(
        &self,
        etab: Uuid,
        version: Uuid,
        cible: Uuid,
        declencheur: &str,
        jour: NaiveDate,
        jour_ouvre: bool,
        gel: bool,
        faits: &dyn LecteurFaits,
    ) -> Result<Execution, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (regle, etat, _) = charger_regle(&mut tx, etab, version).await?;
        if etat != "active" {
            return Err(conflit("Seule une version active s'exécute."));
        }
        let periode = regle.une_fois_par.cle(jour);
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND version_id = $2 AND cible_id = $3 AND periode_cle = $4 AND resultat = 'effets_produits')",
        )
        .bind(etab).bind(version).bind(cible).bind(&periode)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let du_jour: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND version_id = $2 AND resultat = 'effets_produits' AND cree_le >= now() - interval '1 day'",
        )
        .bind(etab).bind(version).fetch_one(&mut *tx).await.map_err(db)?;
        let effets_du_jour = u32::try_from(du_jour)
            .unwrap_or(u32::MAX)
            .saturating_mul(regle.effets.len().max(1) as u32);
        let decision = evaluer(
            &regle,
            &Contexte {
                declencheur,
                jour,
                jour_ouvre,
                gel,
                deja_fait_periode: deja,
                effets_du_jour,
                faits,
            },
        );

        let exec = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_auto_regle_execution (id, etablissement_id, version_id, cible_id, periode_cle, declencheur_code, resultat, pourquoi, correlation_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(exec).bind(etab).bind(version).bind(cible).bind(&decision.periode).bind(declencheur)
        .bind(decision.resultat.code()).bind(decision.pourquoi.chars().take(600).collect::<String>()).bind(Uuid::new_v4())
        .execute(&mut *tx).await.map_err(ecriture)?;
        for f in &decision.faits_lus {
            sqlx::query("INSERT INTO ent_auto_regle_execution_fait (id, etablissement_id, execution_id, fait_code, fenetre_jours, valeur) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(Uuid::new_v4()).bind(etab).bind(exec).bind(&f.fait).bind(f.fenetre_jours.map(|n| n as i16))
                .bind(f.valeur.texte().chars().take(40).collect::<String>())
                .execute(&mut *tx).await.map_err(ecriture)?;
        }

        let (mut sautes, mut creees) = (0usize, 0usize);
        if decision.resultat == Resultat::EffetsProduits {
            let maintenant = Utc::now();
            for e in &regle.effets {
                // Destinataire nommé qui a quitté le personnel : effet sauté et journalisé, jamais produit ailleurs.
                if let Some(c) = e.destinataire.compte() {
                    if !compte_du_personnel(&mut tx, etab, c).await? {
                        sautes += 1;
                        continue;
                    }
                }
                if e.code == crate::regles_auto::CodeEffet::InformationInterne {
                    informer(&mut tx, etab, exec, &e.destinataire, &e.titre, maintenant).await?;
                    sqlx::query("INSERT INTO ent_auto_regle_execution_effet (id, etablissement_id, execution_id, effet_code, objet_id) VALUES ($1, $2, $3, $4, $5)")
                        .bind(Uuid::new_v4()).bind(etab).bind(exec).bind(e.code.code()).bind(exec)
                        .execute(&mut *tx).await.map_err(ecriture)?;
                    continue;
                }
                let destinataires = match &e.destinataire {
                    DestinataireRegle::Direction => vec![],
                    DestinataireRegle::Compte(c) => vec![Destinataire::Compte(*c)],
                };
                let r = ouvrir_tache(
                    &mut tx,
                    &OuvertureTache {
                        etablissement_id: etab,
                        nature: "regles.tache",
                        objet_id: exec,
                        eleve_id: Some(cible),
                        valeurs: vec![(Var::Libelle, e.titre.clone())],
                        destinataires,
                        echeance_le: e
                            .echeance_jours
                            .map(|j| maintenant + Duration::days(i64::from(j))),
                        version_source: crate::afaire::version_de(maintenant),
                        par_compte_id: None,
                        maintenant,
                    },
                )
                .await?;
                creees += r.taches_creees;
                sqlx::query("INSERT INTO ent_auto_regle_execution_effet (id, etablissement_id, execution_id, effet_code, objet_id) VALUES ($1, $2, $3, $4, $5)")
                    .bind(Uuid::new_v4()).bind(etab).bind(exec).bind(e.code.code()).bind(exec)
                    .execute(&mut *tx).await.map_err(ecriture)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(Execution {
            id: exec,
            decision,
            effets_sautes: sautes,
            taches_creees: creees,
        })
    }
}

/// Effet « information interne » : un avis dans l'application, à la direction ou au compte nommé, sans tâche. Le titre
/// est neutre (contrôlé à l'écriture de la règle) et aucun nom d'élève n'est envoyé.
async fn informer(
    conn: &mut PgConnection,
    etab: Uuid,
    execution: Uuid,
    destinataire: &DestinataireRegle,
    titre: &str,
    maintenant: chrono::DateTime<Utc>,
) -> Result<(), EntDbError> {
    let comptes: Vec<Uuid> = match destinataire {
        DestinataireRegle::Compte(c) => vec![*c],
        DestinataireRegle::Direction => sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction' AND etat = 'ouvert'",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?,
    };
    for compte in comptes {
        crate::notifications::notifier_personne(
            conn,
            crate::notifications::EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: compte,
                kind: "regles.information",
                titre,
                corps: "Une règle automatique a repéré un élève : ouvrez le journal des règles.",
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: execution,
                cle_dedup: format!("regle:{execution}:{compte}"),
                droit_requis: None,
                regroupable: true,
                canaux_voulus: &[],
            },
            Uuid::new_v4(),
            maintenant,
        )
        .await?;
    }
    Ok(())
}

async fn compte_du_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    compte: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))",
    )
    .bind(etab).bind(compte).fetch_one(&mut *conn).await.map_err(db)
}

async fn inserer_version(
    conn: &mut PgConnection,
    etab: Uuid,
    regle_id: Uuid,
    version_id: Uuid,
    numero: i32,
    auteur: Uuid,
    r: &Regle,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_auto_regle_version (id, etablissement_id, regle_id, numero, declencheur_code, population_type, population_valeur, au_moins, jours_ouvres_seulement, une_fois_par, plafond_jour, redige_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(version_id).bind(etab).bind(regle_id).bind(numero).bind(&r.declencheur)
    .bind(r.population.type_code()).bind(r.population.valeur()).bind(r.au_moins.map(i16::from))
    .bind(r.jours_ouvres_seulement).bind(r.une_fois_par.code()).bind(r.plafond_jour as i32).bind(auteur)
    .execute(&mut *conn).await.map_err(ecriture)?;
    for (i, c) in r.conditions.iter().enumerate() {
        let (t, e, b, k) = valeur_colonnes(&c.valeur);
        sqlx::query(
            "INSERT INTO ent_auto_regle_condition (id, etablissement_id, version_id, rang, fait_code, operateur, type_valeur, valeur_entier, valeur_booleen, valeur_code, fenetre_jours)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(version_id).bind(i as i16 + 1).bind(&c.fait).bind(c.operateur.code())
        .bind(t).bind(e).bind(b).bind(k).bind(c.fenetre_jours.map(|n| n as i16))
        .execute(&mut *conn).await.map_err(ecriture)?;
    }
    for (i, e) in r.effets.iter().enumerate() {
        sqlx::query(
            "INSERT INTO ent_auto_regle_effet (id, etablissement_id, version_id, rang, effet_code, destinataire_type, destinataire_compte_id, titre, echeance_jours)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(version_id).bind(i as i16 + 1).bind(e.code.code())
        .bind(e.destinataire.type_code()).bind(e.destinataire.compte()).bind(e.titre.trim()).bind(e.echeance_jours.map(|n| n as i16))
        .execute(&mut *conn).await.map_err(ecriture)?;
    }
    Ok(())
}
