//! Socle 44, lot RM9 (migration 7491) : conventions de mise à disposition de locaux à des tiers (conception 44 §16.1).
//!
//! - **R-RM30** : une salle n'est réservée pour un tiers que depuis une convention **signée** qui couvre la date et l'horaire.
//! - **Une seule commande de réservation** : les créneaux passent par `agenda_reserver_lieu` (cours, indisponibilités, autres
//!   réservations, salle non réservable) ; les occurrences en conflit sont rendues, jamais perdues en silence.
//! - **Signature** : au moins un créneau, attestation d'assurance couvrant la période (réglable) et, dans le public, avis du
//!   conseil d'administration et collectivité.
//! - **Résiliation** : les réservations à venir sont annulées. Rien ne se supprime.
//! - **Droits** : gérer (`agenda.lieux.gerer`).

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_types::agenda::{AnnulationReservation, NouvelleReservation, SerieReservation};
use ent_types::materiel_conventions::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte, texte_opt, tx};

pub const KIND_FIN: &str = "materiel.convention";

/// Règles pures.
pub mod regles {
    use super::*;

    /// Première date du jour de semaine voulu à partir de `depuis`, sans dépasser `au`.
    pub fn premiere_date(depuis: NaiveDate, au: NaiveDate, jour_semaine: i16) -> Option<NaiveDate> {
        (0..7)
            .map(|i| depuis + Duration::days(i))
            .find(|d| d.weekday().number_from_monday() as i16 == jour_semaine)
            .filter(|d| *d <= au)
    }

    pub fn manques(
        s: &ConventionSaisieDto,
        r: &ConventionsReglageDto,
        creneaux: usize,
    ) -> Vec<String> {
        let mut m = Vec::new();
        if creneaux == 0 {
            m.push("au moins un créneau".to_string());
        }
        if r.assurance_obligatoire
            && (s.assurance_reference.is_none() || s.assurance_fin.is_none_or(|f| f < s.au))
        {
            m.push("attestation d'assurance couvrant toute la période".to_string());
        }
        if r.secteur == "public" {
            if s.avis_ca_reference.is_none() {
                m.push("avis du conseil d'administration".to_string());
            }
            if s.collectivite.is_none() {
                m.push("collectivité signataire".to_string());
            }
        }
        m
    }

    pub fn couvre(
        c: (i16, NaiveTime, NaiveTime),
        jour: NaiveDate,
        hd: NaiveTime,
        hf: NaiveTime,
    ) -> bool {
        jour.weekday().number_from_monday() as i16 == c.0 && c.1 <= hd && hf <= c.2 && hd < hf
    }
}

const REGLAGE_SECTEUR: &str = "public";

pub(crate) async fn reglage_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<ConventionsReglageDto, EntDbError> {
    let r: Option<(String, bool, i32, i32)> = sqlx::query_as(
        "SELECT secteur, assurance_obligatoire, fin_rappel_jours, preventif_anticipation_jours \
           FROM ent_materiel_conventions_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    let (secteur, assurance_obligatoire, fin_rappel_jours, preventif_anticipation_jours) =
        r.unwrap_or_else(|| (REGLAGE_SECTEUR.to_string(), true, 30, 14));
    Ok(ConventionsReglageDto {
        secteur,
        assurance_obligatoire,
        fin_rappel_jours,
        preventif_anticipation_jours,
    })
}

#[derive(FromRow)]
struct LigneConvention {
    id: Uuid,
    tiers_nom: String,
    tiers_contact: Option<String>,
    objet: String,
    du: NaiveDate,
    au: NaiveDate,
    collectivite: Option<String>,
    avis_ca_reference: Option<String>,
    assurance_reference: Option<String>,
    assurance_fin: Option<NaiveDate>,
    conditions: Option<String>,
    document_ref: Option<String>,
    etat: String,
    signee_le: Option<NaiveDate>,
    motif_resiliation: Option<String>,
    version: i32,
    a_venir: i64,
}

const SELECT_CONVENTION: &str = "SELECT c.id, c.tiers_nom, c.tiers_contact, c.objet, c.du, c.au, c.collectivite, \
    c.avis_ca_reference, c.assurance_reference, c.assurance_fin, c.conditions, c.document_ref, c.etat, c.signee_le, \
    c.motif_resiliation, c.version, \
    (SELECT count(*) FROM ent_materiel_conventions_reservation l JOIN ent_agenda_reservation r \
        ON r.etablissement_id = l.etablissement_id AND r.id = l.reservation_id \
      WHERE l.etablissement_id = c.etablissement_id AND l.convention_id = c.id AND r.fin > now() \
        AND r.statut IN ('demandee', 'confirmee')) AS a_venir \
    FROM ent_materiel_conventions c";

async fn creneaux_tx(
    c: &mut PgConnection,
    etab: Uuid,
    convention: Uuid,
) -> Result<Vec<ConventionCreneauDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, String, i16, NaiveTime, NaiveTime)> = sqlx::query_as(
        "SELECT k.id, k.salle_id, s.libelle, k.jour_semaine, k.heure_debut, k.heure_fin \
           FROM ent_materiel_conventions_creneau k JOIN ent_salle s ON s.etablissement_id = k.etablissement_id AND s.id = k.salle_id \
          WHERE k.etablissement_id = $1 AND k.convention_id = $2 ORDER BY k.jour_semaine, k.heure_debut",
    )
    .bind(etab)
    .bind(convention)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, salle_id, salle_libelle, jour_semaine, heure_debut, heure_fin)| {
                ConventionCreneauDto {
                    id,
                    salle_id,
                    salle_libelle,
                    jour_semaine,
                    heure_debut,
                    heure_fin,
                }
            },
        )
        .collect())
}

async fn dto(
    c: &mut PgConnection,
    etab: Uuid,
    l: LigneConvention,
    r: &ConventionsReglageDto,
    jour: NaiveDate,
) -> Result<ConventionDto, EntDbError> {
    let creneaux = creneaux_tx(c, etab, l.id).await?;
    let saisie = ConventionSaisieDto {
        tiers_nom: l.tiers_nom,
        tiers_contact: l.tiers_contact,
        objet: l.objet,
        du: l.du,
        au: l.au,
        collectivite: l.collectivite,
        avis_ca_reference: l.avis_ca_reference,
        assurance_reference: l.assurance_reference,
        assurance_fin: l.assurance_fin,
        conditions: l.conditions,
        document_ref: l.document_ref,
    };
    let manques = if l.etat == "brouillon" {
        regles::manques(&saisie, r, creneaux.len())
    } else {
        Vec::new()
    };
    let etat = if l.etat == "signee" && saisie.au < jour {
        "expiree".to_string()
    } else {
        l.etat
    };
    Ok(ConventionDto {
        id: l.id,
        saisie,
        etat,
        signee_le: l.signee_le,
        motif_resiliation: l.motif_resiliation,
        version: l.version,
        creneaux,
        reservations_a_venir: l.a_venir,
        manques,
    })
}

async fn une(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    jour: NaiveDate,
) -> Result<ConventionDto, EntDbError> {
    let r = reglage_tx(c, etab).await?;
    let l = sqlx::query_as::<_, LigneConvention>(&format!(
        "{SELECT_CONVENTION} WHERE c.etablissement_id = $1 AND c.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    dto(c, etab, l, &r, jour).await
}

fn nettoyer(s: ConventionSaisieDto) -> Result<ConventionSaisieDto, EntDbError> {
    if s.au < s.du || s.au > s.du + Duration::days(366) {
        return Err(EntDbError::SaisieInvalide(
            "la période va de la date de début à un an au plus",
        ));
    }
    Ok(ConventionSaisieDto {
        tiers_nom: texte(&s.tiers_nom, 120)?,
        tiers_contact: texte_opt(s.tiers_contact.as_deref(), 200)?,
        objet: texte(&s.objet, 300)?,
        du: s.du,
        au: s.au,
        collectivite: texte_opt(s.collectivite.as_deref(), 120)?,
        avis_ca_reference: texte_opt(s.avis_ca_reference.as_deref(), 120)?,
        assurance_reference: texte_opt(s.assurance_reference.as_deref(), 120)?,
        assurance_fin: s.assurance_fin,
        conditions: texte_opt(s.conditions.as_deref(), 2000)?,
        document_ref: texte_opt(s.document_ref.as_deref(), 200)?,
    })
}

async fn lier(
    c: &mut PgConnection,
    etab: Uuid,
    convention: Uuid,
    reservation: Uuid,
    salle: Uuid,
    jour: NaiveDate,
    hd: NaiveTime,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_materiel_conventions_reservation (etablissement_id, reservation_id, convention_id, salle_id, jour, heure_debut) \
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
    )
    .bind(etab)
    .bind(reservation)
    .bind(convention)
    .bind(salle)
    .bind(jour)
    .bind(hd)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    pub async fn conventions_tableau(
        &self,
        a: &Acteur<'_>,
    ) -> Result<ConventionsTableauDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let etab = a.etablissement_id;
        let jour = self.jour_etablissement(etab).await?;
        let mut t = tx(self, a).await?;
        let reglage = reglage_tx(&mut t, etab).await?;
        let salles: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif ORDER BY libelle LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let lignes = sqlx::query_as::<_, LigneConvention>(&format!(
            "{SELECT_CONVENTION} WHERE c.etablissement_id = $1 ORDER BY c.au DESC, c.tiers_nom LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let mut conventions = Vec::with_capacity(lignes.len());
        for l in lignes {
            conventions.push(dto(&mut t, etab, l, &reglage, jour).await?);
        }
        t.commit().await.map_err(db)?;
        Ok(ConventionsTableauDto {
            reglage,
            salles: salles
                .into_iter()
                .map(|(id, libelle)| ConventionsChoixDto { id, libelle })
                .collect(),
            conventions,
        })
    }

    pub async fn conventions_regler(
        &self,
        a: &Acteur<'_>,
        s: ConventionsReglageDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !["public", "prive"].contains(&s.secteur.as_str())
            || !(7..=180).contains(&s.fin_rappel_jours)
            || !(0..=90).contains(&s.preventif_anticipation_jours)
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_conventions_reglage (etablissement_id, secteur, assurance_obligatoire, fin_rappel_jours, \
                preventif_anticipation_jours, modifie_par) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id) DO UPDATE SET secteur = $2, assurance_obligatoire = $3, fin_rappel_jours = $4, \
                preventif_anticipation_jours = $5, modifie_par = $6, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(&s.secteur)
        .bind(s.assurance_obligatoire)
        .bind(s.fin_rappel_jours)
        .bind(s.preventif_anticipation_jours)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn convention_creer(
        &self,
        a: &Acteur<'_>,
        s: ConventionSaisieDto,
    ) -> Result<ConventionDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let s = nettoyer(s)?;
        let etab = a.etablissement_id;
        let jour = self.jour_etablissement(etab).await?;
        let id = Uuid::new_v4();
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_conventions (id, etablissement_id, tiers_nom, tiers_contact, objet, du, au, collectivite, \
                avis_ca_reference, assurance_reference, assurance_fin, conditions, document_ref, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(etab)
        .bind(&s.tiers_nom)
        .bind(&s.tiers_contact)
        .bind(&s.objet)
        .bind(s.du)
        .bind(s.au)
        .bind(&s.collectivite)
        .bind(&s.avis_ca_reference)
        .bind(&s.assurance_reference)
        .bind(s.assurance_fin)
        .bind(&s.conditions)
        .bind(&s.document_ref)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let v = une(&mut t, etab, id, jour).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ajoute un créneau à un brouillon (les créneaux d'une convention signée ne changent plus).
    pub async fn convention_creneau_ajouter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: ConventionCreneauSaisieDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !(1..=7).contains(&s.jour_semaine) || s.heure_fin <= s.heure_debut {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_materiel_conventions WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "brouillon" {
            return Err(conflit());
        }
        let salle: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_salle WHERE etablissement_id = $1 AND id = $2 AND actif)")
            .bind(etab)
            .bind(s.salle_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if !salle {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_materiel_conventions_creneau (id, etablissement_id, convention_id, salle_id, jour_semaine, heure_debut, heure_fin) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(s.salle_id)
        .bind(s.jour_semaine)
        .bind(s.heure_debut)
        .bind(s.heure_fin)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Signe puis réserve les créneaux à venir.
    pub async fn convention_signer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        version: i32,
    ) -> Result<ConventionRapportDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let etab = a.etablissement_id;
        let jour = self.jour_etablissement(etab).await?;
        let mut t = tx(self, a).await?;
        let c = une(&mut t, etab, id, jour).await?;
        if c.etat != "brouillon" || c.version != version {
            return Err(conflit());
        }
        if !c.manques.is_empty() {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "il manque : {}",
                c.manques.join(", ")
            )));
        }
        let n = sqlx::query(
            "UPDATE ent_materiel_conventions SET etat = 'signee', signee_le = $4, version = version + 1 \
              WHERE etablissement_id = $1 AND id = $2 AND version = $3 AND etat = 'brouillon'",
        )
        .bind(etab)
        .bind(id)
        .bind(version)
        .bind(jour)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        t.commit().await.map_err(db)?;
        self.convention_reserver(a, id).await
    }

    /// Réserve les occurrences à venir qui ne le sont pas encore (rejouable après un conflit levé).
    pub async fn convention_reserver(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ConventionRapportDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let etab = a.etablissement_id;
        let jour = self.jour_etablissement(etab).await?;
        let mut t = tx(self, a).await?;
        let c = une(&mut t, etab, id, jour).await?;
        if c.etat != "signee" {
            return Err(EntDbError::ConflitDossier(
                "seule une convention signée et en cours réserve des salles",
            ));
        }
        let deja: Vec<(Uuid, NaiveDate, NaiveTime)> = sqlx::query_as(
            "SELECT l.salle_id, l.jour, l.heure_debut FROM ent_materiel_conventions_reservation l \
               JOIN ent_agenda_reservation r ON r.etablissement_id = l.etablissement_id AND r.id = l.reservation_id \
              WHERE l.etablissement_id = $1 AND l.convention_id = $2 AND r.statut IN ('demandee', 'confirmee')",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let intitule: String = format!("Convention : {}", c.saisie.tiers_nom)
            .chars()
            .take(200)
            .collect();
        let depuis = c.saisie.du.max(jour);
        let mut rapport = ConventionRapportDto {
            reservees: 0,
            conflits: Vec::new(),
        };
        for k in &c.creneaux {
            let Some(premier) = regles::premiere_date(depuis, c.saisie.au, k.jour_semaine) else {
                continue;
            };
            let existe = |d: NaiveDate| deja.contains(&(k.salle_id, d, k.heure_debut));
            let mut d = premier;
            while d <= c.saisie.au && existe(d) {
                d += Duration::days(7);
            }
            if d > c.saisie.au {
                continue;
            }
            let demande = NouvelleReservation {
                salle_id: k.salle_id,
                jour: d,
                heure_debut: k.heure_debut,
                heure_fin: k.heure_fin,
                intitule: intitule.clone(),
                matiere: None,
                classe: None,
                motif_categorie: Some("evenement".to_string()),
                effectif: None,
                mise_en_place: None,
                commentaire: None,
                pour_user_id: None,
                serie: Some(SerieReservation {
                    jours_semaine: vec![k.jour_semaine],
                    intervalle_semaines: Some(1),
                    au: c.saisie.au,
                }),
                confirmer_partiel: true,
            };
            let refus = |m: String| ConventionConflitDto {
                salle_libelle: k.salle_libelle.clone(),
                jour: None,
                motif: m,
            };
            let r = match self.agenda_reserver_lieu(a, demande).await {
                Ok(r) => r,
                Err(EntDbError::ConflitDossier(m)) => {
                    rapport.conflits.push(refus(m.to_string()));
                    continue;
                }
                Err(EntDbError::ConflitDossierDetail(m)) => {
                    rapport.conflits.push(refus(m));
                    continue;
                }
                Err(e) => return Err(e),
            };
            let mut t = tx(self, a).await?;
            for o in r.occurrences {
                if let Some(res) = o.reservation_id {
                    lier(&mut t, etab, id, res, k.salle_id, o.jour, k.heure_debut).await?;
                    rapport.reservees += 1;
                } else if let Some(m) = o.conflit.filter(|_| !existe(o.jour)) {
                    rapport.conflits.push(ConventionConflitDto {
                        salle_libelle: k.salle_libelle.clone(),
                        jour: Some(o.jour),
                        motif: m,
                    });
                }
            }
            t.commit().await.map_err(db)?;
        }
        Ok(rapport)
    }

    /// Réservation ponctuelle pour le tiers : refusée hors d'une convention signée qui couvre la salle et l'horaire (R-RM30).
    pub async fn convention_reserver_ponctuel(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: ConventionPonctuelleDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let etab = a.etablissement_id;
        let jour = self.jour_etablissement(etab).await?;
        let mut t = tx(self, a).await?;
        let c = une(&mut t, etab, id, jour).await?;
        t.commit().await.map_err(db)?;
        let couvert = c.etat == "signee"
            && s.jour >= c.saisie.du
            && s.jour <= c.saisie.au
            && c.creneaux.iter().any(|k| {
                k.salle_id == s.salle_id
                    && regles::couvre(
                        (k.jour_semaine, k.heure_debut, k.heure_fin),
                        s.jour,
                        s.heure_debut,
                        s.heure_fin,
                    )
            });
        if !couvert {
            return Err(EntDbError::ConflitDossier(
                "aucune convention signée ne couvre cette salle à cet horaire",
            ));
        }
        let r = self
            .agenda_reserver_lieu(
                a,
                NouvelleReservation {
                    salle_id: s.salle_id,
                    jour: s.jour,
                    heure_debut: s.heure_debut,
                    heure_fin: s.heure_fin,
                    intitule: format!("Convention : {}", c.saisie.tiers_nom)
                        .chars()
                        .take(200)
                        .collect(),
                    matiere: None,
                    classe: None,
                    motif_categorie: Some("evenement".to_string()),
                    effectif: None,
                    mise_en_place: None,
                    commentaire: None,
                    pour_user_id: None,
                    serie: None,
                    confirmer_partiel: false,
                },
            )
            .await?;
        let mut t = tx(self, a).await?;
        for o in r.occurrences {
            if let Some(res) = o.reservation_id {
                lier(&mut t, etab, id, res, s.salle_id, o.jour, s.heure_debut).await?;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Résilie (motif obligatoire) et annule les réservations à venir ; rend le nombre annulé.
    pub async fn convention_resilier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: ConventionVersionDto,
    ) -> Result<usize, EntDbError> {
        self.materiel_gerer(a).await?;
        let motif = texte(s.motif.as_deref().unwrap_or_default(), 300)?;
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_conventions SET etat = 'resiliee', motif_resiliation = $4, version = version + 1 \
              WHERE etablissement_id = $1 AND id = $2 AND version = $3 AND etat <> 'resiliee'",
        )
        .bind(etab)
        .bind(id)
        .bind(s.version)
        .bind(&motif)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        let a_venir: Vec<Uuid> = sqlx::query_scalar(
            "SELECT r.id FROM ent_materiel_conventions_reservation l \
               JOIN ent_agenda_reservation r ON r.etablissement_id = l.etablissement_id AND r.id = l.reservation_id \
              WHERE l.etablissement_id = $1 AND l.convention_id = $2 AND r.statut IN ('demandee', 'confirmee') AND r.debut > now()",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let (mut annulees, mut echecs) = (0, 0);
        for r in a_venir {
            let an = AnnulationReservation {
                motif: Some("Convention résiliée".to_string()),
                portee: None,
            };
            match self.agenda_annuler_reservation(a, r, an).await {
                Ok(n) => annulees += n,
                Err(e) => {
                    echecs += 1;
                    tracing::warn!(error = %e, "réservation d'une convention résiliée non annulée");
                }
            }
        }
        // La convention est résiliée : on le dit plutôt que de laisser croire que les salles sont libérées.
        if echecs > 0 {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "La convention est résiliée, mais {echecs} réservation(s) n'ont pas pu être annulées : annulez-les dans l'agenda."
            )));
        }
        Ok(annulees)
    }
}
