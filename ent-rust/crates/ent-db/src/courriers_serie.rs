//! Courriers en série : les mêmes modèles pour une classe ou une liste d'élèves, puis le dépôt de chaque exemplaire
//! dans l'espace documents de la famille. Aucun droit nouveau : préparer un courrier passe par
//! `courrier_preparer_for_actor`, déposer par l'émission du moteur documentaire (`documents.emettre`), et la famille
//! lit avec les restrictions du coffre (parent écarté, payeur, élève majeur).

use std::collections::HashSet;

use ent_courriers::{Domaine, Modele};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents::{
    DemandeRendu, DocumentRendu, ErreurRendu, NatureDecl, RenduDocument, COURRIER_FINANCIER,
    COURRIER_SCOLARITE, COURRIER_VIE_SCOLAIRE,
};
use crate::documents_natures::{titulaires_destinataires, VUE_ARGENT, VUE_DOCUMENTS};
use crate::documents_repo::{DemandeEmission, DestinataireDoc, Moteur, SujetDoc};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

/// Une promotion au plus par lot.
pub const SERIE_MAX: usize = 200;

#[derive(Debug, Clone, serde::Serialize)]
pub struct EleveSerie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
}

/// Les documents qui n'ont besoin que de l'élève (et d'une période) se font en série ; les autres visent une punition,
/// une convention ou un conseil précis.
pub fn courrier_en_serie(m: &Modele) -> bool {
    matches!(
        m.domaine,
        Domaine::Scolarite | Domaine::Finances | Domaine::Inscription | Domaine::Assiduite
    )
}

/// Les seuls documents écrits pour la famille, donc déposables. La liste est fermée : un nouveau modèle ne se dépose
/// pas tant qu'il n'y est pas inscrit. En sont exclus la fiche de signalement d'absentéisme (adressée au directeur
/// académique, avec les adresses de tous les responsables), le bordereau adressé à un autre établissement et le reçu
/// de don.
const DEPOSABLES: &[&str] = &[
    "certificat_radiation",
    "contrat_scolarisation",
    "lettre_libre",
    "attestation_scolarite_passee",
    "attestation_regime",
    "attestation_ancien_eleve",
    "echeancier_paiement",
    "attestation_frais_payes",
    "situation_compte",
    "accord_etalement",
    "mandat_prelevement",
    "reponse_aide",
    "accuse_reception_dossier",
    "demande_pieces",
    "convocation_entretien_admission",
    "lettre_reinscription",
    "confirmation_non_reinscription",
    "decision_admission",
    "proposition_de_place",
    "reponse_recours",
    "reglement_financier",
    "avis_absence",
    "relance_absences",
    "convocation_absenteisme",
    "convocation_commission_absenteisme",
    "releve_absences",
    "courrier_retards",
    "attestation_assiduite",
    "engagement_assiduite",
    "billet",
];

pub fn courrier_deposable(m: &Modele) -> bool {
    DEPOSABLES.contains(&m.code)
}

fn exiger_deposable(m: &Modele) -> Result<(), EntDbError> {
    if courrier_deposable(m) {
        Ok(())
    } else {
        Err(EntDbError::Refus(
            RefusMetier::Conflit,
            "ce document n'est pas destiné à la famille : gardez le PDF",
        ))
    }
}

/// Ne se dépose pas sans que la personne le demande expressément.
pub fn courrier_sensible(m: &Modele) -> bool {
    m.domaine == Domaine::Assiduite || matches!(m.code, "reponse_aide" | "accord_etalement")
}

fn nature_de(m: &Modele) -> &'static NatureDecl {
    match m.domaine {
        Domaine::Finances => &COURRIER_FINANCIER,
        Domaine::Assiduite => &COURRIER_VIE_SCOLAIRE,
        _ => &COURRIER_SCOLARITE,
    }
}

/// Personnes à qui la rubrique « vie scolaire » de cet élève est ouverte.
async fn personnes_vie_scolaire(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<HashSet<Uuid>, EntDbError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien_rubrique
          WHERE etablissement_id = $1 AND eleve_id = $2 AND rubrique = 'vie_scolaire' AND personne_id IS NOT NULL",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(ids.into_iter().collect())
}

/// Vrai si la personne est un responsable de l'élève sans la rubrique « vie scolaire » (l'élève lui-même passe).
async fn ferme_vie_scolaire(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    personne: Uuid,
) -> Result<bool, EntDbError> {
    let lui_meme: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3)",
    )
    .bind(etab)
    .bind(personne)
    .bind(eleve)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(!lui_meme && !personnes_vie_scolaire(conn, etab, eleve).await?.contains(&personne))
}

/// Le PDF validé par la personne, rendu tel quel au moteur documentaire.
struct RenduFige(Vec<u8>);

impl RenduDocument for RenduFige {
    fn rendre(&self, _: &DemandeRendu<'_>) -> Result<DocumentRendu, ErreurRendu> {
        Ok(DocumentRendu {
            octets: self.0.clone(),
            nb_pages: crate::documents_pdf::compter_pages(&self.0).max(1),
        })
    }
}

impl PgEnt {
    /// Les élèves du lot : la classe et/ou les élèves désignés, sans les élèves protégés cachés à l'acteur.
    pub async fn courrier_serie_eleves(
        &self,
        a: &Acteur<'_>,
        m: &Modele,
        classe: Option<&str>,
        ids: &[Uuid],
    ) -> Result<Vec<EleveSerie>, EntDbError> {
        if !self
            .courrier_autorise(a.etablissement_id, a.user_id, a.role, m)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !courrier_en_serie(m) {
            return Err(EntDbError::SaisieInvalide(
                "ce document se prépare un par un",
            ));
        }
        if ids.len() > SERIE_MAX {
            return Err(EntDbError::SaisieInvalide("200 élèves au plus à la fois"));
        }
        let classe = classe.map(str::trim).filter(|c| !c.is_empty());
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, nom, prenom, classe FROM ent_eleve
              WHERE etablissement_id = $1 AND (id = ANY($2) OR (classe = $3 AND status = 'actif'))
              ORDER BY classe, nom, prenom, id",
        )
        .bind(a.etablissement_id)
        .bind(ids)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let tous: Vec<Uuid> = lignes.iter().map(|x| x.0).collect();
        let caches: HashSet<Uuid> = self
            .eleves_caches_au_tiers(a.etablissement_id, a.user_id, a.role, &tous)
            .await?;
        let out: Vec<EleveSerie> = lignes
            .into_iter()
            .filter(|x| !caches.contains(&x.0))
            .map(|(eleve_id, nom, prenom, classe)| EleveSerie {
                eleve_id,
                nom,
                prenom,
                classe,
            })
            .collect();
        if out.len() > SERIE_MAX {
            return Err(EntDbError::SaisieInvalide("200 élèves au plus à la fois"));
        }
        Ok(out)
    }

    /// À qui déposer l'exemplaire de cet élève : l'élève majeur, sinon les responsables que les restrictions
    /// laissent lire les documents ; un courrier financier suit les payeurs.
    pub async fn courrier_destinataires_depot(
        &self,
        a: &Acteur<'_>,
        m: &Modele,
        eleve: Uuid,
    ) -> Result<Vec<DestinataireDoc>, EntDbError> {
        exiger_deposable(m)?;
        self.exiger_eleve_visible(a.etablissement_id, a.user_id, a.role, eleve)
            .await?;
        let jour = self.aujourdhui_etablissement(a.etablissement_id).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let existe: Option<(String, String)> = sqlx::query_as(
            "SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (prenom, nom) = existe.ok_or_else(introuvable)?;
        let dest = if m.domaine == Domaine::Finances {
            titulaires_destinataires(&mut tx, a.etablissement_id, eleve, jour, VUE_ARGENT).await?
        } else if crate::eleve_photo::majeur_ou_emancipe_tx(
            &mut tx,
            a.etablissement_id,
            eleve,
            jour,
        )
        .await?
        {
            let p: Option<(Uuid, bool)> = sqlx::query_as(
                "SELECT id, user_id IS NOT NULL FROM ent_personne
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL ORDER BY id LIMIT 1",
            )
            .bind(a.etablissement_id)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            p.map(|(personne, compte)| DestinataireDoc {
                personne_id: Some(personne),
                agent_id: None,
                nom: Some(format!("{prenom} {nom}")),
                adresse: None,
                au_coffre: compte,
            })
            .into_iter()
            .collect()
        } else {
            let mut d =
                titulaires_destinataires(&mut tx, a.etablissement_id, eleve, jour, VUE_DOCUMENTS)
                    .await?;
            // La vie scolaire exige aussi sa rubrique : « documents » seule ne l'ouvre pas.
            if m.domaine == Domaine::Assiduite {
                let vs = personnes_vie_scolaire(&mut tx, a.etablissement_id, eleve).await?;
                d.retain(|x| x.personne_id.is_some_and(|p| vs.contains(&p)));
            }
            d
        };
        tx.commit().await.map_err(db)?;
        Ok(dest)
    }

    /// Dépose un exemplaire dans l'espace d'**un** destinataire. Rend `false` s'il l'a déjà reçu aujourd'hui
    /// (un second clic ne double rien).
    #[allow(clippy::too_many_arguments)]
    pub async fn courrier_deposer(
        &self,
        a: &Acteur<'_>,
        m: &Modele,
        eleve: Uuid,
        titre: &str,
        destinataire: DestinataireDoc,
        octets: Vec<u8>,
        moteur: &Moteur<'_>,
    ) -> Result<bool, EntDbError> {
        exiger_deposable(m)?;
        let Some(personne) = destinataire.personne_id.filter(|_| destinataire.au_coffre) else {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "pas de compte : à remettre sur papier",
            ));
        };
        let nature = nature_de(m);
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_doc_document d
                              JOIN ent_doc_mise_a_disposition x
                                ON x.etablissement_id = d.etablissement_id AND x.document_id = d.id
                             WHERE d.etablissement_id = $1 AND d.source_brique = 'courriers' AND d.source_type = $2
                               AND d.source_id = $3 AND x.personne_id = $4 AND x.retiree_le IS NULL
                               AND d.etat = 'emis' AND ent_aujourdhui_etab($1, d.cree_le) = ent_aujourdhui_etab($1))",
        )
        .bind(a.etablissement_id)
        .bind(m.code)
        .bind(eleve)
        .bind(personne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Relu au dépôt : la liste des destinataires a pu être prise avant le retrait de la rubrique.
        let ferme = m.domaine == Domaine::Assiduite
            && ferme_vie_scolaire(&mut tx, a.etablissement_id, eleve, personne).await?;
        tx.commit().await.map_err(db)?;
        if ferme {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "ce responsable n'a pas accès à la vie scolaire de l'élève",
            ));
        }
        if deja {
            return Ok(false);
        }
        let rendu = RenduFige(octets);
        self.emettre_document_for_actor(
            a,
            DemandeEmission {
                nature_code: nature.code.to_string(),
                sujet: SujetDoc::Eleve(eleve),
                titre: titre.chars().take(200).collect(),
                annee_scolaire_id: None,
                donnees: Vec::new(),
                destinataires: vec![destinataire],
                source: Some(("courriers".into(), m.code.into(), eleve)),
                au_nom_de_agent_id: None,
                langue: "fr".to_string(),
            },
            &Moteur {
                rendu: &rendu,
                ..*moteur
            },
        )
        .await?;
        Ok(true)
    }
}
