//! Socle 35 inclusion, lot IN9 : transitions, dossier de liaison (`35_INCLUSION.md` §9.11, §13.11 ; INC-250 à 253, 280 ;
//! R-INC17). Migration 6430.
//!
//! - **Départ** (INC-250 à 252, 280) : la gestion propose un dossier de liaison (les mesures **en vigueur** de l'élève,
//!   figées par une empreinte) ; le titulaire de l'autorité parentale (mineur) ou l'élève (majeur) y répond par un
//!   **accord** ou une **opposition** ; la gestion ne le transmet (papier ou lien) qu'avec un accord et sans opposition.
//!   Rien n'est jamais transmis automatiquement ; jamais de santé ni de suivi social, des codes du catalogue seulement.
//! - **Arrivée** (INC-253, CINC-01) : la gestion enregistre ce qu'un autre établissement transmet ; les mesures ne
//!   s'appliquent qu'après **relecture** de la gestion, comme aménagements saisis (la nouvelle signature se fait à la
//!   première révision du dossier).
//!
//! Tout est cloisonné par établissement (RLS) ; les élèves sous confidentialité renforcée n'existent pas pour un tiers ;
//! l'IA ne lit rien de ce lot (R-INC19).

use chrono::NaiveDate;
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer};
use crate::inclusion_in2::eleve_actif;
use crate::inclusion_in2b::{codes_valides, empreinte};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::sante_s3::{eleve_majeur, est_titulaire};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PROPOSEE: &str = "inclusion.liaison_proposee";
    pub const ACCORD: &str = "inclusion.liaison_accord";
    pub const OPPOSITION: &str = "inclusion.opposition";
    pub const TRANSMISE: &str = "inclusion.liaison_transmise";
    pub const RECUE: &str = "inclusion.liaison_recue";
}

const CORRESPONDANT_MAX: usize = 120;
const LISTE_MAX: i64 = 300;

#[derive(Debug, Clone, Deserialize)]
pub struct ProposerLiaison {
    pub eleve_id: Uuid,
    /// Établissement de destination (texte court, sans donnée de l'élève).
    pub correspondant: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RecevoirLiaison {
    pub eleve_id: Uuid,
    /// Établissement d'origine.
    pub correspondant: String,
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseLiaison {
    /// `accord` ou `opposition`.
    pub reponse: String,
    pub empreinte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TransmettreLiaison {
    /// `papier` ou `lien`.
    pub mode: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReponseVue {
    pub partie: String,
    pub reponse: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiaisonVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub sens: String,
    pub correspondant: String,
    pub statut: String,
    pub empreinte: String,
    pub mesures: Vec<String>,
    /// Libellés du catalogue, dans le même ordre : ce que la famille lit avant de répondre.
    pub mesures_libelles: Vec<String>,
    pub mode_transmission: Option<String>,
    pub transmise_le: Option<NaiveDate>,
    pub relue_le: Option<NaiveDate>,
    /// Gestion seulement : les réponses recueillies.
    pub reponses: Vec<ReponseVue>,
    /// Famille et élève majeur : une réponse est attendue de vous.
    pub a_repondre: bool,
}

fn canonique(
    id: Uuid,
    eleve: Uuid,
    sens: &str,
    correspondant: &str,
    codes_tries: &[String],
) -> String {
    format!(
        "inc-li-v1|{id}|{eleve}|{sens}|{correspondant}|{}",
        codes_tries.join(",")
    )
}

fn correspondant_valide(c: &str) -> Result<String, EntDbError> {
    let c = c.trim();
    if c.is_empty() || c.chars().count() > CORRESPONDANT_MAX || c.contains(['\r', '\n']) {
        return Err(refus(
            RefusMetier::Invalide,
            "Le nom de l'établissement tient en 120 caractères au plus, sur une ligne.",
        ));
    }
    Ok(c.to_string())
}

type Ligne = (
    Uuid,
    Uuid,
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<NaiveDate>,
    Option<NaiveDate>,
);

const SELECT_LIAISON: &str =
    "SELECT l.id, l.eleve_id, e.nom, e.prenom, l.sens, l.correspondant, l.statut, l.empreinte,
            l.mode_transmission, l.transmise_le, l.relue_le
       FROM ent_inc_liaison l JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id";

async fn vue_de(
    conn: &mut PgConnection,
    etab: Uuid,
    l: Ligne,
    avec_reponses: bool,
    a_repondre: bool,
) -> Result<LiaisonVue, EntDbError> {
    let mesures: Vec<String> = sqlx::query_scalar("SELECT code FROM ent_inc_liaison_mesure WHERE etablissement_id = $1 AND liaison_id = $2 ORDER BY code")
        .bind(etab).bind(l.0).fetch_all(&mut *conn).await.map_err(db)?;
    let reponses: Vec<ReponseVue> = if avec_reponses {
        let r: Vec<(String, String)> = sqlx::query_as("SELECT partie, reponse FROM ent_inc_liaison_reponse WHERE etablissement_id = $1 AND liaison_id = $2 ORDER BY repondu_le")
            .bind(etab).bind(l.0).fetch_all(&mut *conn).await.map_err(db)?;
        r.into_iter()
            .map(|(partie, reponse)| ReponseVue { partie, reponse })
            .collect()
    } else {
        Vec::new()
    };
    let mesures_libelles = mesures
        .iter()
        .map(|c| {
            crate::accompagnement::amenagement_du_catalogue(c)
                .map_or_else(|| c.clone(), |a| a.libelle.to_string())
        })
        .collect();
    Ok(LiaisonVue {
        mesures_libelles,
        id: l.0,
        eleve_id: l.1,
        nom: l.2,
        prenom: l.3,
        sens: l.4,
        correspondant: l.5,
        statut: l.6.clone(),
        empreinte: l.7,
        mesures,
        mode_transmission: l.8,
        transmise_le: l.9,
        relue_le: l.10,
        reponses,
        a_repondre: a_repondre && matches!(l.6.as_str(), "proposee" | "accordee"),
    })
}

async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    avec_reponses: bool,
) -> Result<LiaisonVue, EntDbError> {
    let l: Ligne = sqlx::query_as(&format!(
        "{SELECT_LIAISON} WHERE l.etablissement_id = $1 AND l.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    vue_de(conn, etab, l, avec_reponses, false).await
}

impl PgEnt {
    async fn in9_gestion(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.in1_gestionnaire(conn, etab, acteur, role)
            .await
            .map(|_| ())
    }

    /// Charge une liaison pour la gestion, verrouillée ; renvoie (élève, sens, statut).
    async fn in9_liaison_gestion(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Uuid, String, String), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        self.in9_gestion(conn, etab, acteur, role)
            .await
            .map_err(|e| match e {
                EntDbError::Forbidden => introuvable(),
                e => e,
            })?;
        let r: (Uuid, String, String) = sqlx::query_as("SELECT eleve_id, sens, statut FROM ent_inc_liaison WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(conn, etab, acteur, role, r.0)
            .await?;
        Ok(r)
    }

    /// Propose le dossier de liaison d'un élève qui part (INC-250) : ses mesures en vigueur, figées.
    pub async fn inclusion_liaison_proposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: ProposerLiaison,
    ) -> Result<LiaisonVue, EntDbError> {
        let correspondant = correspondant_valide(&p.correspondant)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in9_gestion(&mut tx, etab, acteur, role).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, p.eleve_id)
            .await?;
        eleve_actif(&mut tx, etab, p.eleve_id).await?;
        let codes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT m.code FROM ent_inc_version v
               JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
               JOIN ent_inc_version_mesure m ON m.etablissement_id = v.etablissement_id AND m.version_id = v.id
              WHERE v.etablissement_id = $1 AND d.eleve_id = $2 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL
                AND v.abandonnee_le IS NULL ORDER BY m.code LIMIT 60")
            .bind(etab).bind(p.eleve_id).fetch_all(&mut *tx).await.map_err(db)?;
        if codes.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucune mesure en vigueur à transmettre pour cet élève.",
            ));
        }
        // Une opposition reste : aucun nouveau dossier vers le même établissement pour ce même élève.
        let opposee: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_inc_liaison WHERE etablissement_id = $1 AND eleve_id = $2 AND sens = 'depart' AND statut = 'opposee' AND lower(correspondant) = lower($3))")
            .bind(etab).bind(p.eleve_id).bind(&correspondant).fetch_one(&mut *tx).await.map_err(db)?;
        if opposee {
            return Err(refus(
                RefusMetier::Conflit,
                "Une opposition a déjà été enregistrée pour cet établissement.",
            ));
        }
        let id = Uuid::new_v4();
        let emp = empreinte(&canonique(id, p.eleve_id, "depart", &correspondant, &codes));
        let ins = sqlx::query("INSERT INTO ent_inc_liaison (id, etablissement_id, eleve_id, sens, correspondant, empreinte, statut, cree_par) VALUES ($1, $2, $3, 'depart', $4, $5, 'proposee', $6)")
            .bind(id).bind(etab).bind(p.eleve_id).bind(&correspondant).bind(&emp).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Un dossier de liaison est déjà en cours pour cet élève.",
                ));
            }
        }
        ins.map_err(db)?;
        for c in &codes {
            sqlx::query("INSERT INTO ent_inc_liaison_mesure (id, etablissement_id, liaison_id, code) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(c).execute(&mut *tx).await.map_err(db)?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(p.eleve_id),
            "liaison",
            "creer",
        )
        .await?;
        evenement(&mut tx, etab, types::PROPOSEE, id, Some(p.eleve_id), acteur).await?;
        let v = charger(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre ce qu'un autre établissement transmet (INC-253).
    pub async fn inclusion_liaison_recevoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: RecevoirLiaison,
    ) -> Result<LiaisonVue, EntDbError> {
        let correspondant = correspondant_valide(&r.correspondant)?;
        let codes = codes_valides(&r.codes)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in9_gestion(&mut tx, etab, acteur, role).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, r.eleve_id)
            .await?;
        eleve_actif(&mut tx, etab, r.eleve_id).await?;
        let id = Uuid::new_v4();
        let emp = empreinte(&canonique(
            id,
            r.eleve_id,
            "arrivee",
            &correspondant,
            &codes,
        ));
        sqlx::query("INSERT INTO ent_inc_liaison (id, etablissement_id, eleve_id, sens, correspondant, empreinte, statut, cree_par) VALUES ($1, $2, $3, 'arrivee', $4, $5, 'recue', $6)")
            .bind(id).bind(etab).bind(r.eleve_id).bind(&correspondant).bind(&emp).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        for c in &codes {
            sqlx::query("INSERT INTO ent_inc_liaison_mesure (id, etablissement_id, liaison_id, code) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(c).execute(&mut *tx).await.map_err(db)?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(r.eleve_id),
            "liaison",
            "creer",
        )
        .await?;
        evenement(&mut tx, etab, types::RECUE, id, Some(r.eleve_id), acteur).await?;
        let v = charger(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Relecture d'un dossier reçu (CINC-01) : les mesures deviennent des aménagements saisis (portée cours et examen).
    pub async fn inclusion_liaison_relire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LiaisonVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, sens, statut) = self
            .in9_liaison_gestion(&mut tx, etab, acteur, role, id)
            .await?;
        if sens != "arrivee" || statut != "recue" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un dossier reçu et non relu se relit.",
            ));
        }
        eleve_actif(&mut tx, etab, eleve).await?;
        let codes: Vec<String> = sqlx::query_scalar("SELECT code FROM ent_inc_liaison_mesure WHERE etablissement_id = $1 AND liaison_id = $2 ORDER BY code")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        for c in &codes {
            // Un aménagement déjà actif de même code reste tel quel.
            sqlx::query("INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
                         VALUES ($1, $2, $3, $4, 'les_deux', ent_aujourdhui_etab($2), $5)
                         ON CONFLICT (etablissement_id, eleve_id, code) WHERE actif DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(c).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_inc_liaison SET statut = 'relue', relue_le = $3, relue_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(jour).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "liaison",
            "modifier",
        )
        .await?;
        let v = charger(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Transmet le dossier (INC-252) : accord obligatoire, aucune opposition.
    pub async fn inclusion_liaison_transmettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        t: TransmettreLiaison,
    ) -> Result<LiaisonVue, EntDbError> {
        if !matches!(t.mode.as_str(), "papier" | "lien") {
            return Err(refus(
                RefusMetier::Invalide,
                "Le mode de transmission est papier ou lien.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, sens, statut) = self
            .in9_liaison_gestion(&mut tx, etab, acteur, role, id)
            .await?;
        if sens != "depart" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un dossier de départ se transmet.",
            ));
        }
        match statut.as_str() {
            "accordee" => {}
            "proposee" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "La famille (ou l'élève majeur) doit d'abord donner son accord.",
                ))
            }
            "opposee" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "La transmission a fait l'objet d'une opposition.",
                ))
            }
            _ => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce dossier est déjà transmis ou abandonné.",
                ))
            }
        }
        let jour = jour_etab(&mut tx, etab).await?;
        // L'accord doit venir de la bonne partie à ce jour : un titulaire pour un mineur, l'élève s'il est devenu majeur.
        let partie = if eleve_majeur(&mut tx, etab, eleve, jour).await? {
            "eleve"
        } else {
            "titulaire"
        };
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_inc_liaison_reponse WHERE etablissement_id = $1 AND liaison_id = $2 AND partie = $3 AND reponse = 'accord')")
            .bind(etab).bind(id).bind(partie).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(refus(RefusMetier::Conflit, "L'accord n'est plus celui de la bonne personne (majorité atteinte) : demandez-le de nouveau."));
        }
        sqlx::query("UPDATE ent_inc_liaison SET statut = 'transmise', transmise_le = $3, transmise_par = $4, mode_transmission = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(jour).bind(acteur).bind(&t.mode).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "liaison",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::TRANSMISE, id, Some(eleve), acteur).await?;
        let v = charger(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Abandonne un dossier non transmis (départ) ou non relu (arrivée).
    pub async fn inclusion_liaison_abandonner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _, statut) = self
            .in9_liaison_gestion(&mut tx, etab, acteur, role, id)
            .await?;
        if !matches!(statut.as_str(), "proposee" | "accordee" | "recue") {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce dossier est déjà transmis, relu, refusé ou abandonné.",
            ));
        }
        sqlx::query("UPDATE ent_inc_liaison SET statut = 'abandonnee', abandonnee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "liaison",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les dossiers de liaison (gestion) : départs et arrivées, les plus récents d'abord.
    pub async fn inclusion_liaisons_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LiaisonVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in9_gestion(&mut tx, etab, acteur, role).await?;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT_LIAISON} WHERE l.etablissement_id = $1 AND l.statut <> 'abandonnee' ORDER BY l.cree_le DESC LIMIT {LISTE_MAX}"))
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for ligne in l {
            if self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, ligne.1)
                .await?
            {
                continue;
            }
            v.push(vue_de(&mut tx, etab, ligne, true, false).await?);
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "liaison", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Famille ou élève : un parent doit être titulaire (mineur) ; un élève ne voit que lui.
    async fn in9_famille(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<&'static str, EntDbError> {
        match Role::parse(role) {
            Some(Role::Parent)
                if self
                    .parent_titulaire_eleve_mineur(etab, acteur, eleve)
                    .await? =>
            {
                Ok("titulaire")
            }
            Some(Role::Eleve) if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve) => {
                Ok("eleve")
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    /// Les propositions de départ de l'élève, vues de sa famille (mineur) ou de lui-même (majeur).
    pub async fn inclusion_mes_liaisons_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<LiaisonVue>, EntDbError> {
        let partie = self.in9_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let majeur = eleve_majeur(&mut tx, etab, eleve, jour).await?;
        let peut = (partie == "eleve") == majeur;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT_LIAISON} WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.sens = 'depart' AND l.statut <> 'abandonnee' ORDER BY l.cree_le DESC LIMIT 20"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for ligne in l {
            let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_inc_liaison_reponse WHERE etablissement_id = $1 AND liaison_id = $2 AND repondu_par = $3)")
                .bind(etab).bind(ligne.0).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            v.push(vue_de(&mut tx, etab, ligne, false, peut && !deja).await?);
        }
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "liaison", "lire").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Accord (INC-251) ou opposition (INC-280) : un titulaire pour un mineur, l'élève pour un majeur, sur l'empreinte lue.
    pub async fn inclusion_liaison_repondre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: ReponseLiaison,
    ) -> Result<LiaisonVue, EntDbError> {
        if !matches!(r.reponse.as_str(), "accord" | "opposition") {
            return Err(refus(
                RefusMetier::Invalide,
                "La réponse est accord ou opposition.",
            ));
        }
        let eleve: Uuid = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let o: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_inc_liaison WHERE etablissement_id = $1 AND id = $2 AND sens = 'depart'")
                .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
            tx.commit().await.map_err(db)?;
            o.ok_or_else(|| {
                if Role::parse(role).is_some_and(|x| x.is_staff()) {
                    introuvable()
                } else {
                    EntDbError::Forbidden
                }
            })?
        };
        if Role::parse(role).is_some_and(|x| x.is_staff()) {
            return Err(introuvable());
        }
        let partie = self.in9_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (statut, emp, sens, correspondant): (String, String, String, String) = sqlx::query_as(
            "SELECT statut, empreinte, sens, correspondant FROM ent_inc_liaison WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(EntDbError::Forbidden)?;
        if !matches!(statut.as_str(), "proposee" | "accordee") {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce dossier de liaison n'attend plus de réponse : lisez-le de nouveau.",
            ));
        }
        if emp != r.empreinte.trim().to_ascii_lowercase() {
            return Err(refus(
                RefusMetier::Conflit,
                "Le dossier a changé depuis votre lecture : relisez-le avant de répondre.",
            ));
        }
        let codes: Vec<String> = sqlx::query_scalar("SELECT code FROM ent_inc_liaison_mesure WHERE etablissement_id = $1 AND liaison_id = $2 ORDER BY code")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        if empreinte(&canonique(id, eleve, &sens, &correspondant, &codes)) != emp {
            return Err(refus(
                RefusMetier::Conflit,
                "L'empreinte du dossier ne correspond plus à son contenu : réponse refusée.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let majeur = eleve_majeur(&mut tx, etab, eleve, jour).await?;
        if (partie == "eleve") != majeur {
            return Err(EntDbError::Forbidden);
        }
        if partie == "titulaire" {
            let p: Option<Uuid> = sqlx::query_scalar(
                "SELECT personne_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND autorite_parentale
                  ORDER BY personne_id LIMIT 1")
                .bind(etab).bind(eleve).bind(acteur).fetch_optional(&mut *tx).await.map_err(db)?;
            let p = p.ok_or(EntDbError::Forbidden)?;
            if !est_titulaire(&mut tx, etab, eleve, p).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        let ins = sqlx::query("INSERT INTO ent_inc_liaison_reponse (id, etablissement_id, liaison_id, partie, reponse, repondu_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(partie).bind(&r.reponse).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Vous avez déjà répondu à ce dossier.",
                ));
            }
        }
        ins.map_err(db)?;
        let (suivant, evt) = if r.reponse == "opposition" {
            ("opposee", types::OPPOSITION)
        } else {
            ("accordee", types::ACCORD)
        };
        if suivant == "opposee" || statut == "proposee" {
            sqlx::query(
                "UPDATE ent_inc_liaison SET statut = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(suivant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "liaison",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, evt, id, Some(eleve), acteur).await?;
        let v = charger(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_empreinte_depend_du_sens_du_correspondant_et_des_mesures() {
        let n = Uuid::nil();
        let a = empreinte(&canonique(n, n, "depart", "Collège A", &["lecteur".into()]));
        assert_eq!(a.len(), 64);
        assert_ne!(
            a,
            empreinte(&canonique(
                n,
                n,
                "arrivee",
                "Collège A",
                &["lecteur".into()]
            ))
        );
        assert_ne!(
            a,
            empreinte(&canonique(n, n, "depart", "Collège B", &["lecteur".into()]))
        );
        assert_ne!(
            a,
            empreinte(&canonique(
                n,
                n,
                "depart",
                "Collège A",
                &["lecteur".into(), "tiers_temps".into()]
            ))
        );
    }

    #[test]
    fn le_correspondant_tient_sur_une_ligne() {
        assert!(correspondant_valide("  ").is_err());
        assert!(correspondant_valide("a\nb").is_err());
        assert!(correspondant_valide(&"x".repeat(121)).is_err());
        assert_eq!(
            correspondant_valide(" Collège Jean Moulin ").unwrap(),
            "Collège Jean Moulin"
        );
    }
}
