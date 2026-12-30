//! Socle 4, lot A10 (§8.11, ADM-51) : assurance scolaire de l'élève et identifiants officiels des responsables.
//! Lecture et écriture : `personnes.gerer`.

use super::*;
use ent_types::dossier_suivi::{
    AssuranceBody, AssuranceDto, IdentifiantPersonneBody, IdentifiantPersonneDto,
};

const SYSTEMES: [&str; 4] = [
    "siecle_personne",
    "onde_responsable",
    "aaf_jointure",
    "ancien_logiciel",
];

#[derive(sqlx::FromRow)]
struct LigneAssurance {
    id: Uuid,
    assureur: String,
    numero_contrat: Option<String>,
    garanties: Vec<String>,
    du: NaiveDate,
    au: NaiveDate,
}

/// Écrit un identifiant de personne ; `false` s'il est déjà attribué ou si la personne en a déjà un pour ce système.
pub(super) async fn inserer_identifiant_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    personne: Uuid,
    systeme: &str,
    valeur: &str,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    let n = sqlx::query(
        "INSERT INTO ent_personne_identifiant (id, etablissement_id, personne_id, systeme, valeur, cree_par)
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(personne)
    .bind(systeme)
    .bind(valeur)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected();
    Ok(n > 0)
}

impl PgEnt {
    pub async fn assurances_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<AssuranceDto>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.dossier_exiger_eleve(etab, actor, role, eleve_id)
            .await?;
        let lignes = sqlx::query_as::<_, LigneAssurance>(
            "SELECT id, assureur, numero_contrat, garanties, du, au FROM ent_eleve_assurance
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY au DESC, cree_le DESC LIMIT 20",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| AssuranceDto {
                id: l.id,
                assureur: l.assureur,
                numero_contrat: l.numero_contrat,
                garanties: l.garanties,
                du: l.du,
                au: l.au,
            })
            .collect())
    }

    pub async fn enregistrer_assurance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        b: &AssuranceBody,
    ) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.dossier_exiger_eleve(etab, actor, role, eleve_id)
            .await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve_id)
            .await?;
        let assureur = b.assureur.trim();
        if assureur.is_empty() || assureur.chars().count() > 120 {
            return Err(invalide(
                "nom de l'assureur obligatoire (120 caractères au plus)",
            ));
        }
        let numero = opt(&b.numero_contrat);
        if numero.as_ref().is_some_and(|n| n.chars().count() > 60) {
            return Err(invalide("numéro de contrat trop long"));
        }
        if b.au < b.du {
            return Err(invalide("la fin de validité précède le début"));
        }
        if b.garanties.is_empty()
            || b.garanties
                .iter()
                .any(|g| g != "responsabilite_civile" && g != "individuelle_accident")
        {
            return Err(invalide("garanties manquantes ou inconnues"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_eleve_assurance (id, etablissement_id, eleve_id, assureur, numero_contrat, garanties,
                    du, au, verifiee_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(assureur)
        .bind(numero)
        .bind(&b.garanties)
        .bind(b.du)
        .bind(b.au)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve_id),
            "assurance_enregistree",
            "Assurance scolaire enregistrée",
            json!({ "assurance_id": id }),
            false,
            actor,
        )
        .await?;
        commit(tx).await
    }

    pub async fn identifiants_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
    ) -> Result<Vec<IdentifiantPersonneDto>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, systeme, valeur FROM ent_personne_identifiant
              WHERE etablissement_id = $1 AND personne_id = $2 AND revoque_le IS NULL ORDER BY systeme",
        )
        .bind(etab)
        .bind(personne_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(id, systeme, valeur)| IdentifiantPersonneDto {
                id,
                personne_id,
                systeme,
                valeur,
            })
            .collect())
    }

    pub async fn ajouter_identifiant_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
        b: &IdentifiantPersonneBody,
    ) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, personne_id)
            .await?;
        if !SYSTEMES.contains(&b.systeme.as_str()) {
            return Err(invalide("système d'identifiant inconnu"));
        }
        let valeur = b.valeur.trim();
        if valeur.is_empty() || valeur.chars().count() > 80 {
            return Err(invalide("identifiant obligatoire (80 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = personne_tx(&mut tx, etab, personne_id, true)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if p.fusionnee_dans.is_some() {
            return Err(EntDbError::ConflitDossier(
                "personne fusionnée dans une autre fiche",
            ));
        }
        if !inserer_identifiant_tx(&mut tx, etab, personne_id, &b.systeme, valeur, actor).await? {
            return Err(EntDbError::ConflitDossier(
                "identifiant déjà attribué, ou la personne en a déjà un pour ce système",
            ));
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "identifiant_personne_ajoute",
            "Identifiant d'une personne ajouté",
            json!({ "personne_id": personne_id, "systeme": b.systeme }),
            false,
            actor,
        )
        .await?;
        commit(tx).await
    }

    pub async fn revoquer_identifiant_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        identifiant_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_personne_identifiant SET revoque_le = now(), revoque_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL RETURNING personne_id",
        )
        .bind(etab)
        .bind(identifiant_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((personne_id,)) = row else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        // La transaction est abandonnée si l'agent est en conflit d'intérêts.
        self.exiger_pas_de_conflit_personne(etab, actor, role, personne_id)
            .await?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "identifiant_personne_revoque",
            "Identifiant d'une personne retiré",
            json!({ "personne_id": personne_id }),
            false,
            actor,
        )
        .await?;
        commit(tx).await
    }
}
