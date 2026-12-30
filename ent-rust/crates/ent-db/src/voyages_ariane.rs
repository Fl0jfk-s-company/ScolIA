//! Socle 42, lot V9a (migration 734) : déclaration Ariane d'un voyage à l'étranger (VOY-125, R-SV10, §8.2).
//!
//! - **Déclarer** (date, référence/justificatif) ou **retirer** la déclaration (motif) : porteur ou `voyages.valider`. Historique en
//!   ajout seul, la plus récente ligne fait foi. Seulement pour une sortie **à l'étranger**, avant le départ.
//! - **Garde R-SV10** : une sortie à l'étranger ne passe pas `prete` sans déclaration Ariane (confirmation de la liste, ou
//!   autorisation quand la liste est déjà confirmée).
//! - Aucune donnée d'élève. AST, pièces vues, dossier préfecture et OST (socle 4 à venir) : lots suivants.

use chrono::{NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, refus, texte, texte_opt, tx, Fait, SortieLigne,
};

#[derive(Debug, Clone, Deserialize)]
pub struct ArianeSaisie {
    pub declaree_le: NaiveDate,
    /// Référence ou justificatif de la déclaration (numéro, intitulé de la pièce déposée).
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArianeRetrait {
    pub motif: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ArianeLigne {
    pub id: Uuid,
    pub action: String,
    pub declaree_le: Option<NaiveDate>,
    pub reference: Option<String>,
    pub motif: Option<String>,
    pub cree_le: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArianeEtat {
    /// La sortie est à l'étranger : la déclaration est obligatoire avant `prete`.
    pub requise: bool,
    pub declaree: bool,
    pub historique: Vec<ArianeLigne>,
}

async fn historique(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<ArianeLigne>, EntDbError> {
    sqlx::query_as::<_, ArianeLigne>(
        "SELECT id, action, declaree_le, reference, motif, cree_le FROM ent_sortie_ariane
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le DESC, id LIMIT 100",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn declaree(h: &[ArianeLigne]) -> bool {
    h.first().is_some_and(|l| l.action == "declaree")
}

/// Garde R-SV10 : appelée là où une sortie à l'étranger deviendrait `prete`.
pub(crate) async fn exiger_declaration(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    if s.destination != "etranger" {
        return Ok(());
    }
    let h = historique(conn, a.etablissement_id, s.id).await?;
    if declaree(&h) {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "Sortie à l'étranger : la déclaration Ariane doit être faite avant que la sortie soit prête.",
        ))
    }
}

/// Le pays ou la destination change : la déclaration déjà faite ne vaut plus, elle est retirée (ajout seul).
/// Rend vrai si une déclaration a été retirée.
pub(crate) async fn retirer_pour_changement(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    if !declaree(&historique(conn, etab, sortie).await?) {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO ent_sortie_ariane (id, etablissement_id, sortie_id, action, motif, cree_par_user_id)
         VALUES ($1,$2,$3,'retiree','Destination ou pays modifié',$4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(sortie)
    .bind(user)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(true)
}

impl PgEnt {
    /// VOY-125 : déclare la sortie sur Ariane (ou corrige la déclaration par une nouvelle ligne).
    pub async fn voyage_ariane_declarer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: ArianeSaisie,
    ) -> Result<ArianeEtat, EntDbError> {
        let reference = texte_opt(saisie.reference.as_deref(), 80)?;
        if saisie.declaree_le > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Invalide,
                "La déclaration n'est pas datée dans le futur.",
            ));
        }
        self.ariane_ecrire(a, id, "declaree", Some(saisie.declaree_le), reference, None)
            .await
    }

    /// Retire la déclaration (motif obligatoire) : la sortie à l'étranger redevient non déclarée.
    pub async fn voyage_ariane_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        r: ArianeRetrait,
    ) -> Result<ArianeEtat, EntDbError> {
        let motif = texte(&r.motif, 500).map_err(|_| invalide())?;
        self.ariane_ecrire(a, id, "retiree", None, None, Some(motif))
            .await
    }

    async fn ariane_ecrire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        action: &str,
        declaree_le: Option<NaiveDate>,
        reference: Option<String>,
        motif: Option<String>,
    ) -> Result<ArianeEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.gere(Action::VoyagesValider) {
            return Err(interdit());
        }
        if s.destination != "etranger" {
            return Err(refus(
                RefusMetier::Conflit,
                "Ariane ne concerne que les sorties à l'étranger.",
            ));
        }
        if matches!(
            s.etat.as_str(),
            "en_cours" | "rentree" | "close" | "refusee" | "annulee"
        ) {
            return Err(refus(
                RefusMetier::Conflit,
                "La déclaration se gère avant le départ.",
            ));
        }
        if action == "retiree" && !declaree(&historique(&mut t, a.etablissement_id, id).await?) {
            return Err(refus(RefusMetier::Conflit, "Aucune déclaration à retirer."));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_ariane (id, etablissement_id, sortie_id, action, declaree_le, reference, motif, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(action)
        .bind(declaree_le)
        .bind(&reference)
        .bind(&motif)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                action: if action == "declaree" {
                    "ariane_declaree"
                } else {
                    "ariane_retiree"
                },
                etat_avant: None,
                etat_apres: None,
                champ: None,
                avant: None,
                apres: None,
                motif: motif.as_deref(),
            },
        )
        .await?;
        let h = historique(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(ArianeEtat {
            requise: true,
            declaree: declaree(&h),
            historique: h,
        })
    }

    /// État de la déclaration Ariane d'une sortie (porteur, direction, validation).
    pub async fn voyage_ariane(&self, a: &Acteur<'_>, id: Uuid) -> Result<ArianeEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.a(Action::VoyagesValider) || acces.a(Action::VoyagesAutoriser))
        {
            return Err(interdit());
        }
        let h = historique(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(ArianeEtat {
            requise: s.destination == "etranger",
            declaree: declaree(&h),
            historique: h,
        })
    }
}
