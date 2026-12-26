//! Socle 45 (CDI), lot BIB6 : le CDI comme lieu (`45_CDI.md` §12, CDI-104, 105, 107, 108, 194, 197 à 199, R-CDI10, R-CDI11).
//!
//! La présence au CDI est une **localisation** : aucune de ces écritures ne touche l'assiduité (R-CDI28). Les règles
//! d'accueil (ouverture, fermeture, responsable présent, jauge) vivent dans `domain-eleve::cdi::lieu`.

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
        .map(|r| CreneauCdiDto { id: r.get(0), jour_semaine: r.get(1), debut: r.get(2), fin: r.get(3), jauge: r.get(4) })
        .collect())
}

async fn fermetures_tx(c: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> Result<Vec<FermetureCdiDto>, EntDbError> {
    let l = sqlx::query("SELECT id, jour, debut, fin, motif FROM ent_cdi_fermeture WHERE etablissement_id = $1 AND jour = $2 ORDER BY debut")
        .bind(etab)
        .bind(jour)
        .fetch_all(c)
        .await
        .map_err(db)?;
    Ok(l.iter()
        .map(|r| FermetureCdiDto { id: r.get(0), jour: r.get(1), debut: r.get(2), fin: r.get(3), motif: r.get(4) })
        .collect())
}

async fn responsables_tx(c: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> Result<Vec<ResponsableCdiDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT COALESCE(NULLIF(trim(concat_ws(' ', p.prenom, p.nom_usage)), ''), 'Agent'), r.debut, r.fin
           FROM ent_cdi_responsable r
           LEFT JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.user_id = r.user_id
          WHERE r.etablissement_id = $1 AND r.jour = $2 ORDER BY r.debut",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter().map(|r| ResponsableCdiDto { nom: r.get(0), debut: r.get(1), fin: r.get(2) }).collect())
}

async fn venues_tx(c: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> Result<Vec<VenueCdiDto>, EntDbError> {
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
    async fn cdi_lieu_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::CdiPreter).await?
            || self.a_action_etablissement(etab, acteur, role, Action::AssiduiteSuivre).await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn cdi_journee_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, jour: NaiveDate) -> Result<JourneeCdiDto, EntDbError> {
        self.cdi_lieu_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let semaine = jour.weekday().number_from_monday() as i16;
        let j = JourneeCdiDto {
            jour,
            creneaux: creneaux_tx(&mut tx, etab).await?.into_iter().filter(|c| c.jour_semaine == semaine).collect(),
            fermetures: fermetures_tx(&mut tx, etab, jour).await?,
            responsables: responsables_tx(&mut tx, etab, jour).await?,
            venues: venues_tx(&mut tx, etab, jour).await?,
        };
        tx.commit().await.map_err(db)?;
        Ok(j)
    }

    pub async fn cdi_creneaux_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<CreneauCdiDto>, EntDbError> {
        self.cdi_lieu_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = creneaux_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_creneau_ajouter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, n: NouveauCreneauCdi) -> Result<CreneauCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer).await?;
        if !(1..=7).contains(&n.jour_semaine) || n.fin <= n.debut || !(1..=500).contains(&n.jauge) {
            return Err(conflit("créneau invalide : jour, heures ou jauge"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if creneaux_tx(&mut tx, etab).await?.iter().any(|c| c.jour_semaine == n.jour_semaine && c.debut < n.fin && n.debut < c.fin) {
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
        Ok(CreneauCdiDto { id, jour_semaine: n.jour_semaine, debut: n.debut, fin: n.fin, jauge: n.jauge })
    }

    pub async fn cdi_creneau_retirer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer).await?;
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
    pub async fn cdi_fermeture_ajouter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, n: NouvelleFermetureCdi) -> Result<FermetureCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter).await?;
        let motif = n.motif.trim();
        if motif.is_empty() || motif.chars().count() > 200 || n.debut.is_some() != n.fin.is_some() || matches!((n.debut, n.fin), (Some(d), Some(f)) if f <= d) {
            return Err(conflit("fermeture invalide : motif et, le cas échéant, deux heures dans l'ordre"));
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
            "UPDATE ent_cdi_venue SET statut = 'annule'
              WHERE etablissement_id = $1 AND jour = $2 AND statut = 'attendu'
                AND ($3::time IS NULL OR (debut < $4 AND $3 < fin))",
        )
        .bind(etab)
        .bind(n.jour)
        .bind(n.debut)
        .bind(n.fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FermetureCdiDto { id, jour: n.jour, debut: n.debut, fin: n.fin, motif: motif.to_string() })
    }

    /// CDI-107 : l'agent de la session se déclare responsable présent.
    pub async fn cdi_responsable_declarer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, d: DeclarerResponsableCdi) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter).await?;
        if d.fin <= d.debut {
            return Err(conflit("la fin doit être après le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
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
    pub async fn cdi_venues_ajouter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, n: NouvelleVenueCdi) -> Result<Vec<VenueCdiDto>, EntDbError> {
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
        let connus: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)")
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
            .map(|c| Creneau { jour: c.jour_semaine, debut: c.debut, fin: c.fin, jauge: c.jauge })
            .collect();
        let fermetures: Vec<Fermeture> = fermetures_tx(&mut tx, etab, n.jour)
            .await?
            .iter()
            .map(|f| Fermeture { heures: f.debut.zip(f.fin) })
            .collect();
        let responsables: Vec<(NaiveTime, NaiveTime)> = responsables_tx(&mut tx, etab, n.jour).await?.iter().map(|r| (r.debut, r.fin)).collect();
        let venues = venues_tx(&mut tx, etab, n.jour).await?;
        if venues.iter().any(|v| eleves.contains(&v.eleve_id) && matches!(v.statut.as_str(), "attendu" | "present")) {
            return Err(conflit("un des élèves choisis est déjà attendu ou présent au CDI ce jour"));
        }
        let occupants: Vec<(NaiveTime, NaiveTime)> =
            venues.iter().filter(|v| matches!(v.statut.as_str(), "attendu" | "present")).map(|v| (v.debut, v.fin)).collect();
        verifier_accueil(&creneaux, &fermetures, &responsables, &occupants, n.jour, (n.debut, n.fin), eleves.len()).map_err(conflit)?;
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
    pub async fn cdi_venue_pointer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, p: PointageVenueCdi) -> Result<(), EntDbError> {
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
            return Err(conflit("cette venue n'est plus dans l'état attendu : actualisez la page"));
        }
        Ok(())
    }
}
