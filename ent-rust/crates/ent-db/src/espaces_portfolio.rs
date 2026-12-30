//! Portfolio de l'élève (socle 32 ET10, `32_BUREAUTIQUE.md` §14) : l'élève verse ses productions (version figée), choisit
//! qui les voit, accepte ou décline les propositions d'un professeur. Jamais public, jamais un autre élève. La famille ne
//! voit que ce qui lui est montré, et seulement tant que l'élève est mineur.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::droits_demandes::eleve_majeur_le;
use crate::espaces::{LienTelechargement, RoleEspace};
use crate::espaces_casier::eleves_de_l_espace;
use crate::espaces_contenu::acces_element;
use crate::espaces_service::{
    avertir_sur, conflit, exiger_personnel, interdit, introuvable, invalide, jour_a, journaliser,
    publier_evenement, Moi,
};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_object::presign::{Disposition, LinkSpec};

const VISIBILITES: &[&str] = &["moi", "mes_professeurs", "famille"];
const PORTFOLIO_MAX: i64 = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct FichePortfolio {
    pub titre: String,
    #[serde(default)]
    pub matiere: Option<String>,
    #[serde(default)]
    pub reflexion: Option<String>,
    pub visibilite: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PortfolioElement {
    pub id: Uuid,
    pub element_id: Uuid,
    pub titre: String,
    pub matiere: Option<String>,
    pub reflexion: Option<String>,
    pub visibilite: String,
    pub ajoute_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PropositionPortfolio {
    pub id: Uuid,
    pub nom: String,
    pub de_nom: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Portfolio {
    pub elements: Vec<PortfolioElement>,
    /// Vide pour un professeur ou une famille.
    pub propositions: Vec<PropositionPortfolio>,
}

/// Qui lit : décide des éléments montrés.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lecteur {
    Eleve,
    Professeur,
    Famille,
}

fn verifier_fiche(
    f: &FichePortfolio,
) -> Result<(String, Option<String>, Option<String>), EntDbError> {
    let titre = f.titre.trim().to_string();
    if titre.is_empty() || titre.chars().count() > 200 {
        return Err(invalide("Donnez un titre (200 caractères au plus)."));
    }
    let court = |v: &Option<String>, max: usize, m: &'static str| {
        let v = v
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        if v.as_ref().is_some_and(|v| v.chars().count() > max) {
            Err(invalide(m))
        } else {
            Ok(v)
        }
    };
    if !VISIBILITES.contains(&f.visibilite.as_str()) {
        return Err(invalide("Visibilité inconnue."));
    }
    Ok((
        titre,
        court(&f.matiere, 80, "La matière dépasse 80 caractères.")?,
        court(&f.reflexion, 1000, "Le texte dépasse 1 000 caractères.")?,
    ))
}

async fn eleve_du_compte(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(|| interdit("Le portfolio est celui d'un élève."))
}

/// Verse un élément dont l'élève est auteur ou coauteur : version courante figée.
async fn verser(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    moi: Moi,
    element: Uuid,
    fiche: &FichePortfolio,
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    let (titre, matiere, reflexion) = verifier_fiche(fiche)?;
    let (el, esp, _) = acces_element(conn, etab, element, moi, jour, true, false).await?;
    let auteur: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_espace_version WHERE etablissement_id = $1 AND element_id = $2 AND auteur_personne_id = $3)",
    )
    .bind(etab)
    .bind(element)
    .bind(moi.personne)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if el.auteur != moi.personne && !auteur {
        return Err(interdit(
            "On ne verse que ses propres travaux (seul ou à plusieurs).",
        ));
    }
    let version = el
        .version_courante
        .filter(|_| el.etat == "disponible")
        .ok_or_else(|| conflit("Ce fichier n'est pas encore disponible."))?;
    let (deja, total): (bool, i64) = sqlx::query_as(
        "SELECT COALESCE(bool_or(element_id = $3), false), count(*) FROM ent_portfolio_element
          WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(eleve)
    .bind(element)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if deja {
        return Err(conflit("Ce travail est déjà dans votre portfolio."));
    }
    if total >= PORTFOLIO_MAX {
        return Err(conflit("Votre portfolio est plein : retirez un élément."));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_portfolio_element
            (id, etablissement_id, eleve_id, element_id, version_id, titre, matiere, reflexion, visibilite, ajoute_le)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(etab)
    .bind(eleve)
    .bind(element)
    .bind(version)
    .bind(titre)
    .bind(matiere)
    .bind(reflexion)
    .bind(&fiche.visibilite)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_espace_version_figee (version_id, etablissement_id, socle_code, reference_id) VALUES ($1, $2, 'portfolio', $3)",
    )
    .bind(version)
    .bind(etab)
    .bind(id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    journaliser(
        conn,
        etab,
        Some(esp.id),
        Some(element),
        Some(moi.personne),
        "portfolio.verse",
        None,
        maintenant,
    )
    .await?;
    Ok(id)
}

async fn elements_de(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    lecteur: Lecteur,
) -> Result<Vec<PortfolioElement>, EntDbError> {
    let l = sqlx::query(
        "SELECT p.id, p.element_id, p.titre, p.matiere, p.reflexion, p.visibilite, p.ajoute_le FROM ent_portfolio_element p
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.retire_le IS NULL
            AND ($3 = 'eleve' OR ($3 = 'professeur' AND p.visibilite <> 'moi') OR ($3 = 'famille' AND p.visibilite = 'famille'))
            AND NOT EXISTS (SELECT 1 FROM ent_espace_masquage m WHERE m.etablissement_id = p.etablissement_id
                               AND m.element_id = p.element_id AND m.motif_code = 'illicite')
          ORDER BY p.ajoute_le DESC, p.id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(match lecteur {
        Lecteur::Eleve => "eleve",
        Lecteur::Professeur => "professeur",
        Lecteur::Famille => "famille",
    })
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| PortfolioElement {
            id: r.get(0),
            element_id: r.get(1),
            titre: r.get(2),
            matiere: r.get(3),
            reflexion: r.get(4),
            visibilite: r.get(5),
            ajoute_le: r.get(6),
        })
        .collect())
}

impl PgEnt {
    /// L'élève dont je peux lire le portfolio : moi ; mon enfant mineur (rubrique « documents » ouverte) ; un élève d'un
    /// espace que j'anime.
    async fn portfolio_lecteur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(Uuid, Lecteur), EntDbError> {
        match (role, eleve) {
            ("eleve", None) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                Ok((eleve_du_compte(&mut tx, etab, user).await?, Lecteur::Eleve))
            }
            ("parent", Some(e)) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let jour = jour_a(&mut tx, etab, maintenant).await?;
                let lie: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_documents l
                       JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                      WHERE l.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL AND l.eleve_id = $3)",
                )
                .bind(etab)
                .bind(user)
                .bind(e)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !lie
                    || eleve_majeur_le(&mut tx, etab, e, jour)
                        .await?
                        .unwrap_or(true)
                {
                    return Err(introuvable());
                }
                Ok((e, Lecteur::Famille))
            }
            (_, Some(e)) => {
                exiger_personnel(role)?;
                let espaces = self.espaces_lister(etab, user, role, maintenant).await?;
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let jour = jour_a(&mut tx, etab, maintenant).await?;
                for esp in espaces.iter().filter(|x| {
                    x.role == RoleEspace::Animateur
                        && matches!(x.type_espace.as_str(), "cours" | "groupe" | "classe")
                }) {
                    if eleves_de_l_espace(&mut tx, etab, esp.id, jour)
                        .await?
                        .iter()
                        .any(|x| x.eleve_id == e)
                    {
                        return Ok((e, Lecteur::Professeur));
                    }
                }
                Err(introuvable())
            }
            _ => Err(introuvable()),
        }
    }

    /// ETR-225 : un portfolio, selon qui le lit.
    pub async fn portfolio_voir(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Portfolio, EntDbError> {
        let (eleve, lecteur) = self
            .portfolio_lecteur(etab, user, role, eleve, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let elements = elements_de(&mut tx, etab, eleve, lecteur).await?;
        let propositions = if lecteur == Lecteur::Eleve {
            sqlx::query(
                "SELECT q.id, x.nom, btrim(COALESCE(p.prenom || ' ', '') || p.nom), q.message FROM ent_portfolio_proposition q
                   JOIN ent_espace_element x ON x.etablissement_id = q.etablissement_id AND x.id = q.element_id
                   JOIN ent_personne p ON p.etablissement_id = q.etablissement_id AND p.id = q.par_personne_id
                  WHERE q.etablissement_id = $1 AND q.eleve_id = $2 AND q.decision IS NULL AND x.etat = 'disponible'
                  ORDER BY q.cree_le",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|r| PropositionPortfolio { id: r.get(0), nom: r.get(1), de_nom: r.get(2), message: r.get(3) })
            .collect()
        } else {
            Vec::new()
        };
        Ok(Portfolio {
            elements,
            propositions,
        })
    }

    /// ETR-220 : verser un de mes travaux.
    pub async fn portfolio_verser(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        fiche: FichePortfolio,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let eleve = eleve_du_compte(&mut tx, etab, user).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let id = verser(
            &mut tx, etab, eleve, moi, element_id, &fiche, jour, maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "portfolio.verse",
            id,
            Some(user),
            json!({ "portfolio_id": id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// ETR-223, ETR-224 : titrer, classer et régler qui voit.
    pub async fn portfolio_modifier(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        fiche: FichePortfolio,
    ) -> Result<(), EntDbError> {
        if role != "eleve" {
            return Err(interdit("Le portfolio est celui de l'élève."));
        }
        let (titre, matiere, reflexion) = verifier_fiche(&fiche)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = eleve_du_compte(&mut tx, etab, user).await?;
        let n = sqlx::query(
            "UPDATE ent_portfolio_element SET titre = $4, matiere = $5, reflexion = $6, visibilite = $7
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(titre)
        .bind(matiere)
        .bind(reflexion)
        .bind(&fiche.visibilite)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-226 : retirer de mon portfolio (le document d'origine et les coauteurs ne bougent pas).
    pub async fn portfolio_retirer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if role != "eleve" {
            return Err(interdit("Le portfolio est celui de l'élève."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = eleve_du_compte(&mut tx, etab, user).await?;
        let n = sqlx::query(
            "UPDATE ent_portfolio_element SET retire_le = $4
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        sqlx::query("DELETE FROM ent_espace_version_figee WHERE etablissement_id = $1 AND socle_code = 'portfolio' AND reference_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        publier_evenement(
            &mut tx,
            etab,
            "portfolio.retire",
            id,
            Some(user),
            json!({ "portfolio_id": id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-221 : un professeur propose à un élève de verser un travail que cet élève peut lire.
    pub async fn portfolio_proposer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        eleve_id: Uuid,
        message: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_personnel(role)?;
        let message = message
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        if message.as_ref().is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("Le mot dépasse 300 caractères."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, esp, acces) =
            acces_element(&mut tx, etab, element_id, moi, jour, false, false).await?;
        if !acces.anime() {
            return Err(interdit(
                "Seul un animateur de l'espace propose un versement.",
            ));
        }
        let personne: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // L'élève doit pouvoir lire le document : sinon la proposition dévoilerait son nom.
        acces_element(
            &mut tx,
            etab,
            element_id,
            Moi {
                user: moi.user,
                personne,
            },
            jour,
            false,
            false,
        )
        .await
        .map_err(|_| invalide("Cet élève n'a pas accès à ce document."))?;
        let id = Uuid::new_v4();
        let cree = sqlx::query(
            "INSERT INTO ent_portfolio_proposition (id, etablissement_id, eleve_id, element_id, par_personne_id, message, cree_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, eleve_id, element_id) WHERE decision IS NULL DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(element_id)
        .bind(moi.personne)
        .bind(message)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if cree == 0 {
            return Ok(());
        }
        let ev = publier_evenement(
            &mut tx,
            etab,
            "portfolio.propose",
            id,
            Some(user),
            json!({ "proposition_id": id, "espace_id": esp.id }),
        )
        .await?;
        avertir_sur(
            &mut tx,
            etab,
            personne,
            "portfolio.propose",
            "Un travail mérite votre portfolio",
            "Ouvrez votre portfolio dans ENT.",
            id,
            ev,
            maintenant,
            &[],
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-222 : accepter (le travail est versé, visible de moi seul) ou décliner.
    pub async fn portfolio_repondre(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        proposition_id: Uuid,
        accepter: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let eleve = eleve_du_compte(&mut tx, etab, user).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let element: Uuid = sqlx::query_scalar(
            "UPDATE ent_portfolio_proposition SET decision = $4, decidee_le = $5
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND decision IS NULL RETURNING element_id",
        )
        .bind(etab)
        .bind(proposition_id)
        .bind(eleve)
        .bind(if accepter { "acceptee" } else { "declinee" })
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if accepter {
            let (el, _, _) = acces_element(&mut tx, etab, element, moi, jour, false, false).await?;
            let version = el
                .version_courante
                .filter(|_| el.etat == "disponible")
                .ok_or_else(|| conflit("Ce fichier n'est plus disponible."))?;
            let id = Uuid::new_v4();
            // La proposition d'un professeur vaut pour un travail que l'élève peut lire, même s'il n'en est pas l'auteur.
            let cree = sqlx::query(
                "INSERT INTO ent_portfolio_element
                    (id, etablissement_id, eleve_id, element_id, version_id, titre, visibilite, ajoute_le)
                 VALUES ($1, $2, $3, $4, $5, $6, 'moi', $7)
                 ON CONFLICT (etablissement_id, eleve_id, element_id) WHERE retire_le IS NULL DO NOTHING",
            )
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(element)
            .bind(version)
            .bind(&el.nom)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if cree == 1 {
                sqlx::query(
                    "INSERT INTO ent_espace_version_figee (version_id, etablissement_id, socle_code, reference_id) VALUES ($1, $2, 'portfolio', $3)",
                )
                .bind(version)
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                publier_evenement(
                    &mut tx,
                    etab,
                    "portfolio.verse",
                    id,
                    Some(user),
                    json!({ "portfolio_id": id }),
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Lien court vers la version versée, pour qui voit cet élément du portfolio.
    pub async fn portfolio_lien(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        eleve: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<LienTelechargement, EntDbError> {
        let (eleve, lecteur) = self
            .portfolio_lecteur(etab, user, role, eleve, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !elements_de(&mut tx, etab, eleve, lecteur)
            .await?
            .iter()
            .any(|e| e.id == id)
        {
            return Err(introuvable());
        }
        let l = sqlx::query(
            "SELECT o.cle_objet, v.type_reel, x.nom FROM ent_portfolio_element p
               JOIN ent_espace_version v ON v.etablissement_id = p.etablissement_id AND v.id = p.version_id
               JOIN ent_espace_element x ON x.etablissement_id = v.etablissement_id AND x.id = v.element_id
               JOIN ent_objet o ON o.etablissement_id = v.etablissement_id AND o.id = v.objet_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND v.etat = 'disponible' AND v.elaguee_le IS NULL
                AND o.supprime_le IS NULL",
        )
        .bind(etab)
        .bind(id)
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
        Ok(LienTelechargement {
            url: lien.url,
            expire_le: DateTime::from_timestamp(lien.expires_at, 0)
                .unwrap_or(maintenant + Duration::seconds(60)),
            nom,
        })
    }
}
