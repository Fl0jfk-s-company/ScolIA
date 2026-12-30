//! Arrivée enrichie (socle 6, lot P16) : prise de fonctions et procès-verbal d'installation (PRS-116), dossier d'arrivée et pièces à
//! fournir (PRS-117, PRS-118).
//!
//! Rien n'est réinventé : le document et sa signature viennent du module Documents, les pièces de `documents_pieces` (quarantaine,
//! antivirus, version désarmée, contrôle). Ce module relie l'agent, son engagement et ces briques.
//!
//! * La gestion exige `personnels.gerer` ; les briques exigent en plus leurs propres droits (dossiers des agents, pièces).
//! * L'agent agit sur lui-même sans droit à détenir, y compris avant son premier jour, et ne contrôle jamais sa propre pièce.

use chrono::NaiveDate;
use ent_auth::{Action, PublicKeyCredential};
use ent_events::types;
use ent_types::personnels_installation::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents::{DonneeRendu, PV_INSTALLATION};
use crate::documents_pieces::{
    type_piece, ControleDecision, DemandePiece, DepotPiece, EtatManque, PieceDeposee, PieceLue,
    PortePiece, SujetPiece, CATALOGUE,
};
use crate::documents_repo::{DemandeEmission, SujetDoc};
use crate::documents_signature_signer::{ContexteSignature, DefiPasskey};
use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{
    agent_du_user_tx, conflit, db, ecriture, engagement_tx, introuvable, invalide, journal_tx,
    publier_tx,
};
use crate::personnels_prevision::prevenir_agent_tx;
use crate::personnels_prevision_service::direction_contresignataire_tx;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const BRIQUE: &str = "personnels";
const TYPES_MAX: usize = 10;

/// Pièces habituelles selon la nature d'engagement : cochées d'avance, jamais imposées.
fn pieces_conseillees(nature: &str) -> &'static [&'static str] {
    match nature {
        "intervenant" | "benevole" | "service_civique" | "stagiaire_ecole"
        | "mis_a_disposition" => &[
            "agent_identite",
            "agent_attestation_employeur",
            "agent_responsabilite_civile",
        ],
        "contractuel" | "vacataire" | "maitre_contractuel" | "maitre_agree"
        | "delegue_auxiliaire" => &["agent_identite", "agent_diplome", "agent_affectation"],
        "titulaire" | "stagiaire" => &["agent_affectation"],
        _ => &["agent_identite", "agent_affectation"],
    }
}

fn code_etat(e: EtatManque) -> &'static str {
    match e {
        EtatManque::AFournir => "a_fournir",
        EtatManque::EnAnalyse => "en_analyse",
        EtatManque::RecueEnAttente => "a_controler",
        EtatManque::Refusee => "refusee",
        EtatManque::Perimee => "perimee",
    }
}

fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

#[derive(sqlx::FromRow)]
struct Situation {
    agent: String,
    email: Option<String>,
    contact: bool,
    engagement_id: Option<Uuid>,
    nature: Option<String>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    installe_le: Option<NaiveDate>,
    fonction: Option<String>,
}

/// L'agent et l'engagement dont on parle : un engagement précis, sinon celui en cours, sinon le prochain, sinon le dernier.
async fn situation_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    engagement: Option<Uuid>,
    jour: NaiveDate,
) -> Result<Situation, EntDbError> {
    sqlx::query_as(
        "SELECT btrim(coalesce(p.prenom || ' ', '') || p.nom) AS agent, p.email,
                EXISTS (SELECT 1 FROM ent_agent_contact_urgence c WHERE c.etablissement_id = a.etablissement_id AND c.agent_id = a.id
                          AND c.du <= $4 AND (c.au IS NULL OR c.au >= $4)) AS contact,
                e.id AS engagement_id, e.nature, e.du, e.au, e.installe_le,
                (SELECT f.libelle FROM ent_agent_fonction af JOIN ent_fonction f ON f.id = af.fonction_id
                  WHERE af.etablissement_id = a.etablissement_id AND af.agent_id = a.id AND af.annule_le IS NULL
                    AND (af.au IS NULL OR af.au >= $4)
                  ORDER BY af.principale DESC, af.du LIMIT 1) AS fonction
           FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
           LEFT JOIN LATERAL (
                SELECT x.id, x.nature, x.du, x.au, x.installe_le FROM ent_agent_engagement x
                 WHERE x.etablissement_id = a.etablissement_id AND x.agent_id = a.id AND x.annule_le IS NULL
                   AND ($3::uuid IS NULL OR x.id = $3)
                 ORDER BY (x.du <= $4 AND (x.au IS NULL OR x.au >= $4)) DESC, (x.du > $4) DESC, abs(x.du - $4), x.id
                 LIMIT 1) e ON true
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(agent)
    .bind(engagement)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

#[derive(sqlx::FromRow)]
struct LignePv {
    id: Uuid,
    agent_id: Uuid,
    installe_le: NaiveDate,
    etabli_le: chrono::DateTime<chrono::Utc>,
    document_id: Uuid,
    circuit_id: Uuid,
    circuit_etat: String,
    agent_signe: bool,
    a_mon_tour: bool,
}

impl LignePv {
    fn statut(&self) -> &'static str {
        match self.circuit_etat.as_str() {
            "ouvert" if self.agent_signe => "a_contresigner",
            "ouvert" => "a_signer",
            "complet" => "signe",
            "refuse" => "refuse",
            _ => "caduc",
        }
    }

    fn dto(&self) -> ProcesVerbalDto {
        ProcesVerbalDto {
            id: self.id,
            installe_le: self.installe_le,
            statut: self.statut().into(),
            etabli_le: self.etabli_le,
            a_mon_tour: self.a_mon_tour,
        }
    }
}

/// Le dernier procès-verbal d'un engagement, ou un procès-verbal précis, vu par `user`.
async fn pv_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    engagement: Option<Uuid>,
    id: Option<Uuid>,
    user: Uuid,
) -> Result<Option<LignePv>, EntDbError> {
    sqlx::query_as(
        "SELECT i.id, e.agent_id, i.installe_le, i.etabli_le, i.document_id, i.circuit_id, c.etat AS circuit_etat,
                EXISTS (SELECT 1 FROM ent_doc_signataire s WHERE s.etablissement_id = i.etablissement_id
                          AND s.circuit_id = i.circuit_id AND s.role = 'agent' AND s.etat = 'signe') AS agent_signe,
                EXISTS (SELECT 1 FROM ent_doc_signataire s
                          JOIN ent_agent ag ON ag.etablissement_id = s.etablissement_id AND ag.id = s.agent_id
                          JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
                         WHERE s.etablissement_id = i.etablissement_id AND s.circuit_id = i.circuit_id
                           AND s.etat = 'invite' AND p.user_id = $4) AS a_mon_tour
           FROM ent_agent_installation i
           JOIN ent_agent_engagement e ON e.etablissement_id = i.etablissement_id AND e.id = i.engagement_id
           JOIN ent_doc_circuit c ON c.etablissement_id = i.etablissement_id AND c.id = i.circuit_id
          WHERE i.etablissement_id = $1 AND (i.engagement_id = $2 OR i.id = $3)
          ORDER BY i.etabli_le DESC, i.id LIMIT 1",
    )
    .bind(etab)
    .bind(engagement)
    .bind(id)
    .bind(user)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    async fn mon_agent(&self, a: &Acteur<'_>) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        agent_du_user_tx(&mut tx, a.etablissement_id, a.user_id)
            .await?
            .ok_or(EntDbError::Forbidden)
    }

    // ───────────────────────────── Prise de fonctions (PRS-116) ─────────────────────────────

    /// Constate la prise de fonctions et, si demandé, établit le procès-verbal que l'agent puis la direction signent. Une date
    /// corrigée donne un nouveau procès-verbal ; l'ancien, s'il attendait encore une signature, est annulé.
    pub async fn installer_agent_for_actor(
        &self,
        a: &Acteur<'_>,
        engagement_id: Uuid,
        b: &InstallerBody,
        ctx: &ContexteSignature<'_>,
    ) -> Result<DossierArriveeDto, EntDbError> {
        let etab = a.etablissement_id;
        self.exiger_personnels(etab, a.user_id, a.role, Action::PersonnelsGerer)
            .await?;
        // Un double clic n'établit pas deux procès-verbaux.
        let mut garde = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seul: bool = sqlx::query_scalar(
            "SELECT pg_try_advisory_xact_lock(hashtextextended('installation:' || $1::text, 0))",
        )
        .bind(engagement_id)
        .fetch_one(&mut *garde)
        .await
        .map_err(db)?;
        if !seul {
            return Err(conflit(
                "Cette prise de fonctions est déjà en cours d'enregistrement.",
            ));
        }

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let e = engagement_tx(&mut tx, etab, engagement_id, true).await?;
        if b.installe_le < e.du || b.installe_le > jour || e.au.is_some_and(|au| b.installe_le > au)
        {
            return Err(invalide(
                "La prise de fonctions se situe pendant l'engagement et n'est pas dans le futur.",
            ));
        }
        let ancien = pv_tx(&mut tx, etab, Some(engagement_id), None, a.user_id).await?;
        let en_vigueur = ancien.as_ref().is_some_and(|p| {
            p.installe_le == b.installe_le
                && matches!(p.statut(), "a_signer" | "a_contresigner" | "signe")
        });
        let change = e.installe_le != Some(b.installe_le);
        if !change && (en_vigueur || !b.proces_verbal) {
            return Err(conflit("Cette prise de fonctions est déjà enregistrée."));
        }
        let chef = match b.proces_verbal {
            true => {
                Some(direction_contresignataire_tx(&mut tx, etab, e.agent_id, a.user_id).await?)
            }
            false => None,
        };
        if change {
            sqlx::query("UPDATE ent_agent_engagement SET installe_le = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(engagement_id)
                .bind(b.installe_le)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
            let faits = json!({ "agent_id": e.agent_id, "engagement_id": engagement_id, "installe_le": b.installe_le });
            journal_tx(
                &mut tx,
                etab,
                "engagement_installe",
                "Prise de fonctions constatée",
                faits.clone(),
                a.user_id,
            )
            .await?;
            publier_tx(
                &mut tx,
                etab,
                types::PERSONNEL_INSTALLE,
                e.agent_id,
                faits,
                a.user_id,
            )
            .await?;
        }
        let s = situation_tx(&mut tx, etab, e.agent_id, Some(engagement_id), jour).await?;
        tx.commit().await.map_err(db)?;

        if let Some(chef) = chef {
            self.etablir_pv(a, engagement_id, e.agent_id, chef, b.installe_le, &s, ctx)
                .await?;
        }
        // L'ancien procès-verbal n'attend plus de signature. Déjà signé, il reste au dossier.
        if let Some(p) = ancien.filter(|p| !en_vigueur && p.circuit_etat == "ouvert") {
            if let Err(x) = self
                .annuler_document_for_actor(a, p.document_id, "Date de prise de fonctions corrigée")
                .await
            {
                tracing::warn!(error = %x, "procès-verbal d'installation : ancien document non annulé");
            }
        }
        self.dossier_arrivee_for_actor(a, e.agent_id).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn etablir_pv(
        &self,
        a: &Acteur<'_>,
        engagement: Uuid,
        agent: Uuid,
        chef: Uuid,
        installe_le: NaiveDate,
        s: &Situation,
        ctx: &ContexteSignature<'_>,
    ) -> Result<(), EntDbError> {
        let etab = a.etablissement_id;
        let id = Uuid::new_v4();
        let d = |cle: &str, valeur: String| DonneeRendu {
            cle: cle.into(),
            valeur,
        };
        let mut donnees = vec![
            d("agent", s.agent.clone()),
            d("installe_le", date_fr(installe_le)),
        ];
        donnees.extend(
            s.nature
                .as_deref()
                .map(|n| d("nature", libelle_nature_engagement(n).into())),
        );
        donnees.extend(s.fonction.clone().map(|f| d("fonction", f)));
        donnees.extend(s.du.map(|x| d("du", date_fr(x))));
        donnees.extend(s.au.map(|x| d("au", date_fr(x))));
        let document = self
            .emettre_document_for_actor(
                a,
                DemandeEmission {
                    nature_code: PV_INSTALLATION.code.to_string(),
                    sujet: SujetDoc::Agent(agent),
                    titre: format!("Procès-verbal d'installation - {}", s.agent)
                        .chars()
                        .take(200)
                        .collect(),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires: vec![],
                    source: Some((BRIQUE.into(), "installation".into(), id)),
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
        sqlx::query(
            "INSERT INTO ent_agent_installation (id, etablissement_id, engagement_id, installe_le, document_id, circuit_id, etabli_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(engagement)
        .bind(installe_le)
        .bind(document.document_id)
        .bind(circuit)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let faits = json!({ "agent_id": agent, "engagement_id": engagement, "document_id": document.document_id });
        journal_tx(
            &mut tx,
            etab,
            "installation_pv_etabli",
            "Procès-verbal d'installation envoyé à la signature",
            faits,
            a.user_id,
        )
        .await?;
        prevenir_agent_tx(
            &mut tx,
            etab,
            agent,
            id,
            format!("installation:a-signer:{id}"),
            "Votre procès-verbal d'installation est à signer",
            "Vérifiez la date de votre prise de fonctions, puis signez.",
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Le procès-verbal, pour l'agent concerné, son signataire du moment, ou la gestion des personnels.
    async fn pv_lisible(&self, a: &Acteur<'_>, id: Uuid) -> Result<LignePv, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let p = pv_tx(&mut tx, a.etablissement_id, None, Some(id), a.user_id)
            .await?
            .ok_or_else(introuvable)?;
        let moi =
            agent_du_user_tx(&mut tx, a.etablissement_id, a.user_id).await? == Some(p.agent_id);
        drop(tx);
        if moi
            || p.a_mon_tour
            || self
                .a_action_etablissement(
                    a.etablissement_id,
                    a.user_id,
                    a.role,
                    Action::PersonnelsGerer,
                )
                .await?
        {
            return Ok(p);
        }
        Err(introuvable())
    }

    /// Avant le premier jour, la session ne prépare que sa propre arrivée, même avec un rôle de gestion déjà attribué : la pièce ou le
    /// procès-verbal d'un collègue est introuvable.
    pub async fn exiger_mon_arrivee(
        &self,
        a: &Acteur<'_>,
        piece: Option<Uuid>,
        pv: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let moi = self.mon_agent(a).await?;
        if let Some(piece) = piece {
            if self.agent_de_la_piece(a.etablissement_id, piece).await? != moi {
                return Err(introuvable());
            }
        }
        if let Some(pv) = pv {
            let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
                .await
                .map_err(db)?;
            let p = pv_tx(&mut tx, a.etablissement_id, None, Some(pv), a.user_id)
                .await?
                .ok_or_else(introuvable)?;
            if p.agent_id != moi {
                return Err(introuvable());
            }
        }
        Ok(())
    }

    pub async fn installation_pdf_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let p = self.pv_lisible(a, id).await?;
        self.pdf_du_circuit(a.etablissement_id, Some(p.circuit_id))
            .await
    }

    pub async fn installation_defi_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DefiPasskey, EntDbError> {
        let p = self.pv_lisible(a, id).await?;
        let sid = self.mon_signataire(a, Some(p.circuit_id)).await?;
        self.demarrer_signature_passkey_for_actor(a, sid).await
    }

    pub async fn installation_signer_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        defi_id: Uuid,
        credential: &PublicKeyCredential,
        ctx: &ContexteSignature<'_>,
    ) -> Result<(), EntDbError> {
        let p = self.pv_lisible(a, id).await?;
        self.mon_signataire(a, Some(p.circuit_id)).await?;
        self.signer_passkey_for_actor(a, ctx, defi_id, credential)
            .await
            .map(|_| ())
    }

    // ───────────────────────────── Dossier d'arrivée (PRS-117, PRS-118) ─────────────────────────────

    pub async fn mon_dossier_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<DossierArriveeDto, EntDbError> {
        let agent = self.mon_agent(a).await?;
        self.dossier_arrivee(a, agent, false).await
    }

    pub async fn dossier_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
        agent: Uuid,
    ) -> Result<DossierArriveeDto, EntDbError> {
        self.exiger_personnels(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::PersonnelsGerer,
        )
        .await?;
        self.dossier_arrivee(a, agent, true).await
    }

    async fn dossier_arrivee(
        &self,
        a: &Acteur<'_>,
        agent: Uuid,
        gestion: bool,
    ) -> Result<DossierArriveeDto, EntDbError> {
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let s = situation_tx(&mut tx, etab, agent, None, jour).await?;
        let pv = match s.engagement_id {
            Some(e) => pv_tx(&mut tx, etab, Some(e), None, a.user_id)
                .await?
                .map(|p| p.dto()),
            None => None,
        };
        type Acceptee = (
            Uuid,
            String,
            bool,
            Option<NaiveDate>,
            Uuid,
            Option<NaiveDate>,
        );
        let acceptees: Vec<Acceptee> = sqlx::query_as(
            "SELECT DISTINCT ON (d.type_code) d.id, d.type_code, d.obligatoire, d.echeance, p.id, p.valable_jusqu_au
               FROM ent_doc_piece_demande d
               JOIN ent_doc_piece p ON p.etablissement_id = d.etablissement_id AND p.id = d.piece_id
              WHERE d.etablissement_id = $1 AND d.agent_id = $2 AND d.etat = 'satisfaite'
                AND (p.valable_jusqu_au IS NULL OR p.valable_jusqu_au >= $3)
              ORDER BY d.type_code, d.cloturee_le DESC",
        )
        .bind(etab)
        .bind(agent)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let mut pieces: Vec<PieceArriveeDto> = self
            .ce_qui_manque_for_actor(a, SujetPiece::Agent(agent))
            .await?
            .into_iter()
            .map(|l| PieceArriveeDto {
                demande_id: l.demande_id,
                type_code: l.type_code,
                libelle: l.libelle,
                conseil: l.conseil.into(),
                obligatoire: l.obligatoire,
                echeance: l.echeance,
                etat: code_etat(l.etat).into(),
                piece_id: l.piece_id,
                refus_motif: l.refus_motif,
                valable_jusqu_au: l.perimee_le,
            })
            .collect();
        // Une pièce périmée déjà redemandée n'apparaît qu'une fois.
        let redemandees: Vec<String> = pieces
            .iter()
            .filter(|p| p.etat != "perimee")
            .map(|p| p.type_code.clone())
            .collect();
        pieces.retain(|p| p.etat != "perimee" || !redemandees.contains(&p.type_code));
        for (demande_id, code, obligatoire, echeance, piece, valable) in acceptees {
            pieces.retain(|p| p.etat != "perimee" || p.type_code != code);
            let Some(t) = type_piece(&code) else { continue };
            pieces.push(PieceArriveeDto {
                demande_id,
                libelle: t.libelle.into(),
                conseil: String::new(),
                type_code: code,
                obligatoire,
                echeance,
                etat: "acceptee".into(),
                // Une pièce d'identité est effacée une fois vérifiée : rien à ouvrir.
                piece_id: t.copie_gardee.then_some(piece),
                refus_motif: None,
                valable_jusqu_au: valable,
            });
        }
        let conseillees = pieces_conseillees(s.nature.as_deref().unwrap_or(""));
        let types = CATALOGUE
            .iter()
            .filter(|t| gestion && t.demandable && t.portee == PortePiece::Agent)
            .map(|t| TypePieceArriveeDto {
                code: t.code.into(),
                libelle: t.libelle.into(),
                conseillee: conseillees.contains(&t.code),
            })
            .collect();
        let a_une_adresse = s.email.as_deref().is_some_and(|m| !m.trim().is_empty());
        Ok(DossierArriveeDto {
            agent_id: agent,
            complet: a_une_adresse
                && s.contact
                && pieces
                    .iter()
                    .all(|p| !p.obligatoire || p.etat == "acceptee"),
            agent: s.agent,
            engagement_id: s.engagement_id,
            nature: s.nature,
            du: s.du,
            installe_le: s.installe_le,
            proces_verbal: pv,
            a_une_adresse,
            a_un_contact_urgence: s.contact,
            pieces,
            types,
        })
    }

    /// Demande des pièces à l'agent. Une demande déjà ouverte n'est pas doublée ; l'agent n'est prévenu qu'une fois par envoi.
    pub async fn demander_pieces_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
        agent: Uuid,
        b: &DemanderPiecesBody,
    ) -> Result<DossierArriveeDto, EntDbError> {
        let etab = a.etablissement_id;
        self.exiger_personnels(etab, a.user_id, a.role, Action::PersonnelsGerer)
            .await?;
        if b.types.is_empty() || b.types.len() > TYPES_MAX {
            return Err(invalide("Choisissez au moins une pièce."));
        }
        if b.types
            .iter()
            .any(|t| type_piece(t).is_none_or(|d| !d.demandable || d.portee != PortePiece::Agent))
        {
            return Err(invalide("Cette pièce ne se demande pas à un agent."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        situation_tx(&mut tx, etab, agent, None, jour).await?;
        tx.commit().await.map_err(db)?;
        if b.echeance.is_some_and(|e| e < jour) {
            return Err(invalide("La date limite est déjà passée."));
        }
        let mut premiere = None;
        for t in &b.types {
            let d = self
                .demander_piece_for_actor(
                    a,
                    DemandePiece {
                        type_code: t.clone(),
                        sujet: SujetPiece::Agent(agent),
                        motif_affiche: "Dossier d'arrivée dans l'établissement".into(),
                        echeance: b.echeance,
                        obligatoire: true,
                        brique: BRIQUE.into(),
                        reference_externe: None,
                    },
                )
                .await?;
            if !d.deja_ouverte {
                premiere.get_or_insert(d.demande_id);
            }
        }
        if let Some(id) = premiere {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            prevenir_agent_tx(
                &mut tx,
                etab,
                agent,
                id,
                format!("arrivee:pieces:{id}"),
                "Des pièces sont à fournir pour votre dossier",
                "Déposez-les depuis votre espace, en PDF ou en photo.",
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        self.dossier_arrivee(a, agent, true).await
    }

    /// L'agent dépose la pièce demandée. Elle passe par la quarantaine et l'antivirus avant que quiconque ne la lise.
    pub async fn deposer_piece_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
        demande: Uuid,
        fichiers: Vec<Vec<u8>>,
    ) -> Result<PieceDeposee, EntDbError> {
        let agent = self.mon_agent(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let type_code: Option<String> = sqlx::query_scalar(
            "SELECT type_code FROM ent_doc_piece_demande WHERE etablissement_id = $1 AND id = $2 AND agent_id = $3 AND etat = 'ouverte'",
        )
        .bind(a.etablissement_id)
        .bind(demande)
        .bind(agent)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        self.deposer_piece_for_actor(
            a,
            DepotPiece {
                type_code: type_code.ok_or_else(introuvable)?,
                sujet: SujetPiece::Agent(agent),
                demande_id: Some(demande),
                motif_autre: None,
                fichiers,
            },
        )
        .await
    }

    /// L'agent dont relève la pièce ; une pièce d'élève n'existe pas pour ce module.
    async fn agent_de_la_piece(&self, etab: Uuid, piece: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let g: Option<Option<Uuid>> = sqlx::query_scalar(
            "SELECT agent_id FROM ent_doc_piece WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(piece)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        g.flatten().ok_or_else(introuvable)
    }

    pub async fn lire_piece_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
        piece: Uuid,
    ) -> Result<PieceLue, EntDbError> {
        self.agent_de_la_piece(a.etablissement_id, piece).await?;
        self.lire_piece_justificative_for_actor(a, piece).await
    }

    /// PRS-118 : la pièce est acceptée, ou refusée avec un motif que l'agent lit.
    pub async fn controler_piece_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
        piece: Uuid,
        b: &ControlerPieceArriveeBody,
    ) -> Result<DossierArriveeDto, EntDbError> {
        let etab = a.etablissement_id;
        self.exiger_personnels(etab, a.user_id, a.role, Action::PersonnelsGerer)
            .await?;
        let agent = self.agent_de_la_piece(etab, piece).await?;
        let decision = if b.accepter {
            ControleDecision::Accepter {
                valable_jusqu_au: b.valable_jusqu_au,
            }
        } else {
            let motif = b
                .motif
                .clone()
                .ok_or_else(|| invalide("Choisissez le motif du refus."))?;
            ControleDecision::Refuser {
                motif,
                commentaire: b.commentaire.clone(),
            }
        };
        self.controler_piece_for_actor(a, piece, decision).await?;
        if !b.accepter {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            prevenir_agent_tx(
                &mut tx,
                etab,
                agent,
                piece,
                format!("arrivee:piece-refusee:{piece}"),
                "Une pièce de votre dossier est à refaire",
                "Ouvrez votre dossier d'arrivée pour lire le motif et déposer la pièce de nouveau.",
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        self.dossier_arrivee(a, agent, true).await
    }

    /// La pièce n'est finalement pas nécessaire.
    pub async fn annuler_demande_arrivee_for_actor(
        &self,
        a: &Acteur<'_>,
        demande: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::PersonnelsGerer,
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let ici: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_doc_piece_demande WHERE etablissement_id = $1 AND id = $2 AND agent_id IS NOT NULL
                              AND brique_demandeuse = $3)",
        )
        .bind(a.etablissement_id)
        .bind(demande)
        .bind(BRIQUE)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        if !ici {
            return Err(introuvable());
        }
        self.annuler_demande_piece_for_actor(a, demande, "Pièce non nécessaire")
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_pieces_conseillees_existent_et_concernent_un_agent() {
        for n in ["titulaire", "contractuel", "benevole", "aed", ""] {
            for c in pieces_conseillees(n) {
                let t = type_piece(c).unwrap_or_else(|| panic!("{c} absent du catalogue"));
                assert!(t.demandable && t.portee == PortePiece::Agent, "{c}");
            }
        }
    }
}
