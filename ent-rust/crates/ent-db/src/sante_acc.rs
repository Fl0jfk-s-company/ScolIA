//! Santé (socle 2, lot S2-11) : PAI complet et signatures, contraintes publiées sans
//! donnée médicale, passages à l'infirmerie, fiche d'urgence, registre des protocoles.
//!
//! **Minimisation (Q7 HDS en attente du DPO).**
//! - Les événements de ce module ne portent JAMAIS de donnée de santé : ni motif, ni
//!   soins, ni diagnostic, ni code de contrainte (identifiants et états seulement).
//! - Une contrainte publiée est un code d'un catalogue fermé ([`CATALOGUE_CONTRAINTES`]) :
//!   la base ne reçoit aucun texte libre pour les destinataires hors santé.
//! - Textes cliniques (PAI, notes de soins) chiffrés (socle 1, D3) ; tables sous RLS
//!   (`TenantTx`, migrations 100 et 215).
//! - Consultations des données de santé journalisées (`tracer_acces_sensible`).
//!
//! **Droits** (moteur D-017) : `sante.lire` / `sante.saisir` pour le personnel de santé,
//! `contraintes.lire` (professeurs, portée « mes classes »), `sante.urgence_lire`
//! (fiche d'urgence minimale), `repas.*` et `sorties.*` pour les audiences
//! « restauration » et « sorties ».

use crate::outbox::Publier;
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable, invalide};
use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
use domain_eleve::{
    plan_signer_pai_famille, plan_upsert_pai, today_utc, DomainError, Pai, SignerPaiFamille,
    UpsertPai,
};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Types d'événements du lot (constantes locales, comme `types_vs`). Leurs charges
/// utiles ne contiennent que des identifiants, des états et des dates techniques.
pub mod types_sante {
    pub const PASSAGE: &str = "infirmerie.passage";
    pub const PAI: &str = "infirmerie.pai";
    pub const PAI_SIGNE: &str = "infirmerie.pai_signe";
    pub const FAMILLE_INFORMEE: &str = "infirmerie.famille_informee";
    pub const RENVOI_DOMICILE: &str = "infirmerie.renvoi_domicile";
    pub const CONTRAINTE_PUBLIEE: &str = "sante.contrainte_publiee";
    pub const CONTRAINTE_RETIREE: &str = "sante.contrainte_retiree";
    pub const PROTOCOLE_MIS_A_JOUR: &str = "sante.protocole_mis_a_jour";
}

// ---------------------------------------------------------------------------
// Catalogues fermés (aucun texte libre côté destinataires)
// ---------------------------------------------------------------------------

/// Destinataires d'une contrainte publiée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Restauration,
    Enseignants,
    Sorties,
}

impl Audience {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Restauration => "restauration",
            Self::Enseignants => "enseignants",
            Self::Sorties => "sorties",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "restauration" => Some(Self::Restauration),
            "enseignants" => Some(Self::Enseignants),
            "sorties" => Some(Self::Sorties),
            _ => None,
        }
    }
}

/// Entrée du catalogue des contraintes : le libellé est **le seul texte** publié.
pub struct EntreeContrainte {
    pub code: &'static str,
    pub libelle: &'static str,
    pub audiences: &'static [Audience],
}

use Audience::{Enseignants as ENS, Restauration as RST, Sorties as SOR};

/// Contraintes publiables (SAN-06). La contrainte, jamais le diagnostic : aucun
/// libellé ne nomme une maladie, un traitement ou un symptôme (test de minimisation).
pub const CATALOGUE_CONTRAINTES: &[EntreeContrainte] = &[
    EntreeContrainte {
        code: "pai_alimentaire",
        libelle: "Projet d'accueil alimentaire : repas adapté",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_sans_arachide",
        libelle: "Repas sans arachide",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_sans_fruits_a_coque",
        libelle: "Repas sans fruits à coque",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_sans_lait",
        libelle: "Repas sans lait ni produits laitiers",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_sans_oeuf",
        libelle: "Repas sans œuf",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_sans_gluten",
        libelle: "Repas sans gluten",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_sans_poisson",
        libelle: "Repas sans poisson ni fruits de mer",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "repas_panier",
        libelle: "Repas fourni par la famille",
        audiences: &[RST],
    },
    EntreeContrainte {
        code: "trousse_urgence",
        libelle: "Trousse d'urgence à emporter",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "ne_pas_courir",
        libelle: "Ne pas courir",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "pas_effort_intense",
        libelle: "Pas d'effort physique intense",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "acces_eau_libre",
        libelle: "Accès libre à l'eau",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "acces_toilettes_libre",
        libelle: "Accès libre aux toilettes",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "pauses_autorisees",
        libelle: "Pauses autorisées",
        audiences: &[ENS],
    },
    EntreeContrainte {
        code: "eviter_chaleur",
        libelle: "Éviter l'exposition prolongée à la chaleur",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "prevenir_infirmerie",
        libelle: "Prévenir l'infirmerie au moindre doute",
        audiences: &[ENS, SOR],
    },
    EntreeContrainte {
        code: "ascenseur",
        libelle: "Usage de l'ascenseur",
        audiences: &[ENS, SOR],
    },
];

pub fn contrainte_du_catalogue(code: &str) -> Option<&'static EntreeContrainte> {
    CATALOGUE_CONTRAINTES.iter().find(|e| e.code == code)
}

/// Libellé d'un code (le code lui-même s'il n'est plus au catalogue : jamais de texte libre).
fn libelle_contrainte(code: &str) -> String {
    contrainte_du_catalogue(code)
        .map(|e| e.libelle.to_string())
        .unwrap_or_else(|| code.to_string())
}

// ---------------------------------------------------------------------------
// PAI complet
// ---------------------------------------------------------------------------

/// Champs du PAI complet absents du PAI historique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtrasPai {
    /// Échéance de la révision annuelle.
    pub date_revision: Option<NaiveDate>,
    pub trousse_urgence: bool,
    /// Lieu de rangement (« infirmerie », « vie scolaire »…) : non médical.
    pub trousse_lieu: String,
    pub trousse_peremption: Option<NaiveDate>,
}

impl ExtrasPai {
    /// Valeurs à la création d'un PAI sans extras : révision un an après le début.
    pub fn par_defaut(date_debut: NaiveDate) -> Self {
        Self {
            date_revision: Some(un_an_apres(date_debut)),
            trousse_urgence: false,
            trousse_lieu: String::new(),
            trousse_peremption: None,
        }
    }

    pub(crate) fn valider(&self, date_debut: NaiveDate) -> Result<(), EntDbError> {
        if self.trousse_lieu.chars().count() > 80 || self.trousse_lieu.chars().any(char::is_control)
        {
            return Err(invalide());
        }
        if let Some(r) = self.date_revision {
            if r < date_debut {
                return Err(invalide());
            }
        }
        if self.trousse_urgence && self.trousse_lieu.trim().is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "le lieu de la trousse d'urgence est obligatoire",
            ));
        }
        Ok(())
    }
}

fn un_an_apres(d: NaiveDate) -> NaiveDate {
    d.with_year(d.year() + 1)
        .unwrap_or_else(|| d + chrono::Duration::days(365))
}

/// Parties qui signent un PAI (les quatre premières sont requises).
pub const PARTIES_REQUISES: [&str; 4] = ["famille", "medecin", "chef_etablissement", "infirmier"];
pub const PARTIES_PAI: [&str; 5] = [
    "famille",
    "medecin",
    "chef_etablissement",
    "infirmier",
    "collectivite",
];

#[derive(Debug, Clone, Serialize)]
pub struct SignaturePai {
    pub partie: String,
    pub signataire_nom: String,
    pub signe_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaiComplet {
    pub pai: Pai,
    pub version: i32,
    pub date_revision: Option<NaiveDate>,
    /// Révision échue ou à moins de 30 jours.
    pub revision_due: bool,
    pub trousse_urgence: bool,
    pub trousse_lieu: String,
    pub trousse_peremption: Option<NaiveDate>,
    pub trousse_perimee: bool,
    /// Signatures de la **version courante** uniquement.
    pub signatures: Vec<SignaturePai>,
    pub parties_manquantes: Vec<String>,
    pub complet: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct ExtrasRow {
    version: i32,
    date_revision: Option<NaiveDate>,
    trousse_urgence: bool,
    trousse_lieu: String,
    trousse_peremption: Option<NaiveDate>,
}

/// PAI à réviser (liste de l'infirmerie).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PaiARevoir {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub date_revision: NaiveDate,
    /// Négatif : échue depuis ce nombre de jours.
    pub jours_restants: i32,
}

// ---------------------------------------------------------------------------
// Contraintes publiées
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ContraintePubliee {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub audiences: Vec<String>,
    pub date_debut: NaiveDate,
    pub date_fin: Option<NaiveDate>,
    /// `pai` | `pap` | `pps` | `manuel` : visible du seul personnel de santé.
    pub source: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct ContrainteRow {
    id: Uuid,
    eleve_id: Uuid,
    code: String,
    audiences: Vec<String>,
    source: String,
    date_debut: NaiveDate,
    date_fin: Option<NaiveDate>,
}

impl ContrainteRow {
    fn vue(self, avec_source: bool) -> ContraintePubliee {
        ContraintePubliee {
            id: self.id,
            eleve_id: self.eleve_id,
            libelle: libelle_contrainte(&self.code),
            code: self.code,
            audiences: self.audiences,
            date_debut: self.date_debut,
            date_fin: self.date_fin,
            source: avec_source.then_some(self.source),
        }
    }
}

/// Contraintes d'un élève pour une liste (restauration, sorties, enseignants).
#[derive(Debug, Clone, Serialize)]
pub struct ContraintesEleve {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub contraintes: Vec<ContraintePubliee>,
}

#[derive(Debug, Clone)]
pub struct PublierContrainte {
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub code: String,
    pub audiences: Vec<Audience>,
    pub date_fin: Option<NaiveDate>,
}

// ---------------------------------------------------------------------------
// Passages
// ---------------------------------------------------------------------------

pub const ISSUES: [&str; 6] = [
    "non_renseignee",
    "retour_classe",
    "repos_infirmerie",
    "famille_appelee",
    "renvoi_domicile",
    "secours_appeles",
];

/// Issues qui déclenchent l'information automatique de la famille (règle par défaut [H],
/// à valider par l'établissement) ; un accident aussi.
fn issue_informe_famille(issue: &str) -> bool {
    matches!(
        issue,
        "famille_appelee" | "renvoi_domicile" | "secours_appeles"
    )
}

fn doit_informer(motif: &str, issue: &str) -> bool {
    motif == "accident" || issue_informe_famille(issue)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PassageSante {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub jour: NaiveDate,
    pub heure_arrivee: Option<NaiveTime>,
    pub heure_sortie: Option<NaiveTime>,
    pub motif: String,
    /// Note clinique : jamais exposée à la famille.
    pub note_soins: String,
    pub soins: String,
    pub issue: String,
    pub visible_famille: bool,
    pub famille_information: String,
    pub famille_informee_at: Option<DateTime<Utc>>,
    pub recupere_par_nom: Option<String>,
    pub created_at: DateTime<Utc>,
}

const COLONNES_PASSAGE: &str = "p.id, p.eleve_id, e.nom, e.prenom, e.classe, p.jour, \
    p.heure_arrivee, p.heure_sortie, p.motif, p.note_soins, p.soins, p.issue, p.visible_famille, \
    p.famille_information, p.famille_informee_at, p.recupere_par_nom, p.created_at";

#[derive(Debug, Clone)]
pub struct NouveauPassage {
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub jour: NaiveDate,
    pub heure_arrivee: Option<NaiveTime>,
    pub motif: String,
    pub note_soins: String,
    pub soins: String,
    pub visible_famille: bool,
    pub issue: String,
    /// Informer la famille même si la règle ne l'impose pas.
    pub informer_famille: bool,
}

#[derive(Debug, Clone)]
pub struct ClorePassage {
    pub etablissement_id: Uuid,
    pub passage_id: Uuid,
    pub heure_sortie: Option<NaiveTime>,
    pub issue: String,
    pub soins: Option<String>,
    /// Renvoi au domicile : personne (responsable actif ou contact habilité) venue chercher l'élève.
    pub recupere_par_personne_id: Option<Uuid>,
}

// ---------------------------------------------------------------------------
// Fiche d'urgence
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PersonneUrgence {
    pub personne_id: Uuid,
    pub nom: String,
    pub relation: String,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
    pub peut_recuperer: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FicheUrgence {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub date_naissance: Option<NaiveDate>,
    /// `minimale` (encadrant : contacts + contraintes) ou `complete` (personnel de santé).
    pub niveau: String,
    pub genere_le: DateTime<Utc>,
    pub responsables: Vec<PersonneUrgence>,
    pub contacts: Vec<PersonneUrgence>,
    pub contraintes: Vec<ContraintePubliee>,
    pub trousse_urgence: bool,
    pub trousse_lieu: String,
    /// Conduite à tenir générique (niveau minimal et complet).
    pub consigne_generale: String,
    /// Niveau complet uniquement : protocole du PAI et médecin référent.
    pub protocole_urgence: Option<String>,
    pub medecin_nom: Option<String>,
    pub urgence_tel: Option<String>,
}

pub const CONSIGNE_URGENCE: &str = "En cas d'urgence vitale : appeler le 15 (SAMU) ou le 112, \
    puis prévenir sans délai l'établissement et la famille.";

// ---------------------------------------------------------------------------
// Protocoles (registre de l'établissement)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ProtocoleSante {
    pub id: Uuid,
    pub titre: String,
    pub categorie: String,
    pub contenu: String,
    pub version: i32,
    pub actif: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct EnregistrerProtocole {
    pub etablissement_id: Uuid,
    pub id: Option<Uuid>,
    pub titre: String,
    pub categorie: String,
    pub contenu: String,
    pub actif: bool,
}

// ---------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------

fn texte(v: &str, max: usize) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.chars().count() > max || t.chars().any(|c| c.is_control() && c != '\n') {
        return Err(invalide());
    }
    Ok(t.to_string())
}

#[allow(clippy::too_many_arguments)]
async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    aggregate_id: Uuid,
    eleve_id: Option<Uuid>,
    payload: serde_json::Value,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Infirmerie,
        aggregate_id,
        eleve_id,
        payload,
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

async fn tenant(pool: &sqlx::PgPool, etab: Uuid) -> Result<TenantTx<'static>, EntDbError> {
    TenantTx::begin(pool, etab).await.map_err(db)
}

impl PgEnt {
    /// Socle 34 S0 (SD-08) : un compte « famille » accède-t-il aux données de santé de l'élève ? Règle unique en base
    /// (`ent_san_famille_autorisee`, migration 720) : lien actif **avec autorité parentale**, personne non visée par une
    /// interdiction en cours, élève **mineur** non émancipé. Un parent sans autorité, visé par une interdiction ou parent
    /// d'un élève majeur ne lit ni n'écrit rien de la santé (fiche, PAI, pièces, passages, résumé PDF, signature).
    pub(crate) async fn famille_sante_autorisee(
        &self,
        etab: Uuid,
        compte: Uuid,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = tenant(self.pool(), etab).await?;
        let ok: bool = sqlx::query_scalar("SELECT ent_san_famille_autorisee($1, $2, $3)")
            .bind(etab)
            .bind(compte)
            .bind(eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ok)
    }

    /// Socle 34 S0 (contre-revue M3, SD-11) : le lecteur d'un journal voit-il les traces de consultation de santé
    /// (`sante.lire`) et du psychologue (`psy.lire`) ? Hors de ces cercles, une ligne « Consultation du PAI » d'un
    /// élève révèle à elle seule qu'il a un PAI (34_SANTE.md §30.10 : `audit.lire` sans entrées santé).
    pub(crate) async fn lecteur_traces_sante(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(bool, bool), EntDbError> {
        Ok((
            self.a_action_quelconque(etab, acteur, role, Action::SanteLire)
                .await?,
            self.a_action_quelconque(etab, acteur, role, Action::PsyLire)
                .await?,
        ))
    }

    /// Socle 34 S0 (SD-01) : la direction qui gère l'accompagnement de l'élève (`accompagnement.gerer`) lit la vue
    /// d'organisation du PAI et signe sa partie ; ni motif, ni note interne, ni pièce.
    pub(crate) async fn vue_organisation_pai(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        self.exiger_eleve_existe(etab, eleve_id).await?;
        self.staff_eleve(etab, acteur, role, Action::AccompagnementGerer, eleve_id)
            .await
    }

    async fn est_personnel_sante(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        self.staff_eleve(etab, acteur, role, action, eleve_id).await
    }

    async fn exiger_sante(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
        eleve_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_eleve_existe(etab, eleve_id).await?;
        if self
            .est_personnel_sante(etab, acteur, role, action, eleve_id)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // -----------------------------------------------------------------------
    // PAI (SAN-05)
    // -----------------------------------------------------------------------

    /// Écrit le PAI (création ou mise à jour) : PAI, version, contraintes dérivées et
    /// événement dans **une** transaction. Toute écriture invalide les signatures.
    pub async fn enregistrer_pai_for_actor(
        &self,
        role: &str,
        cmd: UpsertPai,
        extras: Option<ExtrasPai>,
    ) -> Result<Pai, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let (etab, acteur, eleve_id, actif) = (
            cmd.etablissement_id,
            cmd.actor_user_id,
            cmd.eleve_id,
            cmd.actif,
        );
        self.exiger_sante(etab, acteur, role, Action::SanteSaisir, eleve_id)
            .await?;
        let planned = plan_upsert_pai(cmd)?;
        if let Some(e) = &extras {
            e.valider(planned.date_debut)?;
        }
        let repo = self.infirmerie_repo();
        let mut tx = tenant(self.pool(), etab).await?;
        let pai = repo
            .upsert_pai_tx(&mut tx, &planned, extras.as_ref())
            .await?;
        let (version,): (i32,) =
            sqlx::query_as("SELECT version FROM ent_pai WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(pai.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        self.synchroniser_contraintes_pai(&mut tx, &pai, acteur)
            .await?;
        // Minimisation : ni motif, ni mesures, ni protocole dans l'événement.
        evenement(
            &mut tx,
            etab,
            types_sante::PAI,
            pai.id,
            Some(eleve_id),
            json!({ "actif": pai.actif, "version": version, "date_debut": pai.date_debut.to_string() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Aligne le drapeau de la fiche santé (comportement historique).
        if let Some(mut fiche) = repo.get_fiche(etab, eleve_id).await? {
            if fiche.pai_actif != actif {
                fiche.pai_actif = actif;
                fiche.updated_by_user_id = acteur;
                fiche.updated_at = Utc::now();
                repo.upsert_fiche(&fiche).await?;
            }
        }
        Ok(pai)
    }

    /// La trousse d'urgence du PAI se publie (et se retire) automatiquement ;
    /// un PAI inactif retire toutes les contraintes qu'il a dérivées.
    async fn synchroniser_contraintes_pai(
        &self,
        conn: &mut PgConnection,
        pai: &Pai,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        let (trousse,): (bool,) = sqlx::query_as(
            "SELECT trousse_urgence FROM ent_pai WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(pai.etablissement_id)
        .bind(pai.id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !pai.actif {
            retirer_contraintes_source(conn, pai, None, acteur).await?;
        } else if trousse {
            publier_contrainte_tx(
                conn,
                pai.etablissement_id,
                pai.eleve_id,
                "trousse_urgence",
                &[Audience::Enseignants, Audience::Sorties],
                "pai",
                Some(pai.id),
                pai.date_debut.max(today_utc()),
                pai.date_fin,
                acteur,
            )
            .await?;
        } else {
            retirer_contraintes_source(conn, pai, Some("trousse_urgence"), acteur).await?;
        }
        Ok(())
    }

    /// Signature d'une partie du PAI (version courante). La famille signe depuis son
    /// compte ; médecin et collectivité sont consignés par le personnel de santé ;
    /// la direction signe pour le chef d'établissement.
    pub async fn signer_pai_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        partie: &str,
        signataire_nom: Option<&str>,
    ) -> Result<PaiComplet, EntDbError> {
        self.exiger_module_sante(etab).await?;
        self.signer_pai_version_for_actor(
            etab,
            acteur,
            role,
            eleve_id,
            partie,
            signataire_nom,
            None,
        )
        .await
    }

    /// Signature d'une version précise : si `version_attendue` est fournie et ne correspond
    /// plus à la version courante (PAI modifié entre-temps), conflit — on ne signe jamais un
    /// contenu qu'on n'a pas vu.
    #[allow(clippy::too_many_arguments)]
    pub async fn signer_pai_version_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        partie: &str,
        signataire_nom: Option<&str>,
        version_attendue: Option<i32>,
    ) -> Result<PaiComplet, EntDbError> {
        self.exiger_module_sante(etab).await?;
        if !PARTIES_PAI.contains(&partie) {
            return Err(invalide());
        }
        // F2 (contre-revue S0) : un élève protégé est introuvable pour un tiers avant toute signature (sinon la
        // signature serait validée puis la relecture refusée).
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let nom: String;
        if partie == "famille" {
            if parsed != Role::Parent
                || !self.famille_sante_autorisee(etab, acteur, eleve_id).await?
            {
                return Err(EntDbError::Forbidden);
            }
            let n: Option<(Option<String>,)> =
                sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                    .bind(acteur)
                    .fetch_optional(self.pool())
                    .await
                    .map_err(db)?;
            nom = n
                .and_then(|(d,)| d)
                .filter(|d| !d.trim().is_empty())
                .unwrap_or_else(|| "Responsable légal".into());
        } else if partie == "chef_etablissement" {
            // Socle 34 S0 (SD-01) : le chef d'établissement signe le PAI sans droit de santé ; il lit la vue
            // d'organisation (mesures et conduite à tenir, ni motif ni note interne), jamais les pièces.
            if parsed != Role::Direction
                || !self
                    .vue_organisation_pai(etab, acteur, role, eleve_id)
                    .await?
            {
                return Err(EntDbError::Forbidden);
            }
            nom = texte(signataire_nom.unwrap_or(""), 120)?;
            if nom.is_empty() {
                return Err(invalide());
            }
        } else {
            self.exiger_sante(etab, acteur, role, Action::SanteSaisir, eleve_id)
                .await?;
            // L'infirmier signe pour lui-même : pas de signature « infirmier » par un autre profil.
            if partie == "infirmier" && parsed != Role::Infirmerie {
                return Err(EntDbError::Forbidden);
            }
            nom = texte(signataire_nom.unwrap_or(""), 120)?;
            if nom.is_empty() {
                return Err(invalide());
            }
        }
        let repo = self.infirmerie_repo();
        let mut tx = tenant(self.pool(), etab).await?;
        let pai = repo
            .get_pai_tx(&mut tx, etab, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !pai.actif {
            return Err(DomainError::PaiInactif.into());
        }
        let (version,): (i32,) = sqlx::query_as(
            "SELECT version FROM ent_pai WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(pai.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if version_attendue.is_some_and(|v| v != version) {
            return Err(EntDbError::ConflitDossier(
                "le PAI a été modifié : relisez-le avant de signer",
            ));
        }
        let signature_id = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_pai_signature
                (id, etablissement_id, eleve_id, pai_id, version, partie, signataire_nom,
                 signataire_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (pai_id, version, partie) DO NOTHING",
        )
        .bind(signature_id)
        .bind(etab)
        .bind(eleve_id)
        .bind(pai.id)
        .bind(version)
        .bind(partie)
        .bind(&nom)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if ins.rows_affected() == 0 {
            return Err(DomainError::PaiDejaSigne.into());
        }
        if partie == "famille" {
            // Colonnes historiques lues par l'ancienne vue : même signature.
            let signe = plan_signer_pai_famille(
                &pai,
                &SignerPaiFamille {
                    etablissement_id: etab,
                    eleve_id,
                    actor_user_id: acteur,
                },
            );
            if let Ok(s) = signe {
                sqlx::query(
                    "UPDATE ent_pai SET signe_famille_at = $3, signe_famille_user_id = $4
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(pai.id)
                .bind(s.signe_famille_at)
                .bind(s.signe_famille_user_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        evenement(
            &mut tx,
            etab,
            types_sante::PAI_SIGNE,
            pai.id,
            Some(eleve_id),
            json!({ "partie": partie, "version": version }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.pai_complet_for_actor(etab, acteur, role, eleve_id)
            .await?
            .ok_or_else(introuvable)
    }

    /// PAI et ses compléments, avec les contrôles de lecture du PAI historique
    /// (personnel de santé ; responsable lié ; élève lui-même) et la trace de consultation.
    pub async fn pai_complet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<PaiComplet>, EntDbError> {
        self.exiger_module_sante(etab).await?;
        // E6 : un élève protégé est introuvable d'un tiers (défense en profondeur, en plus de la couche HTTP).
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        let organisation = Role::parse(role) == Some(Role::Direction)
            && !self
                .est_personnel_sante(etab, acteur, role, Action::SanteLire, eleve_id)
                .await?;
        let pai = if organisation {
            if !self
                .vue_organisation_pai(etab, acteur, role, eleve_id)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            let p = self.infirmerie_repo().get_pai(etab, eleve_id).await?;
            self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "pai_organisation")
                .await?;
            p.map(|mut p| {
                p.motif.clear();
                p.note_interne.clear();
                p
            })
        } else {
            self.get_pai_for_actor(etab, acteur, role, eleve_id).await?
        };
        let Some(pai) = pai else {
            return Ok(None);
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let ex: ExtrasRow = sqlx::query_as(
            "SELECT version, date_revision, trousse_urgence, trousse_lieu, trousse_peremption
               FROM ent_pai WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(pai.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT partie, signataire_nom, signe_at FROM ent_pai_signature
              WHERE etablissement_id = $1 AND pai_id = $2 AND version = $3
              ORDER BY signe_at",
        )
        .bind(etab)
        .bind(pai.id)
        .bind(ex.version)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let signatures: Vec<SignaturePai> = lignes
            .into_iter()
            .map(|(partie, signataire_nom, signe_at)| SignaturePai {
                partie,
                signataire_nom,
                signe_at,
            })
            .collect();
        let manquantes: Vec<String> = PARTIES_REQUISES
            .iter()
            .filter(|p| !signatures.iter().any(|s| s.partie == **p))
            .map(|p| p.to_string())
            .collect();
        let aujourdhui = today_utc();
        Ok(Some(PaiComplet {
            version: ex.version,
            revision_due: ex
                .date_revision
                .is_some_and(|d| d <= aujourdhui + chrono::Duration::days(30)),
            date_revision: ex.date_revision,
            trousse_urgence: ex.trousse_urgence,
            trousse_lieu: ex.trousse_lieu,
            trousse_perimee: ex.trousse_peremption.is_some_and(|d| d < aujourdhui),
            trousse_peremption: ex.trousse_peremption,
            complet: manquantes.is_empty(),
            parties_manquantes: manquantes,
            signatures,
            pai,
        }))
    }

    /// PAI dont la révision est échue ou proche (`horizon_jours`), élèves couverts
    /// par la portée de `sante.lire`.
    pub async fn pai_a_reviser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        horizon_jours: i32,
    ) -> Result<Vec<PaiARevoir>, EntDbError> {
        self.exiger_module_sante(etab).await?;
        if !self
            .a_action_quelconque(etab, acteur, role, Action::SanteLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let autorises = self
            .eleves_autorises(etab, acteur, role, Action::SanteLire)
            .await?;
        let horizon = horizon_jours.clamp(0, 365);
        let mut tx = tenant(self.pool(), etab).await?;
        let mut liste: Vec<PaiARevoir> = sqlx::query_as(
            "SELECT p.eleve_id, e.nom, e.prenom, e.classe, p.date_revision,
                    (p.date_revision - ent_aujourdhui_etab($1))::int AS jours_restants
               FROM ent_pai p JOIN ent_eleve e ON e.id = p.eleve_id AND e.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.actif AND p.date_revision IS NOT NULL
                AND p.date_revision <= ent_aujourdhui_etab($1) + $2::int
              ORDER BY p.date_revision, e.nom, e.prenom",
        )
        .bind(etab)
        .bind(horizon)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let Some(ens) = autorises {
            liste.retain(|p| ens.contains(&p.eleve_id));
        }
        self.tracer_acces_sante(etab, acteur, role, None, "pai_a_reviser")
            .await?;
        Ok(liste)
    }

    // -----------------------------------------------------------------------
    // Contraintes publiées (SAN-06)
    // -----------------------------------------------------------------------

    /// Publie (ou met à jour) une contrainte du catalogue vers des audiences.
    pub async fn publier_contrainte_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: PublierContrainte,
    ) -> Result<ContraintePubliee, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let etab = cmd.etablissement_id;
        self.exiger_sante(etab, acteur, role, Action::SanteSaisir, cmd.eleve_id)
            .await?;
        let entree = contrainte_du_catalogue(&cmd.code)
            .ok_or(EntDbError::SaisieInvalide("contrainte hors catalogue"))?;
        if cmd.audiences.is_empty() || cmd.audiences.iter().any(|a| !entree.audiences.contains(a)) {
            return Err(EntDbError::SaisieInvalide(
                "audience non prévue pour cette contrainte",
            ));
        }
        let debut = today_utc();
        if cmd.date_fin.is_some_and(|f| f < debut) {
            return Err(invalide());
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let id = publier_contrainte_tx(
            &mut tx,
            etab,
            cmd.eleve_id,
            &cmd.code,
            &cmd.audiences,
            "manuel",
            None,
            debut,
            cmd.date_fin,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ContraintePubliee {
            id,
            eleve_id: cmd.eleve_id,
            libelle: entree.libelle.to_string(),
            code: cmd.code,
            audiences: cmd
                .audiences
                .iter()
                .map(|a| a.as_str().to_string())
                .collect(),
            date_debut: debut,
            date_fin: cmd.date_fin,
            source: Some("manuel".into()),
        })
    }

    pub async fn retirer_contrainte_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrainte_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_module_sante(etab).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let ligne: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_contrainte_publiee
              WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(contrainte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve_id,) = ligne.ok_or_else(introuvable)?;
        if !self
            .est_personnel_sante(etab, acteur, role, Action::SanteSaisir, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_contrainte_publiee SET actif = false, retire_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrainte_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types_sante::CONTRAINTE_RETIREE,
            contrainte_id,
            Some(eleve_id),
            json!({ "contrainte_id": contrainte_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Droit de lire les contraintes d'une audience (hors personnel de santé).
    async fn audience_autorisee(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        audience: Audience,
    ) -> Result<bool, EntDbError> {
        Ok(match audience {
            Audience::Restauration => {
                self.a_action_etablissement(etab, acteur, role, Action::RepasGerer)
                    .await?
                    || self
                        .a_action_etablissement(etab, acteur, role, Action::RepasScanner)
                        .await?
            }
            Audience::Sorties => {
                self.a_action_etablissement(etab, acteur, role, Action::SortiesGerer)
                    .await?
                    || self
                        .a_action_etablissement(etab, acteur, role, Action::SortiesControler)
                        .await?
            }
            Audience::Enseignants => {
                self.a_action_quelconque(etab, acteur, role, Action::ContraintesLire)
                    .await?
            }
        })
    }

    /// Contraintes publiées d'un élève. Le personnel de santé voit tout (avec la
    /// source) ; les autres ne voient que les contraintes de **leur** audience.
    pub async fn contraintes_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        audience: Option<Audience>,
    ) -> Result<Vec<ContraintePubliee>, EntDbError> {
        self.exiger_module_sante(etab).await?;
        self.exiger_eleve_existe(etab, eleve_id).await?;
        let sante = self
            .est_personnel_sante(etab, acteur, role, Action::SanteLire, eleve_id)
            .await?;
        // Élève protégé : absent pour un tiers hors personnel de santé (la santé garde l'accès, sécurité).
        if !sante {
            self.exiger_eleve_visible(etab, acteur, role, eleve_id)
                .await?;
        }
        let filtre: Option<Audience> = if sante {
            audience
        } else {
            let a = audience.ok_or(EntDbError::Forbidden)?;
            if !self.audience_autorisee(etab, acteur, role, a).await? {
                return Err(EntDbError::Forbidden);
            }
            if a == Audience::Enseignants
                && !self
                    .autoriser_eleve(etab, acteur, role, Action::ContraintesLire, eleve_id)
                    .await?
            {
                return Err(EntDbError::Forbidden);
            }
            Some(a)
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let rows: Vec<ContrainteRow> = sqlx::query_as(
            "SELECT id, eleve_id, code, audiences, source, date_debut, date_fin
               FROM ent_contrainte_publiee
              WHERE etablissement_id = $1 AND eleve_id = $2 AND actif
                AND date_debut <= ent_aujourdhui_etab($1) AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))
                AND ($3::text IS NULL OR $3 = ANY(audiences))
              ORDER BY code",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(filtre.map(Audience::as_str))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(|r| r.vue(sante)).collect())
    }

    /// Contraintes d'un élève lues à l'écran : la trace est écrite avant de servir (R-S8). Le passage au self, qui a son
    /// propre journal, appelle directement la lecture.
    pub async fn consulter_contraintes_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        audience: Option<Audience>,
    ) -> Result<Vec<ContraintePubliee>, EntDbError> {
        let v = self
            .contraintes_eleve_for_actor(etab, acteur, role, eleve_id, audience)
            .await?;
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "consignes")
            .await?;
        Ok(v)
    }

    /// Même trace pour la liste d'une audience.
    pub async fn consulter_contraintes_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        audience: Audience,
    ) -> Result<Vec<ContraintesEleve>, EntDbError> {
        let v = self
            .contraintes_liste_for_actor(etab, acteur, role, audience)
            .await?;
        self.tracer_acces_sante(etab, acteur, role, None, "consignes")
            .await?;
        Ok(v)
    }

    /// Liste des élèves ayant une contrainte pour l'audience (cantine, sorties,
    /// professeurs : ceux dont l'acteur a la charge).
    pub async fn contraintes_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        audience: Audience,
    ) -> Result<Vec<ContraintesEleve>, EntDbError> {
        self.exiger_module_sante(etab).await?;
        if !self
            .audience_autorisee(etab, acteur, role, audience)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let limite = if audience == Audience::Enseignants {
            self.eleves_autorises(etab, acteur, role, Action::ContraintesLire)
                .await?
        } else {
            None
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let rows: Vec<(String, String, Option<String>, ContrainteLigne)> = {
            let l: Vec<ContrainteLigne> = sqlx::query_as(
                "SELECT c.id, c.eleve_id, c.code, c.audiences, c.source, c.date_debut, c.date_fin,
                        e.nom, e.prenom, e.classe
                   FROM ent_contrainte_publiee c
                   JOIN ent_eleve e ON e.id = c.eleve_id AND e.etablissement_id = c.etablissement_id
                  WHERE c.etablissement_id = $1 AND c.actif AND $2 = ANY(c.audiences)
                    AND c.date_debut <= ent_aujourdhui_etab($1)
                    AND (c.date_fin IS NULL OR c.date_fin >= ent_aujourdhui_etab($1))
                  ORDER BY e.nom, e.prenom, c.code",
            )
            .bind(etab)
            .bind(audience.as_str())
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            l.into_iter()
                .map(|x| (x.nom.clone(), x.prenom.clone(), x.classe.clone(), x))
                .collect()
        };
        tx.commit().await.map_err(db)?;
        let mut par_eleve: BTreeMap<(String, String, Uuid), ContraintesEleve> = BTreeMap::new();
        for (nom, prenom, classe, l) in rows {
            if limite
                .as_ref()
                .is_some_and(|ens| !ens.contains(&l.eleve_id))
            {
                continue;
            }
            let eleve_id = l.eleve_id;
            let entree = par_eleve
                .entry((nom.clone(), prenom.clone(), eleve_id))
                .or_insert_with(|| ContraintesEleve {
                    eleve_id,
                    nom,
                    prenom,
                    classe,
                    contraintes: Vec::new(),
                });
            // La source (PAI…) n'est jamais communiquée à ces audiences.
            entree.contraintes.push(
                ContrainteRow {
                    id: l.id,
                    eleve_id: l.eleve_id,
                    code: l.code,
                    audiences: l.audiences,
                    source: l.source,
                    date_debut: l.date_debut,
                    date_fin: l.date_fin,
                }
                .vue(false),
            );
        }
        // Liste de sécurité (allergies, dispenses) : un élève protégé y reste, l'écarter en silence le mettrait en danger.
        Ok(par_eleve.into_values().collect())
    }

    // -----------------------------------------------------------------------
    // Passages à l'infirmerie (SAN-02, SAN-03, SAN-04)
    // -----------------------------------------------------------------------

    pub async fn enregistrer_passage_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: NouveauPassage,
    ) -> Result<PassageSante, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let etab = cmd.etablissement_id;
        self.exiger_sante(etab, acteur, role, Action::SanteSaisir, cmd.eleve_id)
            .await?;
        if domain_eleve::PassageInfirmerieMotif::parse(&cmd.motif).is_none()
            || !ISSUES.contains(&cmd.issue.as_str())
            || cmd.issue == "renvoi_domicile"
        {
            // Le renvoi au domicile se consigne à la clôture, avec la personne qui récupère.
            return Err(invalide());
        }
        let note = texte(&cmd.note_soins, 4000)?;
        let soins = texte(&cmd.soins, 4000)?;
        if note.is_empty() && soins.is_empty() {
            return Err(EntDbError::Domain(DomainError::PassageInfirmerieInvalide));
        }
        let id = Uuid::new_v4();
        let champs = self.infirmerie_repo().champs();
        let note_s = champs.sceller("ent_infirmerie_passage", "note_soins", id, &note)?;
        let soins_s = champs.sceller("ent_infirmerie_passage", "soins", id, &soins)?;
        let informer = cmd.informer_famille || doit_informer(&cmd.motif, &cmd.issue);
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_infirmerie_passage
                (id, etablissement_id, eleve_id, jour, motif, note_soins, soins, visible_famille,
                 created_by_user_id, heure_arrivee, issue, famille_information)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'non')",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.eleve_id)
        .bind(cmd.jour)
        .bind(&cmd.motif)
        .bind(&note_s)
        .bind(&soins_s)
        // Socle 34 S0 (SD-08) : forcé à faux, quelle que soit la demande.
        .bind(false)
        .bind(acteur)
        .bind(cmd.heure_arrivee)
        .bind(&cmd.issue)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types_sante::PASSAGE,
            id,
            Some(cmd.eleve_id),
            json!({ "jour": cmd.jour.to_string(), "visible_famille": false }),
            acteur,
        )
        .await?;
        if informer {
            informer_famille_tx(&mut tx, etab, id, cmd.eleve_id, cmd.jour, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        self.lire_passage(etab, id).await
    }

    /// Clôture d'un passage : heure de sortie, issue, soins complémentaires. Le renvoi
    /// au domicile exige la personne qui récupère l'élève (responsable actif ou contact
    /// habilité à récupérer).
    pub async fn cloturer_passage_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: ClorePassage,
    ) -> Result<PassageSante, EntDbError> {
        self.cloturer_passage_a(acteur, role, cmd, Utc::now()).await
    }

    /// Comme [`Self::cloturer_passage_for_actor`], à un instant donné (horloge injectée : les tests ne dépendent pas de
    /// l'heure réelle). **M1 : la remise est évaluée au jour local de l'établissement À LA CLÔTURE** (c'est le moment où
    /// l'élève part), pas au jour du passage : un statut échu, une interdiction posée ou un lien suspendu depuis l'arrivée
    /// comptent.
    pub async fn cloturer_passage_a(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: ClorePassage,
        maintenant: DateTime<Utc>,
    ) -> Result<PassageSante, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let etab = cmd.etablissement_id;
        let courant = self.lire_passage(etab, cmd.passage_id).await?;
        self.exiger_sante(etab, acteur, role, Action::SanteSaisir, courant.eleve_id)
            .await?;
        if !ISSUES.contains(&cmd.issue.as_str()) || cmd.issue == "non_renseignee" {
            return Err(invalide());
        }
        let mut recupere_nom: Option<String> = None;
        if cmd.issue == "renvoi_domicile" {
            let pid = cmd
                .recupere_par_personne_id
                .ok_or(EntDbError::SaisieInvalide(
                    "la personne qui récupère l'élève est obligatoire",
                ))?;
            recupere_nom = Some(
                self.personne_habilitee_a_recuperer(
                    etab,
                    courant.eleve_id,
                    pid,
                    self.jour_local(etab, maintenant).await?,
                )
                .await?
                .ok_or(EntDbError::SaisieInvalide(
                    "personne non habilitée à récupérer l'élève",
                ))?,
            );
        }
        let champs = self.infirmerie_repo().champs();
        let soins_s = match cmd.soins.as_deref() {
            Some(s) => Some(champs.sceller(
                "ent_infirmerie_passage",
                "soins",
                courant.id,
                &texte(s, 4000)?,
            )?),
            None => None,
        };
        let mut tx = tenant(self.pool(), etab).await?;
        // Socle 34 S0 (SD-14) : la clôture n'a lieu qu'une fois (`cloture_le`, migration 720) ; un passage clôturé ne se
        // réécrit plus que par une correction tracée (`corriger_passage_for_actor`).
        let cloture = sqlx::query(
            "UPDATE ent_infirmerie_passage SET
                heure_sortie = COALESCE($3, heure_sortie), issue = $4,
                soins = COALESCE($5, soins), recupere_par_nom = $6, recupere_par_personne_id = $7,
                cloture_le = now(), updated_at = now()
              WHERE etablissement_id = $1 AND id = $2 AND cloture_le IS NULL",
        )
        .bind(etab)
        .bind(courant.id)
        .bind(cmd.heure_sortie)
        .bind(&cmd.issue)
        .bind(soins_s)
        .bind(&recupere_nom)
        .bind(cmd.recupere_par_personne_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if cloture.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "passage déjà clôturé : passez par une correction motivée",
            ));
        }
        if cmd.issue == "renvoi_domicile" {
            evenement(
                &mut tx,
                etab,
                types_sante::RENVOI_DOMICILE,
                courant.id,
                Some(courant.eleve_id),
                json!({ "passage_id": courant.id, "jour": courant.jour.to_string() }),
                acteur,
            )
            .await?;
        }
        if courant.famille_information != "informee" && doit_informer(&courant.motif, &cmd.issue) {
            informer_famille_tx(
                &mut tx,
                etab,
                courant.id,
                courant.eleve_id,
                courant.jour,
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.lire_passage(etab, courant.id).await
    }

    /// Socle 34 S0 (SD-14) : correction d'un passage **clôturé** (issue, soins ou heure de sortie), toujours motivée et
    /// tracée en ajout seul (`ent_infirmerie_passage_correction` : qui, quand, motif, valeurs avant et après ; les soins
    /// y sont scellés). Le renvoi au domicile ne s'obtient jamais par correction (il exige le contrôle de remise de la
    /// clôture) ; un passage non clôturé se clôture, il ne se corrige pas. Le déclencheur de la migration 720 refuse toute
    /// réécriture qui ne passe pas par ici.
    #[allow(clippy::too_many_arguments)]
    pub async fn corriger_passage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        passage_id: Uuid,
        champ: &str,
        valeur: &str,
        motif: &str,
    ) -> Result<PassageSante, EntDbError> {
        self.exiger_module_sante(etab).await?;
        let mut courant = self.lire_passage(etab, passage_id).await?;
        self.exiger_sante(etab, acteur, role, Action::SanteSaisir, courant.eleve_id)
            .await?;
        let motif = texte(motif, 300)?;
        if motif.chars().count() < 5 {
            return Err(EntDbError::SaisieInvalide(
                "le motif de la correction est obligatoire",
            ));
        }
        self.ouvrir_passage(&mut courant)?;
        let correction_id = Uuid::new_v4();
        let champs = self.infirmerie_repo().champs();
        // (avant, après) écrits dans la correction ; valeur scellée pour la colonne du passage.
        let (avant, apres, nouvelle): (Option<String>, Option<String>, String) = match champ {
            "issue" => {
                let v = valeur.trim();
                if !ISSUES.contains(&v) || v == "non_renseignee" || v == "renvoi_domicile" {
                    return Err(invalide());
                }
                if courant.issue == "renvoi_domicile" {
                    // Le départ de l'élève a eu lieu : il reste la preuve de la remise.
                    return Err(EntDbError::SaisieInvalide(
                        "un renvoi au domicile ne se corrige pas",
                    ));
                }
                (
                    Some(courant.issue.clone()),
                    Some(v.to_string()),
                    v.to_string(),
                )
            }
            "soins" => {
                let v = texte(valeur, 4000)?;
                (
                    Some(champs.sceller(
                        "ent_infirmerie_passage_correction",
                        "avant",
                        correction_id,
                        &courant.soins,
                    )?),
                    Some(champs.sceller(
                        "ent_infirmerie_passage_correction",
                        "apres",
                        correction_id,
                        &v,
                    )?),
                    champs.sceller("ent_infirmerie_passage", "soins", courant.id, &v)?,
                )
            }
            "heure_sortie" => {
                let v =
                    NaiveTime::parse_from_str(valeur.trim(), "%H:%M").map_err(|_| invalide())?;
                (
                    courant.heure_sortie.map(|h| h.format("%H:%M").to_string()),
                    Some(v.format("%H:%M").to_string()),
                    v.format("%H:%M").to_string(),
                )
            }
            _ => return Err(invalide()),
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let clos: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT cloture_le FROM ent_infirmerie_passage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(courant.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !matches!(clos, Some(Some(_))) {
            return Err(EntDbError::ConflitDossier(
                "passage non clôturé : clôturez-le plutôt que de le corriger",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_infirmerie_passage_correction
                (id, etablissement_id, passage_id, eleve_id, champ, avant, apres, motif, corrige_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(correction_id)
        .bind(etab)
        .bind(courant.id)
        .bind(courant.eleve_id)
        .bind(champ)
        .bind(&avant)
        .bind(&apres)
        .bind(&motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("SELECT set_config('app.san_correction_passage', $1, true)")
            .bind(courant.id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let sql = match champ {
            "issue" => "UPDATE ent_infirmerie_passage SET issue = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2",
            "soins" => "UPDATE ent_infirmerie_passage SET soins = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2",
            _ => "UPDATE ent_infirmerie_passage SET heure_sortie = $3::time, updated_at = now() WHERE etablissement_id = $1 AND id = $2",
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(courant.id)
            .bind(&nouvelle)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("SELECT set_config('app.san_correction_passage', '', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.lire_passage(etab, courant.id).await
    }

    /// SAN-03 : informer la famille (notification sans détail médical), à la demande.
    pub async fn informer_famille_passage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        passage_id: Uuid,
    ) -> Result<PassageSante, EntDbError> {
        self.exiger_module_sante(etab).await?;
        let p = self.lire_passage(etab, passage_id).await?;
        self.exiger_sante(etab, acteur, role, Action::SanteSaisir, p.eleve_id)
            .await?;
        if p.famille_information == "informee" {
            return Ok(p);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        informer_famille_tx(&mut tx, etab, p.id, p.eleve_id, p.jour, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.lire_passage(etab, passage_id).await
    }

    /// Jour local de l'établissement à un instant (fuseau de l'établissement, comme l'internat).
    async fn jour_local(
        &self,
        etab: Uuid,
        instant: DateTime<Utc>,
    ) -> Result<NaiveDate, EntDbError> {
        let mut tx = tenant(self.pool(), etab).await?;
        let jour: NaiveDate = sqlx::query_scalar(
            "SELECT ($1::timestamptz AT TIME ZONE ent_internat_fuseau($2))::date",
        )
        .bind(instant)
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(jour)
    }

    /// Nom de la personne si elle peut récupérer l'élève. **La règle n'est pas réécrite ici** : elle passe par la fonction de
    /// remise unique de l'internat (`ent_internat_remise`) : titulaire en exercice, personne autorisée à récupérer, tiers
    /// autorisé ; une interdiction (chaîne de fusions comprise) bloque toujours ; un acte posé par une personne devenue
    /// visée ou privée de son droit ne vaut plus. Le jour est celui que l'appelant fixe (la clôture, pas le passage).
    pub(crate) async fn personne_habilitee_a_recuperer(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        personne_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<String>, EntDbError> {
        let mut tx = tenant(self.pool(), etab).await?;
        let ok = crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
            &mut tx,
            etab,
            eleve_id,
            personne_id,
            jour,
        )
        .await?;
        let nom: Option<(Option<String>, String)> = if ok {
            sqlx::query_as(
                "SELECT prenom, nom FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(personne_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        } else {
            None
        };
        tx.commit().await.map_err(db)?;
        // Même libellé que `Personne::libelle` : « Prénom NOM », ou le nom seul.
        Ok(nom.map(
            |(p, n)| match p.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                Some(p) => format!("{p} {n}"),
                None => n,
            },
        ))
    }

    async fn lire_passage(&self, etab: Uuid, id: Uuid) -> Result<PassageSante, EntDbError> {
        let mut tx = tenant(self.pool(), etab).await?;
        let row: Option<PassageSante> = sqlx::query_as(&format!(
            "SELECT {COLONNES_PASSAGE} FROM ent_infirmerie_passage p
               JOIN ent_eleve e ON e.id = p.eleve_id AND e.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut p = row.ok_or_else(introuvable)?;
        self.ouvrir_passage(&mut p)?;
        Ok(p)
    }

    fn ouvrir_passage(&self, p: &mut PassageSante) -> Result<(), EntDbError> {
        let c = self.infirmerie_repo().champs();
        p.note_soins = c.ouvrir("ent_infirmerie_passage", "note_soins", p.id, &p.note_soins)?;
        p.soins = c.ouvrir("ent_infirmerie_passage", "soins", p.id, &p.soins)?;
        Ok(())
    }

    /// Tableau du jour (ou d'un élève) : passages couverts par `sante.lire`. La famille
    /// ne voit que les passages marqués visibles, sans note ni soins.
    pub async fn passages_sante_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<PassageSante>, EntDbError> {
        self.exiger_module_sante(etab).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let personnel = match eleve_id {
            Some(e) => {
                self.est_personnel_sante(etab, acteur, role, Action::SanteLire, e)
                    .await?
            }
            None => {
                self.a_action_quelconque(etab, acteur, role, Action::SanteLire)
                    .await?
            }
        };
        if !personnel {
            // Famille / élève : uniquement les passages d'un élève précis qui les concerne.
            let e = eleve_id.ok_or(EntDbError::Forbidden)?;
            let autorise = match parsed {
                Role::Parent => self.famille_sante_autorisee(etab, acteur, e).await?,
                Role::Eleve => self.eleve_id_for_compte(etab, acteur).await? == Some(e),
                _ => false,
            };
            if !autorise {
                return Err(EntDbError::Forbidden);
            }
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let mut rows: Vec<PassageSante> = sqlx::query_as(&format!(
            "SELECT {COLONNES_PASSAGE} FROM ent_infirmerie_passage p
               JOIN ent_eleve e ON e.id = p.eleve_id AND e.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1
                AND ($2::uuid IS NULL OR p.eleve_id = $2)
                AND ($3::date IS NULL OR p.jour = $3)
              ORDER BY p.jour DESC, p.created_at DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(if eleve_id.is_none() {
            Some(jour.unwrap_or_else(today_utc))
        } else {
            jour
        })
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if personnel {
            if eleve_id.is_none() {
                if let Some(ens) = self
                    .eleves_autorises(etab, acteur, role, Action::SanteLire)
                    .await?
                {
                    rows.retain(|p| ens.contains(&p.eleve_id));
                }
            }
            for p in rows.iter_mut() {
                self.ouvrir_passage(p)?;
            }
            self.tracer_acces_sante(etab, acteur, role, eleve_id, "passages")
                .await?;
        } else {
            // Socle 34 S0 (SD-08) : `visible_famille` ne sert plus rien tant que le cabinet (S5) n'existe pas ; la
            // famille et l'élève apprennent un passage par l'avis neutre, jamais par le registre.
            rows.clear();
            for p in rows.iter_mut() {
                p.note_soins.clear();
                p.soins.clear();
                p.recupere_par_nom = None;
            }
        }
        Ok(rows)
    }

    // -----------------------------------------------------------------------
    // Fiche d'urgence
    // -----------------------------------------------------------------------

    /// Fiche d'urgence imprimable. Niveau « complet » : personnel de santé
    /// (`sante.lire`). Niveau « minimal » : encadrants (`sante.urgence_lire`) — contacts,
    /// contraintes publiées, trousse ; ni diagnostic, ni traitement, ni protocole.
    /// Chaque consultation est journalisée.
    pub async fn fiche_urgence_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<FicheUrgence, EntDbError> {
        self.fiche_urgence_a(etab, acteur, role, eleve_id, Utc::now())
            .await
    }

    /// Comme [`Self::fiche_urgence_for_actor`], à un instant donné (horloge injectée).
    pub async fn fiche_urgence_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheUrgence, EntDbError> {
        self.fiche_urgence_interne(etab, acteur, role, eleve_id, maintenant, None)
            .await
    }

    /// Fiche d'urgence. `urgence` (socle 34, lot S1, SAN-307) : ouverture en urgence par la vie scolaire, avec un motif
    /// d'une liste fermée ; toujours **minimale**, pour tout élève de l'établissement, tracée en contexte « urgence » et
    /// signalée au cercle de soins (jamais refusée au-delà du seuil : signalée).
    pub(crate) async fn fiche_urgence_interne(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        maintenant: DateTime<Utc>,
        urgence: Option<&'static str>,
    ) -> Result<FicheUrgence, EntDbError> {
        self.exiger_module_sante(etab).await?;
        self.exiger_eleve_existe(etab, eleve_id).await?;
        // E6 : un élève protégé est introuvable d'un tiers (défense en profondeur, en plus de la couche HTTP).
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        let complet = urgence.is_none()
            && self
                .est_personnel_sante(etab, acteur, role, Action::SanteLire, eleve_id)
                .await?;
        let permis = if urgence.is_some() {
            self.a_action_etablissement(etab, acteur, role, Action::SanteUrgenceOuvrir)
                .await?
        } else {
            complet
                || self
                    .staff_eleve(etab, acteur, role, Action::SanteUrgenceLire, eleve_id)
                    .await?
        };
        if !permis {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let (nom, prenom, classe, naissance): (String, String, Option<String>, Option<NaiveDate>) =
            sqlx::query_as(
                "SELECT nom, prenom, classe, date_naissance FROM ent_eleve
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let trousse: Option<(bool, String)> = sqlx::query_as(
            "SELECT trousse_urgence, trousse_lieu FROM ent_pai
              WHERE etablissement_id = $1 AND eleve_id = $2 AND actif",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let contraintes: Vec<ContrainteRow> = sqlx::query_as(
            "SELECT id, eleve_id, code, audiences, source, date_debut, date_fin
               FROM ent_contrainte_publiee
              WHERE etablissement_id = $1 AND eleve_id = $2 AND actif
                AND date_debut <= ent_aujourdhui_etab($1) AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))
                AND ($3 OR audiences && ARRAY['enseignants', 'sorties']::text[])
              ORDER BY code",
        )
        .bind(etab)
        .bind(eleve_id)
        // Niveau minimal : jamais les contraintes réservées à la restauration (allergie alimentaire).
        .bind(complet)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // M2 : « peut récupérer » n'est JAMAIS réécrit ici (ni « toujours vrai » pour un responsable, ni la case du contact) :
        // il vient de la fonction unique de remise de l'internat, au jour local, interdictions et pertes de droit comprises.
        let jour = self.jour_local(etab, maintenant).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let mut peut: std::collections::HashMap<Uuid, bool> = std::collections::HashMap::new();
        let responsables_bruts = self.responsables_bruts(etab, eleve_id).await?;
        let contacts_bruts = self.contacts_bruts(etab, eleve_id).await?;
        let personnes = responsables_bruts
            .iter()
            .filter(|r| r.actif)
            .map(|r| r.personne.id)
            .chain(
                contacts_bruts
                    .iter()
                    .filter(|c| c.statut == "valide")
                    .map(|c| c.personne.id),
            );
        for pid in personnes {
            if let std::collections::hash_map::Entry::Vacant(v) = peut.entry(pid) {
                v.insert(
                    crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
                        &mut tx, etab, eleve_id, pid, jour,
                    )
                    .await?,
                );
            }
        }
        tx.commit().await.map_err(db)?;
        let responsables = responsables_bruts
            .into_iter()
            .filter(|r| r.actif)
            .map(|r| PersonneUrgence {
                personne_id: r.personne.id,
                nom: r.personne.libelle(),
                relation: r.lien,
                telephone: r.personne.telephone,
                telephone_2: r.personne.telephone_2,
                peut_recuperer: peut.get(&r.personne.id).copied().unwrap_or(false),
            })
            .collect();
        let contacts = contacts_bruts
            .into_iter()
            .filter(|c| c.statut == "valide")
            .map(|c| PersonneUrgence {
                personne_id: c.personne.id,
                nom: c.personne.libelle(),
                relation: c.relation,
                telephone: c.personne.telephone,
                telephone_2: c.personne.telephone_2,
                peut_recuperer: peut.get(&c.personne.id).copied().unwrap_or(false),
            })
            .collect();
        let (mut protocole, mut medecin, mut tel) = (None, None, None);
        if complet {
            if let Some(p) = self.infirmerie_repo().get_pai(etab, eleve_id).await? {
                if p.actif && !p.protocole_urgence.is_empty() {
                    protocole = Some(p.protocole_urgence);
                }
            }
            if let Some(f) = self.infirmerie_repo().get_fiche(etab, eleve_id).await? {
                medecin = f.medecin_nom;
                tel = f.urgence_tel;
            }
        }
        match urgence {
            Some(motif) => {
                self.tracer_acces_sante_urgence(
                    etab,
                    acteur,
                    role,
                    eleve_id,
                    "fiche_urgence",
                    motif,
                )
                .await?
            }
            None => {
                let categorie = if complet {
                    "fiche_urgence_complete"
                } else {
                    "fiche_urgence"
                };
                self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), categorie)
                    .await?
            }
        }
        let (trousse_ok, trousse_lieu) = trousse.unwrap_or((false, String::new()));
        Ok(FicheUrgence {
            eleve_id,
            nom,
            prenom,
            classe,
            date_naissance: naissance,
            niveau: if complet { "complete" } else { "minimale" }.into(),
            genere_le: maintenant,
            responsables,
            contacts,
            contraintes: contraintes.into_iter().map(|c| c.vue(false)).collect(),
            trousse_urgence: trousse_ok,
            trousse_lieu,
            consigne_generale: CONSIGNE_URGENCE.into(),
            protocole_urgence: protocole,
            medecin_nom: medecin,
            urgence_tel: tel,
        })
    }

    // -----------------------------------------------------------------------
    // Protocoles d'urgence (SAN-08)
    // -----------------------------------------------------------------------

    pub async fn protocoles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ProtocoleSante>, EntDbError> {
        self.exiger_module_sante(etab).await?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::SanteLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query_as(
            "SELECT id, titre, categorie, contenu, version, actif, updated_at
               FROM ent_sante_protocole WHERE etablissement_id = $1 ORDER BY actif DESC, titre",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn enregistrer_protocole_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: EnregistrerProtocole,
    ) -> Result<ProtocoleSante, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let etab = cmd.etablissement_id;
        self.exiger_action_etab(etab, acteur, role, Action::SanteSaisir)
            .await?;
        let titre = texte(&cmd.titre, 120)?;
        let contenu = texte(&cmd.contenu, 8000)?;
        if titre.is_empty() || !["urgence", "traitement", "autre"].contains(&cmd.categorie.as_str())
        {
            return Err(invalide());
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let id = cmd.id.unwrap_or_else(Uuid::new_v4);
        let p: ProtocoleSante = sqlx::query_as(
            "INSERT INTO ent_sante_protocole
                (id, etablissement_id, titre, categorie, contenu, actif, mis_a_jour_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (id) DO UPDATE SET
                titre = EXCLUDED.titre, categorie = EXCLUDED.categorie,
                contenu = EXCLUDED.contenu, actif = EXCLUDED.actif,
                version = ent_sante_protocole.version + 1,
                mis_a_jour_par_user_id = EXCLUDED.mis_a_jour_par_user_id, updated_at = now()
              WHERE ent_sante_protocole.etablissement_id = EXCLUDED.etablissement_id
             RETURNING id, titre, categorie, contenu, version, actif, updated_at",
        )
        .bind(id)
        .bind(etab)
        .bind(&titre)
        .bind(&cmd.categorie)
        .bind(&contenu)
        .bind(cmd.actif)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                EntDbError::ConflitDossier("un protocole porte déjà ce titre")
            }
            _ => EntDbError::Domain(map_sqlx("sante_protocole", e)),
        })?;
        evenement(
            &mut tx,
            etab,
            types_sante::PROTOCOLE_MIS_A_JOUR,
            p.id,
            None,
            json!({ "protocole_id": p.id, "version": p.version }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }
}

#[derive(Debug, sqlx::FromRow)]
struct ContrainteLigne {
    id: Uuid,
    eleve_id: Uuid,
    code: String,
    audiences: Vec<String>,
    source: String,
    date_debut: NaiveDate,
    date_fin: Option<NaiveDate>,
    nom: String,
    prenom: String,
    classe: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn publier_contrainte_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    code: &str,
    audiences: &[Audience],
    source: &str,
    source_id: Option<Uuid>,
    date_debut: NaiveDate,
    date_fin: Option<NaiveDate>,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    let auds: Vec<String> = audiences.iter().map(|a| a.as_str().to_string()).collect();
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO ent_contrainte_publiee
            (id, etablissement_id, eleve_id, code, audiences, source, source_id, date_debut,
             date_fin, publie_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT (etablissement_id, eleve_id, code) WHERE actif DO UPDATE SET
            audiences = EXCLUDED.audiences,
            -- Une publication manuelle ne détache pas une contrainte dérivée du PAI.
            source = CASE WHEN ent_contrainte_publiee.source = 'pai' AND EXCLUDED.source = 'manuel'
                          THEN ent_contrainte_publiee.source ELSE EXCLUDED.source END,
            source_id = CASE WHEN ent_contrainte_publiee.source = 'pai' AND EXCLUDED.source = 'manuel'
                             THEN ent_contrainte_publiee.source_id ELSE EXCLUDED.source_id END,
            date_debut = EXCLUDED.date_debut,
            date_fin = EXCLUDED.date_fin, publie_par_user_id = EXCLUDED.publie_par_user_id
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve_id)
    .bind(code)
    .bind(&auds)
    .bind(source)
    .bind(source_id)
    .bind(date_debut)
    .bind(date_fin)
    .bind(acteur)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    // Ni code ni libellé dans l'événement : les destinataires relisent la contrainte
    // avec leurs droits.
    evenement(
        conn,
        etab,
        types_sante::CONTRAINTE_PUBLIEE,
        id,
        Some(eleve_id),
        json!({ "contrainte_id": id, "audiences": auds }),
        acteur,
    )
    .await?;
    Ok(id)
}

async fn retirer_contraintes_source(
    conn: &mut PgConnection,
    pai: &Pai,
    code: Option<&str>,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let retirees: Vec<(Uuid,)> = sqlx::query_as(
        "UPDATE ent_contrainte_publiee SET actif = false, retire_at = now()
          WHERE etablissement_id = $1 AND eleve_id = $2 AND source = 'pai' AND source_id = $3
            AND actif AND ($4::text IS NULL OR code = $4)
         RETURNING id",
    )
    .bind(pai.etablissement_id)
    .bind(pai.eleve_id)
    .bind(pai.id)
    .bind(code)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id,) in retirees {
        evenement(
            conn,
            pai.etablissement_id,
            types_sante::CONTRAINTE_RETIREE,
            id,
            Some(pai.eleve_id),
            json!({ "contrainte_id": id }),
            acteur,
        )
        .await?;
    }
    Ok(())
}

/// Marque la famille informée et publie `infirmerie.famille_informee` (la notification
/// est produite par le consommateur d'événements ; elle ne contient aucun détail médical).
async fn informer_famille_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    passage_id: Uuid,
    eleve_id: Uuid,
    jour: NaiveDate,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let maj = sqlx::query(
        "UPDATE ent_infirmerie_passage SET famille_information = 'informee',
            famille_informee_at = now(), famille_informee_par = $3, updated_at = now()
          WHERE etablissement_id = $1 AND id = $2 AND famille_information <> 'informee'",
    )
    .bind(etab)
    .bind(passage_id)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    // Deux appels concurrents : un seul événement, donc une seule notification.
    if maj.rows_affected() == 0 {
        return Ok(());
    }
    evenement(
        conn,
        etab,
        types_sante::FAMILLE_INFORMEE,
        passage_id,
        Some(eleve_id),
        json!({ "passage_id": passage_id, "jour": jour.to_string() }),
        acteur,
    )
    .await
}

/// Traces de consultation (domaine `consultation`) qui portent sur la santé de l'élève.
const TRACES_SANTE: &[&str] = &[
    "pai",
    "pai_piece",
    "lien_pai_piece",
    "pai_organisation",
    "pai_a_reviser",
    "fiche_sante",
    "fiche_sante_pdf",
    "passages_infirmerie",
];
/// Traces de consultation qui portent sur le dossier du psychologue.
const TRACES_PSY: &[&str] = &["dossier_psy", "entretiens_psy"];

/// Socle 34 S0 (contre-revue M3) : la trace est-elle cachée au lecteur (`lecteur` : résultat de
/// [`PgEnt::lecteur_traces_sante`]) ?
pub(crate) fn trace_sante_cachee(domaine: &str, action: &str, lecteur: (bool, bool)) -> bool {
    let (sante, psy) = lecteur;
    domaine == "consultation"
        && ((!sante && TRACES_SANTE.contains(&action)) || (!psy && TRACES_PSY.contains(&action)))
}

/// Socle 34 S0 (SD-04, RP1-20) : hors infirmerie, le personnel voit la dispense (élève, dates, matière) mais ni le
/// commentaire libre, qui porte le motif médical, ni le motif « médical » lui-même (servi comme « autre ») : l'arrêté
/// « SAGESSE » ne donne au chef, au CPE et aux professeurs que le nom de l'élève dispensé. La famille et l'élève
/// gardent leur propre dispense entière.
pub(crate) fn masquer_dispenses_vs(role: Role, l: &mut [domain_eleve::DispenseVs]) {
    if role.is_staff() && role != Role::Infirmerie {
        for d in l.iter_mut() {
            d.commentaire.clear();
            if d.motif == domain_eleve::DispenseVsMotif::Medical {
                d.motif = domain_eleve::DispenseVsMotif::Autre;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimisation : aucun libellé du catalogue ne nomme une pathologie, un
    /// traitement ou un symptôme ; la contrainte, jamais le diagnostic.
    #[test]
    fn catalogue_sans_vocabulaire_medical() {
        const INTERDITS: &[&str] = &[
            "asthme",
            "diabète",
            "diabete",
            "épilep",
            "epilep",
            "anaphyl",
            "allergi",
            "crise",
            "insuline",
            "ventoline",
            "traitement",
            "médicament",
            "medicament",
            "diagnostic",
            "maladie",
            "handicap",
            "trouble",
            "syndrome",
            "cardiaque",
            "cancer",
            "autisme",
            "dys",
            "tdah",
            "ordonnance",
            "épipen",
            "epipen",
        ];
        let mut vus = std::collections::HashSet::new();
        for e in CATALOGUE_CONTRAINTES {
            assert!(vus.insert(e.code), "code en double : {}", e.code);
            assert!(!e.audiences.is_empty());
            let l = e.libelle.to_lowercase();
            let c = e.code.to_lowercase();
            for m in INTERDITS {
                assert!(!l.contains(m), "libellé « {} » contient « {m} »", e.libelle);
                assert!(!c.contains(m), "code « {} » contient « {m} »", e.code);
            }
        }
    }

    #[test]
    fn regle_information_famille() {
        assert!(doit_informer("accident", "retour_classe"));
        assert!(doit_informer("soins", "famille_appelee"));
        assert!(doit_informer("malaise", "renvoi_domicile"));
        assert!(!doit_informer("soins", "retour_classe"));
        assert!(!doit_informer("malaise", "non_renseignee"));
    }

    #[test]
    fn revision_un_an_apres() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        assert_eq!(un_an_apres(d), NaiveDate::from_ymd_opt(2027, 9, 1).unwrap());
        let bissextile = NaiveDate::from_ymd_opt(2028, 2, 29).unwrap();
        assert_eq!(
            un_an_apres(bissextile),
            NaiveDate::from_ymd_opt(2029, 2, 28)
                .unwrap_or(bissextile + chrono::Duration::days(365))
        );
    }

    #[test]
    fn extras_exigent_un_lieu_pour_la_trousse() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let mut e = ExtrasPai::par_defaut(d);
        assert!(e.valider(d).is_ok());
        e.trousse_urgence = true;
        assert!(e.valider(d).is_err());
        e.trousse_lieu = "infirmerie".into();
        assert!(e.valider(d).is_ok());
        e.date_revision = Some(d - chrono::Duration::days(1));
        assert!(e.valider(d).is_err());
    }
}
