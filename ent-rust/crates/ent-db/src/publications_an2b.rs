//! Publications, lot AN2b (§9.2, §9.4) : le valideur modifie puis renvoie à l'auteur pour accord, délégation de la
//! validation par rubrique, avis de retrait aux personnes déjà informées. Réglages de l'établissement lus ici.
use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate, Utc};
use domain_eleve::publication::{empreinte_version, plan_contenu, plan_motif};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::publications::{
    charger, criteres_de, introuvable, journal_pub, refus, vue_de, LignePub, PublicationVue,
    SELECT_PUB,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierEtRenvoyer {
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    /// Ce qui a été changé et pourquoi, pour l'auteur.
    pub commentaire: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDelegationValidation {
    pub rubrique: String,
    pub user_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct DelegationValidationVue {
    pub id: Uuid,
    pub rubrique: String,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct PersonnelChoix {
    pub user_id: Uuid,
    pub nom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DelegationsValidation {
    pub delegations: Vec<DelegationValidationVue>,
    pub personnels: Vec<PersonnelChoix>,
}

/// La personne tient-elle aujourd'hui une délégation pour la rubrique de cette publication ?
pub(crate) async fn delegation_couvre(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    user: Uuid,
    publication: Uuid,
) -> Result<bool, EntDbError> {
    let r: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM ent_pub_validation_delegation d
           JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.rubrique_id = d.rubrique_id
           JOIN ent_membership m ON m.etablissement_id = d.etablissement_id AND m.user_id = d.user_id
                                AND m.role NOT IN ('parent', 'eleve')
          WHERE d.etablissement_id = $1 AND d.user_id = $2 AND p.id = $3 AND d.revoquee_le IS NULL
            AND ent_aujourdhui_etab($1) BETWEEN d.debut AND d.fin
          LIMIT 1",
    )
    .bind(etab)
    .bind(user)
    .bind(publication)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.is_some())
}

/// Réglage « la direction est dispensée de la validation à deux » (après avoir vu l'aperçu).
pub(crate) async fn dispense(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    role: &str,
) -> Result<bool, EntDbError> {
    if Role::parse(role) != Some(Role::Direction) {
        return Ok(false);
    }
    crate::structure_etab::structure::booleen(conn, etab, "publications.direction_dispensee").await
}

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

pub(crate) fn texte_avis_retrait(jour: NaiveDate) -> String {
    let quantieme = if jour.day() == 1 {
        "1er".to_string()
    } else {
        jour.day().to_string()
    };
    format!(
        "Une information du {quantieme} {} a été retirée.",
        MOIS[jour.month0() as usize]
    )
}

/// Ceux qui ont réellement été prévenus : avis externe parti, ou avis de l'ENT ouvert. À lire **avant** l'annulation.
pub(crate) async fn deja_prevenus(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
) -> Result<Vec<(Uuid, Option<Uuid>)>, EntDbError> {
    Ok(sqlx::query_as(
        "SELECT e.destinataire_user_id, e.eleve_id FROM ent_notification_envoi e
          WHERE e.etablissement_id = $1 AND e.source_type = 'systeme' AND e.source_id = $2
            AND e.cle_dedup LIKE 'pub%' AND e.statut IN ('envoye', 'simule', 'regroupe')
          UNION
         SELECT n.destinataire_user_id, n.eleve_id FROM ent_notification n
          WHERE n.etablissement_id = $1 AND n.source_event_id = $2 AND n.lu_le IS NOT NULL",
    )
    .bind(etab)
    .bind(publication)
    .fetch_all(&mut *conn)
    .await?)
}

/// Avis de retrait neutre. Pour une erreur d'audience : l'auteur et la direction seuls (R-PB14).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn avis_de_retrait(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    publication: Uuid,
    evenement: Uuid,
    acteur: Uuid,
    auteur: Uuid,
    erreur_audience: bool,
    prevenus: Vec<(Uuid, Option<Uuid>)>,
) -> Result<(), EntDbError> {
    let (jour,): (NaiveDate,) = sqlx::query_as(
        "SELECT (p.publiee_le AT TIME ZONE COALESCE((SELECT fuseau FROM ent_etablissement_parametre
                  WHERE etablissement_id = $1), 'Europe/Paris'))::date
           FROM ent_pub_publication p WHERE p.etablissement_id = $1 AND p.id = $2",
    )
    .bind(etab)
    .bind(publication)
    .fetch_one(&mut **tx)
    .await?;
    let cibles: Vec<(Uuid, Option<Uuid>)> = if erreur_audience {
        let direction: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'direction'",
        )
        .bind(etab)
        .fetch_all(&mut **tx)
        .await?;
        std::iter::once(auteur)
            .chain(direction.into_iter().map(|(u,)| u))
            .map(|u| (u, None))
            .collect()
    } else {
        prevenus
    };
    let corps = texte_avis_retrait(jour);
    let mut vus = BTreeSet::new();
    let mut envoyes = 0;
    for (u, e) in cibles {
        if !vus.insert(u) {
            continue;
        }
        let (compte_eleve,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)",
        )
        .bind(etab)
        .bind(u)
        .fetch_one(&mut **tx)
        .await?;
        notifier_personne(
            tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: u,
                kind: "annonce",
                titre: "Information retirée",
                corps: &corps,
                eleve_id: e,
                notification_id: None,
                source_type: "systeme",
                source_id: publication,
                cle_dedup: format!("pubretrait:{publication}"),
                droit_requis: if compte_eleve || e.is_none() {
                    None
                } else {
                    Some("lien")
                },
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            evenement,
            Utc::now(),
        )
        .await?;
        envoyes += 1;
    }
    if envoyes > 0 {
        journal_pub(tx, etab, publication, "avis_retrait", acteur, None).await?;
    }
    Ok(())
}

impl PgEnt {
    /// Le valideur corrige lui-même : nouvelle version (il en devient co-auteur) renvoyée à l'auteur pour accord.
    pub async fn pub_modifier_et_renvoyer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        m: ModifierEtRenvoyer,
    ) -> Result<PublicationVue, EntDbError> {
        let commentaire = plan_motif(&m.commentaire).map_err(refus)?;
        let (titre, chapeau, corps) =
            plan_contenu(&m.titre, m.chapeau.as_deref(), &m.corps).map_err(refus)?;
        let empreinte = empreinte_version(&titre, chapeau.as_deref(), &corps);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        self.valideur(etab, user, role, b.auteur, id).await?;
        if b.statut != "soumise" {
            return Err(EntDbError::ConflitDossier(
                "cette publication n'est pas en attente de validation",
            ));
        }
        if empreinte == b.empreinte {
            return Err(EntDbError::SaisieInvalide(
                "aucune modification : valider ou renvoyer avec un commentaire",
            ));
        }
        let numero = b.version + 1;
        sqlx::query(
            "INSERT INTO ent_pub_version (id, etablissement_id, publication_id, numero, titre, chapeau, corps, empreinte, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(numero)
        .bind(&titre)
        .bind(&chapeau)
        .bind(&corps)
        .bind(&empreinte)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'renvoyee', renvoi_commentaire = $3, version_courante = $4, co_auteur_user_id = $5,
                    accord_version = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&commentaire)
        .bind(numero)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        journal_pub(
            &mut tx,
            etab,
            id,
            "modifiee_par_valideur",
            user,
            Some(&commentaire),
        )
        .await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// L'auteur accepte la version du valideur : la publication est validée (à publier ou programmer par l'auteur).
    pub async fn pub_accepter_modification_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
        version: i32,
    ) -> Result<PublicationVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        let r = sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'validee', valide_par_user_id = co_auteur_user_id, validee_le = now(),
                    validee_version = version_courante, renvoi_commentaire = NULL, accord_version = NULL,
                    modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'renvoyee' AND co_auteur_user_id IS NOT NULL
                AND accord_version = version_courante AND version_courante = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "aucune modification de valideur n'attend votre accord sur cette version",
            ));
        }
        journal_pub(&mut tx, etab, id, "accord_auteur", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Mes publications qu'un valideur a modifiées et qui attendent mon accord.
    pub async fn pub_accords_attendus_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<PublicationVue>, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<LignePub> = sqlx::query_as(&format!(
            "{SELECT_PUB} WHERE p.etablissement_id = $1 AND p.auteur_user_id = $2 AND p.statut = 'renvoyee'
               AND p.accord_version = p.version_courante ORDER BY p.modifie_le DESC LIMIT 50"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
        let mut out = Vec::with_capacity(lignes.len());
        for l in lignes {
            let c = criteres_de(&mut conn, etab, l.id).await?;
            out.push(vue_de(l, c));
        }
        Ok(out)
    }

    async fn exiger_direction_publications(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some()
            || !matches!(Role::parse(role), Some(Role::Direction | Role::Admin))
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    pub async fn pub_delegations_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<DelegationsValidation, EntDbError> {
        self.exiger_direction_publications(etab, user, role).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, String, Uuid, Option<String>, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT d.id, r.libelle, d.user_id, u.display_name, d.debut, d.fin
               FROM ent_pub_validation_delegation d
               JOIN ent_pub_rubrique r ON r.etablissement_id = d.etablissement_id AND r.id = d.rubrique_id
               JOIN ent_user u ON u.id = d.user_id
              WHERE d.etablissement_id = $1 AND d.revoquee_le IS NULL AND d.fin >= ent_aujourdhui_etab($1)
              ORDER BY r.libelle, d.debut",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await?;
        let personnels: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT u.id, u.display_name FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND u.id <> $2
              ORDER BY u.display_name, u.id LIMIT 500",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
        Ok(DelegationsValidation {
            delegations: rows
                .into_iter()
                .map(
                    |(id, rubrique, user_id, nom, debut, fin)| DelegationValidationVue {
                        id,
                        rubrique,
                        user_id,
                        nom,
                        debut,
                        fin,
                    },
                )
                .collect(),
            personnels: personnels
                .into_iter()
                .map(|(user_id, nom)| PersonnelChoix { user_id, nom })
                .collect(),
        })
    }

    /// Délègue la validation d'une rubrique à un personnel, pour une période datée.
    pub async fn pub_deleguer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        d: NouvelleDelegationValidation,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_publications(etab, user, role).await?;
        if d.fin < d.debut || (d.fin - d.debut).num_days() > 366 {
            return Err(EntDbError::SaisieInvalide(
                "période de délégation : une fin après le début, un an au plus",
            ));
        }
        if d.user_id == user {
            return Err(EntDbError::SaisieInvalide(
                "on ne se délègue pas à soi-même",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rubrique: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_pub_rubrique WHERE etablissement_id = $1 AND code = $2 AND actif",
        )
        .bind(etab)
        .bind(&d.rubrique)
        .fetch_optional(&mut *tx)
        .await?;
        let (rubrique,) = rubrique.ok_or(EntDbError::SaisieInvalide(
            "rubrique inconnue ou désactivée",
        ))?;
        let personnel: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') LIMIT 1",
        )
        .bind(etab)
        .bind(d.user_id)
        .fetch_optional(&mut *tx)
        .await?;
        personnel.ok_or(EntDbError::SaisieInvalide(
            "la délégation va à un membre du personnel",
        ))?;
        sqlx::query(
            "INSERT INTO ent_pub_validation_delegation (id, etablissement_id, rubrique_id, user_id, delegant_user_id, debut, fin)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(rubrique)
        .bind(d.user_id)
        .bind(user)
        .bind(d.debut)
        .bind(d.fin)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn pub_delegation_revoquer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_publications(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_pub_validation_delegation SET revoquee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await?;
        Ok(())
    }
}
