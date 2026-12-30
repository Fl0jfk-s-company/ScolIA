//! Socle 7, lots D2 et D3 : ce que l'on fait **après** l'émission (réémettre une attestation fausse) et le **libre-service**
//! des familles et des élèves majeurs (§1.6 « le libre-service d'abord »).
//!
//! * La famille n'a aucun droit d'émission : le droit est le **lien** (autorité parentale, non suspendu, à la date du
//!   jour, vue `ent_eleve_lien_documents`) ou la majorité de l'élève qui demande pour lui-même. Ce droit est relu à
//!   chaque demande.
//! * L'établissement peut fermer le libre-service d'une nature (`libre_service_actif = false`) ; ouvert par défaut.
//! * Une demande répétée le même jour ne crée **pas** un second document : celui du jour est rendu.

use chrono::Utc;
use ent_auth::Action;
use ent_mail::OutgoingMail;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents::{
    Correction, NatureDecl, ATTESTATION_ASSIDUITE, ATTESTATION_INSCRIPTION, CERTIFICAT_SCOLARITE,
};
use crate::documents_coffre::{jour_etab, majeurs_parmi};
use crate::documents_repo::{journaliser, DemandeReemission, DocumentEmis, Moteur};
use crate::documents_signature_signer::DefiCode;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stages_convention::PortCourriel;
use crate::tenant_tx::TenantTx;

/// Les natures qu'une famille peut obtenir seule : elles se produisent entièrement à partir des données.
const LIBRE_SERVICE: [&NatureDecl; 3] = [
    &CERTIFICAT_SCOLARITE,
    &ATTESTATION_INSCRIPTION,
    &ATTESTATION_ASSIDUITE,
];

/// Une nature et son ouverture dans l'établissement (réglage).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReglageLibreService {
    pub nature_code: &'static str,
    pub libelle: &'static str,
    pub ouvert: bool,
}

/// Un enfant (ou soi-même) pour qui l'on peut demander.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnfantDemandeur {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffreLibreService {
    pub enfants: Vec<EnfantDemandeur>,
    pub natures: Vec<ReglageLibreService>,
}

fn refus(r: RefusMetier, m: &'static str) -> EntDbError {
    EntDbError::Refus(r, m)
}

fn attestation(code: &str) -> Option<&'static NatureDecl> {
    LIBRE_SERVICE.into_iter().find(|n| n.code == code)
}

async fn ouvert(conn: &mut PgConnection, etab: Uuid, code: &str) -> Result<bool, EntDbError> {
    let r: Option<(bool, Option<bool>)> = sqlx::query_as(
        "SELECT active, libre_service_actif FROM ent_doc_nature_param WHERE etablissement_id = $1 AND nature_code = $2",
    )
    .bind(etab)
    .bind(code)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.is_none_or(|(active, libre)| active && libre != Some(false)))
}

/// Les élèves que le compte peut demander : ceux, **mineurs**, dont il est titulaire qui reçoit les documents, et
/// lui-même s'il est majeur. Les documents d'un élève majeur lui sont adressés (règle du coffre) : ses parents n'en
/// demandent plus, ils ne pourraient pas les ouvrir.
async fn demandables(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<EnfantDemandeur>, EntDbError> {
    let lignes: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom, bool_or(x.soi) AS soi
           FROM (
                SELECT l.eleve_id, false AS soi FROM ent_eleve_lien_documents l
                  JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                 WHERE l.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL
                   AND l.autorite_parentale AND l.suspendu_le IS NULL
                   AND (l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab($1))
                   AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1))
                UNION ALL
                SELECT p.eleve_id, true FROM ent_personne p
                 WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.eleve_id IS NOT NULL AND p.fusionnee_dans IS NULL
            ) x
           JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id
          GROUP BY e.id, e.nom, e.prenom
          ORDER BY e.prenom, e.nom, e.id",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
    let jour = jour_etab(conn, etab).await?;
    let majeurs = majeurs_parmi(conn, etab, &ids, jour).await?;
    Ok(lignes
        .into_iter()
        .filter(|(id, _, _, soi)| majeurs.contains(id) == *soi)
        .map(|(eleve_id, nom, prenom, _)| EnfantDemandeur {
            eleve_id,
            nom,
            prenom,
        })
        .collect())
}

impl PgEnt {
    /// Ce que ce compte peut demander seul : ses élèves et les natures ouvertes. Vide pour le personnel.
    pub async fn offre_libre_service_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<OffreLibreService, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let enfants = demandables(&mut tx, a.etablissement_id, a.user_id).await?;
        let mut natures = Vec::new();
        for n in LIBRE_SERVICE {
            if ouvert(&mut tx, a.etablissement_id, n.code).await? {
                natures.push(ReglageLibreService {
                    nature_code: n.code,
                    libelle: n.libelle,
                    ouvert: true,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(OffreLibreService { enfants, natures })
    }

    /// La famille ou l'élève majeur demande son attestation : elle arrive dans « Mes documents ». Refusée si le lien ne
    /// le permet plus, si l'établissement a fermé ce libre-service, ou si l'élève n'est pas dans l'état voulu.
    pub async fn demander_en_libre_service_for_actor(
        &self,
        a: &Acteur<'_>,
        nature_code: &str,
        eleve_id: Uuid,
        moteur: &Moteur<'_>,
    ) -> Result<Uuid, EntDbError> {
        let n = attestation(nature_code).ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "ce document ne se demande pas en ligne",
            )
        })?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        if !demandables(&mut tx, a.etablissement_id, a.user_id)
            .await?
            .iter()
            .any(|e| e.eleve_id == eleve_id)
        {
            return Err(EntDbError::Forbidden);
        }
        if !ouvert(&mut tx, a.etablissement_id, n.code).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "ce document se demande au secrétariat de l'établissement",
            ));
        }
        // Celui d'aujourd'hui, déjà remis à ce compte, est rendu : pas de numéro gaspillé.
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT d.id FROM ent_doc_document d
               JOIN ent_doc_mise_a_disposition m ON m.etablissement_id = d.etablissement_id AND m.document_id = d.id
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
              WHERE d.etablissement_id = $1 AND d.nature_code = $2 AND d.eleve_id = $3 AND d.etat = 'emis'
                AND p.user_id = $4 AND m.retiree_le IS NULL
                AND ent_aujourdhui_etab(d.etablissement_id, d.cree_le) = ent_aujourdhui_etab($1)
              ORDER BY d.cree_le DESC LIMIT 1",
        )
        .bind(a.etablissement_id)
        .bind(n.code)
        .bind(eleve_id)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let Some((id,)) = deja {
            return Ok(id);
        }
        let emis = self.composer_attestation(a, n, eleve_id, moteur).await?;
        Ok(emis.document_id)
    }

    /// Réglage (établissement) : quelles attestations les familles peuvent obtenir seules.
    pub async fn reglages_libre_service_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<ReglageLibreService>, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsModelesParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for n in LIBRE_SERVICE {
            out.push(ReglageLibreService {
                nature_code: n.code,
                libelle: n.libelle,
                ouvert: ouvert(&mut tx, a.etablissement_id, n.code).await?,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn regler_libre_service_for_actor(
        &self,
        a: &Acteur<'_>,
        nature_code: &str,
        actif: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsModelesParametrer)
            .await?;
        let n = attestation(nature_code).ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "ce document ne se demande pas en ligne",
            )
        })?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_doc_nature_param (etablissement_id, nature_code, libre_service_actif, maj_par)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, nature_code)
             DO UPDATE SET libre_service_actif = EXCLUDED.libre_service_actif, maj_le = now(), maj_par = EXCLUDED.maj_par",
        )
        .bind(a.etablissement_id)
        .bind(n.code)
        .bind(actif)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réémet une attestation fausse (classe, nom corrigés au dossier) : **mêmes numéro et code**, données du jour,
    /// l'ancienne version répond « remplacée ». Motif obligatoire.
    pub async fn reemettre_attestation_for_actor(
        &self,
        a: &Acteur<'_>,
        document_id: Uuid,
        motif: &str,
        moteur: &Moteur<'_>,
    ) -> Result<DocumentEmis, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let ligne: Option<(String, Option<Uuid>)> = sqlx::query_as(
            "SELECT nature_code, eleve_id FROM ent_doc_document WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (code, eleve) = ligne.ok_or_else(introuvable)?;
        let (Some(n), Some(eleve_id)) = (attestation(&code), eleve) else {
            return Err(refus(
                RefusMetier::Conflit,
                "ce document se corrige en en émettant un nouveau, puis en annulant l'ancien",
            ));
        };
        debug_assert!(n.correction == Correction::NouvelleVersion);
        // Le droit avant toute lecture du dossier.
        for action in std::iter::once(&Action::DocumentsEmettre).chain(n.actions_emission.iter()) {
            if !self.doc_peut_sur_sujet(a, *action, Some(eleve_id)).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        let d = self.preparer_attestation(a, n, eleve_id).await?;
        self.reemettre_document_for_actor(
            a,
            DemandeReemission {
                document_id,
                motif: motif.to_string(),
                donnees: d.donnees,
                destinataires: d.destinataires,
                au_nom_de_agent_id: d.au_nom_de_agent_id,
            },
            moteur,
        )
        .await
    }
}

impl PgEnt {
    /// Le code à usage unique part sur le canal enregistré au dossier (SMS, à défaut courriel).
    pub async fn demander_code_document_for_actor(
        &self,
        a: &Acteur<'_>,
        signataire_id: Uuid,
    ) -> Result<DefiCode, EntDbError> {
        self.demander_code_signature_for_actor(a, &PortCourriel(self), signataire_id)
            .await
    }

    /// Code de confirmation d'une signature au guichet, envoyé au téléphone du dossier du signataire.
    pub async fn demander_code_guichet_document_for_actor(
        &self,
        a: &Acteur<'_>,
        signataire_id: Uuid,
    ) -> Result<DefiCode, EntDbError> {
        self.demarrer_confirmation_guichet_for_actor(a, &PortCourriel(self), signataire_id)
            .await
    }

    /// Les agents de direction, qui peuvent signer pour l'établissement. Réservé à qui gère les signatures.
    pub async fn agents_signataires_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsSignaturesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT ag.id, trim(concat_ws(' ', p.prenom, p.nom))
               FROM ent_agent ag
               JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
               JOIN ent_membership m ON m.etablissement_id = p.etablissement_id AND m.user_id = p.user_id
              WHERE ag.etablissement_id = $1 AND m.role = 'direction' AND p.fusionnee_dans IS NULL
              GROUP BY ag.id, p.nom, p.prenom
              ORDER BY p.nom, p.prenom, ag.id",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}

/// Délai avant de relancer une même personne pour le même document.
const RELANCE_JOURS: i64 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BilanRelance {
    pub relances: usize,
    /// Déjà relancées depuis moins de trois jours : laissées tranquilles.
    pub deja_relances: usize,
    /// Pas de compte ou courriel non parti : à joindre autrement.
    pub sans_adresse: usize,
}

impl PgEnt {
    /// **Relance** les personnes qui n'ont pas ouvert un document de la famille de natures donnée. Envoi **demandé**
    /// par un agent (jamais automatique) : un message neutre, sans le nom du document ni de l'élève, une fois tous les
    /// trois jours au plus. Exige `documents.classer` en plus de la lecture du registre et du domaine.
    pub async fn relancer_non_ouverts_for_actor(
        &self,
        a: &Acteur<'_>,
        famille: &str,
    ) -> Result<BilanRelance, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsClasser)
            .await?;
        let lignes = self.non_ouverts_for_actor(a, famille, Utc::now()).await?;
        let mut bilan = BilanRelance::default();
        for l in lignes {
            let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
                .await
                .map_err(db)?;
            let cible = l.mise_a_disposition_id.to_string();
            let (recente,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_doc_journal
                                 WHERE etablissement_id = $1 AND document_id = $2 AND action = 'relance'
                                   AND cible = $3 AND le > now() - make_interval(days => $4))",
            )
            .bind(a.etablissement_id)
            .bind(l.document_id)
            .bind(&cible)
            .bind(RELANCE_JOURS as i32)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if recente {
                bilan.deja_relances += 1;
                tx.commit().await.map_err(db)?;
                continue;
            }
            let adresse: Option<(String,)> = sqlx::query_as(
                "SELECT u.email FROM ent_doc_mise_a_disposition m
                   JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
                   JOIN ent_user u ON u.id = p.user_id
                  WHERE m.etablissement_id = $1 AND m.id = $2",
            )
            .bind(a.etablissement_id)
            .bind(l.mise_a_disposition_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            let Some((adresse,)) = adresse else {
                bilan.sans_adresse += 1;
                continue;
            };
            let voulu = self
                .courriel_voulu(
                    a.etablissement_id,
                    &adresse,
                    "documents.relance",
                    None,
                    "Un document vous attend",
                    "Un document de l'établissement vous attend, rubrique « Mes documents ».",
                    Uuid::new_v4(),
                )
                .await?;
            let parti = !voulu
                || self.mailer().is_ready()
                && self
                    .mailer()
                    .send(OutgoingMail {
                        to: adresse,
                        subject: "Un document vous attend".to_string(),
                        body_text: "Un document de l'établissement vous attend dans votre espace ScolIA, rubrique « Mes documents ».".to_string(),
                        attachments: vec![],
                    })
                    .await
                    .is_ok_and(|r| self.envoi_reussi(&r));
            if !parti {
                bilan.sans_adresse += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
                .await
                .map_err(db)?;
            journaliser(
                &mut tx,
                a,
                Some(l.document_id),
                None,
                "relance",
                (None, None),
                Some(&cible),
                None,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            bilan.relances += 1;
        }
        Ok(bilan)
    }
}

impl PgEnt {
    /// Élèves scolarisés dont un responsable avec autorité a un compte (le chargeur de démonstration leur remet des
    /// documents). Lecture seule.
    pub async fn eleves_avec_famille_connectee(
        &self,
        etab: Uuid,
        limite: i64,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT l.eleve_id FROM ent_eleve_lien_documents l
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
               JOIN ent_eleve_scolarisation s ON s.etablissement_id = l.etablissement_id AND s.eleve_id = l.eleve_id
              WHERE l.etablissement_id = $1 AND p.user_id IS NOT NULL AND l.autorite_parentale AND l.suspendu_le IS NULL
                AND s.date_entree <= ent_aujourdhui_etab($1)
                AND (s.date_sortie IS NULL OR s.date_sortie > ent_aujourdhui_etab($1))
              ORDER BY l.eleve_id LIMIT $2",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|x| x.0).collect())
    }
}
