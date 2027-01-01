//! Accueil, sorties et sûreté (socle 14), lot AC0 « registre des visiteurs » : arrivée et départ d'un visiteur, liste
//! de ceux qui sont dans l'établissement, relecture journalisée du registre, anonymisation à 6 mois.
//!
//! Règles (`docs/socles/14_ACCUEIL_SURETE.md` §6) :
//! * **R-AC1** un visiteur est enregistré avec un motif codé et la personne ou le service visité ; la personne visitée
//!   est un membre du personnel de l'établissement ;
//! * **R-AC2** la pièce d'identité est « vue » (oui / non) : jamais de numéro ni de copie ;
//! * **R-AC3** le registre est en ajout seul : le départ s'enregistre une fois, l'identité s'efface au bout de 6 mois
//!   (`ANONYMISATION_MOIS`), une visite ne se supprime jamais ;
//! * **R-AC4** une visite ouverte depuis plus de 18 h n'est plus comptée « sur site » : l'accueil la régularise ;
//! * **R-AC5** la relecture du registre (noms d'adultes) est réservée (`accueil.registre`) et journalisée ; les
//!   événements ne portent ni nom ni organisme.
//!
//! Chaque fonction `*_a` reçoit l'instant : aucun test ne dépend de l'heure réelle.

use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::accueil::*;
use serde_json::json;
use uuid::Uuid;

pub const MOTIFS_VISITE: [&str; 9] = [
    "rendez_vous",
    "parent",
    "candidat_famille",
    "livraison",
    "prestataire",
    "intervenant",
    "inspection",
    "officiel",
    "autre",
];
/// Au-delà, une visite sans départ n'est plus « sur site » (D-069).
pub const VISITE_OUVERTE_MAX_HEURES: i64 = 18;
/// Conservation de l'identité des visiteurs (D-069 : 6 mois, usage des registres d'accueil).
pub const ANONYMISATION_MOIS: u32 = 6;
const FUTUR_TOLERE_MINUTES: i64 = 5;
/// Période maximale d'une relecture du registre, et nombre de lignes rendues.
pub const REGISTRE_PERIODE_MAX_JOURS: i64 = 31;
pub const REGISTRE_LIGNES_MAX: i64 = 1000;

/// Texte court nettoyé : espaces rognés, vide refusé, longueur en caractères, aucun caractère de contrôle.
fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn texte_opt(
    v: &Option<String>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) => texte(t, max, msg).map(Some),
    }
}

/// Badge visiteur : lettres, chiffres, espace et tiret (comme la contrainte de la migration 2280).
pub fn badge_valide(b: &str) -> bool {
    (1..=20).contains(&b.chars().count())
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-')
}

/// Une visite ouverte est « sur site » tant qu'elle date de moins de 18 h.
pub fn sur_site(arrivee: DateTime<Utc>, maintenant: DateTime<Utc>) -> bool {
    maintenant - arrivee <= Duration::hours(VISITE_OUVERTE_MAX_HEURES)
}

/// Une visite est anonymisable quand son arrivée a plus de 6 mois (même règle que la requête de `anonymiser_visites_a`).
#[cfg(test)]
pub fn anonymisable(arrivee: DateTime<Utc>, maintenant: DateTime<Utc>) -> bool {
    maintenant
        .checked_sub_months(Months::new(ANONYMISATION_MOIS))
        .is_some_and(|limite| arrivee < limite)
}

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    nom: Option<String>,
    prenom: Option<String>,
    organisme: Option<String>,
    motif: String,
    visite_user_id: Option<Uuid>,
    service_visite: Option<String>,
    badge_numero: Option<String>,
    piece_verifiee: bool,
    nb_accompagnants: i16,
    arrivee_le: DateTime<Utc>,
    depart_le: Option<DateTime<Utc>>,
    anonymise_le: Option<DateTime<Utc>>,
}

const COLONNES: &str =
    "id, nom, prenom, organisme, motif, visite_user_id, service_visite, badge_numero, \
     piece_verifiee, nb_accompagnants, arrivee_le, depart_le, anonymise_le";

impl From<Ligne> for VisiteDto {
    fn from(l: Ligne) -> Self {
        VisiteDto {
            id: l.id,
            nom: l.nom,
            prenom: l.prenom,
            organisme: l.organisme,
            motif: l.motif,
            visite_user_id: l.visite_user_id,
            service_visite: l.service_visite,
            badge_numero: l.badge_numero,
            piece_verifiee: l.piece_verifiee,
            nb_accompagnants: l.nb_accompagnants,
            arrivee_le: l.arrivee_le,
            depart_le: l.depart_le,
            anonymisee: l.anonymise_le.is_some(),
            acces_refuse: None,
        }
    }
}

async fn journaliser(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    user: Uuid,
    objet: &str,
    a: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_accueil_lecture (id, etablissement_id, user_id, objet, a) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(user)
        .bind(objet)
        .bind(a)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Arrivée d'un visiteur (R-AC1, R-AC2). L'heure d'arrivée est `maintenant`.
    pub async fn enregistrer_visite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &VisiteSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<VisiteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let nom = texte(&b.nom, 100, "nom invalide (1 à 100 caractères)")?;
        let prenom = texte(&b.prenom, 100, "prénom invalide (1 à 100 caractères)")?;
        let organisme = texte_opt(
            &b.organisme,
            120,
            "organisme invalide (120 caractères au plus)",
        )?;
        let service = texte_opt(
            &b.service_visite,
            80,
            "service visité invalide (80 caractères au plus)",
        )?;
        if !MOTIFS_VISITE.contains(&b.motif.as_str()) {
            return Err(refus("motif de visite inconnu"));
        }
        if b.visite_user_id.is_none() && service.is_none() {
            return Err(refus("indiquer la personne ou le service visité"));
        }
        let badge =
            match b.badge_numero.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(x) if badge_valide(x) => Some(x.to_string()),
                Some(_) => return Err(refus(
                    "numéro de badge invalide (20 caractères : lettres, chiffres, espace, tiret)",
                )),
            };
        if !(0..=50).contains(&b.nb_accompagnants) {
            return Err(refus("nombre d'accompagnants invalide (0 à 50)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(u) = b.visite_user_id {
            let membre: Option<(Uuid,)> = sqlx::query_as(
                "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 \
                   AND role NOT IN ('parent', 'eleve')",
            )
            .bind(etab)
            .bind(u)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if membre.is_none() {
                return Err(refus(
                    "la personne visitée n'est pas du personnel de l'établissement",
                ));
            }
        }
        let id = Uuid::new_v4();
        let ligne: Ligne = sqlx::query_as(&format!(
            "INSERT INTO ent_accueil_visite (id, etablissement_id, nom, prenom, organisme, motif, visite_user_id, \
               service_visite, badge_numero, piece_verifiee, nb_accompagnants, arrivee_le, saisi_par) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) RETURNING {COLONNES}"
        ))
        .bind(id)
        .bind(etab)
        .bind(&nom)
        .bind(&prenom)
        .bind(&organisme)
        .bind(&b.motif)
        .bind(b.visite_user_id)
        .bind(&service)
        .bind(&badge)
        .bind(b.piece_verifiee)
        .bind(b.nb_accompagnants)
        .bind(maintenant)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ACCUEIL_VISITE_ARRIVEE,
            AggregateKind::Accueil,
            id,
            None,
            json!({
                "motif": b.motif, "personne_visitee": b.visite_user_id.is_some(),
                "accompagnants": b.nb_accompagnants, "piece_verifiee": b.piece_verifiee,
            }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let consigne = self
            .rapprocher_acces_refuse(&mut tx, etab, &nom, &prenom, id, maintenant)
            .await?;
        tx.commit().await.map_err(db)?;
        let mut v = VisiteDto::from(ligne);
        v.acces_refuse = consigne;
        Ok(v)
    }

    /// Départ d'un visiteur (R-AC3) : une seule fois ; l'heure peut être régularisée entre l'arrivée et maintenant.
    pub async fn enregistrer_depart_visite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &VisiteDepartDto,
        maintenant: DateTime<Utc>,
    ) -> Result<VisiteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let depart = b.depart_a.unwrap_or(maintenant);
        if depart > maintenant + Duration::minutes(FUTUR_TOLERE_MINUTES) {
            return Err(refus("un départ ne s'enregistre jamais dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actuel: Option<(DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT arrivee_le, depart_le FROM ent_accueil_visite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (arrivee, deja) = actuel.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if deja.is_some() {
            return Err(conflit("le départ de cette visite est déjà enregistré"));
        }
        if depart < arrivee {
            return Err(refus("le départ ne peut pas précéder l'arrivée"));
        }
        let ligne: Ligne = sqlx::query_as(&format!(
            "UPDATE ent_accueil_visite SET depart_le = $3, depart_saisi_par = $4 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
        ))
        .bind(etab)
        .bind(id)
        .bind(depart)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ACCUEIL_VISITE_DEPART,
            AggregateKind::Accueil,
            id,
            None,
            json!({ "duree_minutes": (depart - arrivee).num_minutes() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ligne.into())
    }

    /// Qui est dans l'établissement (R-AC4). Lecture journalisée (`presents`).
    pub async fn visiteurs_presents_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<VisiteursPresentsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_accueil_visite WHERE etablissement_id = $1 AND depart_le IS NULL \
              AND arrivee_le <= $2 ORDER BY arrivee_le"
        ))
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, actor, "presents", maintenant).await?;
        tx.commit().await.map_err(db)?;
        let (mut visites, mut oublies) = (Vec::new(), Vec::new());
        let mut personnes = 0i32;
        for l in lignes {
            if sur_site(l.arrivee_le, maintenant) {
                personnes += 1 + i32::from(l.nb_accompagnants);
                visites.push(VisiteDto::from(l));
            } else {
                oublies.push(VisiteDto::from(l));
            }
        }
        Ok(VisiteursPresentsDto {
            produite_le: maintenant,
            personnes,
            visites,
            depart_non_enregistre: oublies,
        })
    }

    /// Relecture du registre sur une période (R-AC5) : au plus 31 jours et 1000 lignes ; jours de l'établissement.
    pub async fn lister_visites_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<VisiteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRegistre)
            .await?;
        if au < du {
            return Err(refus("la fin de période précède le début"));
        }
        if (au - du).num_days() >= REGISTRE_PERIODE_MAX_JOURS {
            return Err(refus("période trop longue (31 jours au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_accueil_visite WHERE etablissement_id = $1 \
               AND (arrivee_le AT TIME ZONE ent_internat_fuseau($1))::date BETWEEN $2 AND $3 \
             ORDER BY arrivee_le DESC LIMIT {REGISTRE_LIGNES_MAX}"
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, actor, "registre", maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes.into_iter().map(VisiteDto::from).collect())
    }

    /// Anonymise les visites de plus de 6 mois d'un établissement (R-AC3). Renvoie le nombre de visites effacées.
    pub async fn anonymiser_visites_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let Some(limite) = maintenant.checked_sub_months(Months::new(ANONYMISATION_MOIS)) else {
            return Ok(0);
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_visite SET nom = NULL, prenom = NULL, organisme = NULL, visiteur_user_id = NULL, anonymise_le = $3 \
              WHERE etablissement_id = $1 AND anonymise_le IS NULL AND arrivee_le < $2",
        )
        .bind(etab)
        .bind(limite)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        sqlx::query("DELETE FROM ent_accueil_livraison WHERE etablissement_id = $1 AND retiree_le < $2::timestamptz - interval '6 months'")
            .bind(etab)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Tâche planifiée (toutes les heures) : anonymisation des visites de plus de 6 mois, pour chaque établissement.
    pub async fn accueil_tache(&self) -> Result<u64, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("accueil_anonymisation"),
        )
        .await
        .map_err(db)?
        {
            total += self.anonymiser_visites_a(etab, Utc::now()).await?;
            total += self.effacer_main_courante_a(etab, Utc::now()).await?;
            if let Err(e) = async { self.sorties_anticipees_prevenir(etab, self.maintenant_etablissement(etab).await?).await }.await {
                tracing::warn!(%etab, "sorties anticipées : {e}");
            }
            if let Err(e) = self.accueil_escalader_recherches(etab, Utc::now()).await {
                tracing::warn!(%etab, "escalade des recherches : {e}");
            }
            if let Err(e) = async { self.accueil_alertes(etab, self.maintenant_etablissement(etab).await?).await }.await {
                tracing::warn!(%etab, "alertes de l'accueil : {e}");
            }
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn badge() {
        assert!(badge_valide("V-12"));
        assert!(badge_valide("12 bis"));
        assert!(!badge_valide(""));
        assert!(!badge_valide("é"));
        assert!(!badge_valide("123456789012345678901"));
    }

    #[test]
    fn sur_site_et_anonymisation() {
        let t = |m, j, h| Utc.with_ymd_and_hms(2026, m, j, h, 0, 0).unwrap();
        assert!(sur_site(t(12, 4, 8), t(12, 4, 20)));
        assert!(!sur_site(t(12, 4, 8), t(12, 5, 8)));
        assert!(anonymisable(t(5, 31, 12), t(12, 1, 0)));
        assert!(!anonymisable(t(6, 2, 12), t(12, 1, 0)));
    }
}
