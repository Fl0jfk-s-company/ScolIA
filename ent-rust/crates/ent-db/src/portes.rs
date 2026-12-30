//! Socle 28, lots MS2 et MS3 : portes de la mise en service, prérequis, étapes, essai de l'avis d'absence, modules et régimes.
//!
//! * Ce que le système sait vérifier est **recalculé** à chaque lecture ; la base ne garde que les attestations et les dérogations.
//! * Une porte ne s'ouvre qu'avec tous ses prérequis (R-MSE1) ; un prérequis légal n'admet aucune dérogation (R-MSE2).
//! * Fermer ou ouvrir n'efface rien (R-MSE35) ; chaque changement écrit le journal dans sa transaction (R-MSE36).
//! * Une porte ou un module sans ligne est ouvert : la livraison ne ferme aucun établissement déjà en service.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_mail::OutgoingMail;
use ent_types::mise_en_service::*;
use sqlx::PgConnection;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Ce qui ferme ou restreint l'accès, relu au plus toutes les dix secondes par établissement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ouverture {
    pub import_ferme: bool,
    pub personnels_ferme: bool,
    pub familles_ferme: bool,
    pub modules_fermes: Vec<String>,
    /// Modules qui ne sont pas en usage réel : `(code, régime)`.
    pub regimes: Vec<(String, String)>,
    /// Contrat suspendu : lecture seule pour tous.
    pub suspendu: bool,
    /// Sauvegarde restaurée, effacements pas encore refaits (R-RG22), ou impossible de le savoir : fermé à tous, direction comprise.
    pub rejeu_attendu: bool,
}

impl Ouverture {
    /// Ce profil peut-il entrer ? La direction, le secrétariat et l'administrateur préparent, portes fermées comprises.
    pub fn admet(&self, role: Role) -> bool {
        match role {
            _ if self.rejeu_attendu => false,
            Role::Admin | Role::Direction | Role::Administratif => true,
            Role::Parent | Role::Eleve => !self.familles_ferme,
            _ => !self.personnels_ferme,
        }
    }
}

const REFUS_REJEU: &str =
    "une sauvegarde a été restaurée : les suppressions déjà faites doivent d'abord être refaites par la plateforme";
const REFUS_JOURNAL: &str =
    "le journal des suppressions, gardé hors de la base, n'est pas lisible : prévenez la plateforme";
/// Code rendu à l'écran d'accueil quand l'ENT attend un rejeu.
pub const REJEU_ATTENDU: &str = "rejeu_attendu";

const TTL: Duration = Duration::from_secs(10);
type Cache = Mutex<HashMap<Uuid, (Instant, Arc<Ouverture>)>>;
static CACHE: LazyLock<Cache> = LazyLock::new(Cache::default);

fn oublier(etab: Uuid) {
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&etab);
}

pub(crate) async fn journal_mes(
    conn: &mut PgConnection,
    etab: Uuid,
    par: Option<Uuid>,
    objet: &str,
    resume: &str,
) -> Result<(), EntDbError> {
    let court: String = resume.chars().take(600).collect();
    sqlx::query("INSERT INTO mes_journal (id, etablissement_id, objet, resume, par) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(objet)
        .bind(court)
        .bind(par)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn vrai(conn: &mut PgConnection, etab: Uuid, sql: &'static str) -> Result<bool, EntDbError> {
    sqlx::query_scalar(sql)
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

/// Comptes du personnel : `(ouverts, activés)`. Activé : le compte a été utilisé ou porte une passkey.
pub(crate) const COMPTE_ACTIVE: &str = "(NOT u.activation_attendue
    OR EXISTS (SELECT 1 FROM ent_passkey_credential k WHERE k.user_id = u.id)
    OR EXISTS (SELECT 1 FROM ent_session s WHERE s.user_id = u.id))";

pub(crate) async fn reglage(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglageMiseEnService, EntDbError> {
    let l: Option<(Option<Uuid>, Option<Uuid>, i16, bool, i16, i16, i16)> = sqlx::query_as(
        "SELECT referent_numerique, referent_support, seuil_personnels, relances_auto, invitations_jours, relance_premiere_jours, relance_seconde_jours FROM mes_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(
        l.map_or_else(ReglageMiseEnService::default, |(a, b, c, d, e, f, g)| {
            ReglageMiseEnService {
                referent_numerique: a,
                referent_support: b,
                seuil_personnels: c,
                relances_auto: d,
                invitations_jours: e,
                relance_premiere_jours: f,
                relance_seconde_jours: g,
            }
        }),
    )
}

/// Constat d'une étape que le système vérifie seul.
fn sql_etape(code: &str) -> &'static str {
    match code {
        "identite" => "SELECT EXISTS (SELECT 1 FROM ent_etablissement_profil WHERE etablissement_id = $1 AND uai IS NOT NULL)",
        "annee" => "SELECT EXISTS (SELECT 1 FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante)",
        "classes" => "SELECT EXISTS (SELECT 1 FROM ent_classe c JOIN ent_annee_scolaire a ON a.etablissement_id = c.etablissement_id AND a.id = c.annee_id WHERE c.etablissement_id = $1 AND a.courante)",
        "personnels" => "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND role = 'prof')",
        "eleves" => "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif')",
        "emploi_du_temps" => "SELECT EXISTS (SELECT 1 FROM ent_edt_creneau WHERE etablissement_id = $1)",
        _ => "SELECT EXISTS (SELECT 1 FROM rgp_gouvernance WHERE etablissement_id = $1 AND dpo_nom IS NOT NULL)",
    }
}

/// Constat du système pour un prérequis : rempli ou non, et ce qu'il a vu.
async fn constat(
    conn: &mut PgConnection,
    etab: Uuid,
    code: &str,
    r: &ReglageMiseEnService,
) -> Result<(bool, Option<String>), EntDbError> {
    let sql = match code {
        "dpo_designe" => "SELECT EXISTS (SELECT 1 FROM rgp_gouvernance WHERE etablissement_id = $1 AND dpo_nom IS NOT NULL)",
        "aipd_validee" => "SELECT EXISTS (SELECT 1 FROM rgp_aipd WHERE etablissement_id = $1 AND etat = 'validee')",
        "durees_validees" => {
            "SELECT EXISTS (SELECT 1 FROM cons_regle WHERE etablissement_id = $1 AND etat = 'validee')
                AND NOT EXISTS (SELECT 1 FROM cons_regle WHERE etablissement_id = $1 AND etat = 'proposee')"
        }
        "mentions_publiees" => {
            "SELECT EXISTS (SELECT 1 FROM rgp_mention WHERE etablissement_id = $1 AND public = 'familles')"
        }
        "sous_traitance" => {
            "SELECT EXISTS (SELECT 1 FROM plt_etablissement_contrat WHERE etablissement_id = $1 AND sous_traitance_etat = 'signe')"
        }
        "annee_prete" => {
            "SELECT EXISTS (SELECT 1 FROM ent_classe c JOIN ent_annee_scolaire a
                                ON a.etablissement_id = c.etablissement_id AND a.id = c.annee_id
                             WHERE c.etablissement_id = $1 AND a.courante)"
        }
        "avis_absence_teste" => {
            "SELECT EXISTS (SELECT 1 FROM mes_test_avis WHERE etablissement_id = $1 AND resultat = 'recu'
                               AND recu_le > now() - interval '90 days')"
        }
        "restauration" => {
            "SELECT $1::uuid IS NOT NULL AND EXISTS (SELECT 1 FROM plt_exercice_pra WHERE nature = 'restauration' AND reussi
                                                        AND fait_le > ent_aujourdhui_etab($1) - interval '12 months')"
        }
        "personnels_ouverts" => {
            "SELECT NOT EXISTS (SELECT 1 FROM mes_porte WHERE etablissement_id = $1 AND porte = 'ouvert_personnels'
                                   AND etat = 'fermee')"
        }
        "referent_support" => return Ok((r.referent_support.is_some(), None)),
        "personnels_actives" => {
            let (n, actifs): (i64, i64) = sqlx::query_as(&format!(
                "SELECT count(*), count(*) FILTER (WHERE {COMPTE_ACTIVE})
                   FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                  WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND ent_acces_ouvert(u.id, $1)"
            ))
            .bind(etab)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            let part = if n == 0 { 0 } else { actifs * 100 / n };
            return Ok((
                n > 0 && part >= i64::from(r.seuil_personnels),
                Some(format!("{actifs} sur {n} ({part} %), {} % demandés", r.seuil_personnels)),
            ));
        }
        _ => return Ok((false, None)),
    };
    Ok((vrai(conn, etab, sql).await?, None))
}

struct Declaration {
    etat: String,
    reference: Option<String>,
    par: Option<String>,
    le: DateTime<Utc>,
}

async fn declarations(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<HashMap<String, Declaration>, EntDbError> {
    let l: Vec<(String, String, Option<String>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT p.prerequis_code, p.etat, p.reference, coalesce(nullif(btrim(u.display_name), ''), u.email), p.le
           FROM mes_prerequis_etat p LEFT JOIN ent_user u ON u.id = p.par WHERE p.etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(c, etat, reference, par, le)| {
            (
                c,
                Declaration {
                    etat,
                    reference,
                    par,
                    le,
                },
            )
        })
        .collect())
}

async fn prerequis_de(
    conn: &mut PgConnection,
    etab: Uuid,
    porte: &str,
    r: &ReglageMiseEnService,
    decl: &HashMap<String, Declaration>,
) -> Result<Vec<PrerequisVue>, EntDbError> {
    let mut v = Vec::new();
    for x in PREREQUIS.iter().filter(|x| x.porte == porte) {
        let (ok, constat) = match x.mode {
            ModePrerequis::Verifie | ModePrerequis::VerifieOuAtteste => {
                constat(conn, etab, x.code, r).await?
            }
            // Un exercice de restauration consigné par l'exploitation vaut pour tous les établissements.
            ModePrerequis::Operateur if x.code == "restauration" => {
                constat(conn, etab, x.code, r).await?
            }
            _ => (false, None),
        };
        let d = decl.get(x.code).filter(|_| !ok);
        v.push(PrerequisVue {
            code: x.code.into(),
            libelle: x.libelle.into(),
            aide: x.aide.into(),
            etat: if ok {
                "verifie"
            } else {
                d.map_or("manquant", |d| d.etat.as_str())
            }
            .into(),
            mode: match x.mode {
                ModePrerequis::Verifie => "verifie",
                ModePrerequis::VerifieOuAtteste => "verifie_ou_atteste",
                ModePrerequis::Atteste => "atteste",
                ModePrerequis::Operateur => "operateur",
            }
            .into(),
            legal: x.legal,
            lien: x.lien.map(Into::into),
            detail: d.and_then(|d| d.reference.clone()).or(constat),
            par: d.map(|d| d.par.clone().unwrap_or_else(|| "La plateforme".into())),
            le: d.map(|d| d.le),
        });
    }
    Ok(v)
}

fn remplis(v: &[PrerequisVue]) -> bool {
    v.iter().all(|p| p.etat != "manquant")
}

fn porte_connue(code: &str) -> Result<(), EntDbError> {
    if PORTES.iter().any(|(c, _, _)| *c == code) {
        Ok(())
    } else {
        Err(refus("porte inconnue"))
    }
}

fn motif_net(m: Option<&str>) -> Option<String> {
    let t = m
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    ((3..=500).contains(&t.chars().count()) && !t.contains('\0')).then_some(t)
}

impl PgEnt {
    /// État d'ouverture, gardé dix secondes. Une panne de lecture n'ouvre rien : l'erreur remonte.
    pub async fn ouverture(&self, etab: Uuid) -> Result<Arc<Ouverture>, EntDbError> {
        if let Some((t, o)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&etab) {
            if t.elapsed() < TTL {
                return Ok(o.clone());
            }
        }
        let rejeu_attendu = self.rejeu_non_verifie(etab) || self.rejeu_attendu(Some(etab)).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let portes: Vec<String> = sqlx::query_scalar(
            "SELECT porte FROM mes_porte WHERE etablissement_id = $1 AND etat = 'fermee'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let modules: Vec<(String, bool, String)> =
            sqlx::query_as("SELECT module_code, actif, regime FROM mes_module WHERE etablissement_id = $1 ORDER BY module_code")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let suspendu: Option<bool> =
            sqlx::query_scalar("SELECT etat IN ('suspendu', 'termine') FROM plt_etablissement_contrat WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let f = |p: &str| portes.iter().any(|x| x == p);
        let o = Arc::new(Ouverture {
            import_ferme: rejeu_attendu || f(DONNEES_REELLES),
            personnels_ferme: f(OUVERT_PERSONNELS),
            familles_ferme: f(OUVERT_FAMILLES),
            modules_fermes: modules
                .iter()
                .filter(|m| !m.1)
                .map(|m| m.0.clone())
                .collect(),
            regimes: modules
                .into_iter()
                .filter(|m| m.2 != "officiel")
                .map(|m| (m.0, m.2))
                .collect(),
            suspendu: suspendu.unwrap_or(false),
            rejeu_attendu,
        });
        CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(etab, (Instant::now(), o.clone()));
        Ok(o)
    }

    /// Ce que l'écran doit savoir : modules fermés et régimes ; porte fermée pour cette personne, avec sa date visée.
    pub async fn ouverture_vue(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<(EtatModules, Option<(&'static str, Option<NaiveDate>)>), EntDbError> {
        let o = self.ouverture(etab).await?;
        let etat = EtatModules {
            fermes: o.modules_fermes.clone(),
            regimes: o
                .regimes
                .iter()
                .map(|(code, regime)| RegimeModule {
                    code: code.clone(),
                    regime: regime.clone(),
                })
                .collect(),
            lecture_seule: o.suspendu,
        };
        let role = Role::parse(role).unwrap_or(Role::Parent);
        if o.admet(role) {
            return Ok((etat, None));
        }
        if o.rejeu_attendu {
            return Ok((etat, Some((REJEU_ATTENDU, None))));
        }
        let porte = if matches!(role, Role::Parent | Role::Eleve) {
            OUVERT_FAMILLES
        } else {
            OUVERT_PERSONNELS
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let le: Option<Option<NaiveDate>> = sqlx::query_scalar(
            "SELECT prevue_le FROM mes_porte WHERE etablissement_id = $1 AND porte = $2",
        )
        .bind(etab)
        .bind(porte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok((etat, Some((porte, le.flatten()))))
    }

    pub async fn mise_en_service(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<MiseEnServiceVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceLire)
            .await?;
        let peut_gerer = self
            .a_action_etablissement(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        let peut_ouvrir = self
            .a_action_etablissement(etab, acteur, role, Action::MiseEnServiceOuvrirPorte)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = reglage(&mut tx, etab).await?;
        let decl = declarations(&mut tx, etab).await?;
        type P = (
            String,
            String,
            Option<NaiveDate>,
            Option<String>,
            Option<DateTime<Utc>>,
            Option<String>,
        );
        let lignes: Vec<P> = sqlx::query_as(
            "SELECT p.porte, p.etat, p.prevue_le, p.motif, p.change_le, coalesce(nullif(btrim(u.display_name), ''), u.email)
               FROM mes_porte p LEFT JOIN ent_user u ON u.id = p.change_par WHERE p.etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut portes = Vec::new();
        for (code, titre, effet) in PORTES {
            let prerequis = prerequis_de(&mut tx, etab, code, &r, &decl).await?;
            let l = lignes.iter().find(|l| l.0 == code);
            portes.push(PorteVue {
                code: code.into(),
                titre: titre.into(),
                effet: effet.into(),
                ouverte: l.is_none_or(|l| l.1 == "ouverte"),
                prete: remplis(&prerequis),
                prevue_le: l.and_then(|l| l.2),
                motif: l.and_then(|l| l.3.clone()),
                change_le: l.and_then(|l| l.4),
                change_par: l.and_then(|l| l.5.clone()),
                prerequis,
            });
        }
        let cochees: Vec<String> =
            sqlx::query_scalar("SELECT etape_code FROM mes_etape WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let mut etapes = Vec::new();
        for (code, titre, description, lien, automatique) in ETAPES {
            let faite = if *automatique {
                vrai(&mut tx, etab, sql_etape(code)).await?
            } else {
                cochees.iter().any(|c| c == code)
            };
            etapes.push(EtapeVue {
                code: (*code).into(),
                titre: (*titre).into(),
                description: (*description).into(),
                lien: (*lien).into(),
                faite,
                automatique: *automatique,
            });
        }
        let dernier_test: Option<(Uuid, String, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT t.id, t.resultat, t.envoye_le, coalesce(nullif(btrim(u.display_name), ''), u.email)
               FROM mes_test_avis t JOIN ent_user u ON u.id = t.par
              WHERE t.etablissement_id = $1 ORDER BY t.envoye_le DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let referents: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT u.id, coalesce(nullif(btrim(u.display_name), ''), u.email) AS nom
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND ent_acces_ouvert(u.id, $1)
              ORDER BY lower(coalesce(nullif(btrim(u.display_name), ''), u.email)), u.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(MiseEnServiceVue {
            portes,
            etapes,
            reglage: r,
            dernier_test: dernier_test.map(|(id, resultat, envoye_le, par)| TestAvis {
                id,
                resultat,
                envoye_le,
                par,
            }),
            referents_possibles: referents
                .into_iter()
                .map(|(id, nom)| PersonneChoix { id, nom })
                .collect(),
            peut_gerer,
            peut_ouvrir,
        })
    }

    /// Ouvre une porte dont tous les prérequis sont remplis, ou la ferme avec un motif.
    pub async fn porte_changer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        porte: &str,
        b: &ChangerPorte,
    ) -> Result<(), EntDbError> {
        porte_connue(porte)?;
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceOuvrirPorte)
            .await?;
        let motif = motif_net(b.motif.as_deref());
        if b.ouvrir && porte == DONNEES_REELLES {
            // R-RG22 : pas de donnée réelle sans un journal des effacements lisible, ni sur une base restaurée non rejouée.
            match self.rejeu_verifier(etab).await {
                Ok(false) => {}
                Ok(true) => return Err(conflit(REFUS_REJEU)),
                Err(e) => {
                    tracing::error!(etablissement = %etab, erreur = %e, "journal des effacements non vérifié");
                    return Err(conflit(REFUS_JOURNAL));
                }
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.ouvrir {
            let fini: Option<bool> =
                sqlx::query_scalar("SELECT etat = 'termine' FROM plt_etablissement_contrat WHERE etablissement_id = $1")
                    .bind(etab)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            if fini == Some(true) {
                return Err(conflit("le contrat est terminé : l'ENT ne se rouvre pas"));
            }
            let r = reglage(&mut tx, etab).await?;
            let decl = declarations(&mut tx, etab).await?;
            if !remplis(&prerequis_de(&mut tx, etab, porte, &r, &decl).await?) {
                return Err(conflit("il manque des prérequis : la porte reste fermée"));
            }
        } else if motif.is_none() {
            return Err(refus("dites en une phrase pourquoi vous fermez"));
        }
        let n = sqlx::query(
            "INSERT INTO mes_porte (etablissement_id, porte, etat, motif, change_par, change_le) VALUES ($1,$2,$3,$4,$5,now())
             ON CONFLICT (etablissement_id, porte) DO UPDATE
                SET etat = $3, motif = $4, change_par = $5, change_le = now(), modifie_le = now()
              WHERE mes_porte.etat <> $3",
        )
        .bind(etab)
        .bind(porte)
        .bind(if b.ouvrir { "ouverte" } else { "fermee" })
        .bind(&motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(if b.ouvrir {
                "déjà ouverte"
            } else {
                "déjà fermée"
            }));
        }
        let titre = titre_porte(porte);
        let resume = if b.ouvrir {
            format!("Porte « {titre} » ouverte")
        } else {
            format!(
                "Porte « {titre} » fermée : {}",
                motif.as_deref().unwrap_or_default()
            )
        };
        journal_mes(&mut tx, etab, Some(acteur), "porte", &resume).await?;
        tx.commit().await.map_err(db)?;
        oublier(etab);
        Ok(())
    }

    /// Date visée : une information du calendrier, sans effet automatique.
    pub async fn porte_planifier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        porte: &str,
        le: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        porte_connue(porte)?;
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Une porte sans ligne est ouverte : planifier ne la ferme pas.
        sqlx::query(
            "INSERT INTO mes_porte (etablissement_id, porte, etat, prevue_le) VALUES ($1,$2,'ouverte',$3)
             ON CONFLICT (etablissement_id, porte) DO UPDATE SET prevue_le = $3, modifie_le = now()",
        )
        .bind(etab)
        .bind(porte)
        .bind(le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let quand = le.map_or("retirée".to_string(), |d| {
            format!("fixée au {}", d.format("%d/%m/%Y"))
        });
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "porte",
            &format!("Date visée pour « {} » {quand}", titre_porte(porte)),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Atteste un prérequis avec la référence de sa preuve, y déroge (non légal, droit d'ouvrir), ou retire la déclaration.
    pub async fn prerequis_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        b: &AttesterPrerequis,
    ) -> Result<(), EntDbError> {
        let x = prerequis(code).ok_or(refus("prérequis inconnu"))?;
        let action = if b.deroger {
            Action::MiseEnServiceOuvrirPorte
        } else {
            Action::MiseEnServiceGerer
        };
        self.exiger_action_etab(etab, acteur, role, action).await?;
        if x.mode == ModePrerequis::Operateur {
            return Err(refus("ce point est attesté par la plateforme"));
        }
        if b.rempli && b.deroger && x.legal {
            return Err(refus(
                "c'est une obligation légale : aucune dérogation n'est possible",
            ));
        }
        if b.rempli && !b.deroger && x.mode == ModePrerequis::Verifie {
            return Err(refus(
                "ce point est vérifié par le système : corrigez-le dans son écran",
            ));
        }
        let reference = motif_net(b.reference.as_deref());
        if b.rempli && reference.is_none() {
            return Err(refus(if b.deroger {
                "dites en une phrase pourquoi vous passez outre"
            } else {
                "indiquez la preuve : date, nom du document, personne"
            }));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.prerequis_ecrire(&mut tx, etab, Some(acteur), x, b, reference.as_deref())
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn prerequis_ecrire(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        par: Option<Uuid>,
        x: &Prerequis,
        b: &AttesterPrerequis,
        reference: Option<&str>,
    ) -> Result<(), EntDbError> {
        let resume = if !b.rempli {
            sqlx::query("DELETE FROM mes_prerequis_etat WHERE etablissement_id = $1 AND prerequis_code = $2")
                .bind(etab)
                .bind(x.code)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            format!("Déclaration retirée : {}", x.libelle)
        } else {
            sqlx::query(
                "INSERT INTO mes_prerequis_etat (etablissement_id, prerequis_code, etat, reference, par) VALUES ($1,$2,$3,$4,$5)
                 ON CONFLICT (etablissement_id, prerequis_code) DO UPDATE SET etat = $3, reference = $4, par = $5, le = now()",
            )
            .bind(etab)
            .bind(x.code)
            .bind(if b.deroger { "deroge" } else { "atteste" })
            .bind(reference)
            .bind(par)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            let quoi = if b.deroger { "Dérogation" } else { "Attesté" };
            format!("{quoi} : {} ({})", x.libelle, reference.unwrap_or_default())
        };
        journal_mes(conn, etab, par, "prerequis", &resume).await
    }

    /// Mesures d'hébergement attestées par l'opérateur (console de la plateforme, jamais une route).
    pub async fn plateforme_attester(
        &self,
        etab: Uuid,
        code: &str,
        reference: &str,
    ) -> Result<(), EntDbError> {
        let x = prerequis(code)
            .filter(|x| x.mode == ModePrerequis::Operateur)
            .ok_or(refus("prérequis de plateforme inconnu"))?;
        let r = motif_net(Some(reference)).ok_or(refus("indiquez la preuve"))?;
        let b = AttesterPrerequis {
            rempli: true,
            ..Default::default()
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.prerequis_ecrire(&mut tx, etab, None, x, &b, Some(&r))
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn etape_cocher(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        faite: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        let Some(e) = ETAPES.iter().find(|e| e.0 == code) else {
            return Err(refus("étape inconnue"));
        };
        if e.4 {
            return Err(refus("cette étape se coche seule quand elle est faite"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if faite {
            sqlx::query("INSERT INTO mes_etape (etablissement_id, etape_code, faite_par) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
                .bind(etab)
                .bind(code)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("DELETE FROM mes_etape WHERE etablissement_id = $1 AND etape_code = $2")
                .bind(etab)
                .bind(code)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let mot = if faite { "faite" } else { "à refaire" };
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "etape",
            &format!("Étape « {} » {mot}", e.1),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn mise_en_service_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &ReglageMiseEnService,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        if !(0..=100).contains(&b.seuil_personnels) {
            return Err(refus("la part va de 0 à 100 %"));
        }
        if b.invitations_jours != 0 && !(15..=365).contains(&b.invitations_jours) {
            return Err(refus(
                "une invitation se ferme après 15 à 365 jours, ou jamais",
            ));
        }
        if !(1..=30).contains(&b.relance_premiere_jours)
            || b.relance_seconde_jours <= b.relance_premiere_jours
            || b.relance_seconde_jours > 60
        {
            return Err(refus("la première relance part 1 à 30 jours après l'invitation, la seconde plus tard et au plus 60 jours après"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for r in [b.referent_numerique, b.referent_support]
            .into_iter()
            .flatten()
        {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                                   AND role NOT IN ('parent', 'eleve')) AND ent_acces_ouvert($2, $1)",
            )
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus("choisissez une personne de l'établissement"));
            }
        }
        sqlx::query(
            "INSERT INTO mes_reglage (etablissement_id, referent_numerique, referent_support, seuil_personnels, relances_auto, modifie_par, invitations_jours, relance_premiere_jours, relance_seconde_jours)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
             ON CONFLICT (etablissement_id) DO UPDATE SET referent_numerique = $2, referent_support = $3, seuil_personnels = $4,
                 relances_auto = $5, modifie_par = $6, invitations_jours = $7,
                 relance_premiere_jours = $8, relance_seconde_jours = $9, modifie_le = now()",
        )
        .bind(etab)
        .bind(b.referent_numerique)
        .bind(b.referent_support)
        .bind(b.seuil_personnels)
        .bind(b.relances_auto)
        .bind(acteur)
        .bind(b.invitations_jours)
        .bind(b.relance_premiere_jours)
        .bind(b.relance_seconde_jours)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let oui = if b.relances_auto { "oui" } else { "non" };
        let fin = match b.invitations_jours {
            0 => "jamais fermées".to_string(),
            j => format!("fermées après {j} jours"),
        };
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "reglage",
            &format!("Référents et seuils enregistrés ({} % des personnels, relances automatiques : {oui}, invitations {fin})", b.seuil_personnels),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Envoie un avis d'absence d'essai à l'adresse de la personne connectée, par le même chemin que les vrais avis. Elle confirme
    /// ensuite l'avoir reçu : « parti » ne vaut pas « reçu ».
    pub async fn test_avis_envoyer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<TestAvis, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (adresse, nom, recents): (String, String, i64) = sqlx::query_as(
            "SELECT u.email, coalesce(nullif(btrim(u.display_name), ''), u.email),
                    (SELECT count(*) FROM mes_test_avis WHERE etablissement_id = $1 AND envoye_le > now() - interval '1 hour')
               FROM ent_user u WHERE u.id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recents >= 5 {
            return Err(conflit("cinq essais dans l'heure : attendez un peu"));
        }
        tx.commit().await.map_err(db)?;
        let parti = self.mailer().is_ready()
            && self
                .mailer()
                .send(OutgoingMail {
                    to: adresse,
                    subject: "Essai : avis d'absence".into(),
                    body_text: "Bonjour,\n\nCeci est un essai de l'avis d'absence envoyé aux familles. Aucun élève n'est concerné.\n\nSi vous lisez ce message, revenez dans « Mise en service » et cliquez sur « Je l'ai reçu ».\n".into(),
                    attachments: vec![],
                })
                .await
                .is_ok_and(|r| self.envoi_reussi(&r));
        let (id, resultat) = (Uuid::new_v4(), if parti { "envoye" } else { "echec" });
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (envoye_le,): (DateTime<Utc>,) = sqlx::query_as(
            "INSERT INTO mes_test_avis (id, etablissement_id, par, resultat) VALUES ($1,$2,$3,$4) RETURNING envoye_le",
        )
        .bind(id)
        .bind(etab)
        .bind(acteur)
        .bind(resultat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mot = if parti {
            "parti, réception à confirmer"
        } else {
            "non parti"
        };
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "test_avis",
            &format!("Avis d'absence d'essai {mot}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TestAvis {
            id,
            resultat: resultat.into(),
            envoye_le,
            par: nom,
        })
    }

    /// Seule la personne qui a reçu l'essai peut dire qu'elle l'a reçu.
    pub async fn test_avis_confirmer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        recu: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE mes_test_avis SET resultat = CASE WHEN $4 THEN 'recu' ELSE 'echec' END, recu_le = CASE WHEN $4 THEN now() END
              WHERE etablissement_id = $1 AND id = $2 AND par = $3 AND resultat = 'envoye'",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(recu)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        let mot = if recu { "reçu" } else { "jamais arrivé" };
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "test_avis",
            &format!("Avis d'absence d'essai {mot}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn mise_en_service_journal(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneJournalMes>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::MiseEnServiceLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(DateTime<Utc>, Option<String>, String)> = sqlx::query_as(
            "SELECT j.le, coalesce(nullif(btrim(u.display_name), ''), u.email), j.resume
               FROM mes_journal j LEFT JOIN ent_user u ON u.id = j.par
              WHERE j.etablissement_id = $1 ORDER BY j.le DESC, j.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(le, par, resume)| LigneJournalMes {
                le,
                par: par.unwrap_or_else(|| "Automatique ou plateforme".into()),
                resume,
            })
            .collect())
    }

    // ── Modules (MS3) ───────────────────────────────────────────────────────────────────────────────────────────────

    pub async fn modules_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ModuleVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ModulesActiver)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, bool, String, bool, DateTime<Utc>, String, bool)> = sqlx::query_as(
            "SELECT m.module_code, m.actif, m.regime, m.essai, m.modifie_le, coalesce(nullif(btrim(u.display_name), ''), u.email),
                    m.avise_familles
               FROM mes_module m JOIN ent_user u ON u.id = m.modifie_par WHERE m.etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Ce que chaque module attend encore : seulement ce que le système constate seul.
        let mut manquent: Vec<(&str, &str)> = Vec::new();
        for (code, titre, _, _, _) in ETAPES.iter().filter(|e| e.4) {
            if !vrai(&mut tx, etab, sql_etape(code)).await? {
                manquent.push((code, titre));
            }
        }
        Ok(MODULES
            .iter()
            .map(|m| {
                let x = l.iter().find(|x| x.0 == m.code);
                ModuleVue {
                    code: m.code.into(),
                    titre: m.titre.into(),
                    description: m.description.into(),
                    fermable: m.fermable,
                    actif: x.is_none_or(|x| x.1),
                    regime: x.map_or("officiel", |x| x.2.as_str()).into(),
                    essai: x.is_some_and(|x| x.3),
                    avise_familles: (m.code == MODULE_QUI_AVISE).then(|| x.is_some_and(|x| x.6)),
                    modifie_le: x.map(|x| x.4),
                    modifie_par: x.map(|x| x.5.clone()),
                    a_preparer: etapes_du_module(m.code)
                        .iter()
                        .filter_map(|e| {
                            manquent
                                .iter()
                                .find(|(c, _)| c == e)
                                .map(|(_, t)| (*t).to_string())
                        })
                        .collect(),
                }
            })
            .collect())
    }

    /// Ferme, rouvre ou change le régime. Fermé : lecture seule, rien n'est effacé.
    pub async fn module_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        b: &ReglerModule,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ModulesActiver)
            .await?;
        let m = module(code).ok_or(refus("module inconnu"))?;
        let Some((_, regime)) = REGIMES.iter().find(|(c, _)| *c == b.regime) else {
            return Err(refus("régime inconnu"));
        };
        if !b.actif && !m.fermable {
            return Err(refus("ce module fait partie du cœur : il ne se ferme pas"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO mes_module (etablissement_id, module_code, actif, regime, essai, modifie_par, avise_familles) VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id, module_code) DO UPDATE
                SET actif = $3, regime = $4, essai = $5, modifie_par = $6, avise_familles = $7, modifie_le = now()",
        )
        .bind(etab)
        .bind(m.code)
        .bind(b.actif)
        .bind(&b.regime)
        .bind(b.essai)
        .bind(acteur)
        .bind(b.avise_familles && m.code == MODULE_QUI_AVISE)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let etat = if b.actif {
            "ouvert"
        } else {
            "fermé (lecture seule)"
        };
        let essai = if b.essai { ", en essai" } else { "" };
        let avis = match (
            m.code == MODULE_QUI_AVISE && b.regime != "officiel",
            b.avise_familles,
        ) {
            (true, true) => ", ScolIA prévient les familles",
            (true, false) => ", l'outil officiel prévient les familles",
            _ => "",
        };
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "module",
            &format!(
                "Module « {} » {etat}, {}{essai}{avis}",
                m.titre,
                regime.to_lowercase()
            ),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        oublier(etab);
        // La liste des traitements change : l'analyse d'impact en vigueur est à revoir (27).
        if let Err(e) = self.reviser_aipd_si_change(etab).await {
            tracing::warn!(error = %e, "module réglé, analyse d'impact non réexaminée");
        }
        Ok(())
    }
}

/// Appelé par la console après un changement de contrat fait dans un autre processus : sans effet au-delà de dix secondes.
pub(crate) fn ouverture_changee(etab: Uuid) {
    oublier(etab);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_porte_fermee_laisse_entrer_ceux_qui_preparent() {
        let o = Ouverture {
            personnels_ferme: true,
            familles_ferme: true,
            ..Default::default()
        };
        for r in [Role::Admin, Role::Direction, Role::Administratif] {
            assert!(o.admet(r));
        }
        for r in [
            Role::Prof,
            Role::Cpe,
            Role::Compta,
            Role::Personnel,
            Role::Parent,
            Role::Eleve,
        ] {
            assert!(!o.admet(r), "{r:?}");
        }
        let o = Ouverture {
            familles_ferme: true,
            ..Default::default()
        };
        assert!(o.admet(Role::Prof) && !o.admet(Role::Parent));
        assert!(Ouverture::default().admet(Role::Eleve));
    }

    #[test]
    fn un_motif_vide_ou_trop_long_est_refuse() {
        assert_eq!(
            motif_net(Some("  courrier   du 3 mai ")).as_deref(),
            Some("courrier du 3 mai")
        );
        assert!(motif_net(Some("  ")).is_none() && motif_net(None).is_none());
        assert!(motif_net(Some(&"x".repeat(501))).is_none());
    }
}
