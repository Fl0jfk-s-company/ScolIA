//! Socle 45 (CDI), lot BIB6 : le CDI comme lieu (`45_CDI.md` §12, CDI-104, 105, 107, 108, 194, 197 à 199, R-CDI10, R-CDI11).
//!
//! La présence au CDI est une **localisation** : aucune de ces écritures ne touche l'assiduité (R-CDI28). Les règles
//! d'accueil (ouverture, fermeture, responsable présent, jauge) vivent dans `domain-eleve::cdi::lieu`.

use crate::cdi::journaliser_exemplaire;
use crate::cdi_pret::fait_pret;
use chrono::{Datelike, NaiveDate, NaiveTime};
use domain_eleve::lieu::{verifier_accueil, Creneau, Fermeture};
use ent_auth::Action;
use ent_types::cdi_lieu::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi_reservation::exiger_module_actif;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

async fn creneaux_tx(c: &mut PgConnection, etab: Uuid) -> Result<Vec<CreneauCdiDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT id, jour_semaine, debut, fin, jauge FROM ent_cdi_creneau
          WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY jour_semaine, debut",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| CreneauCdiDto {
            id: r.get(0),
            jour_semaine: r.get(1),
            debut: r.get(2),
            fin: r.get(3),
            jauge: r.get(4),
        })
        .collect())
}

async fn fermetures_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<FermetureCdiDto>, EntDbError> {
    let l = sqlx::query("SELECT id, jour, debut, fin, motif FROM ent_cdi_fermeture WHERE etablissement_id = $1 AND jour = $2 AND annulee_le IS NULL ORDER BY debut")
        .bind(etab)
        .bind(jour)
        .fetch_all(c)
        .await
        .map_err(db)?;
    Ok(l.iter()
        .map(|r| FermetureCdiDto {
            id: r.get(0),
            jour: r.get(1),
            debut: r.get(2),
            fin: r.get(3),
            motif: r.get(4),
        })
        .collect())
}

async fn responsables_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<ResponsableCdiDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT COALESCE(NULLIF(trim(concat_ws(' ', p.prenom, p.nom)), ''), 'Agent'), r.debut, r.fin, r.id
           FROM ent_cdi_responsable r
           LEFT JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.user_id = r.user_id
          WHERE r.etablissement_id = $1 AND r.jour = $2 ORDER BY r.debut",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| ResponsableCdiDto {
            id: r.get(3),
            nom: r.get(0),
            debut: r.get(1),
            fin: r.get(2),
        })
        .collect())
}

async fn venues_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<VenueCdiDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT v.id, v.eleve_id, trim(concat_ws(' ', e.prenom, e.nom)), v.debut, v.fin, v.source, v.statut, v.arrivee, v.depart
           FROM ent_cdi_venue v JOIN ent_eleve e ON e.etablissement_id = v.etablissement_id AND e.id = v.eleve_id
          WHERE v.etablissement_id = $1 AND v.jour = $2 AND v.statut <> 'annule'
          ORDER BY v.debut, e.nom, e.prenom",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| VenueCdiDto {
            id: r.get(0),
            eleve_id: r.get(1),
            eleve: r.get(2),
            debut: r.get(3),
            fin: r.get(4),
            source: r.get(5),
            statut: r.get(6),
            arrivee: r.get(7),
            depart: r.get(8),
        })
        .collect())
}

impl PgEnt {
    /// Le comptoir (documentaliste, AED) ou la vie scolaire.
    async fn cdi_lieu_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::CdiPreter)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::AssiduiteSuivre)
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn cdi_journee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<JourneeCdiDto, EntDbError> {
        self.cdi_lieu_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let semaine = jour.weekday().number_from_monday() as i16;
        let j = JourneeCdiDto {
            jour,
            creneaux: creneaux_tx(&mut tx, etab)
                .await?
                .into_iter()
                .filter(|c| c.jour_semaine == semaine)
                .collect(),
            fermetures: fermetures_tx(&mut tx, etab, jour).await?,
            responsables: responsables_tx(&mut tx, etab, jour).await?,
            venues: venues_tx(&mut tx, etab, jour).await?,
        };
        tx.commit().await.map_err(db)?;
        Ok(j)
    }

    pub async fn cdi_creneaux_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CreneauCdiDto>, EntDbError> {
        self.cdi_lieu_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = creneaux_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_creneau_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauCreneauCdi,
    ) -> Result<CreneauCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        if !(1..=7).contains(&n.jour_semaine) || n.fin <= n.debut || !(1..=500).contains(&n.jauge) {
            return Err(conflit("créneau invalide : jour, heures ou jauge"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if creneaux_tx(&mut tx, etab)
            .await?
            .iter()
            .any(|c| c.jour_semaine == n.jour_semaine && c.debut < n.fin && n.debut < c.fin)
        {
            return Err(conflit("un créneau d'ouverture couvre déjà ces heures"));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_creneau (id, etablissement_id, jour_semaine, debut, fin, jauge, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(etab)
            .bind(n.jour_semaine)
            .bind(n.debut)
            .bind(n.fin)
            .bind(n.jauge)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CreneauCdiDto {
            id,
            jour_semaine: n.jour_semaine,
            debut: n.debut,
            fin: n.fin,
            jauge: n.jauge,
        })
    }

    pub async fn cdi_creneau_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cdi_creneau SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// CDI-108 : ferme le CDI (journée ou plage). Les venues attendues sur la plage sont annulées.
    pub async fn cdi_fermeture_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleFermetureCdi,
    ) -> Result<FermetureCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let motif = n.motif.trim();
        if motif.is_empty()
            || motif.chars().count() > 200
            || n.debut.is_some() != n.fin.is_some()
            || matches!((n.debut, n.fin), (Some(d), Some(f)) if f <= d)
        {
            return Err(conflit(
                "fermeture invalide : motif et, le cas échéant, deux heures dans l'ordre",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_fermeture (id, etablissement_id, jour, debut, fin, motif, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(etab)
            .bind(n.jour)
            .bind(n.debut)
            .bind(n.fin)
            .bind(motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cdi_venue SET statut = 'annule', fermeture_id = $5
              WHERE etablissement_id = $1 AND jour = $2 AND statut = 'attendu'
                AND ($3::time IS NULL OR (debut < $4 AND $3 < fin))",
        )
        .bind(etab)
        .bind(n.jour)
        .bind(n.debut)
        .bind(n.fin)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FermetureCdiDto {
            id,
            jour: n.jour,
            debut: n.debut,
            fin: n.fin,
            motif: motif.to_string(),
        })
    }

    /// Fermeture saisie par erreur : elle est annulée (l'historique reste) et les venues qu'elle avait retirées
    /// redeviennent attendues, sauf si une autre fermeture les couvre encore.
    pub async fn cdi_fermeture_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cdi_fermeture SET annulee_le = now(), annulee_par = $3 WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        // Une autre fermeture encore en vigueur reprend la venue à son compte.
        sqlx::query(
            "UPDATE ent_cdi_venue v SET fermeture_id = f.id FROM ent_cdi_fermeture f
              WHERE v.etablissement_id = $1 AND v.fermeture_id = $2 AND f.etablissement_id = $1 AND f.jour = v.jour
                AND f.annulee_le IS NULL AND (f.debut IS NULL OR (v.debut < f.fin AND f.debut < v.fin))",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Un élève inscrit à nouveau depuis garde sa nouvelle venue : l'ancienne reste annulée.
        sqlx::query(
            "UPDATE ent_cdi_venue v SET statut = 'attendu', fermeture_id = NULL
              WHERE v.etablissement_id = $1 AND v.fermeture_id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_cdi_venue o WHERE o.etablissement_id = $1 AND o.eleve_id = v.eleve_id
                                   AND o.jour = v.jour AND o.statut IN ('attendu', 'present'))",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Présence déclarée par erreur : on la retire (l'accueil se juge ensuite sans elle).
    pub async fn cdi_responsable_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n =
            sqlx::query("DELETE FROM ent_cdi_responsable WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// CDI-107 : l'agent de la session se déclare responsable présent.
    pub async fn cdi_responsable_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DeclarerResponsableCdi,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        if d.fin <= d.debut {
            return Err(conflit("la fin doit être après le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        // Redéclarer ses heures remplace les siennes : une personne n'apparaît pas deux fois sur une même plage.
        sqlx::query("DELETE FROM ent_cdi_responsable WHERE etablissement_id = $1 AND user_id = $2 AND jour = $3 AND debut < $5 AND $4 < fin")
            .bind(etab)
            .bind(acteur)
            .bind(d.jour)
            .bind(d.debut)
            .bind(d.fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_cdi_responsable (id, etablissement_id, user_id, jour, debut, fin) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(acteur)
            .bind(d.jour)
            .bind(d.debut)
            .bind(d.fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// CDI-194 et 197 : envoi d'élèves (vie scolaire) ou arrivée spontanée pointée au CDI. Tout ou rien.
    pub async fn cdi_venues_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleVenueCdi,
    ) -> Result<Vec<VenueCdiDto>, EntDbError> {
        self.cdi_lieu_exiger(etab, acteur, role).await?;
        let mut eleves = n.eleve_ids.clone();
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() || eleves.len() > 60 {
            return Err(conflit("choisissez de un à soixante élèves"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        // La jauge se vérifie sous verrou : deux envois simultanés ne la dépassent pas.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || $2::text, 45))")
            .bind(etab)
            .bind(n.jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let connus: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if connus != eleves.len() as i64 {
            return Err(introuvable());
        }
        let creneaux: Vec<Creneau> = creneaux_tx(&mut tx, etab)
            .await?
            .iter()
            .map(|c| Creneau {
                jour: c.jour_semaine,
                debut: c.debut,
                fin: c.fin,
                jauge: c.jauge,
            })
            .collect();
        let fermetures: Vec<Fermeture> = fermetures_tx(&mut tx, etab, n.jour)
            .await?
            .iter()
            .map(|f| Fermeture {
                heures: f.debut.zip(f.fin),
            })
            .collect();
        let responsables: Vec<(NaiveTime, NaiveTime)> = responsables_tx(&mut tx, etab, n.jour)
            .await?
            .iter()
            .map(|r| (r.debut, r.fin))
            .collect();
        let venues = venues_tx(&mut tx, etab, n.jour).await?;
        if venues.iter().any(|v| {
            eleves.contains(&v.eleve_id) && matches!(v.statut.as_str(), "attendu" | "present")
        }) {
            return Err(conflit(
                "un des élèves choisis est déjà attendu ou présent au CDI ce jour",
            ));
        }
        let occupants: Vec<(NaiveTime, NaiveTime)> = venues
            .iter()
            .filter(|v| matches!(v.statut.as_str(), "attendu" | "present"))
            .map(|v| (v.debut, v.fin))
            .collect();
        verifier_accueil(
            &creneaux,
            &fermetures,
            &responsables,
            &occupants,
            n.jour,
            (n.debut, n.fin),
            eleves.len(),
        )
        .map_err(conflit)?;
        for eleve in &eleves {
            sqlx::query(
                "INSERT INTO ent_cdi_venue (id, etablissement_id, eleve_id, jour, debut, fin, source, statut, envoye_par, arrivee)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(n.jour)
            .bind(n.debut)
            .bind(n.fin)
            .bind(if n.deja_la { "spontane" } else { "envoi_vs" })
            .bind(if n.deja_la { "present" } else { "attendu" })
            .bind(acteur)
            .bind(n.deja_la.then_some(n.debut))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = venues_tx(&mut tx, etab, n.jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// CDI-197 : arrivée, départ ou annulation d'une venue.
    pub async fn cdi_venue_pointer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        p: PointageVenueCdi,
    ) -> Result<(), EntDbError> {
        self.cdi_lieu_exiger(etab, acteur, role).await?;
        let (depuis, vers): (&[&str], &str) = match p.geste.as_str() {
            "arrivee" => (&["attendu"], "present"),
            "depart" => (&["present"], "parti"),
            "annulation" => (&["attendu"], "annule"),
            _ => return Err(conflit("geste inconnu")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cdi_venue SET statut = $3,
                    arrivee = CASE WHEN $3 = 'present' THEN $4 ELSE arrivee END,
                    depart = CASE WHEN $3 = 'parti' THEN $4 ELSE depart END
              WHERE etablissement_id = $1 AND id = $2 AND statut = ANY($5)",
        )
        .bind(etab)
        .bind(id)
        .bind(vers)
        .bind(p.heure)
        .bind(depuis.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit(
                "cette venue n'est plus dans l'état attendu : actualisez la page",
            ));
        }
        Ok(())
    }
}

// ── Pertes et dégradations (CDI-174, 177 à 180), sans facturation ──

async fn pertes_tx(
    c: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<PerteCdiDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT x.id, n.titre, e.code_barres, x.nature, x.note, (x.constate_le AT TIME ZONE 'Europe/Paris')::date,
                CASE WHEN x.issue IS NULL THEN trim(concat_ws(' ', p.prenom, p.nom)) END, x.issue, x.issue_motif, x.montant_centimes, x.reference_externe
           FROM ent_cdi_perte x
           JOIN ent_exemplaire e ON e.etablissement_id = x.etablissement_id AND e.id = x.exemplaire_id
           JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
           LEFT JOIN ent_pret pr ON pr.etablissement_id = x.etablissement_id AND pr.id = x.pret_id
           LEFT JOIN ent_personne p ON p.etablissement_id = pr.etablissement_id AND p.id = pr.emprunteur_personne_id
          WHERE x.etablissement_id = $1 AND ($2::uuid IS NULL OR x.id = $2)
          ORDER BY (x.issue IS NOT NULL), x.constate_le DESC LIMIT 200",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| PerteCdiDto {
            id: r.get(0),
            titre: r.get(1),
            code_barres: r.get(2),
            nature: r.get(3),
            note: r.get(4),
            constate_le: r.get(5),
            emprunteur: r.get::<Option<String>, _>(6).filter(|s| !s.is_empty()),
            issue: r.get(7),
            issue_motif: r.get(8),
            montant_centimes: r.get("montant_centimes"),
            reference_externe: r.get("reference_externe"),
        })
        .collect())
}

async fn bareme_tx(c: &mut sqlx::PgConnection, etab: Uuid) -> Result<BaremeCdiDto, EntDbError> {
    let r: Option<(i32, i32)> = sqlx::query_as("SELECT forfait_perte_centimes, degradation_pourcent FROM ent_cdi_bareme WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(c)
        .await
        .map_err(db)?;
    let (forfait_perte_centimes, degradation_pourcent) = r.unwrap_or((1500, 50));
    Ok(BaremeCdiDto {
        forfait_perte_centimes,
        degradation_pourcent,
    })
}

impl PgEnt {
    pub async fn cdi_pertes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PerteCdiDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = pertes_tx(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Perte : le prêt ouvert passe « perdu », l'exemplaire aussi. Dégradation : l'exemplaire est marqué abîmé (et, s'il
    /// était disponible, part en réparation).
    pub async fn cdi_perte_constater_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvellePerteCdi,
    ) -> Result<PerteCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let perte = match n.nature.as_str() {
            "perte" => true,
            "degradation" => false,
            _ => return Err(conflit("choisissez perte ou dégradation")),
        };
        if n.note.chars().count() > 500 {
            return Err(conflit("la note est trop longue (500 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ex = sqlx::query("SELECT id, statut FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2 FOR UPDATE")
            .bind(etab)
            .bind(n.code_barres.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let exemplaire: Uuid = ex.get(0);
        let statut: String = ex.get(1);
        let pret: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_pret WHERE etablissement_id = $1 AND exemplaire_id = $2 AND etat = 'ouvert' FOR UPDATE")
            .bind(etab)
            .bind(exemplaire)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if statut == "perdu" || statut == "retire" {
            return Err(conflit("cet exemplaire est déjà déclaré perdu ou retiré"));
        }
        // Un manuel entre les mains d'un élève se déclare « non rendu » depuis les manuels : sinon la remise resterait ouverte.
        if perte {
            crate::cdi::manuel_non_remis(&mut tx, etab, exemplaire).await?;
        }
        let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_perte WHERE etablissement_id = $1 AND exemplaire_id = $2 AND issue IS NULL)")
            .bind(etab)
            .bind(exemplaire)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja {
            return Err(conflit("un constat est déjà ouvert pour cet exemplaire"));
        }
        let (nouveau, etat) = if perte {
            ("perdu", None)
        } else {
            (
                if statut == "disponible" {
                    "en_reparation"
                } else {
                    statut.as_str()
                },
                Some("abime"),
            )
        };
        if perte {
            if let Some(p) = pret {
                sqlx::query("UPDATE ent_pret SET etat = 'perdu', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(p)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                fait_pret(&mut tx, etab, Some(p), exemplaire, "perte", acteur, None).await?;
            }
        }
        sqlx::query("UPDATE ent_exemplaire SET statut = $3, etat = COALESCE($4, etat), version = version + 1, modifie_le = now(), modifie_par = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(exemplaire)
            .bind(nouveau)
            .bind(etat)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_exemplaire(
            &mut tx,
            etab,
            exemplaire,
            "statut",
            Some(&statut),
            Some(nouveau),
            acteur,
            None,
        )
        .await?;
        let id = Uuid::new_v4();
        let bareme = bareme_tx(&mut tx, etab).await?;
        let prix: Option<i64> = sqlx::query_scalar(
            "SELECT prix_centimes FROM ent_exemplaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exemplaire)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let plein = prix.filter(|p| *p > 0).map_or_else(
            || i64::from(bareme.forfait_perte_centimes),
            |p| p.min(1_000_000),
        );
        let montant = if perte {
            plein
        } else {
            plein * i64::from(bareme.degradation_pourcent) / 100
        };
        sqlx::query("INSERT INTO ent_cdi_perte (id, etablissement_id, exemplaire_id, pret_id, nature, note, constate_par, montant_centimes) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(id)
            .bind(etab)
            .bind(exemplaire)
            .bind(pret)
            .bind(&n.nature)
            .bind(n.note.trim())
            .bind(acteur)
            .bind(i32::try_from(montant).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = pertes_tx(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_bareme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<BaremeCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let b = bareme_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }

    pub async fn cdi_bareme_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: BaremeCdiDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        if !(0..=1_000_000).contains(&b.forfait_perte_centimes)
            || !(0..=100).contains(&b.degradation_pourcent)
        {
            return Err(conflit("forfait de 0 à 10 000 euros, part de 0 à 100 %"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_bareme (etablissement_id, forfait_perte_centimes, degradation_pourcent, modifie_par) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id) DO UPDATE SET forfait_perte_centimes = $2, degradation_pourcent = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(etab)
        .bind(b.forfait_perte_centimes)
        .bind(b.degradation_pourcent)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Ajuste la somme et la référence comptable d'un constat encore ouvert.
    pub async fn cdi_perte_somme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: SommePerteCdiDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let reference = s.reference_externe.trim();
        if !(0..=1_000_000).contains(&s.montant_centimes) || reference.chars().count() > 60 {
            return Err(conflit(
                "somme de 0 à 10 000 euros, référence de 60 caractères au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cdi_perte SET montant_centimes = $3, reference_externe = NULLIF($4, '') WHERE etablissement_id = $1 AND id = $2 AND issue IS NULL")
            .bind(etab)
            .bind(id)
            .bind(s.montant_centimes)
            .bind(reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Clôture : remplacé, retrouvé, remise gracieuse (motif, réservée à qui paramètre le CDI), sans suite ou réparé. Le
    /// lien nominatif du prêt perdu est délié à ce moment (R-CDI2).
    pub async fn cdi_perte_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        i: IssuePerteCdi,
    ) -> Result<(), EntDbError> {
        let action = if i.issue == "remise" || i.issue == "sans_suite" {
            Action::CdiParametrer
        } else {
            Action::CdiPreter
        };
        self.pret_exiger(etab, acteur, role, action).await?;
        let motif = i.motif.trim();
        if (i.issue == "remise" || i.issue == "sans_suite") && motif.is_empty() {
            return Err(conflit("un motif est obligatoire"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = sqlx::query("SELECT exemplaire_id, pret_id, nature FROM ent_cdi_perte WHERE etablissement_id = $1 AND id = $2 AND issue IS NULL FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let exemplaire: Uuid = p.get(0);
        let pret: Option<Uuid> = p.get(1);
        let nature: String = p.get(2);
        let valide = match nature.as_str() {
            "perte" => matches!(
                i.issue.as_str(),
                "remplace" | "retrouve" | "remise" | "sans_suite"
            ),
            _ => matches!(
                i.issue.as_str(),
                "repare" | "remplace" | "remise" | "sans_suite"
            ),
        };
        if !valide {
            return Err(conflit("cette issue ne correspond pas au constat"));
        }
        sqlx::query("UPDATE ent_cdi_perte SET issue = $3, issue_motif = NULLIF($4, ''), issue_le = now(), issue_par = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&i.issue)
            .bind(motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if nature == "perte" {
            if let Some(p) = pret {
                sqlx::query("UPDATE ent_pret SET emprunteur_personne_id = NULL, delie_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'perdu' AND delie_le IS NULL")
                    .bind(etab)
                    .bind(p)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        // Retrouvé ou réparé : l'exemplaire revient en circulation.
        if i.issue == "retrouve" || i.issue == "repare" {
            let av: String = sqlx::query_scalar("SELECT statut FROM ent_exemplaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(exemplaire)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if av == "perdu" || av == "en_reparation" {
                sqlx::query("UPDATE ent_exemplaire SET statut = 'disponible', etat = CASE WHEN $3 = 'repare' THEN 'bon' ELSE etat END, version = version + 1, modifie_le = now(), modifie_par = $4 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(exemplaire)
                    .bind(&i.issue)
                    .bind(acteur)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                journaliser_exemplaire(
                    &mut tx,
                    etab,
                    exemplaire,
                    "statut",
                    Some(&av),
                    Some("disponible"),
                    acteur,
                    None,
                )
                .await?;
                crate::cdi_reservation::mettre_a_la_file(
                    &mut tx,
                    etab,
                    exemplaire,
                    acteur,
                    chrono::Utc::now(),
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
