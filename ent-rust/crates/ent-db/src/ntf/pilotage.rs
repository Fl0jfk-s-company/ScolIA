//! Socle 8, lot N13 — pilotage et conformité : journal des envois et preuve (NTF-66, 76, 77, 79, 81, 145), démasquage motivé
//! (NTF-82), registre (NTF-78), conservation, purge et gels (NTF-80, 84), budget SMS (NTF-111, 112), bruit (NTF-114),
//! suspension d'un canal (NTF-116), familles à prévenir autrement (NTF-63, 64, 146), SMS entrants (NTF-74).
//!
//! Trois droits existants : `notifications.gerer` (journal, preuve, démasquage, budget, canaux), `notifications.parametrer`
//! (durées, purge, gels) et `notifications.avis_voir` (vie scolaire : à prévenir, bilan, SMS entrants). Les destinations sont
//! **masquées** partout ; les motifs d'exclusion sensibles sont fondus en « décision » ; rien de C2 ou C3 ne sort en clair.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::catalogue;
use super::retours;
use crate::documents_signature::masquer_telephone;
use crate::documents_signature_signer::masquer_adresse;
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const PAGE_MAX: i64 = 200;
/// Un dossier de preuve est complet ou refusé, jamais tronqué en silence.
const PREUVE_MAX: i64 = 5000;

// ───────────────────────── Vues ─────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltreJournal {
    pub eleve_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub avis_id: Option<Uuid>,
    pub nature: Option<String>,
    pub canal: Option<String>,
    pub statut: Option<String>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub limite: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneJournal {
    pub avis_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub nature: String,
    pub libelle: String,
    pub eleve: Option<String>,
    /// Absent aussi pour un dossier protégé : il sert à demander le dossier de preuve de l'élève.
    pub eleve_id: Option<Uuid>,
    pub destinataire: String,
    pub personne_id: Option<Uuid>,
    /// Absent : la personne a été écartée (voir `exclusion`).
    pub remise_id: Option<Uuid>,
    pub canal: Option<String>,
    pub statut: String,
    pub motif: Option<String>,
    pub exclusion: Option<String>,
    pub planifiee_pour: Option<DateTime<Utc>>,
    pub transmise_le: Option<DateTime<Utc>>,
    pub remise_le: Option<DateTime<Utc>>,
    pub ouvert_le: Option<DateTime<Utc>>,
    pub lu_le: Option<DateTime<Utc>>,
    pub accuse_le: Option<DateTime<Utc>>,
    /// Destination masquée, telle que réellement utilisée (vide : ENT, push ou non transmis).
    pub destination: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierPreuve {
    pub lignes: Vec<LigneJournal>,
    /// « transmis » ≠ « remis » ≠ « lu » : la légende accompagne toujours le dossier.
    pub legende: Vec<(&'static str, &'static str)>,
    pub etabli_le: DateTime<Utc>,
    /// Empreinte SHA-256 des lignes : toute retouche d'un export se voit.
    pub empreinte: String,
}

pub const LEGENDE: [(&str, &str); 5] = [
    ("planifiee", "Prévu, pas encore parti."),
    (
        "transmise",
        "Confié au fournisseur ; la réception n'est pas prouvée.",
    ),
    ("remise", "Remis (ENT) ou confirmé par le fournisseur."),
    ("ouvert", "Ouvert par la personne après authentification."),
    (
        "accuse",
        "« J'ai pris connaissance » : geste explicite de la personne.",
    ),
];

#[derive(Debug, Clone, Serialize)]
pub struct TraitementRegistre {
    pub traitement: &'static str,
    pub donnees: &'static str,
    pub sous_traitant: &'static str,
    pub base: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Registre {
    pub traitements: Vec<TraitementRegistre>,
    pub conservation: Conservation,
    pub natures: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conservation {
    pub purge_active: bool,
    pub texte_jours: i32,
    pub preuve_jours: i32,
    pub metadonnees_jours: i32,
    pub sms_entrant_jours: i32,
    #[serde(default)]
    pub validee_le: Option<DateTime<Utc>>,
}

impl Default for Conservation {
    fn default() -> Self {
        Conservation {
            purge_active: false,
            texte_jours: 90,
            preuve_jours: 730,
            metadonnees_jours: 730,
            sms_entrant_jours: 365,
            validee_le: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub struct BilanPurge {
    pub textes_effaces: i64,
    pub avis_supprimes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GelPurge {
    pub id: Uuid,
    pub avis_id: Uuid,
    /// De quel avis il s'agit, en mots, et quand il a été créé.
    pub libelle: String,
    pub avis_du: DateTime<Utc>,
    pub motif: String,
    pub jusqu_au: NaiveDate,
    pub pose_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReglageBudget {
    pub sms_mensuel: Option<i32>,
    pub reserve_pct: i16,
    pub alerte_pct: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct BudgetVue {
    pub reglage: ReglageBudget,
    pub consomme: i64,
    /// Le seuil d'alerte est atteint.
    pub alerte: bool,
    pub suspendus: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BruitNature {
    pub libelle: String,
    pub nature: String,
    pub avis: i64,
    pub destinataires: i64,
    pub lus: i64,
    pub envois_externes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Bruit {
    pub jours: i64,
    /// Envois externes par semaine et par destinataire prévenu (moyenne et pire cas).
    pub moyenne_par_semaine: f64,
    pub maximum_par_semaine: f64,
    pub natures: Vec<BruitNature>,
}

#[derive(Debug, Clone, Serialize)]
pub struct APrevenir {
    pub id: Uuid,
    pub avis_id: Uuid,
    pub libelle: String,
    pub eleve: Option<String>,
    /// L'élève concerné, pour la pastille « à prévenir » de l'appel et de sa fiche ; vide si son dossier est protégé.
    pub eleve_id: Option<Uuid>,
    pub destinataire: String,
    pub personne_id: Option<Uuid>,
    pub echeance: DateTime<Utc>,
    pub en_retard: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub struct Bilan {
    /// Familles (destinataires retenus) des avis de vie scolaire du jour.
    pub prevenues: i64,
    pub lues: i64,
    pub a_verifier: i64,
    pub non_jointes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SmsEntrantVu {
    pub id: Uuid,
    pub recu_le: DateTime<Utc>,
    pub expediteur: String,
    pub personne: Option<String>,
    pub personne_id: Option<Uuid>,
    pub texte: String,
    pub classement: String,
    pub traite: bool,
}

/// Libellé neutre d'une nature, sans variable ; C2 et C3 : « Avis de l'établissement ».
fn libelle(nature: &str, sensibilite: &str) -> String {
    if matches!(sensibilite, "c2" | "c3") {
        return "Avis de l'établissement".into();
    }
    let titre = catalogue::nature(nature).map_or("", |n| n.gabarit.titre);
    let mut t = titre.to_string();
    for lien in [
        " au sujet de {prenom}",
        " concernant {prenom}",
        " pour {prenom}",
        " de {prenom}",
    ] {
        t = t.replace(lien, "");
    }
    if t.trim().is_empty() || t.contains(['{', '}']) {
        "Avis de l'établissement".into()
    } else {
        t
    }
}

/// Élève à la fiche confidentielle, vu par quelqu'un qui n'y a pas accès : l'envoi se compte, la famille ne se nomme pas.
const DOSSIER_PROTEGE: &str = "Dossier protégé : voir la direction";

/// Motif d'exclusion : ceux qui révèlent une mesure de protection ou une situation familiale sont fondus (R-N51).
fn exclusion_lisible(code: &str) -> &str {
    match code {
        "interdiction" | "ne_pas_solliciter" | "protege" | "gel" => "décision",
        autre => autre,
    }
}

fn masquer_destination(canal: &str, brut: &str) -> String {
    if canal == "sms" {
        masquer_telephone(brut)
    } else {
        masquer_adresse(brut)
    }
}

#[derive(sqlx::FromRow)]
struct Brut {
    avis_id: Uuid,
    cree_le: DateTime<Utc>,
    nature: String,
    sensibilite: String,
    eleve_id: Option<Uuid>,
    eleve: Option<String>,
    destinataire: Option<String>,
    personne_id: Option<Uuid>,
    exclusion_code: Option<String>,
    remise_id: Option<Uuid>,
    canal: Option<String>,
    statut: String,
    motif: Option<String>,
    planifiee_pour: Option<DateTime<Utc>>,
    transmise_le: Option<DateTime<Utc>>,
    remise_le: Option<DateTime<Utc>>,
    ouvert_le: Option<DateTime<Utc>>,
    lu_le: Option<DateTime<Utc>>,
    accuse_le: Option<DateTime<Utc>>,
    destination: Option<String>,
}

/// La destination réellement utilisée vient du journal du fournisseur : envoi direct (personne sans compte) ou ancien moteur.
const DESTINATION_SQL: &str = "
    CASE r.canal
      WHEN 'email' THEN COALESCE(
        (SELECT o.to_email FROM ent_mail_outbox o WHERE o.etablissement_id = r.etablissement_id
            AND o.source_aggregate = 'ntf_remise' AND o.source_id = r.id LIMIT 1),
        (SELECT o.to_email FROM ent_notification_envoi e JOIN ent_mail_outbox o
             ON o.etablissement_id = e.etablissement_id AND o.source_aggregate = 'notification_envoi' AND o.source_id = e.id
          WHERE e.etablissement_id = r.etablissement_id AND e.source_id = a.id AND e.destinataire_user_id = d.compte_id
            AND e.canal = 'email' LIMIT 1))
      WHEN 'sms' THEN (SELECT o.to_phone FROM ent_notification_envoi e JOIN ent_sms_outbox o
             ON o.etablissement_id = e.etablissement_id AND o.source_aggregate = 'notification_envoi' AND o.source_id = e.id
          WHERE e.etablissement_id = r.etablissement_id AND e.source_id = a.id AND e.destinataire_user_id = d.compte_id
            AND e.canal = 'sms' LIMIT 1)
    END";

impl PgEnt {
    async fn journal_brut(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: &FiltreJournal,
    ) -> Result<Vec<LigneJournal>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let limite = f.limite.unwrap_or(100).clamp(1, PREUVE_MAX + 1);
        let lignes: Vec<Brut> = sqlx::query_as(&format!(
            "SELECT a.id AS avis_id, a.created_at AS cree_le, a.nature, a.sensibilite, a.eleve_id,
                    (SELECT e.prenom || ' ' || e.nom FROM ent_eleve e
                      WHERE e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id) AS eleve,
                    COALESCE(
                      (SELECT p.prenom || ' ' || p.nom FROM ent_personne p
                        WHERE p.etablissement_id = d.etablissement_id AND p.id = d.personne_id),
                      (SELECT u.display_name FROM ent_user u WHERE u.id = d.compte_id)) AS destinataire,
                    d.personne_id, d.exclusion_code, r.id AS remise_id, r.canal,
                    COALESCE(r.statut, 'exclu') AS statut, r.motif, r.planifiee_pour, r.transmise_le, r.remise_le,
                    d.ouvert_le, d.lu_le, d.accuse_le, {DESTINATION_SQL} AS destination
               FROM ent_ntf_avis a
               JOIN ent_ntf_destinataire d ON d.etablissement_id = a.etablissement_id AND d.avis_id = a.id
               LEFT JOIN ent_ntf_remise r ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
              WHERE a.etablissement_id = $1
                AND ($2::uuid IS NULL OR a.eleve_id = $2)
                AND ($3::uuid IS NULL OR d.personne_id = $3)
                AND ($4::uuid IS NULL OR a.id = $4)
                AND ($5::text IS NULL OR a.nature = $5)
                AND ($6::text IS NULL OR r.canal = $6)
                AND ($7::text IS NULL OR COALESCE(r.statut, 'exclu') = $7)
                AND ($8::date IS NULL OR ent_aujourdhui_etab(a.etablissement_id, a.created_at) >= $8)
                AND ($9::date IS NULL OR ent_aujourdhui_etab(a.etablissement_id, a.created_at) <= $9)
              ORDER BY a.created_at DESC, a.id, d.id, r.canal
              LIMIT $10"
        ))
        .bind(etab)
        .bind(f.eleve_id)
        .bind(f.personne_id)
        .bind(f.avis_id)
        .bind(f.nature.as_deref())
        .bind(f.canal.as_deref())
        .bind(f.statut.as_deref())
        .bind(f.du)
        .bind(f.au)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().filter_map(|l| l.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            // Chercher une personne ne révèle pas qu'elle est liée à un élève protégé.
            .filter(|l| f.personne_id.is_none() || !l.eleve_id.is_some_and(|e| caches.contains(&e)))
            .map(|mut l| {
                if l.eleve_id.is_some_and(|e| caches.contains(&e)) {
                    l.eleve = None;
                    l.eleve_id = None;
                    l.destinataire = Some(DOSSIER_PROTEGE.into());
                    l.personne_id = None;
                    l.destination = None;
                }
                let destination = match (&l.canal, &l.destination) {
                    (Some(c), Some(d)) => Some(masquer_destination(c, d)),
                    _ => None,
                };
                LigneJournal {
                    libelle: libelle(&l.nature, &l.sensibilite),
                    avis_id: l.avis_id,
                    cree_le: l.cree_le,
                    nature: l.nature,
                    eleve: l.eleve,
                    eleve_id: l.eleve_id,
                    destinataire: l.destinataire.unwrap_or_else(|| "Personne effacée".into()),
                    personne_id: l.personne_id,
                    remise_id: l.remise_id,
                    canal: l.canal,
                    statut: l.statut,
                    motif: l.motif.as_deref().map(|m| exclusion_lisible(m).to_string()),
                    exclusion: l
                        .exclusion_code
                        .as_deref()
                        .map(|c| exclusion_lisible(c).to_string()),
                    planifiee_pour: l.planifiee_pour,
                    transmise_le: l.transmise_le,
                    remise_le: l.remise_le,
                    ouvert_le: l.ouvert_le,
                    lu_le: l.lu_le,
                    accuse_le: l.accuse_le,
                    destination,
                }
            })
            .collect())
    }

    /// NTF-76, 77 : le journal des envois, depuis les traces figées, jamais recalculé.
    pub async fn ntf_journal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mut filtre: FiltreJournal,
    ) -> Result<Vec<LigneJournal>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        filtre.limite = Some(filtre.limite.unwrap_or(100).min(PAGE_MAX));
        if let Some(e) = filtre.eleve_id {
            self.exiger_eleve_visible(etab, acteur, role, e).await?;
        }
        self.journal_brut(etab, acteur, role, &filtre).await
    }

    /// NTF-66, 79, 81, 145 : dossier de preuve d'un avis, d'un élève sur une période, ou droit d'accès d'une personne.
    /// Au moins l'un des trois est exigé ; l'export est journalisé.
    pub async fn ntf_preuve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mut filtre: FiltreJournal,
    ) -> Result<DossierPreuve, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        if filtre.avis_id.is_none() && filtre.eleve_id.is_none() && filtre.personne_id.is_none() {
            return Err(EntDbError::SaisieInvalide(
                "choisissez un avis, un élève ou une personne",
            ));
        }
        if let Some(e) = filtre.eleve_id {
            self.exiger_eleve_visible(etab, acteur, role, e).await?;
        }
        filtre.limite = Some(PREUVE_MAX + 1);
        let lignes = self.journal_brut(etab, acteur, role, &filtre).await?;
        if lignes.len() as i64 > PREUVE_MAX {
            return Err(EntDbError::SaisieInvalide(
                "trop d'envois pour un seul dossier : réduisez la période",
            ));
        }
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            filtre.eleve_id,
            "notifications",
            "preuve_export",
            "Dossier de preuve des envois exporté",
        )
        .await?;
        let json =
            serde_json::to_vec(&lignes).map_err(|e| EntDbError::Configuration(e.to_string()))?;
        let empreinte = Sha256::digest(&json)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(DossierPreuve {
            lignes,
            legende: LEGENDE.to_vec(),
            etabli_le: Utc::now(),
            empreinte,
        })
    }

    /// NTF-82 : montre la destination entière d'une remise, avec un motif, et le journalise.
    pub async fn ntf_demasquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        remise_id: Uuid,
        motif: &str,
    ) -> Result<String, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        let motif = motif.trim();
        if motif.chars().count() < 5 || motif.chars().count() > 200 {
            return Err(EntDbError::SaisieInvalide(
                "le motif est obligatoire (5 à 200 caractères)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<(Option<Uuid>, Option<String>)> = sqlx::query_as(&format!(
            "SELECT a.eleve_id, {DESTINATION_SQL} FROM ent_ntf_remise r
               JOIN ent_ntf_destinataire d ON d.etablissement_id = r.etablissement_id AND d.id = r.destinataire_id
               JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
              WHERE r.etablissement_id = $1 AND r.id = $2"
        ))
        .bind(etab)
        .bind(remise_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some((eleve, Some(destination))) = l else {
            return Err(domain_eleve::DomainError::NotFound.into());
        };
        if let Some(e) = eleve {
            self.exiger_eleve_visible(etab, acteur, role, e).await?;
        }
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            eleve,
            "notifications",
            "destination_demasquee",
            &format!("Destination d'un envoi démasquée : {motif}"),
        )
        .await?;
        Ok(destination)
    }

    /// Désabonnement en un clic d'une personne sans compte : le jeton reçu par e-mail fait foi.
    pub async fn ntf_desabonner(&self, etab: Uuid, jeton: &str) -> Result<bool, EntDbError> {
        let maintenant = Utc::now();
        if super::desabonnement::appliquer(self.pool(), etab, jeton, maintenant).await? {
            return Ok(true);
        }
        let Some((compte, ligne)) =
            super::desabonnement::compte_du_jeton(self.pool(), etab, jeton, maintenant).await?
        else {
            return Ok(false);
        };
        // Les mêmes écritures que l'écran des préférences : la personne y retrouve son choix et peut le défaire.
        match ligne {
            None => {
                let mut pref = self.mes_preferences_notification(etab, compte).await?;
                pref.email = false;
                self.definir_preferences_notification(etab, compte, pref).await?;
            }
            Some(l) => {
                let mut r = self.mes_reglages_fins_notification(etab, compte).await?;
                for x in &mut r.lignes {
                    // Les autres lignes restent telles quelles.
                    if x.ligne == l {
                        x.personnalise = true;
                        x.email = false;
                        x.push |= !x.sms;
                    }
                }
                self.definir_reglages_fins_notification(etab, compte, r).await?;
            }
        }
        Ok(true)
    }

    /// NTF-78 : registre des traitements des envois (pour le DPO, socle 27).
    pub async fn ntf_registre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Registre, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        let conservation = self.conservation(etab).await?;
        Ok(Registre {
            traitements: vec![
                TraitementRegistre {
                    traitement: "SMS",
                    donnees: "numéro, texte neutre ou court",
                    sous_traitant: "OVH (France)",
                    base: "mission de l'établissement ; consentement quand la nature l'exige",
                },
                TraitementRegistre {
                    traitement: "Courriel",
                    donnees: "adresse, texte sans donnée sensible",
                    sous_traitant: "fournisseur d'e-mail (à choisir, Scaleway TEM recommandé)",
                    base: "mission de l'établissement",
                },
                TraitementRegistre {
                    traitement: "Notification mobile",
                    donnees: "jeton d'appareil, texte neutre",
                    sous_traitant: "Apple, Google (hors UE)",
                    base: "mission de l'établissement ; autorisation du téléphone",
                },
                TraitementRegistre {
                    traitement: "ENT",
                    donnees: "message, ouverture, accusé",
                    sous_traitant: "hébergeur ScolIA",
                    base: "mission de l'établissement",
                },
            ],
            conservation,
            natures: catalogue::NATURES
                .iter()
                .map(|n| (n.code.to_string(), n.gabarit.titre.to_string()))
                .collect(),
        })
    }

    async fn conservation(&self, etab: Uuid) -> Result<Conservation, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<(bool, i32, i32, i32, i32, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT purge_active, texte_jours, preuve_jours, metadonnees_jours, sms_entrant_jours, validee_le
               FROM ent_ntf_conservation WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(
            l.map_or_else(Conservation::default, |(a, t, p, m, s, v)| Conservation {
                purge_active: a,
                texte_jours: t,
                preuve_jours: p,
                metadonnees_jours: m,
                sms_entrant_jours: s,
                validee_le: v,
            }),
        )
    }

    pub async fn ntf_conservation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Conservation, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsParametrer)
            .await?;
        self.conservation(etab).await
    }

    /// Règle les durées. Activer la purge vaut validation datée et signée des durées (Q-N20).
    pub async fn ntf_regler_conservation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        c: Conservation,
    ) -> Result<Conservation, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsParametrer)
            .await?;
        let borne = |v: i32, min: i32, max: i32| (min..=max).contains(&v);
        if !borne(c.texte_jours, 30, 3650)
            || !borne(c.preuve_jours, 365, 3650)
            || !borne(c.metadonnees_jours, 365, 3650)
            || !borne(c.sms_entrant_jours, 30, 1095)
            || c.preuve_jours < c.texte_jours
            || c.metadonnees_jours < c.preuve_jours
        {
            return Err(EntDbError::SaisieInvalide(
                "durées hors bornes (texte 30 jours à 10 ans, preuve et traces d'au moins un an, la preuve entre les deux)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_ntf_conservation (etablissement_id, purge_active, texte_jours, preuve_jours, metadonnees_jours,
                    sms_entrant_jours, validee_par, validee_le, maj_par, maj_le)
             VALUES ($1,$2,$3,$4,$5,$6, CASE WHEN $2 THEN $7::uuid END, CASE WHEN $2 THEN now() END, $7, now())
             ON CONFLICT (etablissement_id) DO UPDATE SET purge_active = $2, texte_jours = $3, preuve_jours = $4,
                    metadonnees_jours = $5, sms_entrant_jours = $6,
                    validee_par = CASE WHEN $2 THEN $7::uuid END, validee_le = CASE WHEN $2 THEN now() END,
                    maj_par = $7, maj_le = now()",
        )
        .bind(etab)
        .bind(c.purge_active)
        .bind(c.texte_jours)
        .bind(c.preuve_jours)
        .bind(c.metadonnees_jours)
        .bind(c.sms_entrant_jours)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etab,
            acteur,
            role,
            "ntf_conservation",
            "Durées de conservation des envois réglées",
            serde_json::json!({ "purge_active": c.purge_active }),
        )
        .await;
        self.conservation(etab).await
    }

    /// NTF-84 : suspend la purge d'un avis (contentieux), jusqu'à une date.
    pub async fn ntf_geler_purge_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        avis_id: Uuid,
        motif: &str,
        jusqu_au: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsParametrer)
            .await?;
        if motif.trim().chars().count() < 3 || motif.chars().count() > 300 {
            return Err(EntDbError::SaisieInvalide("le motif est obligatoire"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ntf_avis WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(avis_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        sqlx::query(
            "INSERT INTO ent_ntf_purge_gel (id, etablissement_id, avis_id, motif, jusqu_au, pose_par)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, avis_id) WHERE leve_le IS NULL DO UPDATE SET motif = $4, jusqu_au = $5",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(avis_id)
        .bind(motif.trim())
        .bind(jusqu_au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn ntf_gels_purge_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<GelPurge>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(Uuid, Uuid, String, NaiveDate, DateTime<Utc>, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT g.id, g.avis_id, g.motif, g.jusqu_au, g.pose_le, a.nature, a.sensibilite, a.created_at
               FROM ent_ntf_purge_gel g
               JOIN ent_ntf_avis a ON a.etablissement_id = g.etablissement_id AND a.id = g.avis_id
              WHERE g.etablissement_id = $1 AND g.leve_le IS NULL ORDER BY g.jusqu_au",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, avis_id, motif, jusqu_au, pose_le, nature, sensibilite, avis_du)| GelPurge {
                    id,
                    avis_id,
                    libelle: libelle(&nature, &sensibilite),
                    avis_du,
                    motif,
                    jusqu_au,
                    pose_le,
                },
            )
            .collect())
    }

    pub async fn ntf_lever_gel_purge_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query("UPDATE ent_ntf_purge_gel SET leve_le = now(), leve_par = $3 WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        Ok(())
    }

    /// NTF-80 : « appliquer maintenant » ; refusé tant que les durées ne sont pas validées.
    pub async fn ntf_purger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<BilanPurge, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsParametrer)
            .await?;
        if !self.conservation(etab).await?.purge_active {
            return Err(EntDbError::SaisieInvalide(
                "validez d'abord les durées (case « appliquer la purge »)",
            ));
        }
        ntf_purger(self.pool(), etab, Some(acteur), Utc::now()).await
    }

    // ───────────────────────── Budget, canaux ─────────────────────────

    pub async fn ntf_budget_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<BudgetVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<(Option<i32>, i16, i16)> =
            sqlx::query_as("SELECT sms_mensuel, reserve_pct, alerte_pct FROM ent_ntf_budget WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let reglage = l.map_or(
            ReglageBudget {
                sms_mensuel: None,
                reserve_pct: 10,
                alerte_pct: 80,
            },
            |(m, r, a)| ReglageBudget {
                sms_mensuel: m,
                reserve_pct: r,
                alerte_pct: a,
            },
        );
        let consomme = retours::segments_du_mois(&mut tx, etab, Utc::now()).await?;
        let suspendus: Vec<String> = sqlx::query_scalar(
            "SELECT canal FROM ent_ntf_canal_suspendu WHERE etablissement_id = $1 ORDER BY canal",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let alerte = reglage.sms_mensuel.is_some_and(|m| {
            m > 0 && consomme * 100 >= i64::from(m) * i64::from(reglage.alerte_pct)
        });
        Ok(BudgetVue {
            reglage,
            consomme,
            alerte,
            suspendus,
        })
    }

    pub async fn ntf_regler_budget_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageBudget,
    ) -> Result<BudgetVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        if r.sms_mensuel.is_some_and(|m| !(0..=1_000_000).contains(&m))
            || !(5..=50).contains(&r.reserve_pct)
            || !(50..=100).contains(&r.alerte_pct)
        {
            return Err(EntDbError::SaisieInvalide(
                "budget hors bornes (réserve 5 à 50 %, alerte 50 à 100 %)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_ntf_budget (etablissement_id, sms_mensuel, reserve_pct, alerte_pct, maj_par, maj_le)
             VALUES ($1,$2,$3,$4,$5,now())
             ON CONFLICT (etablissement_id) DO UPDATE SET sms_mensuel = $2, reserve_pct = $3, alerte_pct = $4, maj_par = $5, maj_le = now()",
        )
        .bind(etab)
        .bind(r.sms_mensuel)
        .bind(r.reserve_pct)
        .bind(r.alerte_pct)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.ntf_budget_for_actor(etab, acteur, role).await
    }

    /// NTF-116 : suspend ou rétablit un canal (les urgences et la sécurité du compte passent toujours).
    pub async fn ntf_suspendre_canal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        canal: &str,
        suspendre: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        if !matches!(canal, "sms" | "email" | "push") {
            return Err(EntDbError::SaisieInvalide("canal inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if suspendre {
            sqlx::query("INSERT INTO ent_ntf_canal_suspendu (etablissement_id, canal, suspendu_par) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
                .bind(etab)
                .bind(canal)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query(
                "DELETE FROM ent_ntf_canal_suspendu WHERE etablissement_id = $1 AND canal = $2",
            )
            .bind(etab)
            .bind(canal)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etab,
            acteur,
            role,
            "ntf_canal",
            "Canal d'envoi suspendu ou rétabli",
            serde_json::json!({ "canal": canal, "suspendu": suspendre }),
        )
        .await;
        Ok(())
    }

    // ───────────────────────── Bruit ─────────────────────────

    pub async fn ntf_bruit_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Bruit, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        const JOURS: i64 = 28;
        let depuis = Utc::now() - Duration::days(JOURS);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(String, String, i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT a.nature, min(a.sensibilite), count(DISTINCT a.id), count(DISTINCT d.id),
                    count(DISTINCT d.id) FILTER (WHERE d.ouvert_le IS NOT NULL OR d.lu_le IS NOT NULL),
                    count(r.id) FILTER (WHERE r.canal <> 'inapp' AND r.statut IN ('transmise', 'remise'))
               FROM ent_ntf_avis a
               JOIN ent_ntf_destinataire d ON d.etablissement_id = a.etablissement_id AND d.avis_id = a.id AND d.retenu
               LEFT JOIN ent_ntf_remise r ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
              WHERE a.etablissement_id = $1 AND a.created_at >= $2
              GROUP BY a.nature ORDER BY 6 DESC, a.nature",
        )
        .bind(etab)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (moy, max): (Option<f64>, Option<f64>) = sqlx::query_as(
            "SELECT avg(n)::float8, max(n)::float8 FROM (
                SELECT d.personne_id, count(*)::float8 / 4 AS n
                  FROM ent_ntf_remise r
                  JOIN ent_ntf_destinataire d ON d.etablissement_id = r.etablissement_id AND d.id = r.destinataire_id
                 WHERE r.etablissement_id = $1 AND r.created_at >= $2 AND r.canal <> 'inapp'
                   AND r.statut IN ('transmise', 'remise') AND d.personne_id IS NOT NULL
                 GROUP BY d.personne_id) t",
        )
        .bind(etab)
        .bind(depuis)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Bruit {
            jours: JOURS,
            moyenne_par_semaine: moy.unwrap_or(0.0),
            maximum_par_semaine: max.unwrap_or(0.0),
            natures: l
                .into_iter()
                .map(
                    |(nature, s, avis, destinataires, lus, envois_externes)| BruitNature {
                        libelle: libelle(&nature, &s),
                        nature,
                        avis,
                        destinataires,
                        lus,
                        envois_externes,
                    },
                )
                .collect(),
        })
    }

    // ───────────────────────── Vie scolaire ─────────────────────────

    /// NTF-63 : familles qu'aucun canal n'atteint et qu'il faut prévenir autrement (appel, courrier).
    pub async fn ntf_a_prevenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<APrevenir>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsAvisVoir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        type Ligne = (
            Uuid,
            Uuid,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<Uuid>,
            DateTime<Utc>,
            Option<Uuid>,
        );
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT t.id, a.id, a.nature, a.sensibilite,
                    (SELECT e.prenom || ' ' || e.nom FROM ent_eleve e WHERE e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id),
                    (SELECT p.prenom || ' ' || p.nom FROM ent_personne p WHERE p.etablissement_id = d.etablissement_id AND p.id = d.personne_id),
                    d.personne_id, t.echeance, a.eleve_id
               FROM ent_ntf_a_prevenir t
               JOIN ent_ntf_destinataire d ON d.etablissement_id = t.etablissement_id AND d.id = t.destinataire_id
               JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
              WHERE t.etablissement_id = $1 AND t.statut = 'a_faire' AND a.statut <> 'annule'
              ORDER BY t.echeance, t.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = l.iter().filter_map(|x| x.8).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        tx.commit().await.map_err(db)?;
        let maintenant = Utc::now();
        Ok(l.into_iter()
            .map(
                |(id, avis_id, nature, s, eleve, destinataire, personne_id, echeance, eleve_id)| {
                    let cache = eleve_id.is_some_and(|e| caches.contains(&e));
                    APrevenir {
                        id,
                        avis_id,
                        libelle: libelle(&nature, &s),
                        eleve: eleve.filter(|_| !cache),
                        eleve_id: eleve_id.filter(|_| !cache),
                        destinataire: if cache {
                            DOSSIER_PROTEGE.into()
                        } else {
                            destinataire.unwrap_or_else(|| "Personne effacée".into())
                        },
                        personne_id: personne_id.filter(|_| !cache),
                        echeance,
                        en_retard: echeance < maintenant,
                    }
                },
            )
            .collect())
    }

    /// NTF-64 : résultat d'un appel. « joint » vaut information donnée ; les autres résultats gardent la tâche close avec leur
    /// raison (le numéro faux se corrige dans le dossier).
    pub async fn ntf_resultat_appel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        resultat: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsAvisVoir)
            .await?;
        if !matches!(
            resultat,
            "joint" | "message_laisse" | "pas_de_reponse" | "numero_faux" | "courrier_envoye"
        ) {
            return Err(EntDbError::SaisieInvalide("résultat inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Sans réponse : la tâche reste à faire, avec une nouvelle échéance.
        if resultat == "pas_de_reponse" {
            let n = sqlx::query("UPDATE ent_ntf_a_prevenir SET echeance = now() + interval '4 hours' WHERE etablissement_id = $1 AND id = $2 AND statut = 'a_faire'")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
            tx.commit().await.map_err(db)?;
            return if n == 0 {
                Err(domain_eleve::DomainError::NotFound.into())
            } else {
                Ok(())
            };
        }
        let dest: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_ntf_a_prevenir SET statut = 'fait', resultat = $3, par = $4, le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'a_faire' RETURNING destinataire_id",
        )
        .bind(etab)
        .bind(id)
        .bind(resultat)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(dest) = dest else {
            return Err(domain_eleve::DomainError::NotFound.into());
        };
        if matches!(resultat, "joint" | "courrier_envoye") {
            let canal = if resultat == "joint" {
                "appel"
            } else {
                "courrier"
            };
            sqlx::query(
                "INSERT INTO ent_ntf_remise (id, etablissement_id, destinataire_id, canal, planifiee_pour, motif_planification,
                        statut, transmise_le, remise_le)
                 VALUES ($1,$2,$3,$4,now(),'manuel',CASE WHEN $4 = 'appel' THEN 'remise' ELSE 'transmise' END, now(),
                         CASE WHEN $4 = 'appel' THEN now() END)
                 ON CONFLICT (destinataire_id, canal) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(dest)
            .bind(canal)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if resultat == "joint" {
                sqlx::query("UPDATE ent_ntf_destinataire SET statut = 'remis', premier_remis_le = COALESCE(premier_remis_le, now()), notifie_le = COALESCE(notifie_le, now()) WHERE etablissement_id = $1 AND id = $2 AND statut IN ('a_remettre', 'non_joint', 'remis')")
                    .bind(etab)
                    .bind(dest)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// NTF-146 : bilan du matin de la vie scolaire (avis de vie scolaire du jour).
    pub async fn ntf_bilan_matin_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Bilan, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsAvisVoir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (prevenues, lues, a_verifier, non_jointes): (i64, i64, i64, i64) = sqlx::query_as(
            "WITH d AS (
                SELECT d.* FROM ent_ntf_destinataire d
                  JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
                 WHERE d.etablissement_id = $1 AND d.retenu AND a.categorie = 'vie_scolaire' AND a.statut <> 'annule'
                   AND ent_aujourdhui_etab($1, a.created_at) = ent_aujourdhui_etab($1)
             ), x AS (
                SELECT d.id, d.statut,
                  bool_or(r.canal <> 'inapp' AND r.statut = 'remise') AS confirme,
                  bool_or(r.canal <> 'inapp' AND r.statut = 'transmise') AS transmis
                  FROM d LEFT JOIN ent_ntf_remise r ON r.etablissement_id = d.etablissement_id AND r.destinataire_id = d.id
                 GROUP BY d.id, d.statut)
             SELECT count(*),
                    count(*) FILTER (WHERE statut IN ('ouvert', 'lu', 'accuse', 'repondu')),
                    count(*) FILTER (WHERE statut = 'remis' AND transmis AND NOT COALESCE(confirme, false)),
                    count(*) FILTER (WHERE statut = 'non_joint' OR (statut = 'remis' AND NOT COALESCE(transmis, false) AND NOT COALESCE(confirme, false)))
               FROM x",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Bilan {
            prevenues,
            lues,
            a_verifier,
            non_jointes,
        })
    }

    /// NTF-74 : SMS reçus, non traités d'abord.
    pub async fn ntf_sms_entrants_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SmsEntrantVu>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsAvisVoir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, DateTime<Utc>, String, Option<String>, Option<Uuid>, String, String, bool)> = sqlx::query_as(
            "SELECT s.id, s.recu_le, s.expediteur_masque,
                    (SELECT p.prenom || ' ' || p.nom FROM ent_personne p WHERE p.etablissement_id = s.etablissement_id AND p.id = s.personne_id),
                    s.personne_id, s.texte, s.classement, s.traite_le IS NOT NULL
               FROM ent_ntf_sms_entrant s WHERE s.etablissement_id = $1
              ORDER BY (s.traite_le IS NOT NULL), s.recu_le DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Ce qu'écrit la famille d'un élève protégé n'est lu que de qui voit sa fiche.
        let personnes: Vec<Uuid> = l.iter().filter_map(|x| x.4).collect();
        let liens: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT personne_id, eleve_id FROM ent_eleve_lien
              WHERE etablissement_id = $1 AND personne_id = ANY($2)
             UNION
             SELECT m.personne_id, l.eleve_id FROM ent_foyer_membre m
               JOIN ent_eleve_lien l ON l.etablissement_id = m.etablissement_id AND l.foyer_id = m.foyer_id
              WHERE m.etablissement_id = $1 AND m.personne_id = ANY($2)
             UNION
             SELECT id, eleve_id FROM ent_personne
              WHERE etablissement_id = $1 AND id = ANY($2) AND eleve_id IS NOT NULL",
        )
        .bind(etab)
        .bind(&personnes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = liens.iter().map(|x| x.1).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        let cachee = |p: Option<Uuid>| {
            p.is_some_and(|p| liens.iter().any(|(q, e)| *q == p && caches.contains(e)))
        };
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, recu_le, expediteur, personne, personne_id, texte, classement, traite)| {
                    let cachee = cachee(personne_id);
                    SmsEntrantVu {
                        id,
                        recu_le,
                        expediteur: if cachee { String::new() } else { expediteur },
                        personne: if cachee {
                            Some(DOSSIER_PROTEGE.into())
                        } else {
                            personne
                        },
                        personne_id: personne_id.filter(|_| !cachee),
                        texte: if cachee {
                            "Message à faire lire à la direction.".into()
                        } else {
                            texte
                        },
                        classement,
                        traite,
                    }
                },
            )
            .collect())
    }

    pub async fn ntf_traiter_sms_entrant_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsAvisVoir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query("UPDATE ent_ntf_sms_entrant SET traite_le = now(), traite_par = $3 WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        Ok(())
    }
}

/// NTF-80 : efface les textes et destinations trop anciens (l'empreinte reste), supprime les avis au-delà de la durée des
/// traces. Un avis gelé (contentieux) n'est jamais touché. Sans validation de l'établissement, rien ne se passe.
pub async fn ntf_purger(
    pool: &sqlx::PgPool,
    etab: Uuid,
    par: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<BilanPurge, EntDbError> {
    let mut tx = TenantTx::begin(pool, etab).await?;
    let c: Option<(i32, i32, i32, i32)> = sqlx::query_as(
        "SELECT texte_jours, preuve_jours, metadonnees_jours, sms_entrant_jours FROM ent_ntf_conservation
          WHERE etablissement_id = $1 AND purge_active",
    )
    .bind(etab)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some((texte, preuve, metadonnees, sms_entrant)) = c else {
        return Ok(BilanPurge::default());
    };
    let limite_texte = maintenant - Duration::days(i64::from(texte));
    let limite_preuve = maintenant - Duration::days(i64::from(preuve));
    let limite_meta = maintenant - Duration::days(i64::from(metadonnees));
    // Sources gardées plus longtemps : avis à preuve récents, et tout avis gelé.
    let protegees = "
        SELECT a.id FROM ent_ntf_avis a
         WHERE a.etablissement_id = $1
           AND ((a.conservation_preuve AND a.created_at >= $3)
                OR EXISTS (SELECT 1 FROM ent_ntf_purge_gel g WHERE g.etablissement_id = a.etablissement_id AND g.avis_id = a.id
                             AND g.leve_le IS NULL AND g.jusqu_au >= $4::date))";
    let efface = "'Texte effacé après la durée de conservation (empreinte ' || encode(sha256(convert_to($TXT, 'UTF8')), 'hex') || ')'";
    let mut textes = 0i64;
    let jour = domain_eleve::horloge::date_paris(maintenant);
    let par_envoi = "(SELECT e.source_id FROM ent_notification_envoi e WHERE e.id = t.source_id)";
    // Une requête nommée par table (aucune table dynamique), son texte, l'avis d'où il vient et sa portée.
    for (mise_a_jour, corps, lien, portee) in [
        (
            "UPDATE ent_notification t SET titre = 'Message de l''établissement', corps",
            "corps",
            "t.source_event_id",
            "",
        ),
        (
            "UPDATE ent_notification_envoi t SET titre = 'Message de l''établissement', corps",
            "corps",
            "t.source_id",
            "",
        ),
        (
            "UPDATE ent_mail_outbox t SET subject = 'Message de l''établissement', to_email = 'efface@invalid', body_text",
            "body_text",
            "COALESCE((SELECT e.source_id FROM ent_notification_envoi e WHERE e.id = t.source_id),
                      (SELECT d.avis_id FROM ent_ntf_remise r JOIN ent_ntf_destinataire d ON d.id = r.destinataire_id
                        WHERE r.id = t.source_id))",
            // Factures, quittances et relances de paiement partent hors de la brique : leur courriel est une pièce
            // comptable, gardée selon les durées de la facturation.
            "AND t.source_aggregate IN ('ntf_remise', 'notification_envoi')",
        ),
        (
            "UPDATE ent_sms_outbox t SET to_phone = 'efface', body",
            "body",
            par_envoi,
            "",
        ),
        (
            "UPDATE ent_push_outbox t SET title = 'Message de l''établissement', token = NULL, body",
            "body",
            par_envoi,
            "",
        ),
    ] {
        let sql = format!(
            "{mise_a_jour} = {}
              WHERE t.etablissement_id = $1 AND t.created_at < $2 AND t.{corps} NOT LIKE 'Texte effacé%'
                {portee}
                AND NOT EXISTS (SELECT 1 FROM ({protegees}) p WHERE p.id = {lien})",
            efface.replace("$TXT", &format!("t.{corps}"))
        );
        textes += sqlx::query(&sql)
            .bind(etab)
            .bind(limite_texte)
            .bind(limite_preuve)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected() as i64;
    }
    // Traces au-delà de leur durée : l'avis et ses destinataires, sauf gel.
    let supprimables = "
        SELECT a.id FROM ent_ntf_avis a
         WHERE a.etablissement_id = $1 AND a.created_at < $2 AND a.statut IN ('termine', 'annule')
           AND NOT EXISTS (SELECT 1 FROM ent_ntf_purge_gel g WHERE g.etablissement_id = a.etablissement_id AND g.avis_id = a.id
                             AND g.leve_le IS NULL AND g.jusqu_au >= $3::date)";
    sqlx::query(&format!(
        "DELETE FROM ent_ntf_purge_gel WHERE etablissement_id = $1 AND avis_id IN ({supprimables})"
    ))
    .bind(etab)
    .bind(limite_meta)
    .bind(jour)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    let avis_supprimes = sqlx::query(&format!(
        "DELETE FROM ent_ntf_avis WHERE etablissement_id = $1 AND id IN ({supprimables})"
    ))
    .bind(etab)
    .bind(limite_meta)
    .bind(jour)
    .execute(&mut *tx)
    .await
    .map_err(db)?
    .rows_affected() as i64;
    for sql in [
        "DELETE FROM ent_ntf_sms_entrant WHERE etablissement_id = $1 AND recu_le < $2",
        "DELETE FROM ent_ntf_retour WHERE etablissement_id = $1 AND recu_le < $2",
    ] {
        sqlx::query(sql)
            .bind(etab)
            .bind(maintenant - Duration::days(i64::from(sms_entrant)))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    sqlx::query("INSERT INTO ent_ntf_purge_passage (id, etablissement_id, execute_le, lance_par, textes_effaces, avis_supprimes) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(maintenant)
        .bind(par)
        .bind(textes.min(i64::from(i32::MAX)) as i32)
        .bind(avis_supprimes.min(i64::from(i32::MAX)) as i32)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(BilanPurge {
        textes_effaces: textes,
        avis_supprimes,
    })
}

/// Passage quotidien de la purge (une fois par vingt-quatre heures au plus), appelé par l'expéditeur.
pub async fn purger_si_du(
    pool: &sqlx::PgPool,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let mut tx = TenantTx::begin(pool, etab).await?;
    let du: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_ntf_conservation WHERE etablissement_id = $1 AND purge_active)
            AND NOT EXISTS (SELECT 1 FROM ent_ntf_purge_passage WHERE etablissement_id = $1 AND execute_le > $2::timestamptz - interval '24 hours')",
    )
    .bind(etab)
    .bind(maintenant)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    if du {
        ntf_purger(pool, etab, None, maintenant).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_neutres_et_exclusions_fondues() {
        assert_eq!(libelle("vie_scolaire.absence_constatee", "c1"), "Absence");
        assert_eq!(
            libelle("vie_scolaire.absence_constatee", "c3"),
            "Avis de l'établissement"
        );
        assert_eq!(libelle("nature.inconnue", "c0"), "Avis de l'établissement");
        assert_eq!(exclusion_lisible("interdiction"), "décision");
        assert_eq!(exclusion_lisible("sans_adresse"), "sans_adresse");
    }

    #[test]
    fn durees_par_defaut_coherentes() {
        let c = Conservation::default();
        assert!(
            !c.purge_active
                && c.preuve_jours >= c.texte_jours
                && c.metadonnees_jours >= c.preuve_jours
        );
    }
}
