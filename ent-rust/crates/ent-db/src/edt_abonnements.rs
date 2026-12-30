//! Socle 10 (emploi du temps), lot T9 — **abonnements iCal à jeton** (`docs/socles/10_EMPLOI_DU_TEMPS.md` §13.4, EDT-116, D14, CL-25,
//! CL-54).
//!
//! | Action | Fonction | Droit |
//! |---|---|---|
//! | 116 s'abonner (soi-même, ou un enfant pour un responsable) | [`PgEnt::edt_abonnement_creer`] | `edt.abonner` |
//! | lister, révoquer | [`PgEnt::edt_abonnements`], [`PgEnt::edt_abonnement_revoquer`] | `edt.abonner` |
//! | flux (route publique, sans session) | [`PgEnt::edt_flux_par_jeton`] | le jeton |
//!
//! **Jeton** : 244 bits (deux UUID v4), seule l'empreinte SHA-256 est en base ; l'adresse est `{établissement}-{secret}.ics` et n'est
//! montrée qu'une fois. Révocable, expire au bout de 400 jours (on en crée un autre ; aucun renouvellement silencieux).
//! **Droits relus à chaque lecture** : le rôle du compte est relu, puis l'accès à l'emploi du temps visé est contrôlé comme pour
//! l'écran (D-022 : un professeur ne lit que les élèves qu'il suit, un responsable que ses enfants). Tout refus, un jeton inconnu,
//! révoqué ou expiré : la même réponse introuvable. Un élève sorti n'a plus de séance : flux **vide**.
//! **Rendu minimisé** : matière, classe, lieu, état (annulé, déplacé, remplacé) ; ni motif, ni liste d'élèves, ni nom d'intervenant
//! (Q-EDT8 : le nom d'usage reste à décider). `UID` stable par séance d'origine : une séance déplacée garde son `UID` et change de
//! début, pour que l'agenda mette à jour au lieu de dupliquer ; une séance annulée reste présente en `STATUS:CANCELLED`.
//! **Heure locale** : les instants sont calculés par la base dans le fuseau du site (`ent_site.fuseau_horaire`, Europe/Paris à défaut),
//! changements d'heure et outre-mer compris, et rendus en UTC avec le fuseau en `X-WR-TIMEZONE` (aucune heure Europe/Paris en dur).
//! Fenêtre : de la veille à 8 semaines. Limites : l'iCal ne remplace jamais une notification (R-E12) ; pas de limitation de débit propre
//! (celle de l'API s'applique) ; le flux lit l'état d'`edt_semaine` (créneaux, déplacements et exceptions) et suivra la bascule T11.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::edt_admin::CibleEdt;
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const MAX_ABONNEMENTS: i64 = 5;
const VALIDITE_JOURS: i64 = 400;
const SEMAINES_AVANT: i64 = 1;
const SEMAINES_APRES: i64 = 8;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Abonnement {
    pub id: Uuid,
    pub cible: String,
    pub eleve_id: Option<Uuid>,
    pub expire_le: DateTime<Utc>,
    pub cree_le: DateTime<Utc>,
    pub dernier_acces_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbonnementCree {
    pub abonnement: Abonnement,
    /// Adresse à donner à l'agenda ; montrée une seule fois.
    pub chemin: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvenementEdt {
    pub uid: String,
    pub debut_utc: NaiveDateTime,
    pub fin_utc: NaiveDateTime,
    pub resume: String,
    pub lieu: Option<String>,
    pub annule: bool,
    pub sequence: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluxEdt {
    pub nom: String,
    pub fuseau: String,
    pub evenements: Vec<EvenementEdt>,
}

pub(crate) fn empreinte(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect()
}

/// `{établissement en 32 hexadécimaux}-{secret en 64 hexadécimaux}[.ics]`.
pub(crate) fn decouper_jeton(jeton: &str) -> Option<(Uuid, &str)> {
    let jeton = jeton.strip_suffix(".ics").unwrap_or(jeton);
    let (etab, secret) = jeton.split_once('-')?;
    if etab.len() != 32 || secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((Uuid::parse_str(etab).ok()?, secret))
}

fn lundi_de(j: NaiveDate) -> NaiveDate {
    j - Duration::days(i64::from(j.weekday().num_days_from_monday()))
}

impl PgEnt {
    /// Le personnel passe par le moteur de droits (`edt.abonner`) ; les familles et les élèves n'ont pas de modèle de droits : seul
    /// l'accès à l'emploi du temps de l'élève visé (D-022) compte, contrôlé à la création et à chaque lecture du flux.
    async fn exiger_abonner(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        match Role::parse(a.role) {
            Some(Role::Parent | Role::Eleve) => Ok(()),
            Some(r) if r.is_staff() => self.exiger_edt(a, Action::EdtAbonner).await,
            _ => Err(EntDbError::Forbidden),
        }
    }

    /// Le compte et l'emploi du temps visé : `(cible, élève)`. Contrôle les droits de lecture comme l'écran.
    async fn cible_abonnement(
        &self,
        a: &Acteur<'_>,
        eleve_id: Option<Uuid>,
    ) -> Result<(CibleEdt, Option<Uuid>), EntDbError> {
        let role = Role::parse(a.role).ok_or(EntDbError::Forbidden)?;
        let eleve = match (eleve_id, role) {
            (Some(e), _) => Some(e),
            (None, Role::Eleve) => {
                self.eleve_id_for_compte(a.etablissement_id, a.user_id)
                    .await?
            }
            (None, r) if r.is_staff() => None,
            (None, _) => return Err(invalide()),
        };
        match eleve {
            Some(e) => {
                self.edt_acces_eleve(a, e).await?;
                Ok((CibleEdt::Eleve(e), Some(e)))
            }
            None => Ok((CibleEdt::Personnel(a.user_id), None)),
        }
    }

    /// EDT-116 : crée un abonnement. L'adresse n'est donnée qu'une fois.
    pub async fn edt_abonnement_creer(
        &self,
        a: &Acteur<'_>,
        eleve_id: Option<Uuid>,
    ) -> Result<AbonnementCree, EntDbError> {
        self.exiger_abonner(a).await?;
        let (_, eleve) = self.cible_abonnement(a, eleve_id).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let actifs: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_edt_abonnement
              WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL AND expire_le > now()",
        )
        .bind(etab)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actifs >= MAX_ABONNEMENTS {
            return Err(conflit());
        }
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let id = Uuid::new_v4();
        let ab: Abonnement = sqlx::query_as(
            "INSERT INTO ent_edt_abonnement (id, etablissement_id, user_id, cible, eleve_id, jeton_hash, expire_le)
             VALUES ($1,$2,$3,$4,$5,$6, now() + make_interval(days => $7::int))
             RETURNING id, cible, eleve_id, expire_le, cree_le, dernier_acces_le",
        )
        .bind(id)
        .bind(etab)
        .bind(a.user_id)
        .bind(if eleve.is_some() { "eleve" } else { "moi" })
        .bind(eleve)
        .bind(empreinte(&secret))
        .bind(VALIDITE_JOURS as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AbonnementCree {
            abonnement: ab,
            chemin: format!("/edt/abonnements/flux/{}-{}.ics", etab.simple(), secret),
        })
    }

    /// Abonnements actifs de l'acteur (jamais le jeton).
    pub async fn edt_abonnements(&self, a: &Acteur<'_>) -> Result<Vec<Abonnement>, EntDbError> {
        self.exiger_abonner(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let v = sqlx::query_as(
            "SELECT id, cible, eleve_id, expire_le, cree_le, dernier_acces_le FROM ent_edt_abonnement
              WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL AND expire_le > now()
              ORDER BY cree_le, id",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Révoque un abonnement de l'acteur (celui d'un autre compte est introuvable). Le flux cesse aussitôt.
    pub async fn edt_abonnement_revoquer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_abonner(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let n = sqlx::query(
            "UPDATE ent_edt_abonnement SET revoque_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND revoque_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Flux d'un jeton (route publique). Les droits du compte sont relus ; tout refus devient « introuvable ».
    pub async fn edt_flux_par_jeton(&self, jeton: &str) -> Result<FluxEdt, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (id, user, eleve): (Uuid, Uuid, Option<Uuid>) = sqlx::query_as(
            "SELECT id, user_id, eleve_id FROM ent_edt_abonnement
              WHERE etablissement_id = $1 AND jeton_hash = $2 AND revoque_le IS NULL AND expire_le > now()",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let role: String = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                AND etat = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))
                AND NOT ent_agent_acces_suspendu(user_id, etablissement_id)
              ORDER BY (role IN ('parent', 'eleve')) = ($3::uuid IS NOT NULL) DESC, role LIMIT 1",
        )
        .bind(etab)
        .bind(user)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let fuseau: String = sqlx::query_scalar(
            "SELECT coalesce((SELECT fuseau_horaire FROM ent_site WHERE etablissement_id = $1 AND fuseau_horaire IS NOT NULL
                               ORDER BY id LIMIT 1), 'Europe/Paris')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_edt_abonnement SET dernier_acces_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let acteur = Acteur {
            etablissement_id: etab,
            user_id: user,
            role: role.as_str(),
        };
        self.exiger_abonner(&acteur)
            .await
            .map_err(|_| introuvable())?;
        let (cible, _) = self
            .cible_abonnement(&acteur, eleve)
            .await
            .map_err(|_| introuvable())?;
        let mut bruts: Vec<(
            String,
            NaiveDate,
            NaiveTime,
            NaiveTime,
            String,
            Option<String>,
            bool,
            u32,
        )> = Vec::new();
        let debut = lundi_de(aujourdhui) - Duration::weeks(SEMAINES_AVANT);
        for k in 0..(SEMAINES_AVANT + SEMAINES_APRES + 1) {
            let sem = self
                .edt_semaine(&acteur, cible.clone(), debut + Duration::weeks(k))
                .await
                .map_err(|_| introuvable())?;
            for s in sem.seances {
                let (jour, uid_jour, annule, sequence) = match s.statut.as_str() {
                    // Le cours d'origine d'un déplacement n'est pas un événement : la séance déplacée garde son UID.
                    "deplacee" => continue,
                    "ajoutee" => (s.jour, s.deplace_depuis.unwrap_or(s.jour), false, 1),
                    "annulee" => (s.jour, s.jour, true, 1),
                    "remplacee" => (s.jour, s.jour, false, 1),
                    _ => (s.jour, s.jour, false, 0),
                };
                let mut resume = if s.classe.is_empty() {
                    s.matiere_libelle.clone()
                } else {
                    format!("{} ({})", s.matiere_libelle, s.classe)
                };
                match s.statut.as_str() {
                    "annulee" => resume = format!("Annulé : {resume}"),
                    "remplacee" => resume = format!("Remplacement : {resume}"),
                    "ajoutee" => resume = format!("Déplacé : {resume}"),
                    _ => {}
                }
                bruts.push((
                    format!("{}-{}@scolia-edt", s.creneau_id, uid_jour.format("%Y%m%d")),
                    jour,
                    s.heure_debut,
                    s.heure_fin,
                    resume,
                    s.salle.clone().filter(|x| !x.trim().is_empty()),
                    annule,
                    sequence,
                ));
            }
        }
        // Instants UTC calculés par la base dans le fuseau du site (heure d'été comprise).
        let jours: Vec<NaiveDate> = bruts.iter().map(|b| b.1).collect();
        let debuts: Vec<NaiveTime> = bruts.iter().map(|b| b.2).collect();
        let fins: Vec<NaiveTime> = bruts.iter().map(|b| b.3).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let instants: Vec<(NaiveDateTime, NaiveDateTime)> = sqlx::query_as(
            "SELECT (j + d) AT TIME ZONE $4 AT TIME ZONE 'UTC', (j + f) AT TIME ZONE $4 AT TIME ZONE 'UTC'
               FROM unnest($1::date[], $2::time[], $3::time[]) WITH ORDINALITY AS t(j, d, f, n) ORDER BY n",
        )
        .bind(&jours)
        .bind(&debuts)
        .bind(&fins)
        .bind(&fuseau)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let evenements = bruts
            .into_iter()
            .zip(instants)
            .map(|(b, (d, f))| EvenementEdt {
                uid: b.0,
                debut_utc: d,
                fin_utc: f,
                resume: b.4,
                lieu: b.5,
                annule: b.6,
                sequence: b.7,
            })
            .collect();
        let nom = if eleve.is_some() {
            "ScolIA — emploi du temps de l'élève"
        } else {
            "ScolIA — mon emploi du temps"
        };
        Ok(FluxEdt {
            nom: nom.to_string(),
            fuseau,
            evenements,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_bien_forme_seulement() {
        let etab = Uuid::new_v4();
        let secret = "a".repeat(64);
        assert_eq!(
            decouper_jeton(&format!("{}-{}.ics", etab.simple(), secret)),
            Some((etab, secret.as_str()))
        );
        assert_eq!(
            decouper_jeton(&format!("{}-{}", etab.simple(), secret)),
            Some((etab, secret.as_str()))
        );
        assert!(decouper_jeton("court").is_none());
        assert!(decouper_jeton(&format!("{}-{}", etab.simple(), "g".repeat(64))).is_none());
    }

    #[test]
    fn empreinte_stable() {
        assert_eq!(empreinte("x").len(), 64);
        assert_ne!(empreinte("x"), empreinte("y"));
    }
}
