//! Socle N1 : réglage des démarches ouvertes et de leurs destinataires, **pour l'écran**. Le paramétrage
//! lui-même (contrôles, journal) reste dans `demandes_routage` et `demandes_files`.

use ent_types::demandes::{DestinataireRegle, FileReglee, NatureReglee, ParametrageDemandes};
use uuid::Uuid;

use crate::demandes::{Confidentialite, PublicNature, RefusDemande};
use crate::demandes_catalogue as cat;
use crate::demandes_routage::{code_public, ReglageNature};
use crate::service::PgEnt;
use crate::tenant_tx::TenantTx;

/// Public depuis son code (`personnel`, `responsable`, `eleve_majeur`, `eleve_mineur`).
pub fn public_de_code(code: &str) -> Option<PublicNature> {
    [PublicNature::Personnel, PublicNature::Responsable, PublicNature::EleveMajeur, PublicNature::EleveMineur]
        .into_iter()
        .find(|p| code_public(*p) == code)
}

impl PgEnt {
    /// Toutes les démarches (ouvertes ou non) et les services qui les reçoivent. Réservé au paramétrage.
    pub async fn parametrage_demandes_for_actor(&self, etab: Uuid, user: Uuid, role: &str) -> Result<ParametrageDemandes, RefusDemande> {
        let files = self.files_for_actor(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let reglees: Vec<(String, bool, Option<Uuid>)> =
            sqlx::query_as("SELECT nature_code, actif, file_defaut_id FROM ent_dem_nature_etab WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await?;
        let publics: Vec<(String, String)> =
            sqlx::query_as("SELECT nature_code, public_code FROM ent_dem_nature_public WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await?;
        // Les règles en vigueur ou à venir, avec un libellé lisible.
        let regles: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT r.id, r.file_id,
                    CASE r.source
                      WHEN 'fonction' THEN 'Fonction : ' || COALESCE((SELECT f.libelle FROM ent_fonction f
                            WHERE f.code = r.fonction_code AND (f.etablissement_id IS NULL OR f.etablissement_id = $1) LIMIT 1), r.fonction_code)
                      WHEN 'mission' THEN 'Mission : ' || COALESCE((SELECT m.libelle FROM ent_mission_type m
                            WHERE m.code = r.mission_type_code AND (m.etablissement_id IS NULL OR m.etablissement_id = $1) LIMIT 1), r.mission_type_code)
                      WHEN 'agent' THEN COALESCE((SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_agent a
                            JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                            WHERE a.etablissement_id = $1 AND a.id = r.agent_id), 'Agent')
                      ELSE COALESCE((SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_personne p
                            WHERE p.etablissement_id = $1 AND p.id = r.personne_id), 'Personne')
                    END
               FROM ent_dem_file_membre_regle r
              WHERE r.etablissement_id = $1 AND r.annule_le IS NULL AND (r.au IS NULL OR r.au >= current_date)
              ORDER BY r.rang, r.du, r.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let natures = cat::toutes_les_natures()
            .into_iter()
            .map(|d| {
                let regle = reglees.iter().find(|r| r.0 == d.code);
                let file = regle
                    .and_then(|r| r.2)
                    .and_then(|id| files.iter().find(|f| f.id == id))
                    .map_or(d.file_defaut, |f| f.code.as_str());
                NatureReglee {
                    code: d.code.to_string(),
                    libelle: d.libelle.to_string(),
                    publics_possibles: d.publics.iter().map(|p| code_public(*p).to_string()).collect(),
                    actif: regle.is_some_and(|r| r.1),
                    publics: publics.iter().filter(|p| p.0 == d.code).map(|p| p.1.clone()).collect(),
                    file_code: file.to_string(),
                    confidentielle: matches!(d.confidentialite, Confidentialite::C2 | Confidentialite::C3),
                }
            })
            .collect();
        let files = files
            .into_iter()
            .map(|f| FileReglee {
                destinataires: regles
                    .iter()
                    .filter(|r| r.1 == f.id)
                    .map(|r| DestinataireRegle { regle_id: r.0, libelle: r.2.clone() })
                    .collect(),
                confidentielle: matches!(f.type_.as_str(), "confidentielle" | "direction"),
                id: f.id,
                code: f.code,
                libelle: f.libelle,
            })
            .collect();
        Ok(ParametrageDemandes { natures, files })
    }

    /// Un seul geste pour démarrer : crée les services par défaut et ouvre les démarches **jamais réglées** à
    /// tous leurs publics. Une démarche déjà réglée (même fermée) n'est pas touchée.
    pub async fn ouvrir_demarches_conseillees_for_actor(&self, etab: Uuid, user: Uuid, role: &str) -> Result<ParametrageDemandes, RefusDemande> {
        self.initialiser_files_defaut_for_actor(etab, user, role).await?;
        let avant = self.parametrage_demandes_for_actor(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let deja: Vec<(String,)> = sqlx::query_as("SELECT nature_code FROM ent_dem_nature_etab WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        for n in avant.natures.iter().filter(|n| !deja.iter().any(|d| d.0 == n.code)) {
            let publics = n.publics_possibles.iter().filter_map(|c| public_de_code(c)).collect();
            self.regler_nature_for_actor(etab, user, role, &n.code, ReglageNature { actif: true, publics, ..Default::default() })
                .await?;
        }
        self.parametrage_demandes_for_actor(etab, user, role).await
    }
}

