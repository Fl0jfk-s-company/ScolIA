//! Socle 42, lot V11a (migration 737) : bilan et clôture d'une sortie (conception §12.6 et §15.5, VOY-227, VOY-230, VOY-231, VOY-239).
//!
//! - **Bilan pédagogique** (porteur ou `voyages.valider`) : texte, bilan des incidents (sans santé ni discipline nominative), marqué
//!   « terminé » ; sortie `rentree` seulement.
//! - **Bilan financier** (comptabilité, `voyages.argent`) : le coût réel est saisi (en attendant les factures fournisseurs du
//!   socle 48) ; les recettes sont celles du suivi de l'argent (versements, reports et aides) ; le solde = recettes − coût réel.
//! - **Traitement du solde** : un excédent est remboursé aux payeurs ou affecté (motif obligatoire) — la comptabilité ; un déficit est
//!   pris en charge par l'établissement — la direction. Une décision, en **ajout seul**. Le remboursement lui-même relève du socle 25
//!   (P7) : ici, seulement la décision. **Aucun rappel aux familles** (R-SV3).
//! - **Clôture** : `rentree` → `close` quand le bilan pédagogique est terminé, le coût réel saisi et le solde traité. Plus rien ne
//!   change ensuite. Les traces portent des nombres, jamais le texte libre.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_argent::centimes_de_texte;
use crate::voyages_argent_repo::{peut_argent, recettes_totales};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Acces, Fait};

#[derive(Debug, Clone, Deserialize)]
pub struct BilanPedagogiqueSaisie {
    pub pedagogique: String,
    #[serde(default)]
    pub incidents: Option<String>,
    /// `true` : le bilan pédagogique est terminé (condition de la clôture).
    #[serde(default)]
    pub termine: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoutReelSaisie {
    /// Coût réel total, en euros (« 12500,50 »).
    pub cout_reel: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionSaisie {
    /// `excedent_rembourse`, `excedent_affecte` ou `deficit_etablissement`.
    #[serde(rename = "type")]
    pub type_: String,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DecisionVue {
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub type_: String,
    pub montant_centimes: i64,
    pub motif: Option<String>,
    pub decide_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanVue {
    pub etat_sortie: String,
    pub pedagogique: Option<String>,
    pub incidents: Option<String>,
    pub pedagogique_termine: bool,
    /// Les chiffres ne sont rendus qu'à la comptabilité et à la direction.
    pub cout_reel_centimes: Option<i64>,
    pub recettes_centimes: Option<i64>,
    /// Recettes − coût réel : positif = excédent, négatif = déficit.
    pub solde_centimes: Option<i64>,
    pub decision: Option<DecisionVue>,
    pub pret_a_clore: bool,
}

#[derive(Debug, FromRow)]
struct BilanLigne {
    pedagogique: Option<String>,
    incidents: Option<String>,
    pedagogique_termine_le: Option<DateTime<Utc>>,
    cout_reel_centimes: Option<i64>,
}

fn peut_pedagogique(acces: &Acces) -> bool {
    acces.porteur || acces.a(Action::VoyagesValider)
}

fn voit_les_chiffres(acces: &Acces) -> bool {
    peut_argent(acces) || acces.a(Action::VoyagesValider)
}

fn texte_borne(t: &str, max: usize) -> Option<String> {
    let t = t.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.chars().take(max).collect())
    }
}

impl PgEnt {
    /// Le bilan **complet** (chiffres compris) : pour les contrôles du service ; jamais rendu tel quel sans passer par [`Self::bilan_vue`].
    async fn bilan_complet(
        &self,
        conn: &mut sqlx::PgConnection,
        a: &Acteur<'_>,
        s: &crate::voyages_repo::SortieLigne,
    ) -> Result<BilanVue, EntDbError> {
        let b: Option<BilanLigne> = sqlx::query_as(
            "SELECT pedagogique, incidents, pedagogique_termine_le, cout_reel_centimes FROM ent_sortie_bilan
              WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(s.id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let decision: Option<DecisionVue> = sqlx::query_as(
            "SELECT type, montant_centimes, motif, decide_le FROM ent_sortie_bilan_decision WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(s.id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let cout = b.as_ref().and_then(|b| b.cout_reel_centimes);
        let recettes = if cout.is_some() || s.etat == "rentree" || s.etat == "close" {
            Some(recettes_totales(conn, s, a.etablissement_id).await?)
        } else {
            None
        };
        let solde = match (recettes, cout) {
            (Some(r), Some(c)) => Some(r - c),
            _ => None,
        };
        let termine = b
            .as_ref()
            .is_some_and(|b| b.pedagogique_termine_le.is_some());
        let traite = solde.is_some_and(|x| x == 0 || decision.is_some());
        Ok(BilanVue {
            etat_sortie: s.etat.clone(),
            pedagogique: b.as_ref().and_then(|b| b.pedagogique.clone()),
            incidents: b.as_ref().and_then(|b| b.incidents.clone()),
            pedagogique_termine: termine,
            cout_reel_centimes: cout,
            recettes_centimes: recettes,
            solde_centimes: solde,
            decision,
            pret_a_clore: s.etat == "rentree" && termine && cout.is_some() && traite,
        })
    }

    /// Le bilan tel qu'il est rendu à l'appelant : les chiffres seulement pour la comptabilité et la direction.
    async fn bilan_vue(
        &self,
        conn: &mut sqlx::PgConnection,
        a: &Acteur<'_>,
        s: &crate::voyages_repo::SortieLigne,
        acces: &Acces,
    ) -> Result<BilanVue, EntDbError> {
        let mut v = self.bilan_complet(conn, a, s).await?;
        if !voit_les_chiffres(acces) {
            v.cout_reel_centimes = None;
            v.recettes_centimes = None;
            v.solde_centimes = None;
        }
        Ok(v)
    }

    /// Le bilan de la sortie (porteur, direction, comptabilité).
    pub async fn voyage_bilan(&self, a: &Acteur<'_>, id: Uuid) -> Result<BilanVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(peut_pedagogique(&acces) || peut_argent(&acces)) {
            return Err(interdit());
        }
        let v = self.bilan_vue(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VOY-239 : rédiger (et terminer) le bilan pédagogique.
    pub async fn voyage_bilan_pedagogique(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: BilanPedagogiqueSaisie,
    ) -> Result<BilanVue, EntDbError> {
        let Some(texte) = texte_borne(&saisie.pedagogique, 8000) else {
            return Err(invalide());
        };
        let incidents = saisie
            .incidents
            .as_deref()
            .and_then(|i| texte_borne(i, 4000));
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_pedagogique(&acces) {
            return Err(interdit());
        }
        if s.etat != "rentree" {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_sortie_bilan (id, etablissement_id, sortie_id, pedagogique, incidents, pedagogique_termine_le, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id, sortie_id) DO UPDATE
                SET pedagogique = EXCLUDED.pedagogique, incidents = EXCLUDED.incidents,
                    pedagogique_termine_le = EXCLUDED.pedagogique_termine_le,
                    version = ent_sortie_bilan.version + 1, modifie_le = now(), modifie_par_user_id = EXCLUDED.modifie_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&texte)
        .bind(&incidents)
        .bind(if saisie.termine { Some(maintenant) } else { None })
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let action = if saisie.termine {
            "bilan_pedagogique_termine"
        } else {
            "bilan_pedagogique_brouillon"
        };
        journaliser(&mut t, a, id, Fait::simple(action)).await?;
        let v = self.bilan_vue(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VOY-227 : saisir le coût réel (comptabilité). Il se corrige tant que le solde n'a pas fait l'objet d'une décision.
    pub async fn voyage_bilan_cout_reel(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: CoutReelSaisie,
    ) -> Result<BilanVue, EntDbError> {
        let Some(cout) = centimes_de_texte(&saisie.cout_reel).filter(|c| *c >= 0) else {
            return Err(invalide());
        };
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_argent(&acces) {
            return Err(interdit());
        }
        if s.etat != "rentree" {
            return Err(conflit());
        }
        let decide: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sortie_bilan_decision WHERE etablissement_id = $1 AND sortie_id = $2)",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if decide {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_sortie_bilan (id, etablissement_id, sortie_id, cout_reel_centimes, cout_reel_saisi_le, cout_reel_saisi_par_user_id, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$6)
             ON CONFLICT (etablissement_id, sortie_id) DO UPDATE
                SET cout_reel_centimes = EXCLUDED.cout_reel_centimes, cout_reel_saisi_le = EXCLUDED.cout_reel_saisi_le,
                    cout_reel_saisi_par_user_id = EXCLUDED.cout_reel_saisi_par_user_id,
                    version = ent_sortie_bilan.version + 1, modifie_le = now(), modifie_par_user_id = EXCLUDED.modifie_par_user_id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(cout)
        .bind(maintenant)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(crate::voyages_argent::euros(cout)),
                ..Fait::simple("bilan_cout_reel")
            },
        )
        .await?;
        let v = self.bilan_vue(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// VOY-230 / VOY-231 : décider du solde (excédent remboursé ou affecté ; déficit pris en charge par l'établissement).
    pub async fn voyage_bilan_decider(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: DecisionSaisie,
    ) -> Result<BilanVue, EntDbError> {
        let motif = saisie.motif.as_deref().and_then(|m| texte_borne(m, 1000));
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        let autorise = match saisie.type_.as_str() {
            "excedent_rembourse" | "excedent_affecte" => peut_argent(&acces),
            "deficit_etablissement" => acces.a(Action::VoyagesValider),
            _ => return Err(invalide()),
        };
        if !autorise {
            return Err(interdit());
        }
        if s.etat != "rentree" {
            return Err(conflit());
        }
        let vue = self.bilan_complet(&mut t, a, &s).await?;
        let Some(solde) = vue.solde_centimes else {
            return Err(conflit());
        };
        let coherent = if saisie.type_ == "deficit_etablissement" {
            solde < 0
        } else {
            solde > 0
        };
        if !coherent
            || (saisie.type_ == "excedent_affecte" && motif.is_none())
            || vue.decision.is_some()
        {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_sortie_bilan_decision (id, etablissement_id, sortie_id, type, montant_centimes, motif, decide_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.type_)
        .bind(solde.abs())
        .bind(&motif)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let action = format!("bilan_{}", saisie.type_);
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(crate::voyages_argent::euros(solde.abs())),
                ..Fait::simple(&action)
            },
        )
        .await?;
        let v = self.bilan_vue(&mut t, a, &s, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Clôturer la sortie : bilan pédagogique terminé, coût réel saisi, solde traité. Plus rien ne change ensuite.
    pub async fn voyage_cloturer(&self, a: &Acteur<'_>, id: Uuid) -> Result<BilanVue, EntDbError> {
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(peut_pedagogique(&acces) || peut_argent(&acces)) {
            return Err(interdit());
        }
        if s.etat != "rentree" {
            return Err(conflit());
        }
        let calcul = self.bilan_complet(&mut t, a, &s).await?;
        if !calcul.pret_a_clore {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_sortie SET etat = 'close', modifie_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        // §21.3 : le conducteur et son téléphone sont effacés à la clôture.
        crate::voyages_prestataires_repo::effacer_contacts_chauffeur(
            &mut t,
            a.etablissement_id,
            id,
        )
        .await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                etat_avant: Some("rentree"),
                etat_apres: Some("close"),
                ..Fait::simple("sortie_close")
            },
        )
        .await?;
        let mut s2 = s.clone();
        s2.etat = "close".into();
        let v = self.bilan_vue(&mut t, a, &s2, &acces).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }
}
