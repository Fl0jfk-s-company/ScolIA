//! Casier et distributions (socle 32 ET7, `32_BUREAUTIQUE.md` §13) : remettre un document aux élèves d'un espace que
//! j'anime, suivre qui l'a ouvert, retirer une erreur, relancer. L'élève voit son casier ; la famille ne voit que ce que
//! l'auteur a coché. La version remise est figée.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::espaces::{LienTelechargement, RoleEspace};
use crate::espaces_contenu::acces_element;
use crate::espaces_service::{
    avertir, conflit, exiger_membre, exiger_ouvert, exiger_personnel, exiger_role, introuvable,
    invalide, jour_a, journaliser, publier_evenement, Moi,
};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_object::presign::{Disposition, LinkSpec};

/// Plafond d'une distribution : très au-dessus d'un niveau entier.
const ELEVES_MAX: usize = 600;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EleveCasier {
    pub eleve_id: Uuid,
    pub nom_affiche: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleRemise {
    pub element_id: Uuid,
    /// Espace que j'anime, dont les élèves sont les destinataires possibles.
    pub espace_id: Uuid,
    pub eleves: Vec<Uuid>,
    #[serde(default)]
    pub consigne: Option<String>,
    #[serde(default)]
    pub a_montrer_famille: bool,
    #[serde(default)]
    pub disponible_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EnvoiCasier {
    pub id: Uuid,
    pub nom: String,
    pub consigne: Option<String>,
    pub a_montrer_famille: bool,
    pub disponible_le: NaiveDate,
    pub cree_le: DateTime<Utc>,
    pub destinataires: Vec<SuiviRemise>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SuiviRemise {
    pub remise_id: Uuid,
    pub eleve_id: Uuid,
    pub nom_affiche: String,
    pub ouvert_le: Option<DateTime<Utc>>,
    pub retire: bool,
}

/// Une remise vue par l'élève ou sa famille.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RemiseRecue {
    pub remise_id: Uuid,
    pub nom: String,
    pub consigne: Option<String>,
    pub de_nom: String,
    pub recu_le: NaiveDate,
    pub ouvert: bool,
    pub retire: bool,
}

/// Les élèves d'un espace à la date (identifiant d'élève, jamais de personne).
pub(crate) async fn eleves_de_l_espace(
    conn: &mut PgConnection,
    etab: Uuid,
    espace: Uuid,
    jour: NaiveDate,
) -> Result<Vec<EleveCasier>, EntDbError> {
    let l = sqlx::query(
        "SELECT DISTINCT p.eleve_id, btrim(COALESCE(p.prenom || ' ', '') || p.nom), lower(p.nom), lower(COALESCE(p.prenom, ''))
           FROM ent_espace_membres_a($1, $2, $3) m
           JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = m.personne_id
          WHERE p.eleve_id IS NOT NULL
          ORDER BY 3, 4",
    )
    .bind(etab)
    .bind(espace)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| EleveCasier {
            eleve_id: r.get(0),
            nom_affiche: r.get(1),
        })
        .collect())
}

async fn exiger_animateur(
    conn: &mut PgConnection,
    etab: Uuid,
    espace: Uuid,
    moi: Moi,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    let (_, r) = exiger_membre(conn, etab, espace, moi.personne, jour, false).await?;
    exiger_role(r, RoleEspace::Animateur)
}

/// L'avis d'une remise disponible : neutre, sans nom de fichier.
async fn avertir_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    kind: &'static str,
    titre: &'static str,
    source: Uuid,
    evenement: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let personne: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    if let Some(p) = personne {
        avertir(
            conn,
            etab,
            p,
            kind,
            titre,
            "Ouvrez votre casier dans ENT.",
            source,
            evenement,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    /// Les élèves à qui je peux remettre un document depuis un espace que j'anime.
    pub async fn casier_eleves(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EleveCasier>, EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        exiger_animateur(&mut tx, etab, espace_id, moi, jour).await?;
        eleves_de_l_espace(&mut tx, etab, espace_id, jour).await
    }

    /// ETR-200 : remettre un élément à un ou plusieurs élèves, à l'identique.
    pub async fn casier_remettre(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouvelleRemise,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        exiger_personnel(role)?;
        if n.eleves.is_empty() || n.eleves.len() > ELEVES_MAX {
            return Err(invalide("Choisissez entre 1 et 600 élèves."));
        }
        let consigne = n
            .consigne
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if consigne.is_some_and(|c| c.chars().count() > 500) {
            return Err(invalide("La consigne dépasse 500 caractères."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let disponible = n.disponible_le.unwrap_or(jour).max(jour);
        if disponible > jour + Duration::days(366) {
            return Err(invalide(
                "La date de mise à disposition est trop lointaine.",
            ));
        }
        let (esp, r) = exiger_membre(&mut tx, etab, n.espace_id, moi.personne, jour, false).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        exiger_ouvert(&esp)?;
        let (el, _, _) =
            acces_element(&mut tx, etab, n.element_id, moi, jour, false, false).await?;
        let version = el
            .version_courante
            .filter(|_| el.etat == "disponible")
            .ok_or_else(|| conflit("Ce fichier n'est pas encore disponible."))?;
        let permis: Vec<Uuid> = eleves_de_l_espace(&mut tx, etab, n.espace_id, jour)
            .await?
            .into_iter()
            .map(|e| e.eleve_id)
            .collect();
        let mut choisis = n.eleves.clone();
        choisis.sort_unstable();
        choisis.dedup();
        if choisis.iter().any(|e| !permis.contains(e)) {
            return Err(invalide("Un des élèves choisis n'est pas dans cet espace."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_casier_distribution
               (id, etablissement_id, auteur_personne_id, espace_id, element_id, version_id, nom, consigne, a_montrer_famille, disponible_le, cree_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(moi.personne)
        .bind(n.espace_id)
        .bind(el.id)
        .bind(version)
        .bind(&el.nom)
        .bind(consigne)
        .bind(n.a_montrer_famille)
        .bind(disponible)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for eleve in &choisis {
            sqlx::query("INSERT INTO ent_casier_remise (id, etablissement_id, distribution_id, eleve_id) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(eleve)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            Some(n.espace_id),
            Some(el.id),
            Some(moi.personne),
            "casier.remis",
            None,
            maintenant,
        )
        .await?;
        let ev = publier_evenement(
            &mut tx,
            etab,
            "espaces.casier_remis",
            n.espace_id,
            Some(user),
            json!({ "distribution_id": id }),
        )
        .await?;
        // Une remise différée n'est annoncée que le jour venu, par le badge du casier.
        if disponible == jour {
            for eleve in &choisis {
                avertir_eleve(
                    &mut tx,
                    etab,
                    *eleve,
                    "espaces.casier_remis",
                    "Nouveau document dans votre casier",
                    id,
                    ev,
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// ETR-203, ETR-208 : mes remises et qui a ouvert.
    pub async fn casier_envois(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<EnvoiCasier>, EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let l = sqlx::query(
            "SELECT id, nom, consigne, a_montrer_famille, disponible_le, cree_le FROM ent_casier_distribution
              WHERE etablissement_id = $1 AND auteur_personne_id = $2 ORDER BY cree_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(moi.personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut envois: Vec<EnvoiCasier> = l
            .iter()
            .map(|r| EnvoiCasier {
                id: r.get(0),
                nom: r.get(1),
                consigne: r.get(2),
                a_montrer_famille: r.get(3),
                disponible_le: r.get(4),
                cree_le: r.get(5),
                destinataires: Vec::new(),
            })
            .collect();
        let ids: Vec<Uuid> = envois.iter().map(|e| e.id).collect();
        let r = sqlx::query(
            "SELECT r.distribution_id, r.id, r.eleve_id, btrim(COALESCE(e.prenom || ' ', '') || e.nom), r.ouvert_le, r.retire_le IS NOT NULL
               FROM ent_casier_remise r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.distribution_id = ANY($2)
              ORDER BY lower(e.nom), lower(e.prenom)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for l in &r {
            let d: Uuid = l.get(0);
            if let Some(e) = envois.iter_mut().find(|e| e.id == d) {
                e.destinataires.push(SuiviRemise {
                    remise_id: l.get(1),
                    eleve_id: l.get(2),
                    nom_affiche: l.get(3),
                    ouvert_le: l.get(4),
                    retire: l.get(5),
                });
            }
        }
        Ok(envois)
    }

    /// ETR-204 : retirer une remise erronée (une seule, ou toute la distribution si `remise` est absent).
    pub async fn casier_retirer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        distribution: Uuid,
        remise: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let espace = ma_distribution(&mut tx, etab, distribution, moi).await?;
        sqlx::query(
            "UPDATE ent_casier_remise SET retire_le = $3
              WHERE etablissement_id = $1 AND distribution_id = $2 AND retire_le IS NULL AND ($4::uuid IS NULL OR id = $4)",
        )
        .bind(etab)
        .bind(distribution)
        .bind(maintenant)
        .bind(remise)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(espace),
            None,
            Some(moi.personne),
            "casier.retire",
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.casier_retire",
            espace,
            Some(user),
            json!({ "distribution_id": distribution }),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// ETR-209 : un seul rappel à ceux qui n'ont pas ouvert ; rend le nombre d'élèves relancés.
    pub async fn casier_relancer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        distribution: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let espace = ma_distribution(&mut tx, etab, distribution, moi).await?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_casier_remise r SET relance_le = $3 FROM ent_casier_distribution d
              WHERE r.etablissement_id = $1 AND r.distribution_id = $2 AND d.etablissement_id = r.etablissement_id AND d.id = r.distribution_id
                AND d.disponible_le <= $4 AND r.ouvert_le IS NULL AND r.retire_le IS NULL AND r.relance_le IS NULL
              RETURNING r.eleve_id",
        )
        .bind(etab)
        .bind(distribution)
        .bind(maintenant)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ev = publier_evenement(
            &mut tx,
            etab,
            "espaces.casier_relance",
            espace,
            Some(user),
            json!({ "distribution_id": distribution }),
        )
        .await?;
        for e in &eleves {
            avertir_eleve(
                &mut tx,
                etab,
                *e,
                "espaces.casier_relance",
                "Un document attend dans votre casier",
                distribution,
                ev,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(eleves.len())
    }

    /// L'élève dont c'est le compte, ou un enfant du responsable connecté. Tout autre cas : introuvable.
    async fn casier_lecteur(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
        role: &str,
        enfant: Option<Uuid>,
    ) -> Result<(Uuid, bool), EntDbError> {
        match (role, enfant) {
            ("eleve", None) => {
                let id: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
                    .bind(etab)
                    .bind(user)
                    .fetch_optional(tx)
                    .await
                    .map_err(db)?;
                id.map(|i| (i, false)).ok_or_else(introuvable)
            }
            ("parent", Some(e)) => {
                let ok: bool = sqlx::query_scalar(
                    // La vue porte les fermetures de rubrique (D-342) et les interdictions : pas le lien familial brut.
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_documents l
                       JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                      WHERE l.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL AND l.eleve_id = $3)",
                )
                .bind(etab)
                .bind(user)
                .bind(e)
                .fetch_one(tx)
                .await
                .map_err(db)?;
                if ok {
                    Ok((e, true))
                } else {
                    Err(introuvable())
                }
            }
            _ => Err(introuvable()),
        }
    }

    /// ETR-205, ETR-206 : mon casier (élève) ou le casier « à montrer » de mon enfant (responsable).
    pub async fn casier_recu(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        enfant: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RemiseRecue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, famille) = self
            .casier_lecteur(&mut tx, etab, user, role, enfant)
            .await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let l = sqlx::query(
            "SELECT r.id, d.nom, d.consigne, btrim(COALESCE(p.prenom || ' ', '') || p.nom), d.disponible_le,
                    r.ouvert_le IS NOT NULL, r.retire_le IS NOT NULL
               FROM ent_casier_remise r
               JOIN ent_casier_distribution d ON d.etablissement_id = r.etablissement_id AND d.id = r.distribution_id
               JOIN ent_personne p ON p.etablissement_id = d.etablissement_id AND p.id = d.auteur_personne_id
              WHERE r.etablissement_id = $1 AND r.eleve_id = $2 AND d.disponible_le <= $3
                AND (NOT $4 OR d.a_montrer_famille)
                AND (r.retire_le IS NULL OR r.ouvert_le IS NOT NULL)
              ORDER BY d.disponible_le DESC, d.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .bind(famille)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.iter()
            .map(|r| {
                let retire: bool = r.get(6);
                RemiseRecue {
                    remise_id: r.get(0),
                    nom: r.get(1),
                    consigne: if retire { None } else { r.get(2) },
                    de_nom: r.get(3),
                    recu_le: r.get(4),
                    ouvert: r.get(5),
                    retire,
                }
            })
            .collect())
    }

    /// Lien court vers le fichier remis. La première ouverture par l'élève (pas par la famille) est notée.
    pub async fn casier_lien(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        remise_id: Uuid,
        enfant: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<LienTelechargement, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, famille) = self
            .casier_lecteur(&mut tx, etab, user, role, enfant)
            .await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let l = sqlx::query(
            "SELECT o.cle_objet, v.type_reel, d.nom FROM ent_casier_remise r
               JOIN ent_casier_distribution d ON d.etablissement_id = r.etablissement_id AND d.id = r.distribution_id
               JOIN ent_espace_version v ON v.etablissement_id = d.etablissement_id AND v.id = d.version_id
               JOIN ent_objet o ON o.etablissement_id = v.etablissement_id AND o.id = v.objet_id
              WHERE r.etablissement_id = $1 AND r.id = $2 AND r.eleve_id = $3 AND r.retire_le IS NULL AND d.disponible_le <= $4
                AND (NOT $5 OR d.a_montrer_famille)
                AND v.etat = 'disponible' AND v.elaguee_le IS NULL AND o.supprime_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_espace_masquage m WHERE m.etablissement_id = d.etablissement_id
                                   AND m.element_id = d.element_id AND m.motif_code = 'illicite')",
        )
        .bind(etab)
        .bind(remise_id)
        .bind(eleve)
        .bind(jour)
        .bind(famille)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (cle, mime, nom): (String, String, String) = (l.get(0), l.get(1), l.get(2));
        let lien = self
            .presigner()
            .issue(
                &LinkSpec {
                    key: cle,
                    user_id: user,
                    etablissement_id: etab,
                    disposition: Disposition::Attachment,
                    filename: nom.clone(),
                    mime,
                },
                maintenant.timestamp(),
            )
            .map_err(|_| conflit("Le téléchargement est momentanément indisponible."))?;
        if !famille {
            sqlx::query("UPDATE ent_casier_remise SET ouvert_le = $3 WHERE etablissement_id = $1 AND id = $2 AND ouvert_le IS NULL")
                .bind(etab)
                .bind(remise_id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(LienTelechargement {
            url: lien.url,
            expire_le: DateTime::from_timestamp(lien.expires_at, 0)
                .unwrap_or(maintenant + Duration::seconds(60)),
            nom,
        })
    }
}

/// L'espace de ma distribution ; une distribution d'autrui répond « introuvable ».
async fn ma_distribution(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    moi: Moi,
) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar("SELECT espace_id FROM ent_casier_distribution WHERE etablissement_id = $1 AND id = $2 AND auteur_personne_id = $3")
        .bind(etab)
        .bind(id)
        .bind(moi.personne)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}
