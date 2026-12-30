//! Socle 50 (premier degré), lot E50-2 — cahier journal : une page par classe et par jour, des entrées par domaine
//! d'apprentissage, un visa du directeur qui fige la page. Droits : écrire = `cahier.ecrire`, viser et rouvrir =
//! `cahier.viser`, lire = `cahier.lire`. (La portée « ma classe » arrive avec le service partagé, lot E50-5.)

use chrono::NaiveDate;
use domain_eleve::{contenu_valide, domaine_connu, DemiJournee, ENTREES_MAX};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e2", e))
}

#[derive(Debug, Clone, Serialize)]
pub struct EntreeCahierJournal {
    pub rang: i16,
    pub demi_journee: String,
    pub domaine: String,
    pub contenu: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EntreeCahierSaisie {
    pub demi_journee: String,
    pub domaine: String,
    pub contenu: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageCahierJournal {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub jour: NaiveDate,
    pub visee: bool,
    pub entrees: Vec<EntreeCahierJournal>,
    /// L'appelant peut viser ou rouvrir cette page (direction, ou directeur de l'école).
    pub peut_viser: bool,
}

impl PgEnt {
    async fn page_lire_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        id: Uuid,
    ) -> Result<PageCahierJournal, EntDbError> {
        let p = sqlx::query(
            "SELECT id, classe_id, jour, visa_le FROM public.ent_ecole_cahier_journal WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or(invalide("page inconnue"))?;
        let entrees = sqlx::query(
            "SELECT rang, demi_journee, domaine, contenu FROM public.ent_ecole_cahier_entree
              WHERE etablissement_id = $1 AND journal_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| EntreeCahierJournal {
            rang: r.get("rang"),
            demi_journee: r.get("demi_journee"),
            domaine: r.get("domaine"),
            contenu: r.get("contenu"),
        })
        .collect();
        Ok(PageCahierJournal {
            id: p.get("id"),
            classe_id: p.get("classe_id"),
            jour: p.get("jour"),
            visee: p
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("visa_le")
                .is_some(),
            entrees,
            peut_viser: false,
        })
    }

    /// Remplace toutes les entrées de la page d'une classe pour un jour (crée la page au besoin).
    /// Une page visée est figée ; un jour à venir au-delà de demain est refusé (préparation à J+1 permise).
    pub async fn ecole_cahier_journal_ecrire_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
        entrees: &[EntreeCahierSaisie],
    ) -> Result<PageCahierJournal, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierEcrire) {
            return Err(EntDbError::Forbidden);
        }
        if entrees.len() > ENTREES_MAX {
            return Err(invalide("quarante entrées au plus par page"));
        }
        for e in entrees {
            if DemiJournee::parse(&e.demi_journee).is_none() {
                return Err(invalide("demi-journée : matin ou après-midi"));
            }
            if !domaine_connu(&e.domaine) {
                return Err(invalide("domaine d'apprentissage inconnu"));
            }
            if !contenu_valide(&e.contenu) {
                return Err(invalide("contenu : 1 à 2000 caractères"));
            }
        }
        if jour > domain_eleve::horloge::jour_paris() + chrono::Duration::days(1) {
            return Err(invalide("pas de page au-delà de demain"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe_id,
            jour,
            Action::CahierEcrire,
        )
        .await?;
        let ecole: Option<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM public.ent_classe c
               JOIN public.ent_ecole_profil p ON p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ecole.is_none() {
            return Err(invalide("classe inconnue ou site sans profil d'école"));
        }
        let page: Uuid = sqlx::query_scalar(
            "INSERT INTO public.ent_ecole_cahier_journal (id, etablissement_id, classe_id, jour, cree_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, classe_id, jour) DO UPDATE SET cree_par = public.ent_ecole_cahier_journal.cree_par
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(jour)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let visee: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
            "SELECT visa_le FROM public.ent_ecole_cahier_journal WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(page)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if visee.is_some() {
            return Err(conflit("page visée : la rouvrir d'abord"));
        }
        sqlx::query("DELETE FROM public.ent_ecole_cahier_entree WHERE etablissement_id = $1 AND journal_id = $2")
            .bind(etablissement_id)
            .bind(page)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (i, e) in entrees.iter().enumerate() {
            sqlx::query(
                "INSERT INTO public.ent_ecole_cahier_entree
                     (id, etablissement_id, journal_id, rang, demi_journee, domaine, contenu, ecrit_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(page)
            .bind(i as i16 + 1)
            .bind(&e.demi_journee)
            .bind(&e.domaine)
            .bind(e.contenu.trim())
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let mut r = Self::page_lire_tx(&mut tx, etablissement_id, page).await?;
        r.peut_viser = Self::exiger_visa_ecole(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe_id,
            Action::CahierViser,
        )
        .await
        .is_ok();
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn ecole_cahier_journal_lire(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<PageCahierJournal>, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierLire) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe_id,
            jour,
            Action::CahierLire,
        )
        .await?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.ent_ecole_cahier_journal WHERE etablissement_id = $1 AND classe_id = $2 AND jour = $3",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match id {
            None => Ok(None),
            Some(id) => {
                let mut p = Self::page_lire_tx(&mut tx, etablissement_id, id).await?;
                p.peut_viser = Self::exiger_visa_ecole(
                    &mut tx,
                    etablissement_id,
                    role,
                    user_id,
                    classe_id,
                    Action::CahierViser,
                )
                .await
                .is_ok();
                Ok(Some(p))
            }
        }
    }

    /// Les pages d'une classe sur une période, en un PDF à remettre à l'inspection (lecture seule, mêmes droits que
    /// la lecture à l'écran ; le directeur et la direction voient toutes les classes).
    pub async fn ecole_cahier_journal_pdf_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<u8>, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierLire) {
            return Err(EntDbError::Forbidden);
        }
        if au < du || (au - du).num_days() > 200 {
            return Err(invalide("période : de 1 à 200 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Self::acces_classe(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            classe_id,
            au,
            Action::CahierLire,
        )
        .await?;
        let classe: String = sqlx::query_scalar(
            "SELECT libelle FROM public.ent_classe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(invalide("classe inconnue"))?;
        let rows: Vec<(
            NaiveDate,
            Option<chrono::DateTime<chrono::Utc>>,
            String,
            String,
            String,
        )> = sqlx::query_as(
            "SELECT j.jour, j.visa_le, e.demi_journee, e.domaine, e.contenu
               FROM public.ent_ecole_cahier_journal j
               JOIN public.ent_ecole_cahier_entree e
                 ON e.etablissement_id = j.etablissement_id AND e.journal_id = j.id
              WHERE j.etablissement_id = $1 AND j.classe_id = $2 AND j.jour BETWEEN $3 AND $4
              ORDER BY j.jour, e.rang",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if rows.is_empty() {
            return Err(conflit("aucune page sur la période"));
        }
        let mut doc = ent_pdf::Document::new(ent_pdf::Meta {
            titre: "Cahier journal".into(),
            auteur: classe.clone(),
            creation: None,
        })
        .avec_en_tete(&classe);
        doc.titre("Cahier journal");
        doc.paragraphe(&format!(
            "{classe}, du {} au {}",
            du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        ));
        let mut courant = None;
        for (jour, visa, demi, domaine, contenu) in rows {
            if courant != Some(jour) {
                courant = Some(jour);
                doc.espace(8.0);
                let v = visa.map_or_else(
                    || "non visée".to_string(),
                    |v| {
                        format!(
                            "visée le {}",
                            domain_eleve::heure_paris(v).date().format("%d/%m/%Y")
                        )
                    },
                );
                doc.paragraphe(&format!("{} ({v})", jour.format("%d/%m/%Y")));
            }
            let demi = if demi == "matin" {
                "Matin"
            } else {
                "Après-midi"
            };
            doc.paragraphe(&format!(
                "{demi} - {} : {contenu}",
                crate::ecole_e3::libelle_domaine(&domaine)
            ));
        }
        Ok(doc.octets())
    }

    /// Vise la page (directeur) : elle est figée. Une page vide ne se vise pas.
    pub async fn ecole_cahier_journal_viser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        page_id: Uuid,
    ) -> Result<PageCahierJournal, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierViser) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let p = Self::page_lire_tx(&mut tx, etablissement_id, page_id).await?;
        Self::exiger_visa_ecole(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            p.classe_id,
            Action::CahierViser,
        )
        .await?;
        if p.visee {
            return Err(conflit("page déjà visée"));
        }
        if p.entrees.is_empty() {
            return Err(conflit("une page vide ne se vise pas"));
        }
        sqlx::query(
            "UPDATE public.ent_ecole_cahier_journal SET visa_le = now(), visa_par = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(page_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = Self::page_lire_tx(&mut tx, etablissement_id, page_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Rouvre une page visée (même droit que le visa).
    pub async fn ecole_cahier_journal_rouvrir_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        page_id: Uuid,
    ) -> Result<PageCahierJournal, EntDbError> {
        if !Self::porte_classe_ouverte(role, Action::CahierViser) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let p = Self::page_lire_tx(&mut tx, etablissement_id, page_id).await?;
        Self::exiger_visa_ecole(
            &mut tx,
            etablissement_id,
            role,
            user_id,
            p.classe_id,
            Action::CahierViser,
        )
        .await?;
        if !p.visee {
            return Err(conflit("page non visée"));
        }
        sqlx::query(
            "UPDATE public.ent_ecole_cahier_journal SET visa_le = NULL, visa_par = NULL WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(page_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = Self::page_lire_tx(&mut tx, etablissement_id, page_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}
