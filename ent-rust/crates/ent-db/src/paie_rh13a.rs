//! Socle 49 (paie), lot RH13a : absences, maintien de salaire, IJSS (`docs/socles/49_PAIE.md` ; R-RH6, R-RH41, R-RH53).
//!
//! * **Règle par nature d'absence** : méthode de retenue (heures réelles, jours ouvrés, jours calendaires) et maintien (aucun, légal).
//!   Aucune valeur par défaut : c'est un choix de l'employeur sur avis de l'expert paie (À CONFIRMER).
//! * **Relevés d'IJSS** : dates et montant, avec ou sans subrogation et rapprochement à la réception. Aucune donnée médicale.
//!   Jamais pour sa propre paie (R-RH41).
//! * **Simulation du maintien légal** d'un mois d'arrêt : les valeurs viennent du référentiel validé ; une valeur non validée refuse
//!   la simulation. La convention collective n'est pas codée (règles non connues).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh12::{bornes_mois, charger, referentiel_a};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_paie as paie;
use ent_types::paie_rh13a::*;
use sqlx::PgConnection;
use uuid::Uuid;

const METHODES: [&str; 3] = ["heures_reelles", "jours_ouvres", "jours_calendaires"];
const MAINTIENS: [&str; 3] = ["aucun", "legal", "conventionnel"];

/// Les valeurs du maintien lues au référentiel validé (`prefixe` : `maintien_legal` ou `ccn_maintien`) ; `None` si l'une n'est pas
/// validée (R-RH53).
pub(crate) fn regle_maintien_de(
    r: &paie::Referentiel,
    prefixe: &str,
) -> Option<paie::absences::RegleMaintien> {
    let v = |suffixe: &str| r.get(&format!("{prefixe}_{suffixe}"), "").map(|x| x.valeur);
    Some(paie::absences::RegleMaintien {
        taux_1_pm: v("taux_1")?,
        taux_2_pm: v("taux_2")?,
        jours_base: v("jours_base")?,
        carence_jours: v("carence_jours")?,
        anciennete_min_annees: v("anciennete_min")?,
        jours_par_5_ans: v("jours_par_5_ans")?,
        jours_max: v("jours_max")?,
    })
}

/// Le maintien légal (art. D1226-1 et suivants).
pub(crate) fn regle_maintien(r: &paie::Referentiel) -> Option<paie::absences::RegleMaintien> {
    regle_maintien_de(r, "maintien_legal")
}

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn nature_ok(c: &str) -> bool {
    (2..=60).contains(&c.len())
        && c.starts_with(|ch: char| ch.is_ascii_lowercase())
        && c.chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// Vrai si le salarié est le compte appelant (jamais pour sa propre paie, R-RH41).
pub(crate) async fn est_moi(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    salarie: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_salarie s \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE s.etablissement_id = $1 AND s.id = $2 AND p.user_id = $3)",
    )
    .bind(etab)
    .bind(salarie)
    .bind(actor)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

type LigneIjss = (
    Uuid,
    Uuid,
    NaiveDate,
    NaiveDate,
    i64,
    bool,
    Option<NaiveDate>,
);

fn ijss_dto(l: LigneIjss) -> IjssDto {
    IjssDto {
        id: l.0,
        salarie_id: l.1,
        du: l.2,
        au: l.3,
        montant_centimes: l.4,
        subrogation: l.5,
        percue_le: l.6,
    }
}

const COLONNES_IJSS: &str = "id, salarie_id, du, au, montant_centimes, subrogation, percue_le";

impl PgEnt {
    /// Les règles des natures d'absence (`paie.bulletins.lire`).
    pub async fn paie_regles_absence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RegleAbsenceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT nature_code, methode_retenue, maintien FROM ent_paie_maintien_regle WHERE etablissement_id = $1 ORDER BY nature_code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(nature_code, methode_retenue, maintien)| RegleAbsenceDto {
                nature_code,
                methode_retenue,
                maintien,
            })
            .collect())
    }

    /// Définit la règle d'une nature (`paie.calculer`) ; chaque changement est journalisé.
    pub async fn paie_definir_regle_absence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nature: &str,
        s: &DefinirRegleBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegleAbsenceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if !nature_ok(nature) {
            return Err(refus("nature d'absence invalide"));
        }
        if !METHODES.contains(&s.methode_retenue.as_str()) {
            return Err(refus(
                "méthode : heures_reelles, jours_ouvres ou jours_calendaires",
            ));
        }
        if !MAINTIENS.contains(&s.maintien.as_str()) {
            return Err(refus("maintien : aucun ou legal"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ancien: Option<(String, String)> = sqlx::query_as(
            "SELECT methode_retenue, maintien FROM ent_paie_maintien_regle WHERE etablissement_id = $1 AND nature_code = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(nature)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_paie_maintien_regle (id, etablissement_id, nature_code, methode_retenue, maintien, modifie_par, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id, nature_code) DO UPDATE SET methode_retenue = EXCLUDED.methode_retenue, \
                maintien = EXCLUDED.maintien, modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(nature)
        .bind(&s.methode_retenue)
        .bind(&s.maintien)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regle_absence_definie",
            None,
            None,
            Some(&format!(
                "{nature} : {} → {} / {}",
                ancien.map_or("aucune".to_string(), |a| format!("{} / {}", a.0, a.1)),
                s.methode_retenue,
                s.maintien
            )),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RegleAbsenceDto {
            nature_code: nature.to_string(),
            methode_retenue: s.methode_retenue.clone(),
            maintien: s.maintien.clone(),
        })
    }

    /// Relevés d'IJSS d'un salarié (`paie.bulletins.lire`), le plus récent d'abord ; jamais pour soi.
    pub async fn paie_ijss_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<IjssDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneIjss> = sqlx::query_as(&format!(
            "SELECT {COLONNES_IJSS} FROM ent_paie_ijss WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY du DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(ijss_dto).collect())
    }

    /// Saisit un relevé d'IJSS (`paie.calculer`) ; jamais pour sa propre paie (R-RH41) ; périodes d'un même salarié sans chevauchement.
    pub async fn paie_ijss_saisir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &SaisirIjssBody,
        maintenant: DateTime<Utc>,
    ) -> Result<IjssDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if s.au < s.du || (s.au - s.du).num_days() > 366 {
            return Err(refus("période d'IJSS invalide (366 jours au plus)"));
        }
        if !(1..=100_000_000).contains(&s.montant_centimes) {
            return Err(refus("montant d'IJSS invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(EntDbError::Forbidden);
        }
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_paie_ijss WHERE etablissement_id = $1 AND salarie_id = $2 AND du <= $4 AND au >= $3)",
        )
        .bind(etab)
        .bind(salarie)
        .bind(s.du)
        .bind(s.au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(conflit(
                "un relevé d'IJSS couvre déjà une partie de cette période",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_ijss (id, etablissement_id, salarie_id, du, au, montant_centimes, subrogation, saisi_par, saisi_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(s.du)
        .bind(s.au)
        .bind(s.montant_centimes)
        .bind(s.subrogation)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "ijss_saisie",
            Some(salarie),
            Some(id),
            Some(if s.subrogation {
                "avec subrogation"
            } else {
                "sans subrogation"
            }),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IjssDto {
            id,
            salarie_id: salarie,
            du: s.du,
            au: s.au,
            montant_centimes: s.montant_centimes,
            subrogation: s.subrogation,
            percue_le: None,
        })
    }

    /// Rapproche un relevé subrogé à la réception des IJSS (`paie.calculer`) ; une seule fois ; jamais pour sa propre paie.
    pub async fn paie_ijss_percue_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &IjssPercueBody,
        maintenant: DateTime<Utc>,
    ) -> Result<IjssDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneIjss> = sqlx::query_as(&format!(
            "SELECT {COLONNES_IJSS} FROM ent_paie_ijss WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let mut l = l.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, l.1).await? {
            return Err(EntDbError::Forbidden);
        }
        if !l.5 {
            return Err(conflit("ce relevé n'est pas subrogé : rien à rapprocher"));
        }
        if l.6.is_some() {
            return Err(conflit("ces IJSS sont déjà rapprochées"));
        }
        if s.le < l.2 || s.le > maintenant.date_naive() {
            return Err(refus("date de réception invalide"));
        }
        sqlx::query(
            "UPDATE ent_paie_ijss SET percue_le = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(s.le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "ijss_percue",
            Some(l.1),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        l.6 = Some(s.le);
        Ok(ijss_dto(l))
    }

    /// Simule le maintien légal d'un mois d'arrêt (`paie.calculer`), sans effet. Jamais pour sa propre paie.
    pub async fn paie_maintien_simuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SimulerMaintienBody,
    ) -> Result<MaintienDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if s.jours_mois > 31 || s.jours_deja > 1000 || s.ijss_mois_centimes < 0 {
            return Err(refus("jours ou IJSS hors bornes"));
        }
        let (debut, fin) = bornes_mois(s.annee, s.mois)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sal: Option<(String, Uuid)> = sqlx::query_as(
            "SELECT matricule, employeur_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.salarie_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (matricule, employeur) = sal.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, s.salarie_id).await? {
            return Err(introuvable());
        }
        let charge = match charger(&mut tx, etab, s.salarie_id, &matricule, debut, fin).await? {
            Ok(Some(c)) => c,
            Ok(None) => return Err(refus("aucun contrat ce mois-là")),
            Err(_) => {
                return Err(conflit(
                    "dossier incomplet : profil de cotisation ou rémunération manquant",
                ))
            }
        };
        let r = referentiel_a(&mut tx, etab, employeur, fin).await?;
        tx.commit().await.map_err(db)?;
        let Some(regle) = regle_maintien(&r) else {
            return Err(conflit(
                "valeurs du maintien légal non validées au référentiel (maintien_legal_*)",
            ));
        };
        let anciennete = i64::from(charge.entrees.anciennete_annees);
        let salaire_jour = paie::montant::rapport(charge.entrees.salaire_base_centimes, 1, 30);
        let m = paie::absences::maintien_legal(
            &regle,
            anciennete,
            s.avec_carence,
            i64::from(s.jours_deja),
            i64::from(s.jours_mois),
            salaire_jour,
            s.ijss_mois_centimes,
        );
        Ok(MaintienDto {
            anciennete_annees: charge.entrees.anciennete_annees,
            salaire_jour_centimes: salaire_jour,
            jours_carence: m.jours_carence,
            jours_taux_1: m.jours_taux_1,
            jours_taux_2: m.jours_taux_2,
            jours_sans_maintien: m.jours_sans_maintien,
            garanti_centimes: m.garanti_centimes,
            ijss_deduites_centimes: m.ijss_deduites_centimes,
            complement_centimes: m.complement_centimes,
        })
    }
}

type LigneArret = (Uuid, Uuid, NaiveDate, NaiveDate, bool, bool);

fn arret_dto(l: LigneArret) -> ArretDto {
    ArretDto {
        id: l.0,
        salarie_id: l.1,
        du: l.2,
        au: l.3,
        professionnel: l.4,
        annule: l.5,
    }
}

const COLONNES_ARRET: &str =
    "id, salarie_id, du, au, professionnel, (annule_le IS NOT NULL) AS annule";

impl PgEnt {
    /// Les arrêts déclarés d'un salarié (`paie.bulletins.lire`), le plus récent d'abord ; jamais pour soi.
    pub async fn paie_arrets_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<ArretDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(introuvable());
        }
        let l: Vec<LigneArret> = sqlx::query_as(&format!(
            "SELECT {COLONNES_ARRET} FROM ent_paie_arret WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY du DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(arret_dto).collect())
    }

    /// Déclare un arrêt (`paie.calculer`) : dates et origine seulement ; pas de chevauchement avec un arrêt non annulé ; jamais pour soi.
    pub async fn paie_arret_declarer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &DeclarerArretBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ArretDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        if s.au < s.du || (s.au - s.du).num_days() > 1100 {
            return Err(refus("période d'arrêt invalide (1 100 jours au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        if est_moi(&mut tx, etab, actor, salarie).await? {
            return Err(EntDbError::Forbidden);
        }
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_paie_arret WHERE etablissement_id = $1 AND salarie_id = $2 AND annule_le IS NULL AND du <= $4 AND au >= $3)",
        )
        .bind(etab)
        .bind(salarie)
        .bind(s.du)
        .bind(s.au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(conflit(
                "un arrêt couvre déjà une partie de cette période (annulez-le ou prolongez-le)",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_arret (id, etablissement_id, salarie_id, du, au, professionnel, declare_par, declare_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(s.du)
        .bind(s.au)
        .bind(s.professionnel)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "arret_declare",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ArretDto {
            id,
            salarie_id: salarie,
            du: s.du,
            au: s.au,
            professionnel: s.professionnel,
            annule: false,
        })
    }

    /// Annule un arrêt déclaré par erreur (`paie.calculer`) ; refusé si une paie validée en dépend n'est pas contrôlé ici : le calcul
    /// suivant n'en tient simplement plus compte. Jamais pour soi.
    pub async fn paie_arret_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ArretDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<LigneArret> = sqlx::query_as(&format!(
            "SELECT {COLONNES_ARRET} FROM ent_paie_arret WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let a = a.ok_or_else(introuvable)?;
        if est_moi(&mut tx, etab, actor, a.1).await? {
            return Err(introuvable());
        }
        if a.5 {
            return Err(conflit("cet arrêt est déjà annulé"));
        }
        sqlx::query(
            "UPDATE ent_paie_arret SET annule_par = $3, annule_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "arret_annule",
            Some(a.1),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ArretDto {
            annule: true,
            ..arret_dto(a)
        })
    }
}
