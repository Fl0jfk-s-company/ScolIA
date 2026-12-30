//! Socle 46, lots DEM5 et DEM6 : séances des instances, ordre du jour, présences, quorum, votes, procès-verbal,
//! délibérations numérotées et actes. Migration 7531. Conception : `46_INSTANCES.md` §10, §20.5, §20.6.
//!
//! - Le **quorum** vient de la règle du type d'instance (jamais inventé) et il est recontrôlé **à chaque vote**
//!   (R-IVD17) ; une seconde convocation (`sans_quorum_de`) siège sans quorum.
//! - Un membre qui se **déporte** ne compte ni au quorum ni au vote du point (R-IVD18).
//! - Une **délibération** ne change jamais (R-IVD21) ; elle n'est applicable qu'une fois **exécutoire** (R-IVD20) :
//!   [`PgEnt::deliberation_executoire`] est le port que les autres domaines lisent (voyage, tarif, barème…).
//! - Droits : la direction gère (`instances.gerer`) ; `instances.lire` consulte ; un membre en exercice consulte les
//!   séances et délibérations de ses instances ([`PgEnt::mes_seances_for_actor`]).

use chrono::{Duration, NaiveDate, NaiveTime};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::instances_dem0::{evenement, instance_ouverte};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::seances_dossier::{pieces_de_seance, siege_comme_eleve, PieceSeance};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const SEANCE_CONVOQUEE: &str = "instances.seance_convoquee";
    pub const DELIBERATION_ADOPTEE: &str = "instances.deliberation_adoptee";
    pub const DELIBERATION_TRANSMISE: &str = "instances.deliberation_transmise";
}

pub const NATURES: [&str; 5] = [
    "information",
    "debat",
    "vote",
    "approbation_pv",
    "question_diverse",
];
pub const OBJETS: [&str; 14] = [
    "sortie",
    "tarif",
    "bareme",
    "budget",
    "dbm",
    "compte_financier",
    "reglement_interieur",
    "convention",
    "contrat",
    "structure",
    "politique_documentaire",
    "projet_etablissement",
    "projet_cvl",
    "libre",
];

/// Délai par défaut (jours) entre transmission et caractère exécutoire (R421-54 : 15 jours ; budget : 30 jours).
/// Réglable par établissement (`ent_acte_delai`).
pub fn delai_par_defaut(objet: &str) -> i64 {
    match objet {
        "budget" => 30,
        "tarif" | "bareme" | "libre" | "projet_cvl" | "politique_documentaire" => 0,
        _ => 15,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerSeance {
    pub instance_id: Uuid,
    pub date_seance: NaiveDate,
    pub heure: NaiveTime,
    pub lieu: Option<String>,
    #[serde(default)]
    pub urgence: bool,
    pub motif_urgence: Option<String>,
    /// Seconde convocation d'une séance sans quorum : elle siège sans quorum.
    pub sans_quorum_de: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterPoint {
    pub intitule: String,
    pub nature: String,
    pub objet_type: Option<String>,
    pub objet_id: Option<Uuid>,
    pub projet_texte: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Presence {
    pub mandat_id: Uuid,
    pub statut: String,
    pub represente_par: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Voter {
    #[serde(default)]
    pub secret: bool,
    pub pour: u32,
    pub contre: u32,
    pub abstentions: u32,
    #[serde(default)]
    pub refus: u32,
    /// Égalité : voix du président (si la règle de l'instance la prévoit).
    #[serde(default)]
    pub preponderante_pour: bool,
    /// Texte de la délibération (objets « vote ») ; par défaut, le projet du point.
    pub texte: Option<String>,
    #[serde(default)]
    pub nominative: bool,
    /// `decision` (défaut) ou `avis`.
    pub portee: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeanceVue {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub numero: i32,
    pub date_seance: NaiveDate,
    pub heure: String,
    pub lieu: Option<String>,
    pub urgence: bool,
    pub etat: String,
    pub convoquee_le: Option<NaiveDate>,
    pub quorum_requis: Option<i32>,
    pub pv_etat: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoteVue {
    pub mode: String,
    pub presents: i32,
    pub representes: i32,
    pub pour: i32,
    pub contre: i32,
    pub abstentions: i32,
    pub refus: i32,
    pub voix_preponderante: bool,
    pub adopte: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PointVue {
    pub id: Uuid,
    pub ordre: i16,
    pub intitule: String,
    pub nature: String,
    pub objet_type: Option<String>,
    pub projet_texte: Option<String>,
    /// Texte amendé en séance, qui sera voté à la place du projet.
    pub texte_amende: Option<String>,
    pub vote: Option<VoteVue>,
    pub deports: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MembrePresence {
    pub mandat_id: Uuid,
    pub nom: String,
    pub college_code: Option<String>,
    pub voix: String,
    pub statut: Option<String>,
    pub represente_par: Option<Uuid>,
    /// Heure (Paris) d'arrivée en cours de séance, puis de départ.
    pub arrive_a: Option<String>,
    pub parti_a: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeanceDetail {
    pub seance: SeanceVue,
    pub points: Vec<PointVue>,
    pub membres: Vec<MembrePresence>,
    /// Présents et représentés à voix délibérative.
    pub comptes: u32,
    /// `None` : la règle de quorum de ce type d'instance n'est pas définie.
    pub quorum_atteint: Option<bool>,
    pub pv_texte: Option<String>,
    /// Le projet de procès-verbal a été adressé aux membres.
    pub pv_diffuse: bool,
    pub secretaire_mandat_id: Option<Uuid>,
    pub pieces: Vec<PieceSeance>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeliberationVue {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub reference: String,
    pub intitule: String,
    pub texte: String,
    pub objet_type: String,
    pub portee: String,
    pub nominative: bool,
    pub etat: String,
    pub adoptee: bool,
    pub transmise_le: Option<NaiveDate>,
    pub accuse_ref: Option<String>,
    pub executoire_le: Option<NaiveDate>,
    pub applicable: bool,
    pub publiee_le: Option<NaiveDate>,
    pub observation: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DelaiActe {
    pub objet_type: String,
    pub delai_jours: i64,
    pub regle_par_etablissement: bool,
}

impl PgEnt {
    pub(crate) async fn sea_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn seance_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerSeance,
    ) -> Result<SeanceVue, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if cmd.urgence
            && cmd
                .motif_urgence
                .as_ref()
                .is_none_or(|m| m.trim().is_empty())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "une convocation en urgence est motivée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        instance_ouverte(&mut tx, etab, cmd.instance_id).await?;
        if let Some(p) = cmd.sans_quorum_de {
            let origine: Option<(Uuid, String)> = sqlx::query_as("SELECT instance_id, CASE WHEN convoquee_le IS NULL THEN 'non_convoquee' ELSE etat END FROM ent_seance WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(p)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            let (inst, etat) = origine.ok_or_else(introuvable)?;
            if inst != cmd.instance_id || etat != "annulee" {
                return Err(refus(RefusMetier::Conflit, "la seconde convocation suit une séance convoquée puis ajournée faute de quorum"));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_seance (id, etablissement_id, instance_id, numero, date_seance, heure, lieu, urgence, motif_urgence, sans_quorum_de, cree_par)
             SELECT $1, $2, $3, COALESCE(max(numero), 0) + 1, $4, $5, $6, $7, $8, $9, $10 FROM ent_seance WHERE etablissement_id = $2 AND instance_id = $3",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.instance_id)
        .bind(cmd.date_seance)
        .bind(cmd.heure)
        .bind(cmd.lieu.as_deref().map(str::trim).filter(|l| !l.is_empty()))
        .bind(cmd.urgence)
        .bind(cmd.motif_urgence)
        .bind(cmd.sans_quorum_de)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        points_approbation(&mut tx, etab, cmd.instance_id, id).await?;
        // La seconde convocation reprend l'ordre du jour de la séance qui n'a pas pu se tenir.
        if let Some(origine) = cmd.sans_quorum_de {
            sqlx::query(
                "INSERT INTO ent_seance_point (id, etablissement_id, seance_id, ordre, intitule, nature, objet_type, objet_id, projet_texte)
                 SELECT gen_random_uuid(), p.etablissement_id, $3,
                        (SELECT COALESCE(max(q.ordre), 0) FROM ent_seance_point q WHERE q.etablissement_id = $1 AND q.seance_id = $3) + row_number() OVER (ORDER BY p.ordre),
                        p.intitule, p.nature, p.objet_type, p.objet_id, p.projet_texte
                   FROM ent_seance_point p WHERE p.etablissement_id = $1 AND p.seance_id = $2 AND p.nature <> 'approbation_pv'",
            )
            .bind(etab)
            .bind(origine)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = seance_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn seance_point_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: AjouterPoint,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !texte_ligne(&cmd.intitule, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "intitulé : 1 à 300 caractères, sur une ligne",
            ));
        }
        if !NATURES.contains(&cmd.nature.as_str()) || cmd.nature == "approbation_pv" {
            return Err(refus(RefusMetier::Invalide, "nature de point inconnue"));
        }
        if (cmd.nature == "vote")
            != cmd
                .objet_type
                .as_deref()
                .is_some_and(|o| OBJETS.contains(&o))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "un point soumis au vote a un objet, les autres n'en ont pas",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["preparation", "convoquee"],
            "l'ordre du jour ne change plus",
        )
        .await?;
        sqlx::query(
            "INSERT INTO ent_seance_point (id, etablissement_id, seance_id, ordre, intitule, nature, objet_type, objet_id, projet_texte)
             SELECT $1, $2, $3, COALESCE(max(ordre), 0) + 1, $4, $5, $6, $7, $8 FROM ent_seance_point WHERE etablissement_id = $2 AND seance_id = $3",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(seance_id)
        .bind(cmd.intitule.trim())
        .bind(&cmd.nature)
        .bind(cmd.objet_type)
        .bind(cmd.objet_id)
        .bind(cmd.projet_texte.filter(|t| !t.trim().is_empty()))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn seance_point_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        point_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (seance,): (Uuid,) = sqlx::query_as(
            "SELECT seance_id FROM ent_seance_point WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(point_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        exiger_etat(
            &mut tx,
            etab,
            seance,
            &["preparation", "convoquee"],
            "l'ordre du jour ne change plus",
        )
        .await?;
        sqlx::query("DELETE FROM ent_seance_point WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(point_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Convoque les membres : le délai du type d'instance est exigé (délai d'urgence si la séance est urgente), puis les
    /// membres qui ont un compte sont prévenus. Rend le nombre de membres prévenus.
    pub async fn seance_convoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<u32, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["preparation"],
            "séance déjà convoquée",
        )
        .await?;
        // Un procès-verbal rédigé depuis la création de la séance entre aussi à l'ordre du jour.
        points_approbation(&mut tx, etab, s.instance_id, seance_id).await?;
        let (points,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_seance_point WHERE etablissement_id = $1 AND seance_id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if points == 0 {
            return Err(refus(RefusMetier::Conflit, "l'ordre du jour est vide"));
        }
        if pieces_de_seance(&mut tx, etab, seance_id)
            .await?
            .iter()
            .any(|p| !p.fournie)
        {
            return Err(refus(
                RefusMetier::Conflit,
                "une pièce annoncée manque : déposez-la ou retirez-la avant de convoquer",
            ));
        }
        let regle: Option<(Option<i32>, Option<i32>, Option<i32>, Option<i32>)> = sqlx::query_as(
            "SELECT r.delai_convocation_jours, r.delai_urgence_jours, r.seconde_conv_min_jours, r.seconde_conv_max_jours
               FROM ent_instance i JOIN ref_instance_regle r ON r.type_id = i.type_id
              WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(s.instance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (delai, urgence, min, max) = regle.unwrap_or_default();
        let jour = domain_eleve::horloge::jour_paris();
        if let (Some(origine), Some(min)) = (s.sans_quorum_de, min) {
            // Seconde convocation (R421-25) : son délai court depuis la séance qui n'a pas réuni le quorum.
            let (premiere,): (NaiveDate,) = sqlx::query_as(
                "SELECT date_seance FROM ent_seance WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(origine)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let ecart = (s.date_seance - premiere).num_days();
            if ecart < i64::from(min) || max.is_some_and(|m| ecart > i64::from(m)) {
                return Err(refus(RefusMetier::Conflit, "la seconde réunion n'est pas dans le délai prévu après la séance sans quorum (CA : 5 à 8 jours)"));
            }
        } else if let Some(d) = if s.urgence { urgence.or(delai) } else { delai } {
            if jour + Duration::days(i64::from(d)) > s.date_seance {
                return Err(refus(RefusMetier::Conflit, "le délai de convocation de cette instance n'est pas respecté (convocation en urgence possible)"));
            }
        }
        if jour > s.date_seance {
            return Err(refus(
                RefusMetier::Conflit,
                "la date de la séance est passée",
            ));
        }
        sqlx::query("UPDATE ent_seance SET etat = 'convoquee', convoquee_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(seance_id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let ids = comptes_des_membres(&mut tx, etab, &s).await?;
        let corps = format!(
            "Séance du {} à {}. L'ordre du jour est dans « Mes instances ».",
            s.date_seance.format("%d/%m/%Y"),
            s.heure.format("%H:%M")
        );
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "instances.convocation",
                titre: "Convocation à une séance",
                corps: &corps,
                eleve_id: None,
                objet_id: seance_id,
                cle: format!("instances.convocation:{seance_id}"),
            },
            &ids,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::SEANCE_CONVOQUEE,
            s.instance_id,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u32)
    }

    pub async fn seance_presences_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        presences: Vec<Presence>,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["convoquee", "ouverte"],
            "les présences se notent pour une séance convoquée",
        )
        .await?;
        let max_proc: Option<(Option<i32>,)> = sqlx::query_as(
            "SELECT r.procurations_max FROM ent_instance i JOIN ref_instance_regle r ON r.type_id = i.type_id WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(s.instance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let max_proc = max_proc.and_then(|(m,)| m).unwrap_or(0);
        for p in &presences {
            if !["present", "excuse", "absent", "represente"].contains(&p.statut.as_str())
                || (p.statut == "represente") != p.represente_par.is_some()
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "statut de présence incohérent",
                ));
            }
            if p.statut == "represente" && max_proc == 0 {
                return Err(refus(
                    RefusMetier::Conflit,
                    "cette instance n'admet pas les procurations",
                ));
            }
            let n = sqlx::query(
                "INSERT INTO ent_seance_presence (etablissement_id, seance_id, mandat_id, statut, represente_par, saisi_par)
                 SELECT $1, $2, m.id, $4, $5, $6 FROM ent_mandat m WHERE m.etablissement_id = $1 AND m.id = $3 AND m.instance_id = $7
                    AND m.du <= $8 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $8
                 ON CONFLICT (seance_id, mandat_id) DO UPDATE SET statut = EXCLUDED.statut, represente_par = EXCLUDED.represente_par, saisi_par = EXCLUDED.saisi_par, saisi_le = now(),
                     arrive_a = CASE WHEN ent_seance_presence.statut = EXCLUDED.statut THEN ent_seance_presence.arrive_a END,
                     parti_a = CASE WHEN ent_seance_presence.statut = EXCLUDED.statut THEN ent_seance_presence.parti_a END",
            )
            .bind(etab)
            .bind(seance_id)
            .bind(p.mandat_id)
            .bind(&p.statut)
            .bind(p.represente_par)
            .bind(acteur)
            .bind(s.instance_id)
            .bind(s.date_seance)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(introuvable());
            }
        }
        if max_proc > 0 {
            // Une procuration est portée par un autre membre, présent à la séance.
            let (sans_porteur,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_seance_presence p WHERE p.etablissement_id = $1 AND p.seance_id = $2 AND p.represente_par IS NOT NULL
                                   AND NOT EXISTS (SELECT 1 FROM ent_seance_presence q WHERE q.etablissement_id = $1 AND q.seance_id = $2
                                                      AND q.mandat_id = p.represente_par AND q.statut = 'present'))",
            )
            .bind(etab)
            .bind(seance_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if sans_porteur {
                return Err(refus(
                    RefusMetier::Conflit,
                    "un membre représenté l'est par un membre présent",
                ));
            }
            let (trop,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_seance_presence WHERE etablissement_id = $1 AND seance_id = $2 AND represente_par IS NOT NULL
                                 GROUP BY represente_par HAVING count(*) > $3)",
            )
            .bind(etab)
            .bind(seance_id)
            .bind(i64::from(max_proc))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if trop {
                return Err(refus(
                    RefusMetier::Conflit,
                    "un membre porte trop de procurations",
                ));
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ouvre la séance si le quorum est réuni (ou si elle est une seconde convocation).
    pub async fn seance_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceVue, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = exiger_etat(
            &mut tx,
            etab,
            seance_id,
            &["convoquee"],
            "la séance doit être convoquée",
        )
        .await?;
        let requis = quorum_de(&mut tx, etab, &s).await?;
        let (presents, representes) = comptes(&mut tx, etab, &s, None).await?;
        if let Some(q) = requis {
            if presents + representes < q {
                return Err(refus(
                    RefusMetier::Conflit,
                    "quorum non atteint : ajourner et convoquer à nouveau",
                ));
            }
        }
        sqlx::query("UPDATE ent_seance SET etat = 'ouverte', ouverte_le = now(), quorum_requis = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(seance_id)
            .bind(requis.map(|q| q as i32))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = seance_vue(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// `ajourner` (faute de quorum, avant ouverture), `cloturer` (séance ouverte).
    pub async fn seance_fin_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        ajourner: bool,
    ) -> Result<SeanceVue, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if ajourner {
            let s = exiger_etat(&mut tx, etab, seance_id, &["preparation", "convoquee"], "une séance ouverte se clôt").await?;
            // Les membres convoqués apprennent que la séance n'a pas lieu.
            if s.convoquee && s.date_seance >= domain_eleve::horloge::jour_paris() {
                let ids = comptes_des_membres(&mut tx, etab, &s).await?;
                let corps = format!("La séance du {} à {} n'a pas lieu. Une nouvelle convocation suivra s'il y a lieu.", s.date_seance.format("%d/%m/%Y"), s.heure.format("%H:%M"));
                notifier_comptes(
                    &mut tx,
                    &Avis {
                        etablissement_id: etab,
                        kind: "instances.convocation",
                        titre: "Séance ajournée",
                        corps: &corps,
                        eleve_id: None,
                        objet_id: seance_id,
                        cle: format!("instances.ajournement:{seance_id}"),
                    },
                    &ids,
                )
                .await?;
            }
            sqlx::query("UPDATE ent_seance SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2")
        } else {
            exiger_etat(&mut tx, etab, seance_id, &["ouverte"], "seule une séance ouverte se clôt").await?;
            let (en_cours,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_seance_scrutin WHERE etablissement_id = $1 AND seance_id = $2 AND etat = 'ouvert')")
                .bind(etab)
                .bind(seance_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if en_cours {
                return Err(refus(RefusMetier::Conflit, "un vote sur tablette est encore ouvert : closez-le ou annulez-le"));
            }
            sqlx::query("UPDATE ent_seance SET etat = 'close', close_le = now() WHERE etablissement_id = $1 AND id = $2")
        }
        .bind(etab)
        .bind(seance_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = seance_vue(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn seance_deport_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        point_id: Uuid,
        mandat_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if motif.trim().is_empty() || motif.chars().count() > 300 {
            return Err(refus(
                RefusMetier::Invalide,
                "le déport est motivé (300 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_seance_deport (etablissement_id, point_id, mandat_id, motif)
             SELECT $1, p.id, m.id, $4 FROM ent_seance_point p
               JOIN ent_seance s ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_id
               JOIN ent_mandat m ON m.etablissement_id = s.etablissement_id AND m.instance_id = s.instance_id AND m.id = $3
              WHERE p.etablissement_id = $1 AND p.id = $2 AND s.etat IN ('convoquee', 'ouverte')
                AND NOT EXISTS (SELECT 1 FROM ent_vote v WHERE v.etablissement_id = p.etablissement_id AND v.point_id = p.id)
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(point_id)
        .bind(mandat_id)
        .bind(motif.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Enregistre le résultat d'un vote (totaux seulement, jamais qui a voté quoi) ; adopté, l'objet devient une
    /// délibération numérotée. L'approbation d'un procès-verbal adoptée approuve le PV.
    pub async fn seance_voter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        point_id: Uuid,
        cmd: Voter,
    ) -> Result<Option<DeliberationVue>, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = enregistrer_vote(&mut tx, etab, acteur, point_id, cmd).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Procès-verbal : sans `texte`, une trame est préparée à partir de la séance ; le secrétaire la complète.
    pub async fn seance_pv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        texte: Option<String>,
    ) -> Result<String, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let d = self
            .seance_detail_for_actor(etab, acteur, role, seance_id)
            .await?;
        if d.seance.etat != "close" {
            return Err(refus(
                RefusMetier::Conflit,
                "le procès-verbal se rédige après la clôture",
            ));
        }
        if d.seance.pv_etat == "approuve" {
            return Err(refus(
                RefusMetier::Conflit,
                "procès-verbal approuvé : il ne change plus",
            ));
        }
        let texte = match texte.filter(|t| !t.trim().is_empty()) {
            Some(t) => t,
            None => d.pv_texte.clone().unwrap_or_else(|| trame_pv(&d)),
        };
        if texte.chars().count() > 100_000 {
            return Err(refus(RefusMetier::Invalide, "procès-verbal trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_seance SET pv_texte = $3, pv_etat = 'projet' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(seance_id)
            .bind(&texte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(texte)
    }

    pub async fn seances_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Option<Uuid>,
    ) -> Result<Vec<SeanceVue>, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_seance WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR instance_id = $2) ORDER BY date_seance DESC, numero DESC")
            .bind(etab)
            .bind(instance_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(seance_vue(&mut tx, etab, id).await?);
        }
        Ok(out)
    }

    pub async fn seance_detail_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceDetail, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        detail(&mut tx, etab, seance_id).await
    }

    /// Pour un membre : les séances convoquées, ouvertes ou closes de ses instances. Le projet de PV n'est lu que par
    /// les membres ; les présences et les votes par personne ne sont pas exposés.
    pub async fn mes_seances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<SeanceDetail>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT s.id FROM ent_seance s
              WHERE s.etablissement_id = $1 AND s.etat IN ('convoquee', 'ouverte', 'close')
                AND EXISTS (SELECT 1 FROM ent_mandat m JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
                             WHERE m.etablissement_id = s.etablissement_id AND m.instance_id = s.instance_id
                               AND m.du <= s.date_seance AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > s.date_seance
                               AND (p.user_id = $2 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)))
              ORDER BY s.date_seance DESC LIMIT 40",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            let mut d = detail(&mut tx, etab, id).await?;
            d.membres.clear();
            for p in &mut d.points {
                p.deports.clear();
            }
            if d.seance.pv_etat != "approuve" && !d.pv_diffuse {
                d.pv_texte = None;
            }
            if siege_comme_eleve(&mut tx, etab, acteur, id).await? {
                d.pieces.retain(|p| !p.nominative);
            }
            d.pieces.retain(|p| p.fournie);
            out.push(d);
        }
        Ok(out)
    }

    pub async fn deliberations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Option<Uuid>,
    ) -> Result<Vec<DeliberationVue>, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        registre_tx(&mut tx, etab, instance_id, false).await
    }

    /// Registre public : actes publiés, non nominatifs (R-IVD22). Lisible par tout compte de l'établissement.
    pub async fn deliberations_publiees(
        &self,
        etab: Uuid,
    ) -> Result<Vec<DeliberationVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        registre_tx(&mut tx, etab, None, true).await
    }

    /// Dépôt déclaré au contrôle de légalité : calcule la date exécutoire d'après le réglage de l'établissement.
    pub async fn deliberation_transmettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        transmise_le: NaiveDate,
        accuse_ref: Option<String>,
    ) -> Result<DeliberationVue, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = deliberation(&mut tx, etab, id).await?;
        if d.etat != "adoptee" || d.executoire_le.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "seule une délibération adoptée, non encore transmise, se transmet",
            ));
        }
        if transmise_le > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Invalide,
                "la date de transmission n'est pas dans l'avenir",
            ));
        }
        // Une date antérieure au vote rendrait l'acte exécutoire trop tôt.
        let (adoptee_le,): (NaiveDate,) = sqlx::query_as(
            "SELECT LEAST(s.date_seance, ent_aujourdhui_etab(v.etablissement_id, v.a)) FROM ent_deliberation d
               JOIN ent_vote v ON v.etablissement_id = d.etablissement_id AND v.id = d.vote_id
               JOIN ent_seance_point p ON p.etablissement_id = v.etablissement_id AND p.id = v.point_id
               JOIN ent_seance s ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_id
              WHERE d.etablissement_id = $1 AND d.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if transmise_le < adoptee_le {
            return Err(refus(
                RefusMetier::Invalide,
                "la transmission ne précède pas la séance",
            ));
        }
        let delai: Option<(i16,)> = sqlx::query_as("SELECT delai_jours FROM ent_acte_delai WHERE etablissement_id = $1 AND objet_type = $2")
            .bind(etab)
            .bind(&d.objet_type)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let delai = delai.map_or_else(|| delai_par_defaut(&d.objet_type), |(j,)| i64::from(j));
        sqlx::query("UPDATE ent_deliberation SET etat = 'transmise', transmise_le = $3, accuse_ref = $4, executoire_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(transmise_le)
            .bind(accuse_ref.filter(|a| !a.trim().is_empty()))
            .bind(transmise_le + Duration::days(delai))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::DELIBERATION_TRANSMISE,
            d.instance_id,
            acteur,
        )
        .await?;
        let v = deliberation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Contrôle : `retiree`, `annulee` ou observation reçue (`etat` absent) ; `publier` inscrit l'acte au registre public.
    pub async fn deliberation_suivre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etat: Option<String>,
        observation: Option<String>,
        publier: bool,
    ) -> Result<DeliberationVue, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if etat
            .as_deref()
            .is_some_and(|e| !["retiree", "annulee"].contains(&e))
        {
            return Err(refus(RefusMetier::Invalide, "suite inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = deliberation(&mut tx, etab, id).await?;
        if ["rejetee", "retiree", "annulee"].contains(&d.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "cette délibération n'a plus de suite",
            ));
        }
        if publier && (d.nominative || !d.applicable) {
            return Err(refus(
                RefusMetier::Conflit,
                "seul un acte exécutoire et non nominatif se publie",
            ));
        }
        sqlx::query(
            "UPDATE ent_deliberation SET etat = COALESCE($3, etat), observation = COALESCE($4, observation),
                    publiee_le = CASE WHEN $3 IS NOT NULL THEN NULL WHEN $5 THEN $6 ELSE publiee_le END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .bind(observation.filter(|o| !o.trim().is_empty()))
        .bind(publier)
        .bind(domain_eleve::horloge::jour_paris())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = deliberation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn actes_delais_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DelaiActe>, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(String, i16)> = sqlx::query_as(
            "SELECT objet_type, delai_jours FROM ent_acte_delai WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(OBJETS
            .iter()
            .map(|o| {
                let r = rows.iter().find(|(t, _)| t == o);
                DelaiActe {
                    objet_type: (*o).into(),
                    delai_jours: r.map_or_else(|| delai_par_defaut(o), |(_, j)| i64::from(*j)),
                    regle_par_etablissement: r.is_some(),
                }
            })
            .collect())
    }

    pub async fn actes_delai_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objet_type: &str,
        delai_jours: i64,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer)
            .await?;
        if !OBJETS.contains(&objet_type) || !(0..=90).contains(&delai_jours) {
            return Err(refus(
                RefusMetier::Invalide,
                "objet inconnu ou délai hors de 0 à 90 jours",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_acte_delai (etablissement_id, objet_type, delai_jours, modifie_par) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, objet_type) DO UPDATE SET delai_jours = EXCLUDED.delai_jours, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(delai_jours as i16)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Port des autres domaines : date à partir de laquelle la délibération adoptée sur cet objet s'applique.
    /// Un simple avis n'autorise rien. `None` : aucune, rejetée, retirée, annulée ou pas encore transmise (R-IVD20).
    pub async fn deliberation_executoire(
        &self,
        etab: Uuid,
        objet_type: &str,
        objet_id: Uuid,
    ) -> Result<Option<NaiveDate>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT min(executoire_le) FROM ent_deliberation WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND adoptee AND etat IN ('adoptee', 'transmise') AND executoire_le IS NOT NULL AND portee = 'decision'",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(objet_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(r.0)
    }
}

// ───────────────────────────── Interne ─────────────────────────────

pub(crate) struct Seance {
    pub(crate) id: Uuid,
    pub(crate) instance_id: Uuid,
    pub(crate) date_seance: NaiveDate,
    heure: NaiveTime,
    urgence: bool,
    quorum: Option<u32>,
    /// Séance d'origine d'une seconde convocation, qui siège sans quorum.
    sans_quorum_de: Option<Uuid>,
    convoquee: bool,
}

/// Écrit un résultat de vote dans la transaction de l'appelant : saisie à la main, ou clôture d'un vote sur tablette.
/// Les droits sont vérifiés avant.
pub(crate) async fn enregistrer_vote(
    tx: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    point_id: Uuid,
    cmd: Voter,
) -> Result<Option<DeliberationVue>, EntDbError> {
    let p = sqlx::query("SELECT seance_id, intitule, nature, objet_type, objet_id, COALESCE(texte_amende, projet_texte) AS projet_texte FROM ent_seance_point WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(point_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    let nature: String = p.get("nature");
    if !["vote", "approbation_pv"].contains(&nature.as_str()) {
        return Err(refus(
            RefusMetier::Conflit,
            "ce point n'est pas soumis au vote",
        ));
    }
    let s = exiger_etat(
        tx,
        etab,
        p.get("seance_id"),
        &["ouverte"],
        "on ne vote qu'en séance ouverte",
    )
    .await?;
    let (tablette,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_seance_scrutin WHERE etablissement_id = $1 AND point_id = $2 AND etat = 'ouvert')")
        .bind(etab)
        .bind(point_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
    if tablette {
        return Err(refus(
            RefusMetier::Conflit,
            "un vote sur tablette est ouvert pour ce point : closez-le ou annulez-le",
        ));
    }
    let (presents, representes) = comptes(tx, etab, &s, Some(point_id)).await?;
    if let Some(q) = s.quorum {
        if presents + representes < q {
            return Err(refus(
                RefusMetier::Conflit,
                "quorum non atteint au moment du vote",
            ));
        }
    }
    if [cmd.pour, cmd.contre, cmd.abstentions, cmd.refus]
        .iter()
        .map(|v| u64::from(*v))
        .sum::<u64>()
        > u64::from(presents + representes)
    {
        return Err(refus(
            RefusMetier::Invalide,
            "plus de voix que de membres présents ou représentés",
        ));
    }
    let preponderante = cmd.preponderante_pour && cmd.pour == cmd.contre;
    if preponderante {
        let autorisee: Option<(Option<bool>,)> = sqlx::query_as(
            "SELECT r.voix_preponderante_president FROM ent_instance i JOIN ref_instance_regle r ON r.type_id = i.type_id WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(s.instance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if autorisee.and_then(|(a,)| a) != Some(true) {
            return Err(refus(
                RefusMetier::Conflit,
                "aucune voix prépondérante prévue pour cette instance",
            ));
        }
    }
    let adopte = cmd.pour > cmd.contre || preponderante;
    let vote = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_vote (id, etablissement_id, point_id, mode, presents, representes, pour, contre, abstentions, refus, voix_preponderante, adopte, saisi_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
    )
    .bind(vote)
    .bind(etab)
    .bind(point_id)
    .bind(if cmd.secret { "secret" } else { "main_levee" })
    .bind(presents as i32)
    .bind(representes as i32)
    .bind(cmd.pour as i32)
    .bind(cmd.contre as i32)
    .bind(cmd.abstentions as i32)
    .bind(cmd.refus as i32)
    .bind(preponderante)
    .bind(adopte)
    .bind(acteur)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "ce point a déjà été voté"),
        _ => db(e),
    })?;
    let mut id_deliberation = None;
    if nature == "approbation_pv" {
        if adopte {
            sqlx::query("UPDATE ent_seance SET pv_etat = 'approuve', pv_approuve_seance_id = $3 WHERE etablissement_id = $1 AND id = $2 AND pv_etat = 'projet'")
                .bind(etab)
                .bind(p.get::<Option<Uuid>, _>("objet_id"))
                .bind(s.id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
    } else {
        let texte = cmd
            .texte
            .filter(|t| !t.trim().is_empty())
            .or_else(|| p.get("projet_texte"))
            .unwrap_or_else(|| p.get("intitule"));
        let portee = cmd.portee.as_deref().unwrap_or("decision");
        if !["decision", "avis"].contains(&portee) {
            return Err(refus(RefusMetier::Invalide, "portée inconnue"));
        }
        let exercice = chrono::Datelike::year(&s.date_seance);
        let (numero,): (i32,) = sqlx::query_as(
            "INSERT INTO ent_deliberation_compteur (etablissement_id, exercice, dernier) VALUES ($1, $2, 1)
             ON CONFLICT (etablissement_id, exercice) DO UPDATE SET dernier = ent_deliberation_compteur.dernier + 1 RETURNING dernier",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        // Privé et organisme de gestion : aucune autorité à qui transmettre, l'acte adopté s'applique le jour de la séance.
        let (sans_controle,): (bool,) = sqlx::query_as(
            "SELECT COALESCE((SELECT t.regime <> 'public' FROM ent_instance i JOIN ref_instance_type t ON t.id = i.type_id WHERE i.etablissement_id = $1 AND i.id = $2), false)",
        )
        .bind(etab)
        .bind(s.instance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let immediat = (adopte && sans_controle).then_some(s.date_seance);
        sqlx::query(
            "INSERT INTO ent_deliberation (id, etablissement_id, instance_id, vote_id, exercice, numero, intitule, texte, objet_type, objet_id, portee, nominative, adoptee, etat, transmise_le, executoire_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$15)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.instance_id)
        .bind(vote)
        .bind(exercice)
        .bind(numero)
        .bind(p.get::<String, _>("intitule"))
        .bind(texte.trim())
        .bind(p.get::<Option<String>, _>("objet_type").unwrap_or_else(|| "libre".into()))
        .bind(p.get::<Option<Uuid>, _>("objet_id"))
        .bind(portee)
        .bind(cmd.nominative)
        .bind(adopte)
        .bind(if adopte { "adoptee" } else { "rejetee" })
        .bind(immediat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if adopte {
            evenement(tx, etab, types::DELIBERATION_ADOPTEE, s.instance_id, acteur).await?;
        }
        id_deliberation = Some(id);
    }
    let v = match id_deliberation {
        Some(id) => Some(deliberation(tx, etab, id).await?),
        None => None,
    };
    Ok(v)
}

pub(crate) async fn exiger_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    etats: &[&str],
    message: &'static str,
) -> Result<Seance, EntDbError> {
    let r = sqlx::query("SELECT id, instance_id, date_seance, heure, urgence, etat, quorum_requis, sans_quorum_de FROM ent_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    let etat: String = r.get("etat");
    if !etats.contains(&etat.as_str()) {
        return Err(refus(RefusMetier::Conflit, message));
    }
    Ok(Seance {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        date_seance: r.get("date_seance"),
        heure: r.get("heure"),
        urgence: r.get("urgence"),
        quorum: r.get::<Option<i32>, _>("quorum_requis").map(|q| q as u32),
        sans_quorum_de: r.get("sans_quorum_de"),
        convoquee: etat == "convoquee",
    })
}

/// Comptes des membres en exercice le jour de la séance.
pub(crate) async fn comptes_des_membres(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &Seance,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT COALESCE(p.user_id, ec.user_id) FROM ent_mandat m
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
           LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = p.etablissement_id AND ec.eleve_id = p.eleve_id
          WHERE m.etablissement_id = $1 AND m.instance_id = $2 AND m.du <= $3 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $3
            AND COALESCE(p.user_id, ec.user_id) IS NOT NULL",
    )
    .bind(etab)
    .bind(s.instance_id)
    .bind(s.date_seance)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Met à l'ordre du jour l'approbation de chaque procès-verbal en projet de l'instance qui n'attend pas déjà la sienne
/// dans une séance à venir ou en cours.
async fn points_approbation(
    conn: &mut PgConnection,
    etab: Uuid,
    instance: Uuid,
    seance: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_seance_point (id, etablissement_id, seance_id, ordre, intitule, nature, objet_id)
         SELECT gen_random_uuid(), $1, $3,
                (SELECT COALESCE(max(q.ordre), 0) FROM ent_seance_point q WHERE q.etablissement_id = $1 AND q.seance_id = $3) + row_number() OVER (ORDER BY a.numero),
                'Approbation du procès-verbal de la séance n° ' || a.numero, 'approbation_pv', a.id
           FROM ent_seance a
          WHERE a.etablissement_id = $1 AND a.instance_id = $2 AND a.id <> $3 AND a.pv_etat = 'projet'
            AND NOT EXISTS (SELECT 1 FROM ent_seance_point p JOIN ent_seance t ON t.etablissement_id = p.etablissement_id AND t.id = p.seance_id
                             WHERE p.etablissement_id = $1 AND p.nature = 'approbation_pv' AND p.objet_id = a.id
                               AND t.etat IN ('preparation', 'convoquee', 'ouverte'))",
    )
    .bind(etab)
    .bind(instance)
    .bind(seance)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Voix délibératives présentes et représentées, hors déportés du point. Un suppléant ne compte que si son titulaire
/// n'est ni présent ni représenté ; une procuration ne compte que si son porteur est présent.
async fn comptes(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &Seance,
    point: Option<Uuid>,
) -> Result<(u32, u32), EntDbError> {
    let (p, r): (i64, i64) = sqlx::query_as(
        "WITH pres AS (
            SELECT pr.mandat_id, CASE WHEN pr.parti_a IS NULL THEN pr.statut ELSE 'absent' END AS statut, pr.represente_par, g.id AS siege, g.titulaire_siege_id AS titulaire
              FROM ent_seance_presence pr
              JOIN ent_mandat m ON m.etablissement_id = pr.etablissement_id AND m.id = pr.mandat_id
              JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id AND g.voix = 'deliberative'
             WHERE pr.etablissement_id = $1 AND pr.seance_id = $2
               AND NOT EXISTS (SELECT 1 FROM ent_seance_deport d WHERE d.etablissement_id = pr.etablissement_id AND d.point_id = $3 AND d.mandat_id = pr.mandat_id))
         SELECT count(*) FILTER (WHERE a.statut = 'present'
                    AND NOT EXISTS (SELECT 1 FROM pres t WHERE t.siege = a.titulaire AND t.statut IN ('present', 'represente'))),
                count(*) FILTER (WHERE a.statut = 'represente'
                    AND EXISTS (SELECT 1 FROM ent_seance_presence q WHERE q.etablissement_id = $1 AND q.seance_id = $2
                                   AND q.mandat_id = a.represente_par AND q.statut = 'present' AND q.parti_a IS NULL))
           FROM pres a",
    )
    .bind(etab)
    .bind(s.id)
    .bind(point)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok((p as u32, r as u32))
}

/// Quorum requis d'après la règle du type ; `None` si elle n'est pas définie (rien n'est inventé).
async fn quorum_de(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &Seance,
) -> Result<Option<u32>, EntDbError> {
    if s.sans_quorum_de.is_some() {
        return Ok(Some(0));
    }
    let mode: Option<(String,)> = sqlx::query_as("SELECT r.quorum_mode FROM ent_instance i JOIN ref_instance_regle r ON r.type_id = i.type_id WHERE i.etablissement_id = $1 AND i.id = $2")
        .bind(etab)
        .bind(s.instance_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    let (en_exercice,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_mandat m JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id
          WHERE m.etablissement_id = $1 AND m.instance_id = $2 AND g.qualite = 'titulaire' AND g.voix = 'deliberative'
            AND m.du <= $3 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $3",
    )
    .bind(etab)
    .bind(s.instance_id)
    .bind(s.date_seance)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(match mode {
        Some((m,)) => crate::instances_dem0::regles::quorum_requis(&m, en_exercice as u32).ok(),
        None => None,
    })
}

async fn seance_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SeanceVue, EntDbError> {
    let r = sqlx::query(
        "SELECT s.*, i.libelle AS instance_libelle FROM ent_seance s JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(SeanceVue {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        instance_libelle: r.get("instance_libelle"),
        numero: r.get("numero"),
        date_seance: r.get("date_seance"),
        heure: r.get::<NaiveTime, _>("heure").format("%H:%M").to_string(),
        lieu: r.get("lieu"),
        urgence: r.get("urgence"),
        etat: r.get("etat"),
        convoquee_le: r.get("convoquee_le"),
        quorum_requis: r.get("quorum_requis"),
        pv_etat: r.get("pv_etat"),
    })
}

async fn detail(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<SeanceDetail, EntDbError> {
    let seance = seance_vue(&mut *conn, etab, id).await?;
    let points = sqlx::query(
        "SELECT p.id, p.ordre, p.intitule, p.nature, p.objet_type, p.projet_texte, p.texte_amende, v.mode, v.presents, v.representes, v.pour, v.contre,
                v.abstentions, v.refus, v.voix_preponderante, v.adopte
           FROM ent_seance_point p LEFT JOIN ent_vote v ON v.etablissement_id = p.etablissement_id AND v.point_id = p.id
          WHERE p.etablissement_id = $1 AND p.seance_id = $2 ORDER BY p.ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let deports: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT d.point_id, d.mandat_id FROM ent_seance_deport d JOIN ent_seance_point p ON p.etablissement_id = d.etablissement_id AND p.id = d.point_id
          WHERE d.etablissement_id = $1 AND p.seance_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let membres = sqlx::query(
        "SELECT m.id, btrim(pe.nom || ' ' || COALESCE(pe.prenom, '')) AS nom, g.college_code, g.voix, pr.statut, pr.represente_par,
                to_char(pr.arrive_a AT TIME ZONE 'Europe/Paris', 'HH24:MI') AS arrive_a, to_char(pr.parti_a AT TIME ZONE 'Europe/Paris', 'HH24:MI') AS parti_a
           FROM ent_mandat m
           JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id
           JOIN ent_personne pe ON pe.etablissement_id = m.etablissement_id AND pe.id = m.personne_id
           LEFT JOIN ent_seance_presence pr ON pr.etablissement_id = m.etablissement_id AND pr.mandat_id = m.id AND pr.seance_id = $2
          WHERE m.etablissement_id = $1 AND m.instance_id = $3 AND m.du <= $4 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $4
          ORDER BY g.college_code, lower(pe.nom)",
    )
    .bind(etab)
    .bind(id)
    .bind(seance.instance_id)
    .bind(seance.date_seance)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let membres: Vec<MembrePresence> = membres
        .into_iter()
        .map(|r| MembrePresence {
            mandat_id: r.get("id"),
            nom: r.get("nom"),
            college_code: r.get("college_code"),
            voix: r.get("voix"),
            statut: r.get("statut"),
            represente_par: r.get("represente_par"),
            arrive_a: r.get("arrive_a"),
            parti_a: r.get("parti_a"),
        })
        .collect();
    let (pv_texte, sans_quorum_de, pv_diffuse, secretaire_mandat_id): (Option<String>, Option<Uuid>, bool, Option<Uuid>) = sqlx::query_as("SELECT pv_texte, sans_quorum_de, pv_diffuse_le IS NOT NULL, secretaire_mandat_id FROM ent_seance WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let s = Seance {
        id,
        instance_id: seance.instance_id,
        date_seance: seance.date_seance,
        heure: NaiveTime::MIN,
        urgence: seance.urgence,
        quorum: None,
        sans_quorum_de,
        convoquee: seance.etat == "convoquee",
    };
    let pieces = pieces_de_seance(&mut *conn, etab, id).await?;
    let (presents, representes) = comptes(&mut *conn, etab, &s, None).await?;
    let comptes = presents + representes;
    let quorum = match seance.quorum_requis {
        Some(q) => Some(q as u32),
        None => quorum_de(conn, etab, &s).await?,
    };
    Ok(SeanceDetail {
        points: points
            .into_iter()
            .map(|r| {
                let pid: Uuid = r.get("id");
                PointVue {
                    id: pid,
                    ordre: r.get("ordre"),
                    intitule: r.get("intitule"),
                    nature: r.get("nature"),
                    objet_type: r.get("objet_type"),
                    projet_texte: r.get("projet_texte"),
                    texte_amende: r.get("texte_amende"),
                    vote: r.get::<Option<String>, _>("mode").map(|mode| VoteVue {
                        mode,
                        presents: r.get("presents"),
                        representes: r.get("representes"),
                        pour: r.get("pour"),
                        contre: r.get("contre"),
                        abstentions: r.get("abstentions"),
                        refus: r.get("refus"),
                        voix_preponderante: r.get("voix_preponderante"),
                        adopte: r.get("adopte"),
                    }),
                    deports: deports
                        .iter()
                        .filter(|(p, _)| *p == pid)
                        .map(|(_, m)| *m)
                        .collect(),
                }
            })
            .collect(),
        seance,
        membres,
        comptes,
        quorum_atteint: quorum.map(|q| comptes >= q),
        pv_texte,
        pv_diffuse,
        secretaire_mandat_id,
        pieces,
    })
}

async fn deliberation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DeliberationVue, EntDbError> {
    let r = sqlx::query(
        "SELECT d.*, i.libelle AS instance_libelle FROM ent_deliberation d JOIN ent_instance i ON i.etablissement_id = d.etablissement_id AND i.id = d.instance_id
          WHERE d.etablissement_id = $1 AND d.id = $2 FOR UPDATE OF d",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(deliberation_de(&r))
}

fn deliberation_de(r: &sqlx::postgres::PgRow) -> DeliberationVue {
    let etat: String = r.get("etat");
    let executoire: Option<NaiveDate> = r.get("executoire_le");
    DeliberationVue {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        instance_libelle: r.get("instance_libelle"),
        reference: format!(
            "{}/{}",
            r.get::<i32, _>("numero"),
            r.get::<i32, _>("exercice")
        ),
        intitule: r.get("intitule"),
        texte: r.get("texte"),
        objet_type: r.get("objet_type"),
        portee: r.get("portee"),
        nominative: r.get("nominative"),
        applicable: etat == "transmise"
            && executoire.is_some_and(|d| d <= domain_eleve::horloge::jour_paris()),
        adoptee: r.get("adoptee"),
        transmise_le: r.get("transmise_le"),
        accuse_ref: r.get("accuse_ref"),
        executoire_le: executoire,
        publiee_le: r.get("publiee_le"),
        observation: r.get("observation"),
        etat,
    }
}

async fn registre_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    instance: Option<Uuid>,
    publics: bool,
) -> Result<Vec<DeliberationVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT d.*, i.libelle AS instance_libelle FROM ent_deliberation d JOIN ent_instance i ON i.etablissement_id = d.etablissement_id AND i.id = d.instance_id
          WHERE d.etablissement_id = $1 AND ($2::uuid IS NULL OR d.instance_id = $2) AND (NOT $3 OR (d.publiee_le IS NOT NULL AND NOT d.nominative))
          ORDER BY d.exercice DESC, d.numero DESC",
    )
    .bind(etab)
    .bind(instance)
    .bind(publics)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows.iter().map(deliberation_de).collect())
}

fn trame_pv(d: &SeanceDetail) -> String {
    let s = &d.seance;
    let mut t = vec![
        format!(
            "Procès-verbal de la séance n° {} : {}",
            s.numero, s.instance_libelle
        ),
        format!(
            "Séance du {} à {}{}.",
            s.date_seance.format("%d/%m/%Y"),
            s.heure,
            s.lieu
                .as_deref()
                .map_or_else(String::new, |l| format!(", {l}"))
        ),
    ];
    for (titre, statut) in [
        ("Présents", "present"),
        ("Représentés", "represente"),
        ("Excusés", "excuse"),
        ("Absents", "absent"),
    ] {
        let noms: Vec<&str> = d
            .membres
            .iter()
            .filter(|m| m.statut.as_deref() == Some(statut))
            .map(|m| m.nom.as_str())
            .collect();
        if !noms.is_empty() {
            t.push(format!("{titre} : {}.", noms.join(", ")));
        }
    }
    match s.quorum_requis {
        Some(q) => t.push(format!(
            "Quorum requis : {q}. Membres comptés : {}.",
            d.comptes
        )),
        None => t.push("Quorum : règle non définie pour ce type d'instance.".to_string()),
    }
    if let Some(sec) = d
        .secretaire_mandat_id
        .and_then(|i| d.membres.iter().find(|m| m.mandat_id == i))
    {
        t.push(format!("Secrétaire de séance : {}.", sec.nom));
    }
    for m in &d.membres {
        match (&m.arrive_a, &m.parti_a) {
            (Some(a), Some(p)) => t.push(format!("{} : arrivée à {a}, départ à {p}.", m.nom)),
            (Some(a), None) => t.push(format!("{} : arrivée à {a}.", m.nom)),
            (None, Some(p)) => t.push(format!("{} : départ à {p}.", m.nom)),
            (None, None) => {}
        }
    }
    for p in &d.points {
        t.push(format!("\n{}. {}", p.ordre, p.intitule));
        if let Some(v) = &p.vote {
            t.push(format!(
                "Vote ({}) : pour {}, contre {}, abstentions {}, refus de vote {} : {}.",
                if v.mode == "secret" {
                    "à bulletin secret"
                } else {
                    "à main levée"
                },
                v.pour,
                v.contre,
                v.abstentions,
                v.refus,
                if v.adopte { "adopté" } else { "rejeté" }
            ));
        } else {
            t.push("Débats : (à compléter par le secrétaire)".to_string());
        }
    }
    t.push("\nLe président de séance                                Le secrétaire".to_string());
    t.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delais_par_defaut() {
        assert_eq!(delai_par_defaut("sortie"), 15);
        assert_eq!(delai_par_defaut("budget"), 30);
        assert_eq!(delai_par_defaut("tarif"), 0);
    }
}
