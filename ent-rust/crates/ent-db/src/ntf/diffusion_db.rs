//! Socle 8, lot N9 (diffusions) — composer, prévisualiser, confirmer, valider à quatre yeux, annuler, arrêter, suivre,
//! relancer les non-lecteurs. Règles pures dans `diffusion.rs`. Conception : `08_NOTIFICATIONS.md` §13 et §17.5.
//!
//! Déroulé : `apercu` (audience comptée sous les droits de l'auteur, exclus comptés sans raison détaillée, coût SMS,
//! contrôles du texte ; valable 30 minutes) → `confirmer` (même auteur, même empreinte) → `en_attente_validation` si le
//! seuil « quatre yeux » est dépassé, sinon `en_delai` → `valider` par un second responsable → délai d'annulation de dix
//! minutes → exécution par le planificateur (`executer_dues`) → `terminee`. Les destinataires ne sont figés qu'à
//! l'exécution : une annulation pendant le délai ne laisse aucune trace chez eux.
//!
//! **Remise simulée.** Tant qu'aucun fournisseur n'est branché, chaque personne reçoit une ligne `simule` : le message est
//! lisible dans l'ENT (« Mes diffusions »), compté, lu ou non, relançable. Aucun push, SMS ni e-mail ne part.
//!
//! **Confirmation par passkey** : pas encore de mécanisme générique d'élévation d'authentification ; le second geste serveur
//! (empreinte) le remplace en attendant, à brancher avant tout envoi réel (signalé à la revue de sécurité).
//!
//! Publics : établissement, classe, niveau, groupe ; départ programmable (NTF-51) ; correctif aux seuls destinataires
//! (NTF-52). Hors de ce lot : traduction (NTF-48), coupon-réponse et document joint (NTF-133,
//! 134), modèles de messages (NTF-131), audience par cours, bilan par classe.

use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use std::collections::HashSet;
use uuid::Uuid;

use super::diffusion::*;
use super::urgence_db::{familles_de, personnels, CiblePrete};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

/// Délai laissé à l'auteur quand un envoi programmé revient en aperçu parce que son public a changé.
const JOURS_POUR_RECONFIRMER: i64 = 7;

/// Aucun fournisseur branché : à passer à `false` avec l'envoi réel.
const REMISE_SIMULEE: bool = true;

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeDiffusion {
    pub titre: String,
    pub texte: String,
    /// `etablissement` ou `classe`.
    pub audience_type: String,
    pub audience_ref: Option<Uuid>,
    /// `familles`, `personnels` ou `tous` (une classe n'a que des familles).
    pub cible: String,
    #[serde(default = "vrai")]
    pub canal_push: bool,
    #[serde(default = "vrai")]
    pub canal_email: bool,
    #[serde(default)]
    pub canal_sms: bool,
    /// L'auteur déclare le texte sans donnée sensible : il part alors en entier sur les canaux externes.
    #[serde(default)]
    pub texte_c0: bool,
}

fn vrai() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffusionVue {
    pub id: Uuid,
    pub titre: String,
    pub texte: String,
    pub audience_type: String,
    pub audience_ref: Option<Uuid>,
    pub cible: String,
    pub canal_push: bool,
    pub canal_email: bool,
    pub canal_sms: bool,
    pub texte_c0: bool,
    pub statut: String,
    pub empreinte: String,
    pub nb_personnes: i32,
    pub nb_exclus: i32,
    pub nb_non_joignables: i32,
    pub nb_sms_segments: i32,
    pub cout_estime_millimes: i32,
    pub quatre_yeux: bool,
    pub auteur: Uuid,
    /// Envoi programmé revenu à confirmer : le nombre de destinataires qu'avait vu l'auteur.
    pub public_avant: Option<i32>,
    /// Renseigné par la liste : ce lecteur peut valider (jamais l'auteur).
    pub peut_valider: bool,
    pub valide_par: Option<Uuid>,
    pub apercu_expire_le: DateTime<Utc>,
    pub annulable_jusqua: Option<DateTime<Utc>>,
    pub lancee_le: Option<DateTime<Utc>>,
    pub terminee_le: Option<DateTime<Utc>>,
    pub relance_de: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
    /// Texte porté par les canaux externes (enveloppe si le texte n'est pas déclaré sans donnée sensible).
    pub texte_externe: String,
    /// Ce qui empêche l'envoi (SMS trop long, numéro, montant, santé, discipline…).
    pub bloquants: Vec<&'static str>,
    /// Ce qui demande une confirmation attentive (e-mail).
    pub avertissements: Vec<&'static str>,
    /// `true` : aucun push, SMS ni e-mail ne part ; le message se lit dans l'ENT.
    pub remise_simulee: bool,
}

/// Qui a reçu une diffusion envoyée à tort, et qui l'a ouverte (NTF-79, CN-48).
#[derive(Debug, Clone, Serialize)]
pub struct RapportEnvoi {
    pub titre: String,
    pub texte: String,
    pub lancee_le: Option<DateTime<Utc>>,
    pub etabli_le: DateTime<Utc>,
    pub lignes: Vec<LigneRapport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneRapport {
    pub destinataire: String,
    pub role: String,
    pub eleve: Option<String>,
    pub canaux: String,
    pub envoye_le: Option<DateTime<Utc>>,
    pub ouvert_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SuiviDiffusion {
    pub diffusion: Option<DiffusionVue>,
    pub transmis: i64,
    pub lus: i64,
    pub non_lus: i64,
    pub exclus: i64,
    pub non_joignables: i64,
    /// Une relance des non-lecteurs est possible (diffusion terminée, des personnes n'ont pas lu).
    pub relancable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffusionRecue {
    pub diffusion_id: Uuid,
    pub titre: String,
    pub texte: String,
    pub recue_le: Option<DateTime<Utc>>,
    pub lu_le: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    titre: String,
    texte: String,
    audience_type: String,
    audience_ref: Option<Uuid>,
    cible: String,
    canal_push: bool,
    canal_email: bool,
    canal_sms: bool,
    texte_c0: bool,
    statut: String,
    empreinte: String,
    apercu_le: DateTime<Utc>,
    nb_personnes: i32,
    nb_exclus: i32,
    nb_non_joignables: i32,
    nb_sms_segments: i32,
    cout_estime_millimes: i32,
    quatre_yeux: bool,
    auteur: Uuid,
    valide_par: Option<Uuid>,
    annulable_jusqua: Option<DateTime<Utc>>,
    lancee_le: Option<DateTime<Utc>>,
    terminee_le: Option<DateTime<Utc>>,
    relance_de: Option<Uuid>,
    cree_le: DateTime<Utc>,
    public_avant: Option<i32>,
}

const COLONNES: &str = "id, titre, texte, audience_type, audience_ref, cible, canal_push, canal_email, canal_sms, texte_c0,
    statut, empreinte, apercu_le, nb_personnes, nb_exclus, nb_non_joignables, nb_sms_segments, cout_estime_millimes,
    quatre_yeux, auteur, valide_par, annulable_jusqua, lancee_le, terminee_le, relance_de, cree_le, public_avant";

impl Ligne {
    fn vue(self) -> DiffusionVue {
        let c = controler(&self.texte, self.texte_c0, self.canal_push, self.canal_email, self.canal_sms);
        let ext = texte_externe(&self.texte, self.texte_c0);
        DiffusionVue {
            public_avant: self.public_avant,
            apercu_expire_le: self.apercu_le + Duration::minutes(VALIDITE_APERCU_MINUTES),
            id: self.id,
            titre: self.titre,
            texte: self.texte,
            audience_type: self.audience_type,
            audience_ref: self.audience_ref,
            cible: self.cible,
            canal_push: self.canal_push,
            canal_email: self.canal_email,
            canal_sms: self.canal_sms,
            texte_c0: self.texte_c0,
            statut: self.statut,
            empreinte: self.empreinte,
            nb_personnes: self.nb_personnes,
            nb_exclus: self.nb_exclus,
            nb_non_joignables: self.nb_non_joignables,
            nb_sms_segments: self.nb_sms_segments,
            cout_estime_millimes: self.cout_estime_millimes,
            quatre_yeux: self.quatre_yeux,
            auteur: self.auteur,
            peut_valider: false,
            valide_par: self.valide_par,
            annulable_jusqua: self.annulable_jusqua,
            lancee_le: self.lancee_le,
            terminee_le: self.terminee_le,
            relance_de: self.relance_de,
            cree_le: self.cree_le,
            texte_externe: ext,
            bloquants: c.bloquants,
            avertissements: c.avertissements,
            remise_simulee: REMISE_SIMULEE,
        }
    }
}

async fn charger(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Option<Ligne>, EntDbError> {
    sqlx::query_as::<_, Ligne>(&format!(
        "SELECT {COLONNES} FROM ent_ntf_diffusion WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

// ───────────────────────────── Audience ─────────────────────────────

struct Source {
    audience: AudienceType,
    reference: Option<Uuid>,
    cible: Cible,
    relance_de: Option<Uuid>,
    push: bool,
    email: bool,
    sms: bool,
}

/// Cible résolue : exclus et non-joignables comptés, canaux déjà restreints au choix de l'auteur.
struct Resolue {
    cibles: Vec<CiblePrete>,
}

impl Resolue {
    fn statut(c: &CiblePrete) -> &'static str {
        if c.exclusion.is_some() {
            "exclu"
        } else if c.canaux.is_empty() {
            "non_joignable"
        } else {
            "simule"
        }
    }
    fn compte(&self) -> (i64, i64, i64) {
        let (mut ok, mut ex, mut nj) = (0, 0, 0);
        for c in &self.cibles {
            match Self::statut(c) {
                "exclu" => ex += 1,
                "non_joignable" => nj += 1,
                _ => ok += 1,
            }
        }
        (ok, ex, nj)
    }
    fn sms(&self) -> i64 {
        self.cibles
            .iter()
            .filter(|c| c.exclusion.is_none() && c.canaux.contains(&"sms"))
            .count() as i64
    }
    /// Clés stables des personnes jointes, pour l'empreinte.
    fn cles(&self) -> Vec<String> {
        self.cibles
            .iter()
            .map(|c| {
                format!(
                    "{}:{}:{}",
                    c.compte_id.map(|u| u.to_string()).unwrap_or_default(),
                    c.personne_id.map(|u| u.to_string()).unwrap_or_default(),
                    Self::statut(c)
                )
            })
            .collect()
    }
}

fn restreindre(mut c: CiblePrete, s: &Source) -> CiblePrete {
    c.canaux = canaux_effectifs(&c.canaux, s.push, s.email, s.sms);
    c
}

async fn resoudre(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &Source,
    maintenant: DateTime<Utc>,
) -> Result<Resolue, EntDbError> {
    let mut v: Vec<CiblePrete> = Vec::new();
    match s.audience {
        AudienceType::Etablissement => {
            if matches!(s.cible, Cible::Personnels | Cible::Tous) {
                v.extend(personnels(conn, etab).await?);
            }
            if matches!(s.cible, Cible::Familles | Cible::Tous) {
                let eleves: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif' ORDER BY id",
                )
                .bind(etab)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?;
                let agents: HashSet<Uuid> = v.iter().filter_map(|c| c.compte_id).collect();
                v.extend(
                    familles_de(conn, etab, eleves, maintenant)
                        .await?
                        .into_iter()
                        .filter(|c| c.compte_id.is_none_or(|id| !agents.contains(&id))),
                );
            }
        }
        AudienceType::Classe => {
            let classe = s.reference.ok_or_else(|| invalide("choisissez une classe"))?;
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(classe)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if !existe {
                return Err(conflit("classe introuvable"));
            }
            let eleves: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT e.id FROM ent_affectation a
                   JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
                  WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND e.status = 'actif'
                    AND a.date_debut <= ent_aujourdhui_etab($1, $3)
                    AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1, $3))
                  ORDER BY e.id",
            )
            .bind(etab)
            .bind(classe)
            .bind(maintenant)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            v.extend(familles_de(conn, etab, eleves, maintenant).await?);
        }
        AudienceType::Niveau | AudienceType::Groupe => {
            let par_niveau = s.audience == AudienceType::Niveau;
            let id = s.reference.ok_or_else(|| invalide("choisissez un niveau ou un groupe"))?;
            let existe: bool = sqlx::query_scalar(if par_niveau {
                "SELECT EXISTS (SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $2)"
            } else {
                "SELECT EXISTS (SELECT 1 FROM ent_groupe WHERE etablissement_id = $1 AND id = $2)"
            })
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if !existe {
                return Err(conflit(if par_niveau { "niveau introuvable" } else { "groupe introuvable" }));
            }
            let eleves: Vec<Uuid> = sqlx::query_scalar(if par_niveau {
                "SELECT DISTINCT e.id FROM ent_affectation a
                   JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
                   JOIN ent_classe c ON c.id = a.classe_id AND c.etablissement_id = a.etablissement_id
                  WHERE a.etablissement_id = $1 AND c.niveau_id = $2 AND e.status = 'actif'
                    AND a.date_debut <= ent_aujourdhui_etab($1, $3)
                    AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1, $3))
                  ORDER BY e.id"
            } else {
                "SELECT DISTINCT e.id FROM ent_affectation a
                   JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
                  WHERE a.etablissement_id = $1 AND a.groupe_id = $2 AND e.status = 'actif'
                    AND a.date_debut <= ent_aujourdhui_etab($1, $3)
                    AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1, $3))
                  ORDER BY e.id"
            })
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            v.extend(familles_de(conn, etab, eleves, maintenant).await?);
        }
        AudienceType::NonLecteurs | AudienceType::Correctif => {
            let origine = s.relance_de.ok_or_else(|| conflit("diffusion d'origine introuvable"))?;
            let lignes: Vec<(String, Option<Uuid>, Option<Uuid>, Option<Uuid>, String)> = sqlx::query_as(
                "SELECT role, compte_id, personne_id, eleve_id, canaux
                   FROM ent_ntf_diffusion_cible
                  WHERE etablissement_id = $1 AND diffusion_id = $2 AND ($3 OR lu_le IS NULL)
                    AND statut IN ('simule', 'envoye')",
            )
            .bind(etab)
            .bind(origine)
            .bind(s.audience == AudienceType::Correctif)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            // La situation est relue : une protection posée ou un lien clos depuis la première diffusion écarte la personne,
            // quel que soit l'enfant concerné ; un agent dont l'accès est fermé n'est plus relancé.
            let personnes: Vec<Uuid> = lignes.iter().filter(|l| l.0 != "personnel").filter_map(|l| l.2).collect();
            let eleves: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT eleve_id FROM ent_eleve_lien
                  WHERE etablissement_id = $1 AND personne_id = ANY($2) ORDER BY eleve_id",
            )
            .bind(etab)
            .bind(&personnes)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let agents: HashSet<Uuid> = if lignes.iter().any(|l| l.0 == "personnel") {
                personnels(conn, etab).await?.into_iter().filter_map(|c| c.compte_id).collect()
            } else {
                HashSet::new()
            };
            let proteges: std::collections::HashMap<Uuid, String> = if eleves.is_empty() {
                Default::default()
            } else {
                familles_de(conn, etab, eleves, maintenant)
                    .await?
                    .into_iter()
                    .filter_map(|c| Some((c.personne_id?, c.exclusion?)))
                    .collect()
            };
            for (role, compte, personne, eleve, canaux) in lignes {
                let famille = role != "personnel";
                if !famille && compte.is_none_or(|c| !agents.contains(&c)) {
                    continue;
                }
                let exclusion = personne.filter(|_| famille).and_then(|p| proteges.get(&p).cloned());
                v.push(CiblePrete {
                    vague: if famille { 2 } else { 1 },
                    role: if famille { "famille" } else { "personnel" },
                    compte_id: compte,
                    personne_id: personne,
                    eleve_id: eleve,
                    canaux: ["inapp", "push", "sms", "email"]
                        .into_iter()
                        .filter(|c| canaux.split(',').any(|x| x == *c))
                        .collect(),
                    exclusion,
                });
            }
        }
    }
    Ok(Resolue { cibles: v.into_iter().map(|c| restreindre(c, s)).collect() })
}

fn source_de(l: &Ligne) -> Result<Source, EntDbError> {
    let audience = match l.audience_type.as_str() {
        "etablissement" => AudienceType::Etablissement,
        "classe" => AudienceType::Classe,
        "niveau" => AudienceType::Niveau,
        "groupe" => AudienceType::Groupe,
        "correctif" => AudienceType::Correctif,
        _ => AudienceType::NonLecteurs,
    };
    Ok(Source {
        audience,
        reference: l.audience_ref,
        cible: Cible::depuis(&l.cible).ok_or_else(|| invalide("cible inconnue"))?,
        relance_de: l.relance_de,
        push: l.canal_push,
        email: l.canal_email,
        sms: l.canal_sms,
    })
}

struct Chiffres {
    personnes: i64,
    exclus: i64,
    non_joignables: i64,
    segments: i64,
    cout: i64,
    quatre_yeux: bool,
    empreinte: String,
}

fn chiffrer(l: &Ligne, s: &Source, r: &Resolue) -> Chiffres {
    let (ok, exclus, nj) = r.compte();
    let (par_sms, _) = segments(&texte_externe(&l.texte, l.texte_c0));
    let seg = r.sms() * par_sms as i64;
    Chiffres {
        personnes: ok,
        exclus,
        non_joignables: nj,
        segments: seg,
        cout: cout_millimes(seg),
        quatre_yeux: quatre_yeux_requis(s.audience, ok, seg),
        empreinte: empreinte(
            &l.texte,
            s.audience,
            s.reference.or(s.relance_de),
            s.cible,
            (s.push, s.email, s.sms),
            l.texte_c0,
            &r.cles(),
        ),
    }
}

/// Relance des non-lecteurs dont l'audience a diminué ou est restée la même depuis l'aperçu.
fn audience_reduite(s: &Source, c: &Chiffres, l: &Ligne) -> bool {
    matches!(s.audience, AudienceType::NonLecteurs | AudienceType::Correctif) && c.personnes <= i64::from(l.nb_personnes)
}

/// Contrôles bloquants communs à l'aperçu et à la confirmation.
fn bloquants_de(l: &Ligne, c: &Chiffres, s: &Source) -> Vec<&'static str> {
    let mut b = controler(&l.texte, l.texte_c0, s.push, s.email, s.sms).bloquants;
    if s.sms && segments(&texte_externe(&l.texte, l.texte_c0)).0 > SEGMENTS_SMS_MAX {
        b.push("sms_trop_long");
    }
    if c.personnes == 0 {
        b.push("aucun_destinataire");
    }
    b
}

// ───────────────────────────── Parcours de l'auteur ─────────────────────────────

impl PgEnt {
    /// Premier geste : calculer l'audience sous les droits de l'auteur, compter, contrôler, **sans rien envoyer**.
    pub async fn ntf_diffusion_apercu_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DemandeDiffusion,
    ) -> Result<DiffusionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let titre = d.titre.trim().to_string();
        if !(TITRE_MIN..=TITRE_MAX).contains(&titre.chars().count()) {
            return Err(invalide("le titre fait entre 3 et 120 caractères"));
        }
        let texte = d.texte.trim().to_string();
        let audience = match d.audience_type.as_str() {
            "etablissement" => AudienceType::Etablissement,
            "classe" => AudienceType::Classe,
            "niveau" => AudienceType::Niveau,
            "groupe" => AudienceType::Groupe,
            _ => return Err(invalide("audience inconnue")),
        };
        let cible = Cible::depuis(&d.cible).ok_or_else(|| invalide("cible inconnue"))?;
        let par_eleves = audience != AudienceType::Etablissement;
        if par_eleves && cible == Cible::Personnels {
            return Err(invalide("une classe, un niveau ou un groupe se joignent par leurs familles"));
        }
        if par_eleves != d.audience_ref.is_some() {
            return Err(invalide(if par_eleves {
                "choisissez une classe, un niveau ou un groupe"
            } else {
                "un établissement entier n'a pas de référence"
            }));
        }
        // Ces publics n'ont que des familles : « tous » est ramené à « familles » (aperçu exact).
        let cible = if par_eleves { Cible::Familles } else { cible };
        if !(d.canal_push || d.canal_email || d.canal_sms) && d.texte_c0 {
            return Err(invalide("déclarer le texte sans donnée sensible n'a de sens que pour un canal externe"));
        }
        let maintenant = Utc::now();
        let mut ligne = Ligne {
            public_avant: None,
            id: Uuid::new_v4(),
            titre,
            texte,
            audience_type: audience.code().into(),
            audience_ref: d.audience_ref,
            cible: cible.code().into(),
            canal_push: d.canal_push,
            canal_email: d.canal_email,
            canal_sms: d.canal_sms,
            texte_c0: d.texte_c0,
            statut: "apercu".into(),
            empreinte: String::new(),
            apercu_le: maintenant,
            nb_personnes: 0,
            nb_exclus: 0,
            nb_non_joignables: 0,
            nb_sms_segments: 0,
            cout_estime_millimes: 0,
            quatre_yeux: false,
            auteur: acteur,
            valide_par: None,
            annulable_jusqua: None,
            lancee_le: None,
            terminee_le: None,
            relance_de: None,
            cree_le: maintenant,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let s = source_de(&ligne)?;
        let r = resoudre(&mut tx, etab, &s, maintenant).await?;
        let c = chiffrer(&ligne, &s, &r);
        ligne.empreinte = c.empreinte.clone();
        ligne.nb_personnes = c.personnes as i32;
        ligne.nb_exclus = c.exclus as i32;
        ligne.nb_non_joignables = c.non_joignables as i32;
        ligne.nb_sms_segments = c.segments as i32;
        ligne.cout_estime_millimes = c.cout as i32;
        ligne.quatre_yeux = c.quatre_yeux;
        inserer(&mut tx, etab, &ligne).await?;
        tx.commit().await.map_err(db)?;
        let mut vue = ligne.vue();
        vue.bloquants = {
            let l = self.relire(etab, vue.id).await?;
            let s = source_de(&l)?;
            bloquants_de(&l, &c, &s)
        };
        Ok(vue)
    }

    async fn relire(&self, etab: Uuid, id: Uuid) -> Result<Ligne, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        l.ok_or_else(|| conflit("diffusion introuvable"))
    }

    /// Deuxième geste : l'auteur confirme **l'état exact** qu'il a vu (empreinte). Au-delà du seuil, un second responsable valide.
    pub async fn ntf_diffusion_confirmer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        empreinte_vue: &str,
        programmee_le: Option<DateTime<Utc>>,
    ) -> Result<DiffusionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let maintenant = Utc::now();
        // NTF-51 : départ à une date choisie, annulable jusque-là. Jamais avant le délai d'annulation ordinaire.
        let delai_ordinaire = maintenant + Duration::minutes(DELAI_ANNULATION_MINUTES);
        if programmee_le.is_some_and(|p| p < delai_ordinaire || p > maintenant + Duration::days(PROGRAMMATION_MAX_JOURS)) {
            return Err(invalide("choisissez une date entre dans dix minutes et dans trois mois"));
        }
        let depart = programmee_le.unwrap_or(delai_ordinaire);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_ntf_diffusion WHERE etablissement_id = $1 AND id = $2 AND statut = 'apercu' FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if l.is_none() {
            return Err(conflit("diffusion introuvable ou déjà confirmée"));
        }
        let ligne = charger(&mut tx, etab, id).await?.ok_or_else(|| conflit("diffusion introuvable"))?;
        if ligne.auteur != acteur {
            return Err(EntDbError::Forbidden);
        }
        if ligne.empreinte != empreinte_vue {
            return Err(conflit("l'aperçu a changé : relisez-le avant de confirmer"));
        }
        if maintenant > ligne.apercu_le + Duration::minutes(VALIDITE_APERCU_MINUTES) {
            return Err(conflit("aperçu périmé : recalculez-le"));
        }
        let s = source_de(&ligne)?;
        let r = resoudre(&mut tx, etab, &s, maintenant).await?;
        let c = chiffrer(&ligne, &s, &r);
        // Une relance ne peut que se réduire (des personnes lisent entre-temps) : elle reste confirmable, sur le compte du jour.
        let reduite = audience_reduite(&s, &c, &ligne);
        if c.empreinte != ligne.empreinte && !reduite {
            return Err(conflit("les destinataires ont changé : recalculez l'aperçu"));
        }
        if reduite && c.personnes == 0 {
            return Err(conflit("tout le monde a déjà lu ce message"));
        }
        if !bloquants_de(&ligne, &c, &s).is_empty() {
            return Err(invalide("le message ne peut pas partir en l'état : corrigez les points signalés"));
        }
        let (statut, delai) = if c.quatre_yeux {
            // La date choisie attend la validation.
            ("en_attente_validation", programmee_le)
        } else {
            ("en_delai", Some(depart))
        };
        sqlx::query(
            "UPDATE ent_ntf_diffusion SET statut = $3, confirme_le = $4, annulable_jusqua = $5, empreinte = $6,
                    nb_personnes = $7, nb_exclus = $8, nb_non_joignables = $9, nb_sms_segments = $10,
                    cout_estime_millimes = $11, quatre_yeux = $12, public_avant = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(statut)
        .bind(maintenant)
        .bind(delai)
        .bind(&c.empreinte)
        .bind(c.personnes as i32)
        .bind(c.exclus as i32)
        .bind(c.non_joignables as i32)
        .bind(c.segments as i32)
        .bind(c.cout as i32)
        .bind(c.quatre_yeux)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Les autres aperçus du même message (même auteur, titre et public), restés non confirmés, sont abandonnés :
        // sinon l'un d'eux pouvait partir ensuite, en double, à tout le monde. Une relance n'est pas concernée.
        if ligne.relance_de.is_none() {
            sqlx::query(
                "UPDATE ent_ntf_diffusion SET statut = 'annulee', clos_par = $3, clos_le = $4
                  WHERE etablissement_id = $1 AND id <> $2 AND auteur = $3 AND statut = 'apercu' AND relance_de IS NULL
                    AND lower(titre) = lower($5) AND audience_type = $6 AND audience_ref IS NOT DISTINCT FROM $7 AND cible = $8",
            )
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .bind(maintenant)
            .bind(&ligne.titre)
            .bind(&ligne.audience_type)
            .bind(ligne.audience_ref)
            .bind(&ligne.cible)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let vue = charger(&mut tx, etab, id).await?.ok_or_else(|| conflit("diffusion introuvable"))?.vue();
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Quatre yeux : un second responsable, jamais l'auteur, valide ; le délai d'annulation court à partir de là.
    pub async fn ntf_diffusion_valider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DiffusionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffusionValider).await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ligne = sqlx::query_as::<_, Ligne>(&format!(
            "SELECT {COLONNES} FROM ent_ntf_diffusion
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'en_attente_validation' FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(conflit("aucune diffusion en attente de validation"))?;
        if ligne.auteur == acteur {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_ntf_diffusion SET statut = 'en_delai', valide_par = $3, valide_le = $4,
                    annulable_jusqua = GREATEST(annulable_jusqua, $5)
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(maintenant)
        .bind(maintenant + Duration::minutes(DELAI_ANNULATION_MINUTES))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let vue = charger(&mut tx, etab, id).await?.ok_or_else(|| conflit("diffusion introuvable"))?.vue();
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Annuler avant le départ (attente de validation ou délai) : l'auteur ou un valideur ; aucune trace chez les destinataires.
    pub async fn ntf_diffusion_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DiffusionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let valideur = self
            .a_action_etablissement(etab, acteur, role, Action::NotificationsDiffusionValider)
            .await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ligne = sqlx::query_as::<_, Ligne>(&format!(
            "SELECT {COLONNES} FROM ent_ntf_diffusion
              WHERE etablissement_id = $1 AND id = $2 AND statut IN ('apercu', 'en_attente_validation', 'en_delai')
              FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(conflit("cette diffusion ne peut plus être annulée"))?;
        if ligne.auteur != acteur && !valideur {
            return Err(EntDbError::Forbidden);
        }
        // Tant que l'exécution n'a pas eu lieu (la ligne est verrouillée), rien n'est parti : on annule encore, même si le
        // planificateur a pris du retard sur les dix minutes.
        sqlx::query(
            "UPDATE ent_ntf_diffusion SET statut = 'annulee', clos_par = $3, clos_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let vue = charger(&mut tx, etab, id).await?.ok_or_else(|| conflit("diffusion introuvable"))?.vue();
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Arrêter une diffusion en cours : les remises non transmises sont annulées, celles déjà parties restent.
    pub async fn ntf_diffusion_arreter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DiffusionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let valideur = self
            .a_action_etablissement(etab, acteur, role, Action::NotificationsDiffusionValider)
            .await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ligne = sqlx::query_as::<_, Ligne>(&format!(
            "SELECT {COLONNES} FROM ent_ntf_diffusion
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'en_cours' FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(conflit("cette diffusion n'est pas en cours"))?;
        if ligne.auteur != acteur && !valideur {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_ntf_diffusion_cible SET statut = 'annule'
              WHERE etablissement_id = $1 AND diffusion_id = $2 AND statut = 'a_envoyer'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_ntf_diffusion SET statut = 'suspendue', clos_par = $3, clos_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let vue = charger(&mut tx, etab, id).await?.ok_or_else(|| conflit("diffusion introuvable"))?.vue();
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Relancer les seuls non-lecteurs : **nouvelle diffusion liée**, nouvel aperçu, nouvelle confirmation.
    pub async fn ntf_diffusion_relancer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DiffusionVue, EntDbError> {
        self.preparer_suite(etab, acteur, role, id, None).await
    }

    /// NTF-52 : correctif d'un message parti, adressé aux seules personnes qui l'ont reçu. Revient « à confirmer ».
    pub async fn ntf_diffusion_corriger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        texte: &str,
    ) -> Result<DiffusionVue, EntDbError> {
        let texte = texte.trim();
        if !(3..=TEXTE_MAX).contains(&texte.chars().count()) {
            return Err(invalide("le texte du correctif fait entre 3 et 2 000 caractères"));
        }
        self.preparer_suite(etab, acteur, role, id, Some(texte.to_string())).await
    }

    async fn preparer_suite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        correctif: Option<String>,
    ) -> Result<DiffusionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let valideur = self
            .a_action_etablissement(etab, acteur, role, Action::NotificationsDiffusionValider)
            .await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Deux préparations simultanées (double clic, deux onglets) ne doivent pas donner deux relances à confirmer :
        // la diffusion d'origine est verrouillée avant de chercher une relance déjà en cours.
        sqlx::query("SELECT 1 FROM ent_ntf_diffusion WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let origine = charger(&mut tx, etab, id).await?.ok_or(conflit("diffusion introuvable"))?;
        let audience = if correctif.is_some() { AudienceType::Correctif } else { AudienceType::NonLecteurs };
        // Un envoi arrêté en cours de route se corrige aussi ; il ne se relance pas.
        if origine.statut != "terminee" && !(correctif.is_some() && origine.statut == "suspendue") {
            return Err(conflit("on relance ou corrige une diffusion partie"));
        }
        if origine.auteur != acteur && !valideur {
            return Err(EntDbError::Forbidden);
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ntf_diffusion
                             WHERE etablissement_id = $1 AND relance_de = $2 AND audience_type = $4
                               AND (statut IN ('en_attente_validation', 'en_delai', 'en_cours')
                                    OR (statut = 'apercu' AND apercu_le > $3)))",
        )
        .bind(etab)
        .bind(id)
        // Un aperçu périmé ne se confirme plus : il ne bloque pas une nouvelle relance.
        .bind(maintenant - Duration::minutes(VALIDITE_APERCU_MINUTES))
        .bind(audience.code())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("une relance ou un correctif est déjà en préparation"));
        }
        let prefixe = if correctif.is_some() { "Correctif" } else { "Relance" };
        let mut titre = format!("{prefixe} : {}", origine.titre);
        titre.truncate(titre.char_indices().nth(TITRE_MAX).map_or(titre.len(), |(i, _)| i));
        let mut ligne = Ligne {
            public_avant: None,
            id: Uuid::new_v4(),
            titre,
            // Un correctif porte son propre texte, classé comme donnée sensible tant qu'il n'est pas redéclaré.
            texte_c0: origine.texte_c0 && correctif.is_none(),
            texte: correctif.clone().unwrap_or_else(|| origine.texte.clone()),
            audience_type: audience.code().into(),
            audience_ref: None,
            cible: origine.cible.clone(),
            canal_push: origine.canal_push,
            canal_email: origine.canal_email,
            canal_sms: origine.canal_sms,
            statut: "apercu".into(),
            empreinte: String::new(),
            apercu_le: maintenant,
            nb_personnes: 0,
            nb_exclus: 0,
            nb_non_joignables: 0,
            nb_sms_segments: 0,
            cout_estime_millimes: 0,
            quatre_yeux: false,
            auteur: acteur,
            valide_par: None,
            annulable_jusqua: None,
            lancee_le: None,
            terminee_le: None,
            relance_de: Some(id),
            cree_le: maintenant,
        };
        let s = source_de(&ligne)?;
        let r = resoudre(&mut tx, etab, &s, maintenant).await?;
        let c = chiffrer(&ligne, &s, &r);
        if c.personnes == 0 {
            return Err(conflit(if correctif.is_some() { "personne n'a reçu ce message" } else { "tout le monde a déjà lu ce message" }));
        }
        ligne.empreinte = c.empreinte.clone();
        ligne.nb_personnes = c.personnes as i32;
        ligne.nb_exclus = c.exclus as i32;
        ligne.nb_non_joignables = c.non_joignables as i32;
        ligne.nb_sms_segments = c.segments as i32;
        ligne.cout_estime_millimes = c.cout as i32;
        ligne.quatre_yeux = c.quatre_yeux;
        inserer(&mut tx, etab, &ligne).await?;
        let mut vue = ligne.vue();
        vue.bloquants = bloquants_de(&charger(&mut tx, etab, vue.id).await?.ok_or(conflit("diffusion introuvable"))?, &c, &s);
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───────────────────── Suivi ─────────────────────

    /// Diffusions de l'établissement (les siennes ; toutes pour qui valide), les plus récentes d'abord.
    pub async fn ntf_diffusion_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DiffusionVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let tout = self
            .a_action_etablissement(etab, acteur, role, Action::NotificationsDiffusionValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes = sqlx::query_as::<_, Ligne>(&format!(
            "SELECT {COLONNES} FROM ent_ntf_diffusion
              WHERE etablissement_id = $1 AND ($3 OR auteur = $2)
              ORDER BY cree_le DESC LIMIT 50"
        ))
        .bind(etab)
        .bind(acteur)
        .bind(tout)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| {
                let mut vue = l.vue();
                vue.peut_valider = tout && vue.statut == "en_attente_validation" && vue.auteur != acteur;
                vue
            })
            .collect())
    }

    /// Suivi : transmis, lus, non lus, exclus. Jamais d'adresse ni de numéro, ni de nom.
    pub async fn ntf_diffusion_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Option<SuiviDiffusion>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsDiffuser).await?;
        let tout = self
            .a_action_etablissement(etab, acteur, role, Action::NotificationsDiffusionValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let Some(l) = charger(&mut tx, etab, id).await? else {
            return Ok(None);
        };
        if l.auteur != acteur && !tout {
            return Ok(None);
        }
        let (transmis, lus, exclus, nj): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE statut IN ('simule', 'envoye')),
                    count(*) FILTER (WHERE statut IN ('simule', 'envoye') AND lu_le IS NOT NULL),
                    count(*) FILTER (WHERE statut = 'exclu'),
                    count(*) FILTER (WHERE statut = 'non_joignable')
               FROM ent_ntf_diffusion_cible WHERE etablissement_id = $1 AND diffusion_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let relancable = l.statut == "terminee" && transmis > lus;
        Ok(Some(SuiviDiffusion {
            diffusion: Some(l.vue()),
            transmis,
            lus,
            non_lus: transmis - lus,
            exclus,
            non_joignables: nj,
            relancable,
        }))
    }

    /// Le rapport d'un envoi à tort : les remises exactes et les ouvertures. Réservé à qui pilote les envois ; chaque
    /// lecture est inscrite au journal des accès ; les dossiers protégés restent tus.
    pub async fn ntf_diffusion_rapport_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Option<RapportEnvoi>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::NotificationsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let Some(l) = charger(&mut tx, etab, id).await? else {
            return Ok(None);
        };
        let lancee_le: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT lancee_le FROM ent_ntf_diffusion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        type Cible = (
            String,
            String,
            Option<Uuid>,
            Option<String>,
            String,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
        );
        let cibles: Vec<Cible> = sqlx::query_as(
            "SELECT COALESCE(
                      (SELECT p.prenom || ' ' || p.nom FROM ent_personne p
                        WHERE p.etablissement_id = c.etablissement_id AND p.id = c.personne_id),
                      (SELECT u.display_name FROM ent_user u WHERE u.id = c.compte_id),
                      'Personne effacée'),
                    c.role, c.eleve_id,
                    (SELECT e.prenom || ' ' || e.nom FROM ent_eleve e
                      WHERE e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id),
                    c.canaux, c.envoye_le, c.lu_le
               FROM ent_ntf_diffusion_cible c
              WHERE c.etablissement_id = $1 AND c.diffusion_id = $2 AND c.statut IN ('simule', 'envoye')
              ORDER BY 1, c.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let eleves: Vec<Uuid> = cibles.iter().filter_map(|x| x.2).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &eleves)
            .await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            None,
            "notifications",
            "rapport_envoi",
            "Rapport d'un envoi (destinataires et ouvertures) consulté",
        )
        .await?;
        Ok(Some(RapportEnvoi {
            titre: l.titre.clone(),
            texte: l.texte.clone(),
            lancee_le,
            etabli_le: Utc::now(),
            lignes: cibles
                .into_iter()
                .map(|(destinataire, role, eleve_id, eleve, canaux, envoye_le, ouvert_le)| {
                    let cache = eleve_id.is_some_and(|e| caches.contains(&e));
                    LigneRapport {
                        destinataire: if cache {
                            "Dossier protégé : voir la direction".into()
                        } else {
                            destinataire
                        },
                        role,
                        eleve: eleve.filter(|_| !cache),
                        canaux,
                        envoye_le,
                        ouvert_le,
                    }
                })
                .collect(),
        }))
    }

    // ───────────────────── Côté destinataire ─────────────────────

    /// Les diffusions que j'ai reçues (les plus récentes d'abord). Seule la session est exigée : chacun lit les siennes.
    pub async fn ntf_diffusions_recues(&self, etab: Uuid, compte: Uuid) -> Result<Vec<DiffusionRecue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v: Vec<(Uuid, String, String, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT d.id, d.titre, d.texte, c.envoye_le, c.lu_le
               FROM ent_ntf_diffusion_cible c
               JOIN ent_ntf_diffusion d ON d.etablissement_id = c.etablissement_id AND d.id = c.diffusion_id
              WHERE c.etablissement_id = $1 AND c.compte_id = $2 AND c.statut IN ('simule', 'envoye')
                AND d.statut IN ('en_cours', 'terminee')
              ORDER BY d.lancee_le DESC NULLS LAST LIMIT 50",
        )
        .bind(etab)
        .bind(compte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v
            .into_iter()
            .map(|(diffusion_id, titre, texte, recue_le, lu_le)| DiffusionRecue { diffusion_id, titre, texte, recue_le, lu_le })
            .collect())
    }

    /// Marquer lue. Un message et ses relances portent le même texte : lire l'un vaut pour tous, sinon une personne qui a lu
    /// la relance resterait « non lue » sur l'original et serait relancée encore. `None` : aucune diffusion de ce nom pour moi.
    pub async fn ntf_diffusion_lire(&self, etab: Uuid, compte: Uuid, id: Uuid) -> Result<Option<bool>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let fait = sqlx::query(
            "WITH RECURSIVE moi AS (
                 SELECT diffusion_id FROM ent_ntf_diffusion_cible
                  WHERE etablissement_id = $1 AND diffusion_id = $2 AND compte_id = $3 AND statut IN ('simule', 'envoye')
             ), liees AS (
                 SELECT diffusion_id AS id FROM moi
                 UNION
                 SELECT v.id FROM liees l
                   JOIN ent_ntf_diffusion d ON d.etablissement_id = $1 AND (d.id = l.id OR d.relance_de = l.id)
                  CROSS JOIN LATERAL (VALUES (d.id), (d.relance_de)) AS v(id)
                  WHERE v.id IS NOT NULL
             )
             UPDATE ent_ntf_diffusion_cible SET lu_le = now()
              WHERE etablissement_id = $1 AND diffusion_id IN (SELECT id FROM liees) AND compte_id = $3 AND lu_le IS NULL
                AND statut IN ('simule', 'envoye')",
        )
        .bind(etab)
        .bind(id)
        .bind(compte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let existe: bool = if fait > 0 {
            true
        } else {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_ntf_diffusion_cible WHERE etablissement_id = $1 AND diffusion_id = $2
                                   AND compte_id = $3 AND statut IN ('simule', 'envoye'))",
            )
            .bind(etab)
            .bind(id)
            .bind(compte)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        };
        tx.commit().await.map_err(db)?;
        Ok(if fait > 0 {
            Some(true)
        } else if existe {
            Some(false)
        } else {
            None
        })
    }
}

async fn inserer(conn: &mut PgConnection, etab: Uuid, l: &Ligne) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_ntf_diffusion
            (id, etablissement_id, titre, texte, audience_type, audience_ref, cible, canal_push, canal_email, canal_sms,
             texte_c0, statut, empreinte, apercu_le, nb_personnes, nb_exclus, nb_non_joignables, nb_sms_segments,
             cout_estime_millimes, quatre_yeux, auteur, relance_de)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'apercu',$12,$13,$14,$15,$16,$17,$18,$19,$20,$21)",
    )
    .bind(l.id)
    .bind(etab)
    .bind(&l.titre)
    .bind(&l.texte)
    .bind(&l.audience_type)
    .bind(l.audience_ref)
    .bind(&l.cible)
    .bind(l.canal_push)
    .bind(l.canal_email)
    .bind(l.canal_sms)
    .bind(l.texte_c0)
    .bind(&l.empreinte)
    .bind(l.apercu_le)
    .bind(l.nb_personnes)
    .bind(l.nb_exclus)
    .bind(l.nb_non_joignables)
    .bind(l.nb_sms_segments)
    .bind(l.cout_estime_millimes)
    .bind(l.quatre_yeux)
    .bind(l.auteur)
    .bind(l.relance_de)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

// ───────────────────────────── Exécution (planificateur) ─────────────────────────────

/// Bilan d'un passage du planificateur.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BilanDiffusions {
    pub executees: u32,
    /// Audience changée de plus de 5 % pendant le délai : retour à l'aperçu, nouvelle confirmation demandée (NTF-51).
    pub a_reconfirmer: u32,
}

/// Exécute les diffusions dont le délai d'annulation est écoulé : audience recalculée à cet instant, une ligne par
/// personne, puis `terminee`. Remise simulée tant qu'aucun fournisseur n'est branché.
pub(crate) async fn executer_dues(
    pool: &PgPool,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<BilanDiffusions, EntDbError> {
    let mut bilan = BilanDiffusions::default();
    let mut tx = TenantTx::begin(pool, etab).await.map_err(db)?;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_ntf_diffusion
          WHERE etablissement_id = $1 AND statut = 'en_delai' AND annulable_jusqua <= $2
          ORDER BY annulable_jusqua, id LIMIT 20 FOR UPDATE SKIP LOCKED",
    )
    .bind(etab)
    .bind(maintenant)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    for id in ids {
        let Some(l) = charger(&mut tx, etab, id).await? else { continue };
        // CN-77 : un message programmé dont l'auteur n'a plus accès à l'établissement ne part pas tout seul.
        let auteur_present: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership
                             WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'
                               AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1, $3)))",
        )
        .bind(etab)
        .bind(l.auteur)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !auteur_present {
            sqlx::query("UPDATE ent_ntf_diffusion SET statut = 'suspendue', clos_le = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            continue;
        }
        let s = source_de(&l)?;
        let r = resoudre(&mut tx, etab, &s, maintenant).await?;
        let c = chiffrer(&l, &s, &r);
        let ecart = (c.personnes - i64::from(l.nb_personnes)).abs() * 100;
        let change = c.personnes == 0 || ecart > 5 * i64::from(l.nb_personnes.max(1));
        // Le seuil « quatre yeux » franchi pendant le délai sans validation : retour à l'aperçu aussi.
        let a_valider = c.quatre_yeux && l.valide_par.is_none();
        // Une relance qui se réduit part à ceux qui restent (à personne si tous ont lu) : rien à reconfirmer.
        if (change && !audience_reduite(&s, &c, &l)) || a_valider {
            // Trop de changements depuis l'aperçu confirmé : on ne part pas sur une audience que personne n'a vue.
            sqlx::query(
                "UPDATE ent_ntf_diffusion
                    SET statut = 'apercu', empreinte = $3, apercu_le = $4, nb_personnes = $5, nb_exclus = $6,
                        nb_non_joignables = $7, nb_sms_segments = $8, cout_estime_millimes = $9, quatre_yeux = $10,
                        annulable_jusqua = NULL, confirme_le = NULL, valide_par = NULL, valide_le = NULL,
                        public_avant = $11
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(&c.empreinte)
            // Un envoi programmé revient à un moment que personne ne choisit : son auteur a une semaine pour le
            // confirmer. La confirmation recompte toujours les destinataires.
            .bind(maintenant + Duration::days(JOURS_POUR_RECONFIRMER))
            .bind(c.personnes as i32)
            .bind(c.exclus as i32)
            .bind(c.non_joignables as i32)
            .bind(c.segments as i32)
            .bind(c.cout as i32)
            .bind(c.quatre_yeux)
            .bind(l.nb_personnes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let raison = if change {
                format!("{} destinataire(s) au lieu de {}", c.personnes, l.nb_personnes)
            } else {
                format!("{} destinataire(s), une deuxième personne doit maintenant valider", c.personnes)
            };
            let corps = format!(
                "« {} » n'est pas parti : {raison}. Confirmez-le ou annulez-le : {}/web/messages-a-tous",
                l.titre,
                crate::inscriptions_reactions::base_publique().trim_end_matches('/')
            );
            crate::notifications::notifier_personne(
                &mut tx,
                crate::notifications::EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: l.auteur,
                    kind: "diffusion_non_partie",
                    titre: "Un envoi attend votre confirmation",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("diffusion_non_partie:{id}:{}", maintenant.timestamp()),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                Uuid::new_v4(),
                maintenant,
            )
            .await?;
            bilan.a_reconfirmer += 1;
            continue;
        }
        sqlx::query(
            "UPDATE ent_ntf_diffusion SET statut = 'en_cours', lancee_le = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let statut_remise = if REMISE_SIMULEE { "simule" } else { "a_envoyer" };
        for cible in &r.cibles {
            let statut = match Resolue::statut(cible) {
                "simule" => statut_remise,
                autre => autre,
            };
            sqlx::query(
                "INSERT INTO ent_ntf_diffusion_cible
                    (id, etablissement_id, diffusion_id, role, compte_id, personne_id, eleve_id, statut, exclusion_code,
                     canaux, envoye_le)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
                 ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(cible.role)
            .bind(cible.compte_id)
            .bind(cible.personne_id)
            .bind(cible.eleve_id)
            .bind(statut)
            .bind(cible.exclusion.as_deref())
            .bind(cible.canaux.join(","))
            .bind(if statut == "simule" { Some(maintenant) } else { None })
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_ntf_diffusion
                SET statut = $3, terminee_le = $4, nb_personnes = $5, nb_exclus = $6, nb_non_joignables = $7
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(if REMISE_SIMULEE { "terminee" } else { "en_cours" })
        .bind(if REMISE_SIMULEE { Some(maintenant) } else { None })
        .bind(c.personnes as i32)
        .bind(c.exclus as i32)
        .bind(c.non_joignables as i32)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        bilan.executees += 1;
    }
    tx.commit().await.map_err(db)?;
    Ok(bilan)
}
