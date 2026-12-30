//! Socle 34 santé, lot S2b : famille appelée, « merci de rappeler l'infirmerie », remise contrôlée, absence des
//! séances restantes, élève majeur, interne (`34_SANTE.md` §10.3, §14.3 ; SAN-140 à 147 ; R-S12, R-S13, R-S16, R-S18 ;
//! CS-01, CS-04, CS-35). Migration 6411.
//!
//! Principes :
//! - **N-1 seulement**, infirmier ou remplaçante du cercle (`sante.registre.saisir`), sur un élève **présent** à
//!   l'infirmerie (mouvement arrivé, sans issue, non annulé).
//! - **La règle de remise n'est jamais réécrite ici** : chaque personne passe par la fonction unique du socle 4
//!   (`personne_peut_prendre_l_eleve_tx` → `ent_internat_remise` : titulaire, personne autorisée, tiers autorisé ;
//!   interdiction toujours prioritaire, chaîne de fusions comprise ; interdiction sans personne identifiée = refus).
//!   Une personne interdite n'est **jamais proposée** ; si elle se présente, la remise est refusée, tracée, et la
//!   consigne est « appeler la direction » (CS-01, R-S18).
//! - **Confidentiel** (R-S12, R-S50) : aucun appel, aucun rappel, aucune information de la famille.
//! - **Élève majeur** (R-S13) : la famille n'est appelée, rappelée ou informée qu'avec son accord, consigné ; il peut
//!   partir seul sur décision de l'infirmière. Un mineur ne part jamais seul.
//! - **Interne** : remise à l'internat seulement s'il y est attendu ce soir (attendu calculé du socle 41).
//! - **Absence des séances restantes** (SAN-145, R-S16) : la remise publie une situation « sortie anticipée » à
//!   l'appel (absent prévenu, sans motif de santé visible) ; la situation « à l'infirmerie » se termine.
//! - **Aucun motif, aucun texte libre** ; chaque lecture est tracée avant d'être servie (R-S8).

use chrono::{DateTime, NaiveDate, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ntf::catalogue::{PASSAGE_INFIRMERIE, RAPPELER_INFIRMERIE};
use crate::ntf::contrat::ValeurParam;
use crate::ntf::service::{aviser, DemandeAvis, RefusAvis};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::refus;
use crate::sante_s2::{
    brut, exiger_n1, heure_effective, maintenant, mouvement, regles, terminer_situation,
    MouvementVue, FUSEAU,
};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Résultats d'un appel à la famille (le rappel demandé a sa propre route).
pub const RESULTATS_APPEL: [&str; 4] = ["joint", "messagerie", "sans_reponse", "numero_errone"];
/// Modes de remise.
pub const MODES_REMISE: [&str; 4] = ["famille", "transport_famille", "majeur_seul", "internat"];
pub const PREUVES: [&str; 2] = ["signature_tablette", "remis_a"];
/// Causes d'une présentation refusée.
pub const CAUSES_REFUS: [&str; 4] = ["interdite", "non_autorisee", "inconnue", "piece_absente"];

pub const CONSIGNE_DIRECTION: &str =
    "Ne remettez pas l'élève. Gardez-le à l'infirmerie et appelez la direction.";
const REFUS_CONFIDENTIEL: &str = "Passage confidentiel : la famille n'est ni appelée ni informée.";
const REFUS_MAJEUR: &str =
    "Élève majeur : sa famille n'est prévenue qu'avec son accord, à consigner.";
/// Contre-revue S2b (constat 3) : la règle de santé des familles n'adresse aucun avis aux parents d'un majeur.
const REFUS_AVIS_MAJEUR: &str =
    "Élève majeur : aucun avis automatique n'atteint sa famille. Avec son accord, appelez-la \
                                 et consignez l'appel.";
const REFUS_PRESENT: &str = "L'élève doit être présent à l'infirmerie (arrivé, sans issue).";

pub mod types {
    pub const ELEVE_REMIS: &str = "sante.eleve_remis";
    pub const REMISE_REFUSEE: &str = "sante.remise_refusee";
    pub const FAMILLE_APPELEE: &str = "sante.famille_appelee";
}

// ── Entrées ───────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct AppelFamille {
    pub personne_id: Uuid,
    pub resultat: String,
    #[serde(default)]
    pub appele_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub accord_majeur: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AccordMajeur {
    #[serde(default)]
    pub accord_majeur: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Presentation {
    #[serde(default)]
    pub personne_id: Option<Uuid>,
    pub cause: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Remise {
    pub mode: String,
    #[serde(default)]
    pub personne_id: Option<Uuid>,
    #[serde(default)]
    pub piece_controlee: bool,
    #[serde(default)]
    pub preuve: Option<String>,
    #[serde(default)]
    pub remis_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub accord_majeur: bool,
}

// ── Vues ──────────────────────────────────────────────────────────────────────────────────────────────────

/// Une personne à appeler ou à qui remettre l'élève : jamais une personne interdite.
#[derive(Debug, Clone, Serialize)]
pub struct Joignable {
    pub personne_id: Uuid,
    pub nom: String,
    pub relation: String,
    pub titulaire: bool,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
    /// Autorisée aujourd'hui à prendre l'élève (règle unique du socle 4).
    pub peut_recuperer: bool,
}

/// Consigne rouge : nom seulement, aucun motif.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PersonneInterdite {
    pub personne_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AppelVue {
    pub personne_id: Option<Uuid>,
    pub resultat: String,
    pub appele_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RemiseVue {
    pub mode: String,
    pub personne_id: Option<Uuid>,
    pub piece_controlee: bool,
    pub preuve: Option<String>,
    pub remis_le: DateTime<Utc>,
}

/// Écran « famille et remise » d'un élève présent à l'infirmerie.
#[derive(Debug, Clone, Serialize)]
pub struct FamilleVue {
    pub mouvement_id: Uuid,
    pub eleve_id: Uuid,
    pub majeur: bool,
    pub interne_ce_soir: bool,
    pub confidentiel: bool,
    pub joignables: Vec<Joignable>,
    pub interdites: Vec<PersonneInterdite>,
    /// Une interdiction sans personne identifiée est en vigueur : aucune remise accompagnée sans la direction.
    pub interdiction_non_nominative: bool,
    pub appels: Vec<AppelVue>,
    pub rappel_demande: bool,
    pub presentations_refusees: i64,
    pub remise: Option<RemiseVue>,
    pub consigne: Option<&'static str>,
}

/// Ce qui suit une présentation refusée.
#[derive(Debug, Clone, Serialize)]
pub struct PresentationRefusee {
    pub id: Uuid,
    pub consigne: &'static str,
}

// ── Règles pures ──────────────────────────────────────────────────────────────────────────────────────────

pub mod regles_remise {
    use super::*;

    /// Issue du mouvement selon le mode de remise.
    pub fn issue_de(mode: &str) -> &'static str {
        match mode {
            "internat" => "internat",
            "transport_famille" => "transport_famille",
            _ => "domicile",
        }
    }

    /// Cohérence d'une remise avant tout accès à la base : personne, pièce et preuve pour une remise accompagnée ;
    /// rien de tout cela pour un départ seul ou à l'internat.
    pub fn verifier(r: &Remise) -> Result<(), &'static str> {
        if !MODES_REMISE.contains(&r.mode.as_str()) {
            return Err("Mode de remise inconnu.");
        }
        let accompagne = matches!(r.mode.as_str(), "famille" | "transport_famille");
        if accompagne {
            if r.personne_id.is_none() {
                return Err("Choisissez la personne qui prend l'élève.");
            }
            if !r.piece_controlee {
                return Err("Contrôlez la pièce d'identité avant la remise.");
            }
            match r.preuve.as_deref() {
                Some(p) if PREUVES.contains(&p) => {}
                _ => return Err("Faites signer sur la tablette, ou cochez « remis à »."),
            }
        } else if r.personne_id.is_some() || r.preuve.is_some() || r.piece_controlee {
            return Err("Un départ seul ou à l'internat ne porte ni personne ni signature.");
        }
        Ok(())
    }
}

// ── Accès à la base ───────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct Etat {
    confidentiel: bool,
    majeur: bool,
    interne: bool,
    jour: NaiveDate,
}

/// Confidentialité du mouvement, majorité et internat de l'élève, jour local.
async fn etat(
    conn: &mut PgConnection,
    etab: Uuid,
    mouvement_id: Uuid,
    eleve_id: Uuid,
) -> Result<Etat, EntDbError> {
    sqlx::query_as(
        "SELECT m.confidentiel,
                COALESCE(ent_internat_eleve_majeur($1, $3, ent_aujourdhui_etab($1)), false) AS majeur,
                EXISTS (SELECT 1 FROM ent_internat_attendu_calcule($1, ent_aujourdhui_etab($1)) a
                         WHERE a.eleve_id = $3) AS interne,
                ent_aujourdhui_etab($1) AS jour
           FROM ent_san_mouvement m WHERE m.etablissement_id = $1 AND m.id = $2",
    )
    .bind(etab)
    .bind(mouvement_id)
    .bind(eleve_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Personnes visées par une interdiction de remise, de visite ou de contact (nom seulement), et interdiction sans
/// personne identifiée. Même lecture que la liste de remise de l'internat.
pub(crate) async fn interdictions(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    jour: NaiveDate,
) -> Result<(Vec<PersonneInterdite>, bool), EntDbError> {
    let noms: Vec<PersonneInterdite> = sqlx::query_as(
        "SELECT DISTINCT p.id AS personne_id, btrim(COALESCE(p.prenom || ' ', '') || p.nom) AS nom
           FROM ent_eleve_interdiction i
           JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL
            AND i.objet && ARRAY['remise', 'visite', 'contact_eleve']::text[]
            AND (i.au IS NULL OR i.au >= $3)
          ORDER BY 2, 1",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let sans_cible: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_interdiction i WHERE i.etablissement_id = $1 AND i.eleve_id = $2
                          AND i.levee_le IS NULL AND i.objet && ARRAY['remise', 'visite', 'contact_eleve']::text[]
                          AND (i.au IS NULL OR i.au >= $3) AND i.personne_id IS NULL)",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok((noms, sans_cible))
}

/// La personne existe dans l'établissement (sinon introuvable, sans violer de clé étrangère).
async fn personne_existe(
    conn: &mut PgConnection,
    etab: Uuid,
    personne_id: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab)
    .bind(personne_id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(crate::sante_s1::introuvable())
    }
}

/// Contre-revue S2b (constat 2) : personnes qu'on n'appelle pas (interdiction de communication), comme le moteur de
/// notifications, chaîne de fusions comprise. « Ne pas solliciter » (réserve de la personne) ne retire pas un
/// titulaire de l'appel d'un enfant malade : défaut prudent documenté.
async fn a_ne_pas_appeler(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT x.id FROM ent_eleve_interdiction i
           JOIN ent_personne x ON x.etablissement_id = i.etablissement_id
                              AND (x.id = i.personne_id OR x.fusionnee_dans = i.personne_id)
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL
            AND 'communication' = ANY (i.objet)
            AND i.du <= $3 AND (i.au IS NULL OR i.au >= $3)
         UNION
         -- Interdiction posée sur un simple nom, tant que la direction n'a pas confirmé le lien (D25, 7032).
         SELECT l.personne_id FROM ent_eleve_lien l
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.personne_id IS NOT NULL
            AND EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) x
                         WHERE 'communication' = ANY (x.objet))",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    mouvement_id: Uuid,
    eleve_id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Infirmerie,
        aggregate_id: mouvement_id,
        eleve_id: Some(eleve_id),
        // Aucun motif, aucun nom : l'identifiant du mouvement seulement.
        payload: serde_json::json!({ "mouvement_id": mouvement_id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

fn refus_avis(e: RefusAvis) -> EntDbError {
    match e {
        RefusAvis::SujetGele => refus(
            RefusMetier::Conflit,
            "Élève décédé : aucun avis n'est émis.",
        ),
        RefusAvis::DiffusionCoupee => refus(
            RefusMetier::Conflit,
            "Élève sorti de l'établissement : les avis à sa famille sont arrêtés.",
        ),
        RefusAvis::NatureDesactivee => refus(
            RefusMetier::Conflit,
            "L'établissement a désactivé cet avis.",
        ),
        RefusAvis::Base(e) => db(e),
        _ => refus(
            RefusMetier::Invalide,
            "Avis refusé par le moteur de notifications.",
        ),
    }
}

impl PgEnt {
    /// Mouvement verrouillé d'un élève présent (arrivé, sans issue, non annulé), avec son état.
    async fn s2b_present(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
    ) -> Result<(crate::sante_s2::Brut, Etat), EntDbError> {
        self.s2_soignant(conn, etab, acteur, role).await?;
        exiger_n1(conn, etab).await?;
        let b = brut(conn, etab, mouvement_id).await?;
        if b.annule_le.is_some() || b.issue.is_some() || b.arrivee_le.is_none() {
            return Err(refus(RefusMetier::Conflit, REFUS_PRESENT));
        }
        let e = etat(conn, etab, mouvement_id, b.eleve_id).await?;
        Ok((b, e))
    }

    /// Joignables dans l'ordre (titulaires de l'autorité parentale, puis contacts d'urgence validés), **sans aucune
    /// personne interdite**, avec « peut récupérer » lu par la règle unique du socle 4.
    pub(crate) async fn s2b_joignables(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
        interdites: &[PersonneInterdite],
    ) -> Result<Vec<Joignable>, EntDbError> {
        let responsables = self.responsables_bruts(etab, eleve_id).await?;
        let contacts = self.contacts_bruts(etab, eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let muets = a_ne_pas_appeler(&mut tx, etab, eleve_id, jour).await?;
        let mut out: Vec<Joignable> = Vec::new();
        let candidats = responsables
            .into_iter()
            .filter(|r| r.actif && r.autorite_parentale)
            .map(|r| (r.personne, r.lien, true))
            .chain(
                contacts
                    .into_iter()
                    .filter(|c| c.statut == "valide")
                    .map(|c| (c.personne, c.relation, false)),
            );
        for (p, relation, titulaire) in candidats {
            if out.iter().any(|j| j.personne_id == p.id)
                || interdites.iter().any(|i| i.personne_id == p.id)
                || muets.contains(&p.id)
            {
                continue;
            }
            if crate::internat_sorties::personne_interdite_tx(&mut tx, etab, eleve_id, p.id, jour)
                .await?
            {
                continue;
            }
            let peut = crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
                &mut tx, etab, eleve_id, p.id, jour,
            )
            .await?;
            out.push(Joignable {
                personne_id: p.id,
                nom: p.libelle(),
                relation,
                titulaire,
                telephone: p.telephone,
                telephone_2: p.telephone_2,
                peut_recuperer: peut,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Écran « famille et remise » (SAN-140, 143) : joignables dans l'ordre, interdictions en rouge (nom seulement),
    /// journal des appels, remise éventuelle. Lecture tracée avant d'être servie.
    pub async fn sante_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
    ) -> Result<FamilleVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        exiger_n1(&mut tx, etab).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.annule_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "Mouvement annulé."));
        }
        let e = etat(&mut tx, etab, mouvement_id, b.eleve_id).await?;
        let (interdites, sans_cible) = interdictions(&mut tx, etab, b.eleve_id, e.jour).await?;
        let appels: Vec<AppelVue> = sqlx::query_as(
            "SELECT personne_id, resultat, appele_le FROM ent_san_appel_famille
              WHERE etablissement_id = $1 AND mouvement_id = $2 ORDER BY appele_le, saisi_le, id",
        )
        .bind(etab)
        .bind(mouvement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let remise: Option<RemiseVue> = sqlx::query_as(
            "SELECT mode, personne_id, piece_controlee, preuve, remis_le FROM ent_san_remise
              WHERE etablissement_id = $1 AND mouvement_id = $2",
        )
        .bind(etab)
        .bind(mouvement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let refusees: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_presentation_refusee WHERE etablissement_id = $1 AND mouvement_id = $2",
        )
        .bind(etab)
        .bind(mouvement_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let joignables = self
            .s2b_joignables(etab, b.eleve_id, e.jour, &interdites)
            .await?;
        self.tracer_acces_sante(etab, acteur, role, Some(b.eleve_id), "mouvements")
            .await?;
        let consigne = if e.confidentiel {
            Some(REFUS_CONFIDENTIEL)
        } else if sans_cible || refusees > 0 {
            Some(CONSIGNE_DIRECTION)
        } else {
            None
        };
        Ok(FamilleVue {
            mouvement_id,
            eleve_id: b.eleve_id,
            majeur: e.majeur,
            interne_ce_soir: e.interne,
            confidentiel: e.confidentiel,
            joignables,
            interdites,
            interdiction_non_nominative: sans_cible,
            rappel_demande: appels.iter().any(|a| a.resultat == "rappel_demande"),
            appels,
            presentations_refusees: refusees,
            remise,
            consigne,
        })
    }

    /// Refus communs à toute prise de contact avec la famille : passage confidentiel (R-S12), majeur sans accord
    /// (R-S13).
    fn s2b_contact_permis(e: &Etat, accord_majeur: bool) -> Result<(), EntDbError> {
        if e.confidentiel {
            return Err(refus(RefusMetier::Conflit, REFUS_CONFIDENTIEL));
        }
        if e.majeur && !accord_majeur {
            return Err(refus(RefusMetier::Conflit, REFUS_MAJEUR));
        }
        Ok(())
    }

    /// Journal d'un appel à la famille (SAN-140) : une personne joignable (jamais interdite), le résultat, l'heure.
    pub async fn sante_appeler_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
        a: AppelFamille,
    ) -> Result<FamilleVue, EntDbError> {
        if !RESULTATS_APPEL.contains(&a.resultat.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Résultat d'appel inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (b, e) = self
            .s2b_present(&mut tx, etab, acteur, role, mouvement_id)
            .await?;
        Self::s2b_contact_permis(&e, a.accord_majeur)?;
        tx.commit().await.map_err(db)?;
        let (interdites, _) = {
            let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let r = interdictions(&mut t, etab, b.eleve_id, e.jour).await?;
            t.commit().await.map_err(db)?;
            r
        };
        let joignables = self
            .s2b_joignables(etab, b.eleve_id, e.jour, &interdites)
            .await?;
        if !joignables.iter().any(|j| j.personne_id == a.personne_id) {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette personne n'est pas joignable pour cet élève.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (b, _) = self
            .s2b_present(&mut tx, etab, acteur, role, mouvement_id)
            .await?;
        let now = maintenant(&mut tx).await?;
        let arrivee =
            heure_effective(&mut tx, etab, mouvement_id, "arrivee_le", b.arrivee_le).await?;
        let le = regles::heure_declaree(now, a.appele_le, arrivee)
            .map_err(|m| refus(RefusMetier::Invalide, m))?;
        sqlx::query(
            "INSERT INTO ent_san_appel_famille (id, etablissement_id, mouvement_id, personne_id, resultat, appele_le,
                                                saisi_par, accord_majeur)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(mouvement_id)
        .bind(a.personne_id)
        .bind(&a.resultat)
        .bind(le)
        .bind(acteur)
        .bind(e.majeur && a.accord_majeur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::FAMILLE_APPELEE,
            mouvement_id,
            b.eleve_id,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.sante_famille_for_actor(etab, acteur, role, mouvement_id)
            .await
    }

    /// « Merci de rappeler l'infirmerie » (SAN-141) : avis U3 à enveloppe neutre aux titulaires (règle de santé des
    /// familles), une fois par mouvement, tracé au journal des appels.
    pub async fn sante_rappel_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
        a: AccordMajeur,
    ) -> Result<FamilleVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (b, e) = self
            .s2b_present(&mut tx, etab, acteur, role, mouvement_id)
            .await?;
        Self::s2b_contact_permis(&e, a.accord_majeur)?;
        if e.majeur {
            return Err(refus(RefusMetier::Conflit, REFUS_AVIS_MAJEUR));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_appel_famille WHERE etablissement_id = $1 AND mouvement_id = $2
                              AND resultat = 'rappel_demande')",
        )
        .bind(etab)
        .bind(mouvement_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "Le rappel a déjà été demandé pour ce passage.",
            ));
        }
        let now = maintenant(&mut tx).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_appel_famille (id, etablissement_id, mouvement_id, personne_id, resultat, appele_le,
                                                saisi_par, accord_majeur)
             VALUES ($1, $2, $3, NULL, 'rappel_demande', $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(mouvement_id)
        .bind(now)
        .bind(acteur)
        .bind(e.majeur && a.accord_majeur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        aviser(
            &mut tx,
            DemandeAvis {
                etablissement_id: etab,
                nature: &RAPPELER_INFIRMERIE,
                eleve_id: Some(b.eleve_id),
                cle: format!("san:rappel:{mouvement_id}"),
                parametres: Vec::new(),
                emetteur_brique: Some("sante"),
                source_type: "sante_rappel".into(),
                source_id: Some(id),
                cause_event_id: None,
                effet_le: now,
                urgence_plus: None,
                delai_min: Some(0),
            },
        )
        .await
        .map_err(refus_avis)?;
        tx.commit().await.map_err(db)?;
        self.sante_famille_for_actor(etab, acteur, role, mouvement_id)
            .await
    }

    /// Informer la famille d'un passage (SAN-147) : avis neutre, jamais de motif ni d'issue ; refusé pour un passage
    /// confidentiel ou un majeur sans accord. Une fois par mouvement (clé d'idempotence). Rend `true` si l'avis est
    /// nouveau.
    pub async fn sante_informer_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
        a: AccordMajeur,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        exiger_n1(&mut tx, etab).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.annule_le.is_some() || b.arrivee_le.is_none() {
            return Err(refus(
                RefusMetier::Conflit,
                "Rien à transmettre : l'élève n'est pas passé à l'infirmerie.",
            ));
        }
        let e = etat(&mut tx, etab, mouvement_id, b.eleve_id).await?;
        Self::s2b_contact_permis(&e, a.accord_majeur)?;
        if e.majeur {
            return Err(refus(RefusMetier::Conflit, REFUS_AVIS_MAJEUR));
        }
        let now = maintenant(&mut tx).await?;
        let jour: NaiveDate = sqlx::query_scalar(&format!(
            "SELECT ($2::timestamptz AT TIME ZONE {FUSEAU})::date"
        ))
        .bind(etab)
        .bind(b.arrivee_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let c = aviser(
            &mut tx,
            DemandeAvis {
                etablissement_id: etab,
                nature: &PASSAGE_INFIRMERIE,
                eleve_id: Some(b.eleve_id),
                cle: format!("san:info:{mouvement_id}"),
                parametres: vec![("jour", ValeurParam::Jour(jour))],
                emetteur_brique: Some("sante"),
                source_type: "sante_mouvement".into(),
                source_id: Some(mouvement_id),
                cause_event_id: None,
                effet_le: now,
                urgence_plus: None,
                delai_min: None,
            },
        )
        .await
        .map_err(refus_avis)?;
        tx.commit().await.map_err(db)?;
        Ok(c.cree)
    }

    /// Une personne se présente et ne peut pas prendre l'élève (CS-01) : trace sans motif, événement pour la
    /// direction, consigne « appeler la direction ».
    pub async fn sante_presentation_refusee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
        p: Presentation,
    ) -> Result<PresentationRefusee, EntDbError> {
        if !CAUSES_REFUS.contains(&p.cause.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Cause de refus inconnue."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (b, e) = self
            .s2b_present(&mut tx, etab, acteur, role, mouvement_id)
            .await?;
        // Contre-revue S2b (constat 7) : pour une personne nommée, la cause est calculée par la règle du socle 4, jamais
        // déclarée (aucune trace d'accusation forgée) ; seule « pièce absente » se déclare pour une personne autorisée.
        let cause = match p.personne_id {
            None if p.cause == "inconnue" => "inconnue",
            None => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une personne inconnue de l'établissement : cause « inconnue ».",
                ))
            }
            Some(pid) => {
                personne_existe(&mut tx, etab, pid).await?;
                if crate::internat_sorties::personne_interdite_tx(
                    &mut tx, etab, b.eleve_id, pid, e.jour,
                )
                .await?
                {
                    "interdite"
                } else if !crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
                    &mut tx, etab, b.eleve_id, pid, e.jour,
                )
                .await?
                {
                    "non_autorisee"
                } else if p.cause == "piece_absente" {
                    "piece_absente"
                } else {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "Cette personne est autorisée aujourd'hui à prendre l'élève.",
                    ));
                }
            }
        };
        let id = self
            .s2b_refuser(
                &mut tx,
                etab,
                acteur,
                mouvement_id,
                b.eleve_id,
                p.personne_id,
                cause,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(PresentationRefusee {
            id,
            consigne: CONSIGNE_DIRECTION,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn s2b_refuser(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        mouvement_id: Uuid,
        eleve_id: Uuid,
        personne_id: Option<Uuid>,
        cause: &str,
    ) -> Result<Uuid, EntDbError> {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_presentation_refusee (id, etablissement_id, mouvement_id, personne_id, cause, par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(mouvement_id)
        .bind(personne_id)
        .bind(cause)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        evenement(
            conn,
            etab,
            types::REMISE_REFUSEE,
            mouvement_id,
            eleve_id,
            acteur,
        )
        .await?;
        Ok(id)
    }

    /// Remise contrôlée (SAN-143, 144, 146) puis absence des séances restantes (SAN-145). Une personne non autorisée
    /// aujourd'hui (interdite, sans droit, ou interdiction sans personne identifiée) : la présentation est tracée et
    /// la remise refusée avec la consigne « appeler la direction ».
    pub async fn sante_remettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mouvement_id: Uuid,
        r: Remise,
    ) -> Result<MouvementVue, EntDbError> {
        regles_remise::verifier(&r).map_err(|m| refus(RefusMetier::Invalide, m))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (b, e) = self
            .s2b_present(&mut tx, etab, acteur, role, mouvement_id)
            .await?;
        match r.mode.as_str() {
            "majeur_seul" if !e.majeur => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Un élève mineur ne part jamais seul : il est remis à une personne autorisée.",
                ))
            }
            "internat" if !e.interne => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "L'élève n'est pas attendu à l'internat ce soir.",
                ))
            }
            _ => {}
        }
        // Contre-revue S2b (constat 1) : un majeur n'est remis à sa famille qu'avec son accord consigné (R-S13).
        if e.majeur && r.personne_id.is_some() && !r.accord_majeur {
            return Err(refus(RefusMetier::Conflit, REFUS_MAJEUR));
        }
        if let Some(pid) = r.personne_id {
            personne_existe(&mut tx, etab, pid).await?;
            if !crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
                &mut tx, etab, b.eleve_id, pid, e.jour,
            )
            .await?
            {
                let interdite = crate::internat_sorties::personne_interdite_tx(
                    &mut tx, etab, b.eleve_id, pid, e.jour,
                )
                .await?;
                let cause = if interdite {
                    "interdite"
                } else {
                    "non_autorisee"
                };
                self.s2b_refuser(
                    &mut tx,
                    etab,
                    acteur,
                    mouvement_id,
                    b.eleve_id,
                    Some(pid),
                    cause,
                )
                .await?;
                tx.commit().await.map_err(db)?;
                return Err(refus(RefusMetier::Conflit, CONSIGNE_DIRECTION));
            }
        }
        let now = maintenant(&mut tx).await?;
        let arrivee =
            heure_effective(&mut tx, etab, mouvement_id, "arrivee_le", b.arrivee_le).await?;
        let remis_le = regles::heure_declaree(now, r.remis_le, arrivee)
            .map_err(|m| refus(RefusMetier::Invalide, m))?;
        let remis_le = arrivee.map_or(remis_le, |a| remis_le.max(a));
        // Contre-revue S2b (constat 5) : la remise est contrôlée au jour local où elle a lieu ; une remise d'un autre
        // jour ne se saisit pas ici (le contrôle des interdictions porterait sur le mauvais jour).
        let jour_remise: NaiveDate = sqlx::query_scalar(&format!(
            "SELECT ($2::timestamptz AT TIME ZONE {FUSEAU})::date"
        ))
        .bind(etab)
        .bind(remis_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if jour_remise != e.jour {
            return Err(refus(
                RefusMetier::Invalide,
                "Une remise se saisit le jour même.",
            ));
        }
        // Absence des séances restantes : situation « sortie anticipée » du jour, sans motif de santé visible (R-S16),
        // sans lien vers la santé ni auteur (contre-revue S2b, constat 9) : la remise la retrouve par `situation_id`.
        let (situation_id, remise_id) = (Uuid::new_v4(), Uuid::new_v4());
        let jour_publie: Option<NaiveDate> = sqlx::query_scalar(&format!(
            "INSERT INTO ent_asd_situation (id, etablissement_id, eleve_id, nature, debut_jour, debut_heure, fin_jour,
                                            fin_heure, source, origine_ref_type, origine_ref_id, canal, cree_par)
             SELECT $2, $1, $3, 'sortie_anticipee', l.t::date, l.t::time, l.t::date, NULL, 'socle',
                    NULL, NULL, 'systeme', NULL
               FROM (SELECT $4::timestamptz AT TIME ZONE {FUSEAU} AS t) l
              WHERE l.t::date = ent_aujourdhui_etab($1)
             RETURNING debut_jour"
        ))
        .bind(etab)
        .bind(situation_id)
        .bind(b.eleve_id)
        .bind(remis_le)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_san_remise (id, etablissement_id, mouvement_id, eleve_id, mode, personne_id,
                                         piece_controlee, preuve, accord_majeur, remis_le, remis_par, situation_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(remise_id)
        .bind(etab)
        .bind(mouvement_id)
        .bind(b.eleve_id)
        .bind(&r.mode)
        .bind(r.personne_id)
        .bind(r.piece_controlee)
        .bind(&r.preuve)
        .bind(e.majeur && r.accord_majeur)
        .bind(remis_le)
        .bind(acteur)
        .bind(jour_publie.map(|_| situation_id))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_san_mouvement SET issue = $3, issue_le = $4, issue_saisie_le = now(), issue_par = $5
              WHERE etablissement_id = $1 AND id = $2 AND issue IS NULL AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(mouvement_id)
        .bind(regles_remise::issue_de(&r.mode))
        .bind(remis_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let fin = match b.situation_id {
            Some(s) => terminer_situation(&mut tx, etab, s, Some(remis_le)).await?,
            None => None,
        };
        evenement(
            &mut tx,
            etab,
            types::ELEVE_REMIS,
            mouvement_id,
            b.eleve_id,
            acteur,
        )
        .await?;
        let v = mouvement(&mut tx, etab, mouvement_id).await?;
        tx.commit().await.map_err(db)?;
        // Contre-revue S2b (constat 8) : la remise est faite ; un échec du rafraîchissement de l'appel ne la fait pas
        // passer pour un échec (l'appel se recalcule à sa prochaine ouverture).
        if let Err(err) = self
            .s2_rafraichir(etab, b.eleve_id, fin.or(jour_publie))
            .await
        {
            tracing::warn!(?err, "santé S2b : rafraîchissement de l'appel après remise");
        }
        self.tracer_acces_sante(etab, acteur, role, Some(b.eleve_id), "mouvements")
            .await?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::regles_remise::{issue_de, verifier};
    use super::*;

    fn r(mode: &str) -> Remise {
        Remise {
            mode: mode.into(),
            personne_id: None,
            piece_controlee: false,
            preuve: None,
            remis_le: None,
            accord_majeur: false,
        }
    }

    #[test]
    fn une_remise_accompagnee_exige_personne_piece_et_preuve() {
        assert!(verifier(&r("famille")).is_err());
        let mut f = r("famille");
        f.personne_id = Some(Uuid::nil());
        assert!(verifier(&f).is_err(), "pièce non contrôlée");
        f.piece_controlee = true;
        assert!(verifier(&f).is_err(), "sans preuve");
        f.preuve = Some("griffonnage".into());
        assert!(verifier(&f).is_err());
        f.preuve = Some("remis_a".into());
        assert!(verifier(&f).is_ok());
        assert!(verifier(&r("teleportation")).is_err());
    }

    #[test]
    fn un_depart_seul_ou_a_l_internat_ne_porte_ni_personne_ni_signature() {
        assert!(verifier(&r("majeur_seul")).is_ok());
        assert!(verifier(&r("internat")).is_ok());
        let mut m = r("majeur_seul");
        m.personne_id = Some(Uuid::nil());
        assert!(verifier(&m).is_err());
    }

    #[test]
    fn issue_selon_le_mode() {
        assert_eq!(issue_de("famille"), "domicile");
        assert_eq!(issue_de("majeur_seul"), "domicile");
        assert_eq!(issue_de("transport_famille"), "transport_famille");
        assert_eq!(issue_de("internat"), "internat");
    }
}
