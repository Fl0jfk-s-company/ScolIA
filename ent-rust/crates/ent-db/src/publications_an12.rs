//! Socle 17, lot AN12 : écran d'affichage du hall. Un appareil déclaré lit un flux public par son jeton (haché en
//! base, révocable). L'éligibilité est revérifiée **à chaque lecture** : publiée, non suspendue, adressée largement
//! (établissement ou niveau, sans exclusion nominative), hors personnels, et marquée pour la version courante.

use chrono::NaiveTime;
use ent_types::publications_an8::{
    ArticleEcranDto, CandidateEcranDto, EcranBody, EcranCreeDto, EcranDto, FluxEcranDto, MarqueEcranBody,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::publications::{introuvable, journal_pub, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Ce qui peut paraître dans un lieu public.
const ELIGIBLE: &str = "p.statut = 'publiee' AND p.public_vise <> 'personnels'
    AND p.nature IN ('annonce', 'actualite', 'avis_organisation', 'partenaire')
    AND NOT p.prise_connaissance_requise
    AND (p.affichage_jusqu_au IS NULL OR p.affichage_jusqu_au >= ent_aujourdhui_etab(p.etablissement_id))
    AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
    AND NOT EXISTS (SELECT 1 FROM ent_pub_audience_critere c WHERE c.etablissement_id = p.etablissement_id
                     AND c.publication_id = p.id AND c.type NOT IN ('etablissement', 'niveau'))";

fn empreinte(secret: &str) -> String {
    Sha256::digest(secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn heure(s: &str) -> Result<NaiveTime, EntDbError> {
    NaiveTime::parse_from_str(s, "%H:%M").map_err(|_| EntDbError::SaisieInvalide("heure au format HH:MM"))
}

fn dto(id: Uuid, libelle: String, emplacement: String, debut: NaiveTime, fin: NaiveTime, revoque: bool, horaires: String) -> EcranDto {
    EcranDto {
        id,
        libelle,
        emplacement,
        heure_debut: debut.format("%H:%M").to_string(),
        heure_fin: fin.format("%H:%M").to_string(),
        revoque,
        horaires,
    }
}

impl PgEnt {
    /// Écrans (déclaration, révocation, marque) : direction de portée établissement.
    async fn exiger_ecrans(&self, etab: Uuid, user: Uuid, role: &str) -> Result<(), EntDbError> {
        if !matches!(role, "direction" | "admin") || self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    pub async fn pub_ecran_declarer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        b: EcranBody,
    ) -> Result<EcranCreeDto, EntDbError> {
        self.exiger_ecrans(etab, user, role).await?;
        let libelle = domain_eleve::publication::plan_motif(&b.libelle).map_err(refus)?;
        let emplacement = domain_eleve::publication::plan_motif(&b.emplacement).map_err(refus)?;
        if libelle.chars().count() > 80 || emplacement.chars().count() > 120 {
            return Err(EntDbError::SaisieInvalide("nom (80) ou emplacement (120) trop long"));
        }
        let (debut, fin) = (heure(&b.heure_debut)?, heure(&b.heure_fin)?);
        if debut >= fin {
            return Err(EntDbError::SaisieInvalide("l'heure de fin suit l'heure de début"));
        }
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_pub_ecran (id, etablissement_id, libelle, emplacement, jeton_hash, heure_debut, heure_fin, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(&libelle)
        .bind(&emplacement)
        .bind(empreinte(&secret))
        .bind(debut)
        .bind(fin)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(EcranCreeDto {
            ecran: dto(id, libelle, emplacement, debut, fin, false, String::new()),
            jeton: format!("{}-{secret}", etab.simple()),
        })
    }

    pub async fn pub_ecrans_for_actor(&self, etab: Uuid, user: Uuid, role: &str) -> Result<Vec<EcranDto>, EntDbError> {
        self.exiger_ecrans(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, String, String, NaiveTime, NaiveTime, bool, String)> = sqlx::query_as(
            "SELECT id, libelle, emplacement, heure_debut, heure_fin, revoque_le IS NOT NULL, horaires FROM ent_pub_ecran
              WHERE etablissement_id = $1 ORDER BY cree_le DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(rows.into_iter().map(|(i, l, e, d, f, r, h)| dto(i, l, e, d, f, r, h)).collect())
    }

    /// Horaires d'ouverture affichés sur un écran en service.
    pub async fn pub_ecran_horaires_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        horaires: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_ecrans(etab, user, role).await?;
        let horaires = horaires.trim();
        if horaires.chars().count() > 500 {
            return Err(EntDbError::SaisieInvalide("horaires : 500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_pub_ecran SET horaires = $3 WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(horaires)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn pub_ecran_revoquer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_ecrans(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_pub_ecran SET revoque_le = now(), revoque_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn pub_ecran_candidates_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<CandidateEcranDto>, EntDbError> {
        self.exiger_ecrans(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, String, bool)> = sqlx::query_as(&format!(
            "SELECT p.id, v.titre, COALESCE(e.version_numero = p.version_courante, false)
               FROM ent_pub_publication p
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                     AND v.numero = p.version_courante
               LEFT JOIN ent_pub_ecran_publication e ON e.etablissement_id = p.etablissement_id AND e.publication_id = p.id
              WHERE p.etablissement_id = $1 AND {ELIGIBLE}
              ORDER BY p.publiee_le DESC LIMIT 100"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(rows.into_iter().map(|(id, titre, marquee)| CandidateEcranDto { id, titre, marquee }).collect())
    }

    pub async fn pub_ecran_marquer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        m: MarqueEcranBody,
    ) -> Result<(), EntDbError> {
        self.exiger_ecrans(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if m.afficher {
            if !m.sans_nom_confirme {
                return Err(EntDbError::SaisieInvalide(
                    "confirmer que le texte ne cite ni élève ni membre du personnel",
                ));
            }
            let n = sqlx::query(&format!(
                "INSERT INTO ent_pub_ecran_publication (etablissement_id, publication_id, version_numero, marquee_par)
                 SELECT p.etablissement_id, p.id, p.version_courante, $3 FROM ent_pub_publication p
                  WHERE p.etablissement_id = $1 AND p.id = $2 AND {ELIGIBLE}
                 ON CONFLICT (etablissement_id, publication_id)
                 DO UPDATE SET version_numero = EXCLUDED.version_numero, marquee_par = EXCLUDED.marquee_par"
            ))
            .bind(etab)
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if n == 0 {
                return Err(EntDbError::ConflitDossier("cette publication ne peut pas paraître sur un écran public"));
            }
            journal_pub(&mut tx, etab, id, "ecran_marquee", user, None).await?;
        } else {
            let n = sqlx::query("DELETE FROM ent_pub_ecran_publication WHERE etablissement_id = $1 AND publication_id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await?
                .rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
            journal_pub(&mut tx, etab, id, "ecran_retiree", user, None).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Flux public d'un jeton. Tout échec (mal formé, inconnu, révoqué) est « introuvable ». Hors des heures
    /// d'ouverture : écran neutre.
    pub async fn pub_ecran_flux(&self, jeton: &str) -> Result<FluxEcranDto, EntDbError> {
        let (etab, secret) = jeton.split_once('-').ok_or_else(introuvable)?;
        let etab = Uuid::try_parse(etab).map_err(|_| introuvable())?;
        if secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ecran: Option<(String, String, bool)> = sqlx::query_as(
            "SELECT e.emplacement, e.horaires,
                    (now() AT TIME ZONE COALESCE((SELECT fuseau FROM ent_etablissement_parametre
                        WHERE etablissement_id = $1), 'Europe/Paris'))::time BETWEEN e.heure_debut AND e.heure_fin
               FROM ent_pub_ecran e
              WHERE e.etablissement_id = $1 AND e.jeton_hash = $2 AND e.revoque_le IS NULL",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_optional(&mut *tx)
        .await?;
        let (emplacement, horaires, ouvert) = ecran.ok_or_else(introuvable)?;
        let publications = if ouvert {
            let rows: Vec<(String, Option<String>, String)> = sqlx::query_as(&format!(
                "SELECT v.titre, v.chapeau, v.corps
                   FROM ent_pub_ecran_publication e
                   JOIN ent_pub_publication p ON p.etablissement_id = e.etablissement_id AND p.id = e.publication_id
                                             AND p.version_courante = e.version_numero
                   JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                         AND v.numero = p.version_courante
                  WHERE e.etablissement_id = $1 AND {ELIGIBLE}
                  ORDER BY (p.importance = 'importante') DESC, p.publiee_le DESC LIMIT 20"
            ))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await?;
            rows.into_iter().map(|(titre, chapeau, corps)| ArticleEcranDto { titre, chapeau, corps }).collect()
        } else {
            Vec::new()
        };
        // Informations du jour (§18) : seulement pendant les heures ; l'alerte, toujours.
        let alerte = crate::publications_jour::alerte_publique(&mut tx, etab).await?;
        let (mut menus, mut cours_annules) = (Vec::new(), Vec::new());
        if ouvert {
            use crate::structure_etab::structure;
            let (jour,): (chrono::NaiveDate,) =
                sqlx::query_as("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(&mut *tx).await?;
            if structure::booleen(&mut tx, etab, "publications.ecran_menus").await? {
                menus = crate::publications_jour::menus_du_jour(&mut tx, etab, jour).await?;
            }
            if structure::booleen(&mut tx, etab, "publications.ecran_cours").await? {
                cours_annules = crate::publications_jour::cours_annules_du_jour(&mut tx, etab, jour, None).await?;
            }
        }
        Ok(FluxEcranDto { emplacement, ouvert, publications, alerte, menus, horaires, cours_annules })
    }
}
