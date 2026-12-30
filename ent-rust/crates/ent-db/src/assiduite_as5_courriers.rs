//! Courriers postaux d'absence (AS-159) et numéros faux (AS-129) : les files de la vie scolaire et la lettre à imprimer.
//! La préparation, la décision, la pose et l'abandon restent dans [`crate::assiduite_as5`]. La lettre ne dit jamais le motif.

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use ent_pdf::{Document, Meta};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct CourrierAFaire {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    pub statut: String,
    pub prepare_le: DateTime<Utc>,
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct NumeroFauxAFaire {
    pub contact_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub personne_nom: Option<String>,
    pub cree_le: DateTime<Utc>,
}

struct Destinataire {
    nom: String,
    adresse: Vec<String>,
}

fn jour_fr(d: NaiveDate) -> String {
    format!("{:02}/{:02}/{}", d.day(), d.month(), d.year())
}

fn periode(debut: NaiveDate, fin: NaiveDate) -> String {
    if debut == fin {
        format!("le {}", jour_fr(debut))
    } else {
        format!("du {} au {}", jour_fr(debut), jour_fr(fin))
    }
}

/// Objet et corps de la lettre, sans motif ni donnée sensible.
fn texte(nature: &str, eleve: &str, quand: Option<&str>) -> (&'static str, String) {
    let quand = quand.map(|q| format!(" {q}")).unwrap_or_default();
    match nature {
        "relance_absence" => (
            "Absence à justifier",
            format!("{eleve} était absent{quand}. Nous n'avons pas reçu le motif de cette absence. Merci de nous le faire parvenir, par l'ENT ou par écrit à la vie scolaire."),
        ),
        "avis_absence" => (
            "Information d'absence",
            format!("Nous vous informons que {eleve} était absent{quand}. Merci de prendre contact avec la vie scolaire si vous n'en aviez pas connaissance."),
        ),
        _ => (
            "Courrier de la vie scolaire",
            format!("La vie scolaire souhaite vous entretenir au sujet de {eleve}. Merci de prendre contact avec elle."),
        ),
    }
}

/// Responsables légaux à qui écrire (la personne choisie, sinon les titulaires de l'autorité parentale ; l'élève majeur lui-même).
async fn destinataires(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    personne: Option<Uuid>,
    majeur: bool,
    nom_eleve: &str,
) -> Result<Vec<Destinataire>, EntDbError> {
    if majeur && personne.is_none() {
        return Ok(vec![Destinataire {
            nom: nom_eleve.to_string(),
            adresse: vec![],
        }]);
    }
    // La vue famille écarte les liens suspendus ou hors dates et les personnes sous interdiction de communication :
    // une lettre sur l'enfant ne leur part jamais, même quand elles gardent l'autorité parentale.
    let lignes: Vec<(String, Option<String>, bool)> = sqlx::query_as(
        "SELECT DISTINCT trim(coalesce(p.prenom, '') || ' ' || p.nom), p.adresse,
                EXISTS (SELECT 1 FROM ent_adresse_protegee a WHERE a.etablissement_id = p.etablissement_id AND a.personne_id = p.id)
           FROM ent_eleve_lien_famille l
           JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2
            AND (($3::uuid IS NULL AND l.autorite_parentale) OR l.personne_id = $3)
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n
                             WHERE n.etablissement_id = l.etablissement_id AND n.personne_id = l.personne_id
                               AND n.ne_pas_solliciter)
          ORDER BY 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(personne)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|(nom, adresse, protegee)| Destinataire {
            nom,
            // Une adresse protégée ne s'imprime jamais : le secrétariat la porte lui-même.
            adresse: if protegee {
                vec!["Adresse protégée : pli remis par le secrétariat".to_string()]
            } else {
                adresse
                    .map(|a| a.lines().map(str::to_string).collect())
                    .unwrap_or_default()
            },
        })
        .collect())
}

impl PgEnt {
    /// Courriers à décider ou à poster de l'établissement (`assiduite.suivre`).
    pub async fn courriers_a_faire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CourrierAFaire>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT c.id, c.eleve_id, trim(e.prenom || ' ' || e.nom) AS eleve_nom, c.nature, c.statut, c.prepare_le
               FROM ent_asd_courrier c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.statut IN ('prepare', 'valide')
              ORDER BY c.prepare_le, c.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Numéros signalés faux, à corriger (`assiduite.suivre`).
    pub async fn numeros_faux_a_faire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<NumeroFauxAFaire>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT c.id AS contact_id, c.eleve_id, trim(e.prenom || ' ' || e.nom) AS eleve_nom,
                    trim(p.prenom || ' ' || p.nom) AS personne_nom, c.cree_le
               FROM ent_asd_contact c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
               LEFT JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
              WHERE c.etablissement_id = $1 AND c.issue = 'numero_faux' AND c.tache_numero_le IS NULL
              ORDER BY c.cree_le, c.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// La lettre d'un courrier **décidé** (R-AS18 : rien ne part avant la décision), une page par destinataire.
    pub async fn courrier_lettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Ligne = (
            Uuid,
            Option<Uuid>,
            Option<Uuid>,
            String,
            String,
            String,
            bool,
            Option<NaiveDate>,
            Option<NaiveDate>,
            NaiveDate,
        );
        let l: Ligne = sqlx::query_as(
            "SELECT c.eleve_id, c.absence_id, c.personne_id, c.nature, c.statut, trim(e.prenom || ' ' || e.nom),
                    ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab(c.etablissement_id, now())),
                    a.jour_debut, a.jour_fin, ent_aujourdhui_etab(c.etablissement_id, now())
               FROM ent_asd_courrier c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
               LEFT JOIN ent_asd_absence a ON a.etablissement_id = c.etablissement_id AND a.id = c.absence_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (eleve, _absence, personne, nature, statut, nom_eleve, majeur, debut, fin, jour) = l;
        if !matches!(statut.as_str(), "valide" | "poste") {
            return Err(EntDbError::ConflitDossier(
                "ce courrier n'est pas encore décidé",
            ));
        }
        let etablissement: String = sqlx::query_scalar("SELECT coalesce((SELECT nom FROM ent_etablissement WHERE id = $1), 'Votre établissement')")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let qui = destinataires(&mut tx, etab, eleve, personne, majeur, &nom_eleve).await?;
        if qui.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "aucun destinataire : vérifiez les responsables de l'élève",
            ));
        }
        let quand = debut.zip(fin).map(|(d, f)| periode(d, f));
        let (objet, corps) = texte(&nature, &nom_eleve, quand.as_deref());
        let mut d = Document::new(Meta {
            titre: objet.into(),
            auteur: etablissement.clone(),
            creation: None,
        })
        .avec_pied("Courrier confidentiel.");
        for (i, p) in qui.iter().enumerate() {
            if i > 0 {
                d.saut_de_page();
            }
            d.titre(&etablissement);
            d.ligne_droite(&p.nom, "", true);
            for ligne in &p.adresse {
                d.ligne_droite(ligne, "", false);
            }
            d.espace(16.0);
            d.paragraphe(&format!("Le {}", jour_fr(jour)));
            d.sous_titre(&format!("Objet : {objet}"));
            d.paragraphe(&corps);
            d.espace(12.0);
            d.paragraphe("La vie scolaire");
        }
        Ok(d.octets())
    }
}
