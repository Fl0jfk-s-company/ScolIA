//! Personnels, lot P8 : service dû, état de service signé, rémunération indicative des missions
//! (`06_PERSONNELS.md` §8.5 et §8.6 ; PRS-130 à PRS-132 ; R-P11 ; migration 7022).
//!
//! * Le service dû = obligation, moins décharges, réductions, compléments faits ailleurs. Les pondérations s'ajoutent aux
//!   heures faites. **Aucun grade, aucun échelon, aucun montant** : la paie n'est pas ici.
//! * L'agent lit son propre calcul, jamais celui d'un collègue.
//! * L'**état de service** est une version figée, émise en PDF puis signée par passkey par l'agent et par la direction
//!   (circuit du module Documents). Une réserve accompagne la signature et ne l'empêche pas.
//! * Une mission porte une nature et un volume de rémunération, à titre indicatif, jamais un montant.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_auth::{Action, PublicKeyCredential};
use ent_events::types;
use ent_types::personnels_prevision::*;
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents::{DonneeRendu, ETAT_SERVICE};
use crate::documents_repo::{DemandeEmission, SujetDoc};
use crate::documents_signature::{ModeSignature, Ordre, RoleSignataire};
use crate::documents_signature_repo::{DemandeCircuit, SignataireDemande};
use crate::documents_signature_signer::{ContexteSignature, DefiPasskey};
use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{
    agent_du_user_tx, agent_tx, conflit, db, ecriture, introuvable, invalide, journal_tx,
    publier_tx,
};
use crate::personnels_prevision::{nom_annee_tx, nombre, prevenir_agent_tx, texte};
use crate::personnels_repartition::annee_tx;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const COMPOSANTES_MAX: usize = 20;

/// Résultat du calcul : dû ici, heures comptées, écart, heures supplémentaires année.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Calcul {
    du_ici: Option<f64>,
    comptees: f64,
    ecart: Option<f64>,
    heures_sup: f64,
}

/// Au centième : les heures sont saisies à deux décimales, l'addition en virgule flottante ne doit pas en inventer.
fn centieme(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Pure : une pondération ajoute aux heures faites, toute autre composante réduit ce qui est dû ici (jamais sous zéro).
fn calculer(
    obligation: Option<f64>,
    composantes: &[ComposanteServiceDto],
    attribuees: f64,
) -> Calcul {
    let somme = |ponderation: bool| -> f64 {
        composantes
            .iter()
            .filter(|c| (c.nature == "ponderation") == ponderation)
            .map(|c| c.heures)
            .sum()
    };
    let comptees = centieme(attribuees + somme(true));
    let du_ici = obligation.map(|o| centieme((o - somme(false)).max(0.0)));
    let ecart = du_ici.map(|d| centieme(comptees - d));
    Calcul {
        du_ici,
        comptees,
        ecart,
        heures_sup: ecart.unwrap_or(0.0).max(0.0),
    }
}

struct Base {
    agent_id: Uuid,
    agent: String,
    saisi: bool,
    obligation: Option<f64>,
    composantes: Vec<ComposanteServiceDto>,
    attribuees: f64,
}

impl Base {
    fn dto(self, etat: Option<EtatServiceDto>) -> ServiceDuDto {
        let c = calculer(self.obligation, &self.composantes, self.attribuees);
        ServiceDuDto {
            agent_id: self.agent_id,
            agent: self.agent,
            saisi: self.saisi,
            obligation_hebdo: self.obligation,
            composantes: self.composantes,
            du_ici: c.du_ici,
            attribuees: centieme(self.attribuees),
            comptees: c.comptees,
            ecart: c.ecart,
            heures_sup_annee: c.heures_sup,
            etat,
        }
    }
}

/// Jour de calcul d'une année : aujourd'hui s'il est dedans, sinon la rentrée (à venir) ou le dernier jour (passée).
async fn jour_de_calcul_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<NaiveDate, EntDbError> {
    let a = annee_tx(conn, etab, annee).await?;
    Ok(aujourdhui_tx(conn, etab)
        .await?
        .clamp(a.date_debut, a.date_fin))
}

/// Agents qui ont un service, une obligation saisie ou un cours dans l'année. `agent` : une seule fiche, même sans rien.
async fn bases_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    jour: NaiveDate,
    agent: Option<Uuid>,
) -> Result<Vec<Base>, EntDbError> {
    let l: Vec<(Uuid, String, Option<Uuid>, Option<f64>, Option<f64>, f64)> = sqlx::query_as(
        "SELECT a.id, btrim(coalesce(p.prenom || ' ', '') || p.nom), d.id, d.obligation_hebdo::float8,
                (SELECT sum(e.heures_dues_hebdo)::float8 FROM ent_agent_engagement e
                  WHERE e.etablissement_id = a.etablissement_id AND e.agent_id = a.id AND e.annule_le IS NULL
                    AND e.du <= $3 AND (e.au IS NULL OR e.au >= $3)),
                coalesce(h.heures, 0)
           FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
           LEFT JOIN ent_agent_service_du d ON d.etablissement_id = a.etablissement_id AND d.agent_id = a.id AND d.annee_id = $2
           LEFT JOIN LATERAL (
                SELECT sum(coalesce(i.heures_hebdo, s.heures_hebdo, 0))::float8 AS heures
                  FROM ent_service_intervenant i
                  JOIN ent_service_enseignement s ON s.etablissement_id = i.etablissement_id AND s.id = i.service_id
                 WHERE i.etablissement_id = a.etablissement_id AND i.agent_id = a.id AND i.annule_le IS NULL
                   AND i.nature IN ('titulaire', 'co_enseignant', 'intervenant', 'assistant')
                   AND i.du <= $3 AND (i.au IS NULL OR i.au >= $3) AND s.annee_id = $2 AND s.etat <> 'annule') h ON true
          WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL
            AND (a.id = $4 OR ($4::uuid IS NULL AND (d.id IS NOT NULL OR h.heures IS NOT NULL)))
          ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), a.id",
    )
    .bind(etab)
    .bind(annee)
    .bind(jour)
    .bind(agent)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = l.iter().filter_map(|x| x.2).collect();
    let comps: Vec<(Uuid, String, String, f64)> = sqlx::query_as(
        "SELECT service_du_id, nature, libelle, heures::float8 FROM ent_agent_service_du_composante
          WHERE etablissement_id = $1 AND service_du_id = ANY($2) ORDER BY nature, libelle, id",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut par: HashMap<Uuid, Vec<ComposanteServiceDto>> = HashMap::new();
    for (id, nature, libelle, heures) in comps {
        par.entry(id).or_default().push(ComposanteServiceDto {
            nature,
            libelle,
            heures,
        });
    }
    Ok(l.into_iter()
        .map(
            |(agent_id, agent, du, obligation, engagement, attribuees)| Base {
                agent_id,
                agent,
                saisi: du.is_some(),
                obligation: obligation.or(engagement),
                composantes: du.and_then(|d| par.remove(&d)).unwrap_or_default(),
                attribuees,
            },
        )
        .collect())
}

/// Heures dues ici, par agent, pour comparer un scénario de répartition.
pub(crate) async fn heures_dues_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    jour: NaiveDate,
    agents: &[Uuid],
) -> Result<HashMap<Uuid, Option<f64>>, EntDbError> {
    let mut out = HashMap::new();
    for a in agents {
        if let Some(b) = bases_tx(conn, etab, annee, jour, Some(*a)).await?.pop() {
            out.insert(*a, calculer(b.obligation, &b.composantes, 0.0).du_ici);
        }
    }
    Ok(out)
}

/// Cours d'un agent à inscrire dans son état de service : « libellé », nature, heures.
async fn cours_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    jour: NaiveDate,
    agent: Uuid,
) -> Result<Vec<Value>, EntDbError> {
    let l: Vec<(String, String, Option<f64>)> = sqlx::query_as(
        "SELECT concat_ws(' : ', coalesce(c.code, g.code), coalesce(nullif(s.matiere_libelle, ''), m.libelle)), i.nature,
                coalesce(i.heures_hebdo, s.heures_hebdo)::float8
           FROM ent_service_intervenant i
           JOIN ent_service_enseignement s ON s.etablissement_id = i.etablissement_id AND s.id = i.service_id
           LEFT JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
           LEFT JOIN ent_groupe g ON g.etablissement_id = s.etablissement_id AND g.id = s.groupe_id
           LEFT JOIN ent_matiere m ON m.etablissement_id = s.etablissement_id AND m.id = s.matiere_id
          WHERE i.etablissement_id = $1 AND s.annee_id = $2 AND i.agent_id = $4 AND i.annule_le IS NULL
            AND i.nature IN ('titulaire', 'co_enseignant', 'intervenant', 'assistant')
            AND i.du <= $3 AND (i.au IS NULL OR i.au >= $3) AND s.etat <> 'annule'
          ORDER BY 1, s.id",
    )
    .bind(etab)
    .bind(annee)
    .bind(jour)
    .bind(agent)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|(libelle, nature, heures)| json!({ "libelle": libelle, "nature": nature, "heures": heures })).collect())
}

/// Contenu figé d'un état de service. Sert aussi à dire qu'une version est dépassée.
fn contenu(annee: &str, d: &ServiceDuDto, cours: Vec<Value>) -> Value {
    json!({
        "annee": annee, "agent": d.agent, "obligation": d.obligation_hebdo, "composantes": d.composantes,
        "du_ici": d.du_ici, "cours": cours, "attribuees": d.attribuees, "comptees": d.comptees,
        "ecart": d.ecart, "heures_sup": d.heures_sup_annee,
    })
}

fn heures_fr(v: f64) -> String {
    let t = format!("{v:.2}");
    format!(
        "{} h",
        t.trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    )
}

/// Données du document : liste plate, dans l'ordre d'affichage.
fn donnees(c: &Value) -> Vec<DonneeRendu> {
    let mut out: Vec<DonneeRendu> = Vec::new();
    let mut mettre = |cle: &str, valeur: String| {
        out.push(DonneeRendu {
            cle: cle.into(),
            valeur,
        })
    };
    let t = |v: &Value| v.as_str().unwrap_or("").to_string();
    let h = |v: &Value| v.as_f64().map(heures_fr);
    mettre("agent", t(&c["agent"]));
    mettre("annee", t(&c["annee"]));
    for (cle, champ) in [
        ("obligation", "obligation"),
        ("du_ici", "du_ici"),
        ("attribuees", "attribuees"),
        ("comptees", "comptees"),
        ("ecart", "ecart"),
        ("heures_sup", "heures_sup"),
    ] {
        if let Some(v) = h(&c[champ]) {
            mettre(cle, v);
        }
    }
    // Une clé par ligne, numérotée : le module Documents n'en garde qu'une valeur, et l'ordre se conserve.
    for (i, x) in c["composantes"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let nature = libelle_code(COMPOSANTES_SERVICE, x["nature"].as_str().unwrap_or(""));
        mettre(
            &format!("composante.{i:03}"),
            format!(
                "{nature}|{}|{}",
                t(&x["libelle"]).replace('|', " "),
                h(&x["heures"]).unwrap_or_default()
            ),
        );
    }
    for (i, x) in c["cours"].as_array().into_iter().flatten().enumerate() {
        mettre(
            &format!("cours.{i:03}"),
            format!(
                "{}|{}",
                t(&x["libelle"]).replace('|', " "),
                h(&x["heures"]).unwrap_or_else(|| "non précisé".into())
            ),
        );
    }
    out
}

#[derive(sqlx::FromRow)]
struct LigneEtat {
    id: Uuid,
    agent_id: Uuid,
    version: i32,
    prepare_le: chrono::DateTime<chrono::Utc>,
    contenu: Value,
    document_id: Option<Uuid>,
    circuit_id: Option<Uuid>,
    circuit_etat: Option<String>,
    agent_signe: bool,
    reserves: Option<String>,
}

impl LigneEtat {
    fn statut(&self) -> &'static str {
        match self.circuit_etat.as_deref() {
            None => "a_envoyer",
            Some("ouvert") if self.agent_signe => "a_contresigner",
            Some("ouvert") => "a_signer",
            Some("complet") => "signe",
            Some("refuse") => "refuse",
            Some(_) => "caduc",
        }
    }

    fn dto(self, actuel: &Value) -> EtatServiceDto {
        EtatServiceDto {
            statut: self.statut().into(),
            depasse: self.contenu != *actuel,
            id: self.id,
            version: self.version,
            prepare_le: self.prepare_le,
            document_id: self.document_id,
            reserves: self.reserves,
        }
    }
}

/// Dernière version de l'état de chaque agent de l'année (ou une version précise).
async fn etats_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
    agent: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<LigneEtat>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT ON (e.agent_id, e.annee_id) e.id, e.agent_id, e.version, e.prepare_le, e.contenu, e.document_id,
                e.circuit_id, c.etat AS circuit_etat,
                EXISTS (SELECT 1 FROM ent_doc_signataire s WHERE s.etablissement_id = e.etablissement_id
                          AND s.circuit_id = e.circuit_id AND s.role = 'agent' AND s.etat = 'signe') AS agent_signe,
                e.reserves
           FROM ent_etat_service e
           LEFT JOIN ent_doc_circuit c ON c.etablissement_id = e.etablissement_id AND c.id = e.circuit_id
          WHERE e.etablissement_id = $1 AND ($2::uuid IS NULL OR e.annee_id = $2)
            AND ($3::uuid IS NULL OR e.agent_id = $3) AND ($4::uuid IS NULL OR e.id = $4)
          ORDER BY e.agent_id, e.annee_id, e.version DESC",
    )
    .bind(etab)
    .bind(annee)
    .bind(agent)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Qui contresigne pour la direction : la personne qui agit si elle est de direction, sinon la première fiche de direction. Jamais
/// l'agent lui-même.
pub(crate) async fn direction_contresignataire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    let chef: Option<Uuid> = sqlx::query_scalar(
        "SELECT ag.id FROM ent_agent ag
           JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
           JOIN ent_membership m ON m.etablissement_id = p.etablissement_id AND m.user_id = p.user_id
          WHERE ag.etablissement_id = $1 AND m.role = 'direction' AND p.fusionnee_dans IS NULL AND ag.id <> $2
          ORDER BY (m.user_id = $3) DESC, p.nom, p.prenom, ag.id LIMIT 1",
    )
    .bind(etab)
    .bind(agent)
    .bind(acteur)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    chef.ok_or_else(|| conflit("Aucun chef d'établissement pour contresigner : créez la fiche d'un compte de direction."))
}

impl PgEnt {
    /// Envoie un document à signer par l'agent, puis par la direction. Sans circuit, le document ne reste pas en vigueur.
    pub(crate) async fn signer_agent_puis_direction(
        &self,
        a: &Acteur<'_>,
        document: Uuid,
        agent: Uuid,
        chef: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut direction = SignataireDemande::agent(RoleSignataire::Etablissement, chef);
        direction.modes = Some(vec![ModeSignature::Passkey, ModeSignature::Papier]);
        let lance = self
            .lancer_circuit_service(
                a,
                DemandeCircuit {
                    document_id: document,
                    ordre: Some(Ordre::Sequentiel),
                    echeance: None,
                    titulaires_de_l_eleve: false,
                    signataires: vec![
                        SignataireDemande::agent(RoleSignataire::Agent, agent),
                        direction,
                    ],
                },
            )
            .await;
        match lance {
            Ok(l) => Ok(l.circuit_id),
            Err(e) => {
                if let Err(x) = self
                    .annuler_document_for_actor(a, document, "Envoi à la signature impossible")
                    .await
                {
                    tracing::error!(error = %x, "document orphelin non annulé");
                }
                Err(e)
            }
        }
    }

    /// Le document d'un circuit, signé s'il l'est déjà.
    pub(crate) async fn pdf_du_circuit(
        &self,
        etab: Uuid,
        circuit: Option<Uuid>,
    ) -> Result<Vec<u8>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cle: Option<String> = sqlx::query_scalar(
            "SELECT coalesce(c.pdf_signe_cle_objet, v.cle_objet) FROM ent_doc_circuit c
               JOIN ent_doc_version v ON v.etablissement_id = c.etablissement_id AND v.id = c.version_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(circuit)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        self.objet_get(&cle.ok_or_else(introuvable)?).await
    }

    /// Ma ligne de signature dans un circuit, si c'est mon tour.
    pub(crate) async fn mon_signataire(
        &self,
        a: &Acteur<'_>,
        circuit: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let sid: Option<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_doc_signataire s
               JOIN ent_agent ag ON ag.etablissement_id = s.etablissement_id AND ag.id = s.agent_id
               JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
              WHERE s.etablissement_id = $1 AND s.circuit_id = $2 AND s.etat = 'invite' AND p.user_id = $3
              ORDER BY s.role LIMIT 1",
        )
        .bind(a.etablissement_id)
        .bind(circuit)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sid.ok_or_else(|| conflit("Ce document n'attend pas votre signature."))
    }

    async fn services_dus(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        annee: Uuid,
        agent: Option<Uuid>,
    ) -> Result<Vec<ServiceDuDto>, EntDbError> {
        let nom = nom_annee_tx(conn, etab, annee).await?;
        let jour = jour_de_calcul_tx(conn, etab, annee).await?;
        let mut etats: HashMap<Uuid, LigneEtat> = etats_tx(conn, etab, Some(annee), agent, None)
            .await?
            .into_iter()
            .map(|e| (e.agent_id, e))
            .collect();
        let mut out = Vec::new();
        for b in bases_tx(conn, etab, annee, jour, agent).await? {
            let mut d = b.dto(None);
            if let Some(e) = etats.remove(&d.agent_id) {
                let cours = cours_tx(conn, etab, annee, jour, d.agent_id).await?;
                d.etat = Some(e.dto(&contenu(&nom, &d, cours)));
            }
            out.push(d);
        }
        Ok(out)
    }

    /// PRS-130 : le service de chacun pour une année.
    pub async fn services_dus_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<ServicesDusDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsServiceDuGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(ServicesDusDto {
            annee_id: annee,
            annee: nom_annee_tx(&mut tx, etab, annee).await?,
            agents: self.services_dus(&mut tx, etab, annee, None).await?,
        })
    }

    /// PRS-130 : obligation et composantes d'un agent. Remplace la saisie précédente.
    pub async fn service_du_modifier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
        agent: Uuid,
        b: &ServiceDuBody,
    ) -> Result<ServiceDuDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsServiceDuGerer)
            .await?;
        nombre(Some(b.obligation_hebdo), 60.0)?;
        if b.composantes.len() > COMPOSANTES_MAX {
            return Err(invalide("Vingt composantes au plus."));
        }
        for c in &b.composantes {
            if !COMPOSANTES_SERVICE.iter().any(|(n, _)| *n == c.nature) {
                return Err(invalide("Nature de composante inconnue."));
            }
            nombre(Some(c.heures), 40.0)?;
            if c.heures < 0.01 {
                return Err(invalide("Une composante a un nombre d'heures positif."));
            }
            if texte(Some(&c.libelle), 120, "Le libellé dépasse 120 caractères.")?.is_none() {
                return Err(invalide("Donnez un libellé à chaque composante."));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if annee_tx(&mut tx, etab, annee).await?.statut == "cloturee" {
            return Err(conflit("Cette année est clôturée."));
        }
        if agent_tx(&mut tx, etab, agent, false)
            .await?
            .fusionne_dans_agent_id
            .is_some()
        {
            return Err(conflit("Cet agent a été fusionné dans un autre."));
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_agent_service_du (id, etablissement_id, agent_id, annee_id, obligation_hebdo, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5::float8::numeric(4,2),$6)
             ON CONFLICT (etablissement_id, agent_id, annee_id) DO UPDATE
                SET obligation_hebdo = EXCLUDED.obligation_hebdo, modifie_le = now(), modifie_par_user_id = EXCLUDED.modifie_par_user_id
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(agent)
        .bind(annee)
        .bind(b.obligation_hebdo)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query("DELETE FROM ent_agent_service_du_composante WHERE etablissement_id = $1 AND service_du_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        for c in &b.composantes {
            sqlx::query(
                "INSERT INTO ent_agent_service_du_composante (id, etablissement_id, service_du_id, nature, libelle, heures)
                 VALUES ($1,$2,$3,$4,$5,$6::float8::numeric(4,2))",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(&c.nature)
            .bind(c.libelle.trim())
            .bind(c.heures)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        let faits = json!({ "agent_id": agent, "annee_id": annee, "obligation_hebdo": b.obligation_hebdo, "composantes": b.composantes });
        journal_tx(
            &mut tx,
            etab,
            "service_du_modifie",
            "Service dû modifié",
            faits,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PERSONNEL_SERVICE_DU_MODIFIE,
            agent,
            json!({ "agent_id": agent, "annee_id": annee }),
            actor,
        )
        .await?;
        let d = self
            .services_dus(&mut tx, etab, annee, Some(agent))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// PRS-130, PRS-131 : mon service, mon calcul, mon état. L'année à venir seulement une fois publiée.
    pub async fn mon_service_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<MonServiceDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(agent) = agent_du_user_tx(&mut tx, etab, actor).await? else {
            return Ok(Vec::new());
        };
        let annees: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT y.id, y.libelle FROM ent_annee_scolaire y
              WHERE y.etablissement_id = $1
                AND (y.statut = 'courante'
                     OR EXISTS (SELECT 1 FROM ent_etat_service e WHERE e.etablissement_id = $1 AND e.annee_id = y.id AND e.agent_id = $2
                                   AND e.document_id IS NOT NULL)
                     OR (y.statut = 'preparation' AND EXISTS (SELECT 1 FROM ent_annee_repartition_publication p
                                                               WHERE p.etablissement_id = $1 AND p.annee_id = y.id)))
              ORDER BY y.date_debut DESC",
        )
        .bind(etab)
        .bind(agent)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (annee_id, annee) in annees {
            let Some(mut service) = self
                .services_dus(&mut tx, etab, annee_id, Some(agent))
                .await?
                .pop()
            else {
                continue;
            };
            // Préparé mais pas encore envoyé : c'est le travail du secrétariat.
            service.etat = service.etat.filter(|e| e.document_id.is_some());
            if service.etat.is_some() || service.saisi || service.attribuees > 0.0 {
                out.push(MonServiceDto {
                    annee_id,
                    annee,
                    service,
                });
            }
        }
        Ok(out)
    }

    /// PRS-131 : fige le service d'un agent, émet le document et l'envoie à signer (l'agent, puis la direction).
    /// Un envoi interrompu reprend la même version.
    pub async fn etat_service_preparer_for_actor(
        &self,
        a: &Acteur<'_>,
        annee: Uuid,
        agent: Uuid,
        ctx: &ContexteSignature<'_>,
    ) -> Result<EtatServiceDto, EntDbError> {
        let etab = a.etablissement_id;
        self.exiger_personnels(etab, a.user_id, a.role, Action::PersonnelsServiceDuGerer)
            .await?;
        // Un double clic n'émet pas deux documents : la seconde demande est refusée tant que la première dure.
        let mut garde = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seul: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended('etat-service:' || $1::text || $2::text, 0))")
            .bind(agent)
            .bind(annee)
            .fetch_one(&mut *garde)
            .await
            .map_err(db)?;
        if !seul {
            return Err(conflit(
                "Cet état de service est déjà en cours de préparation.",
            ));
        }

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom_annee = nom_annee_tx(&mut tx, etab, annee).await?;
        let jour = jour_de_calcul_tx(&mut tx, etab, annee).await?;
        let du = bases_tx(&mut tx, etab, annee, jour, Some(agent))
            .await?
            .pop()
            .ok_or_else(introuvable)?
            .dto(None);
        if du.obligation_hebdo.is_none() {
            return Err(conflit(
                "Saisissez d'abord l'obligation de service de cette personne.",
            ));
        }
        let cours = cours_tx(&mut tx, etab, annee, jour, agent).await?;
        let actuel = contenu(&nom_annee, &du, cours);
        let chef = direction_contresignataire_tx(&mut tx, etab, agent, a.user_id).await?;
        let derniere = etats_tx(&mut tx, etab, Some(annee), Some(agent), None)
            .await?
            .pop();
        if let Some(e) = &derniere {
            if e.contenu == actuel && matches!(e.statut(), "a_signer" | "a_contresigner" | "signe")
            {
                return Err(conflit(
                    "Cet état de service est à jour : il n'y a rien à renvoyer.",
                ));
            }
        }
        let reprise = derniere
            .as_ref()
            .filter(|e| e.document_id.is_none() && e.contenu == actuel)
            .map(|e| (e.id, e.version));
        let (id, version) = match reprise {
            Some(r) => r,
            None => {
                let id = Uuid::new_v4();
                let version = derniere.as_ref().map_or(0, |e| e.version) + 1;
                sqlx::query(
                    "INSERT INTO ent_etat_service (id, etablissement_id, agent_id, annee_id, version, contenu, prepare_par_user_id)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
                .bind(id)
                .bind(etab)
                .bind(agent)
                .bind(annee)
                .bind(version)
                .bind(&actuel)
                .bind(a.user_id)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
                (id, version)
            }
        };
        tx.commit().await.map_err(db)?;

        let titre = format!(
            "État de service {nom_annee} (version {version}) - {}",
            du.agent
        )
        .chars()
        .take(200)
        .collect::<String>();
        let document = self
            .emettre_document_for_actor(
                a,
                DemandeEmission {
                    nature_code: ETAT_SERVICE.code.to_string(),
                    sujet: SujetDoc::Agent(agent),
                    titre,
                    annee_scolaire_id: Some(annee),
                    donnees: donnees(&actuel),
                    destinataires: vec![],
                    source: Some(("personnels".into(), "etat_service".into(), id)),
                    au_nom_de_agent_id: None,
                    langue: "fr".into(),
                },
                &ctx.moteur,
            )
            .await?;
        let circuit = self
            .signer_agent_puis_direction(a, document.document_id, agent, chef)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_etat_service SET document_id = $3, circuit_id = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(document.document_id)
            .bind(circuit)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            "etat_service_prepare",
            "État de service envoyé à la signature",
            json!({ "agent_id": agent, "annee_id": annee, "version": version, "document_id": document.document_id }),
            a.user_id,
        )
        .await?;
        prevenir_agent_tx(
            &mut tx,
            etab,
            agent,
            id,
            format!("etat-service:a-signer:{id}"),
            "Votre état de service est à signer",
            "Relisez votre état de service, ajoutez une réserve si besoin, puis signez-le.",
        )
        .await?;
        let dto = etats_tx(&mut tx, etab, None, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?
            .dto(&actuel);
        tx.commit().await.map_err(db)?;
        // La version remplacée n'attend plus de signature. Déjà signée, elle reste au dossier.
        if let Some(ancien) =
            derniere.filter(|e| e.id != id && matches!(e.circuit_etat.as_deref(), Some("ouvert")))
        {
            if let Some(doc) = ancien.document_id {
                if let Err(x) = self
                    .annuler_document_for_actor(a, doc, "Remplacé par une version plus récente")
                    .await
                {
                    tracing::warn!(error = %x, "état de service : ancienne version non annulée");
                }
            }
        }
        Ok(dto)
    }

    /// L'état demandé, si l'appelant en est l'agent, un signataire, ou s'il gère les services dus.
    async fn etat_lisible(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(LigneEtat, bool), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let e = etats_tx(&mut tx, a.etablissement_id, None, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let moi =
            agent_du_user_tx(&mut tx, a.etablissement_id, a.user_id).await? == Some(e.agent_id);
        drop(tx);
        if moi && e.document_id.is_some() {
            return Ok((e, true));
        }
        if self
            .a_action_etablissement(
                a.etablissement_id,
                a.user_id,
                a.role,
                Action::PersonnelsServiceDuGerer,
            )
            .await?
        {
            return Ok((e, false));
        }
        Err(introuvable())
    }

    pub async fn etat_service_pdf_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let (e, _) = self.etat_lisible(a, id).await?;
        self.pdf_du_circuit(a.etablissement_id, e.circuit_id).await
    }

    /// PRS-131 : l'agent inscrit sa réserve, une fois, tant qu'il n'a pas signé. Elle ne bloque rien.
    pub async fn etat_service_reserves_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: &ReservesBody,
    ) -> Result<(), EntDbError> {
        let t = texte(
            Some(&b.reserves),
            1000,
            "Les réserves dépassent 1 000 caractères.",
        )?
        .ok_or_else(|| invalide("Écrivez votre réserve."))?;
        let (e, moi) = self.etat_lisible(a, id).await?;
        if !moi {
            return Err(EntDbError::Forbidden);
        }
        if e.statut() != "a_signer" {
            return Err(conflit("Une réserve s'inscrit avant de signer."));
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_etat_service SET reserves = $3, reserves_le = now() WHERE etablissement_id = $1 AND id = $2 AND reserves IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&t)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("Une réserve est déjà inscrite sur cette version."));
        }
        journal_tx(
            &mut tx,
            a.etablissement_id,
            "etat_service_reserve",
            "Réserve inscrite sur un état de service",
            json!({ "etat_id": id, "agent_id": e.agent_id }),
            a.user_id,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Ma ligne de signature dans le circuit : l'agent d'abord, la direction ensuite.
    async fn mon_signataire_etat(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(Uuid, LigneEtat), EntDbError> {
        let (e, _) = self.etat_lisible(a, id).await?;
        Ok((self.mon_signataire(a, e.circuit_id).await?, e))
    }

    pub async fn etat_service_defi_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DefiPasskey, EntDbError> {
        let (sid, _) = self.mon_signataire_etat(a, id).await?;
        self.demarrer_signature_passkey_for_actor(a, sid).await
    }

    pub async fn etat_service_signer_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        defi_id: Uuid,
        credential: &PublicKeyCredential,
        ctx: &ContexteSignature<'_>,
    ) -> Result<(), EntDbError> {
        let (_, e) = self.mon_signataire_etat(a, id).await?;
        let faite = self
            .signer_passkey_for_actor(a, ctx, defi_id, credential)
            .await?;
        if faite.circuit_complet {
            let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
                .await
                .map_err(db)?;
            publier_tx(
                &mut tx,
                a.etablissement_id,
                types::PERSONNEL_ETAT_SERVICE_SIGNE,
                e.agent_id,
                json!({ "agent_id": e.agent_id, "etat_id": id, "version": e.version, "avec_reserves": e.reserves.is_some() }),
                a.user_id,
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(())
    }

    // ───────────────────────────── Rémunération indicative des missions (PRS-132) ─────────────────────────────

    /// Missions non annulées qui courent pendant l'année, avec leur nature de rémunération.
    pub async fn missions_remunerees_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<MissionRemunereeDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsServiceDuGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let an = annee_tx(&mut tx, etab, annee).await?;
        type L = (
            Uuid,
            String,
            String,
            NaiveDate,
            Option<NaiveDate>,
            Option<String>,
            Option<f64>,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT m.id, btrim(coalesce(p.prenom || ' ', '') || p.nom), t.libelle, m.du, m.au,
                    r.nature, r.volume::float8, r.unite
               FROM ent_mission m
               LEFT JOIN ent_rh_mission_remuneration r ON r.etablissement_id = m.etablissement_id AND r.mission_id = m.id
               JOIN ent_mission_type t ON t.id = m.type_id
               JOIN ent_agent a ON a.etablissement_id = m.etablissement_id AND a.id = m.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE m.etablissement_id = $1 AND m.annule_le IS NULL AND m.du <= $3 AND (m.au IS NULL OR m.au >= $2)
              ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), t.libelle, m.id",
        )
        .bind(etab)
        .bind(an.date_debut)
        .bind(an.date_fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(mission_id, agent, mission, du, au, nature, volume, unite)| MissionRemunereeDto {
                    mission_id,
                    agent,
                    mission,
                    du,
                    au,
                    nature,
                    volume,
                    unite,
                },
            )
            .collect())
    }

    pub async fn mission_remuneration_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mission: Uuid,
        b: &RemunerationMissionBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsServiceDuGerer)
            .await?;
        let (nature, volume, unite) = remuneration_valide(b)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent: Option<Uuid> =
            sqlx::query_scalar("SELECT agent_id FROM ent_mission WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL FOR UPDATE")
                .bind(etab)
                .bind(mission)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let agent = agent.ok_or_else(introuvable)?;
        match &nature {
            None => {
                sqlx::query("DELETE FROM ent_rh_mission_remuneration WHERE etablissement_id = $1 AND mission_id = $2").bind(etab).bind(mission)
            }
            Some(n) => sqlx::query(
                "INSERT INTO ent_rh_mission_remuneration (etablissement_id, mission_id, nature, volume, unite, modifie_par_user_id)
                 VALUES ($1,$2,$3,$4::float8::numeric(6,2),$5,$6)
                 ON CONFLICT (etablissement_id, mission_id) DO UPDATE
                    SET nature = EXCLUDED.nature, volume = EXCLUDED.volume, unite = EXCLUDED.unite, modifie_le = now(),
                        modifie_par_user_id = EXCLUDED.modifie_par_user_id",
            )
            .bind(etab)
            .bind(mission)
            .bind(n)
            .bind(volume)
            .bind(&unite)
            .bind(actor),
        }
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        // Ni nature ni volume hors de la brique paie : le journal et l'événement disent seulement qu'elle a changé.
        let faits = json!({ "mission_id": mission, "agent_id": agent });
        journal_tx(
            &mut tx,
            etab,
            "mission_remuneration",
            "Nature de rémunération d'une mission modifiée",
            faits.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::MISSION_REMUNERATION_MODIFIEE,
            agent,
            faits,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)
    }
}

/// Pure : nature connue ; volume et unité ensemble, seulement si la mission est rémunérée.
fn remuneration_valide(
    b: &RemunerationMissionBody,
) -> Result<(Option<String>, Option<f64>, Option<String>), EntDbError> {
    let connu = |v: &Option<String>, liste: &[(&str, &str)]| {
        v.as_deref()
            .is_none_or(|x| liste.iter().any(|(c, _)| *c == x))
    };
    if !connu(&b.nature, REMUNERATIONS_MISSION) || !connu(&b.unite, UNITES_REMUNERATION) {
        return Err(invalide("Nature ou unité inconnue."));
    }
    nombre(b.volume, 1000.0)?;
    if b.volume.is_some() != b.unite.is_some() {
        return Err(invalide("Le volume et son unité vont ensemble."));
    }
    if b.volume.is_some() && matches!(b.nature.as_deref(), None | Some("aucune")) {
        return Err(invalide("Un volume suppose une nature de rémunération."));
    }
    Ok((b.nature.clone(), b.volume, b.unite.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(nature: &str, heures: f64) -> ComposanteServiceDto {
        ComposanteServiceDto {
            nature: nature.into(),
            libelle: "x".into(),
            heures,
        }
    }

    #[test]
    fn calcul_du_service() {
        // 18 h dues, 1 h de décharge, 2 h ailleurs ; 15,5 h faites et 1,1 h de pondération.
        let r = calculer(
            Some(18.0),
            &[
                c("decharge", 1.0),
                c("complement_ailleurs", 2.0),
                c("ponderation", 1.1),
            ],
            15.5,
        );
        assert_eq!(
            r,
            Calcul {
                du_ici: Some(15.0),
                comptees: 16.6,
                ecart: Some(1.6),
                heures_sup: 1.6
            }
        );
        // Il manque des heures : aucune heure supplémentaire.
        assert_eq!(calculer(Some(18.0), &[], 16.0).ecart, Some(-2.0));
        assert_eq!(calculer(Some(18.0), &[], 16.0).heures_sup, 0.0);
        // Décharge totale : le dû ne passe pas sous zéro. Sans obligation : aucun écart inventé.
        assert_eq!(
            calculer(Some(18.0), &[c("decharge", 20.0)], 0.0).du_ici,
            Some(0.0)
        );
        assert_eq!(
            calculer(None, &[], 4.0),
            Calcul {
                du_ici: None,
                comptees: 4.0,
                ecart: None,
                heures_sup: 0.0
            }
        );
    }

    #[test]
    fn remuneration_sans_montant_ni_demi_saisie() {
        let b = |n: Option<&str>, v, u: Option<&str>| RemunerationMissionBody {
            nature: n.map(Into::into),
            volume: v,
            unite: u.map(Into::into),
        };
        assert!(remuneration_valide(&b(Some("imp"), Some(1.0), Some("taux"))).is_ok());
        assert!(remuneration_valide(&b(Some("aucune"), None, None)).is_ok());
        assert!(remuneration_valide(&b(None, None, None)).is_ok());
        assert!(remuneration_valide(&b(Some("imp"), Some(1.0), None)).is_err());
        assert!(remuneration_valide(&b(Some("aucune"), Some(1.0), Some("heures"))).is_err());
        assert!(
            remuneration_valide(&b(Some("imp"), Some(1250.0), Some("forfait"))).is_err(),
            "un montant en euros ne passe pas pour un volume"
        );
        assert!(remuneration_valide(&b(Some("euros"), None, None)).is_err());
    }

    #[test]
    fn le_document_porte_les_heures_en_francais() {
        let v = json!({ "annee": "2027-2028", "agent": "Ana Paz", "obligation": 18.0, "composantes": [c("decharge", 1.5)],
                        "cours": [{ "libelle": "4A : Maths", "nature": "titulaire", "heures": 3.5 }], "comptees": 3.5 });
        let d = donnees(&v);
        let une = |cle: &str| d.iter().find(|x| x.cle == cle).map(|x| x.valeur.as_str());
        assert_eq!(une("obligation"), Some("18 h"));
        assert_eq!(une("composante.000"), Some("Décharge|x|1,5 h"));
        assert_eq!(une("cours.000"), Some("4A : Maths|3,5 h"));
        assert_eq!(une("ecart"), None);
    }
}
