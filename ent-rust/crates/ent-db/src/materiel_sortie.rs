//! Socle 44, sortie de l'inventaire (migration 7496 ; conception `44_MATERIEL.md` §8.5, R-RM3, R-RM4, R-RM8).
//!
//! Trois exigences réglables, actives par défaut : la décision (référence et date), l'effacement attesté des
//! données du matériel numérique, le propriétaire (un bien de la collectivité sort par décision de la collectivité). Sans
//! elles, le bien reste « proposé à la réforme », visible à l'inventaire. La direction seule déroge, sur motif tracé.
//! La base refuse par déclencheur tout passage à « réformé » sans sortie enregistrée.

use chrono::{NaiveDate, Utc};
use ent_auth::Role;
use ent_types::materiel::{SortieBienDto, SortieReglagesDto, SortieSaisieDto, SortieTraceDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{interdit, texte_opt, tx};

pub const PROPRIETAIRES: [&str; 3] = ["etablissement", "collectivite", "organisme_gestion"];
pub const DEVENIRS: [&str; 6] = [
    "rebut",
    "d3e",
    "don",
    "cession",
    "transfert",
    "desaffectation",
];
pub const DECISIONS: [&str; 3] = [
    "deliberation_ca",
    "decision_organisme",
    "decision_collectivite",
];
pub const METHODES_EFFACEMENT: [&str; 4] = [
    "reinitialisation",
    "effacement_certifie",
    "destruction_support",
    "sans_donnees",
];

/// Règles pures.
pub mod regles {
    /// Matériel qui peut porter des données personnelles. Un appareil sans stockage s'atteste « sans données ».
    pub fn numerique(categorie: &str) -> bool {
        matches!(categorie, "informatique" | "audiovisuel")
    }

    /// Une décision de ce type peut-elle sortir un bien de ce propriétaire ?
    pub fn decision_admise(proprietaire: &str, decision: &str) -> bool {
        match proprietaire {
            "collectivite" => decision == "decision_collectivite",
            "organisme_gestion" => decision == "decision_organisme",
            "etablissement" => matches!(decision, "deliberation_ca" | "decision_organisme"),
            _ => false,
        }
    }

    /// Message du refus (statique : les combinaisons de manques sont figées, dans l'ordre décision, propriétaire,
    /// effacement).
    pub fn message_refus(manques: &[&str]) -> &'static str {
        macro_rules! msg {
            ($m:literal) => {
                concat!("Il manque : ", $m, ". Le bien reste proposé à la réforme.")
            };
        }
        match manques {
            ["decision"] => msg!("la décision (référence et date)"),
            ["effacement"] => msg!("l'effacement attesté"),
            ["proprietaire"] => msg!("le propriétaire"),
            ["decision_proprietaire"] => msg!("la décision du propriétaire"),
            ["decision", "effacement"] => {
                msg!("la décision (référence et date), l'effacement attesté")
            }
            ["decision", "proprietaire"] => {
                msg!("la décision (référence et date), le propriétaire")
            }
            ["proprietaire", "effacement"] => msg!("le propriétaire, l'effacement attesté"),
            ["decision_proprietaire", "effacement"] => {
                msg!("la décision du propriétaire, l'effacement attesté")
            }
            ["decision", "proprietaire", "effacement"] => {
                msg!("la décision (référence et date), le propriétaire, l'effacement attesté")
            }
            _ => msg!("des éléments obligatoires"),
        }
    }
}

fn refus(n: RefusMetier, m: &'static str) -> EntDbError {
    EntDbError::Refus(n, m)
}

fn direction(a: &Acteur<'_>) -> bool {
    matches!(Role::parse(a.role), Some(Role::Direction | Role::Admin))
}

async fn reglages(c: &mut PgConnection, etab: Uuid) -> Result<SortieReglagesDto, EntDbError> {
    let l: Option<(bool, bool, bool)> = sqlx::query_as(
        "SELECT exiger_decision, exiger_effacement, exiger_proprietaire FROM ent_materiel_sortie_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(
        l.map_or_else(SortieReglagesDto::default, |(d, e, p)| SortieReglagesDto {
            exiger_decision: d,
            exiger_effacement: e,
            exiger_proprietaire: p,
        }),
    )
}

/// Attestation d'effacement encore valable : aucun prêt ouvert, ni créé ni rendu après elle.
async fn effacement_valable(
    c: &mut PgConnection,
    etab: Uuid,
    bien: Uuid,
) -> Result<Option<(Uuid, NaiveDate)>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT e.id, e.efface_le FROM ent_materiel_sortie_effacement e
          WHERE e.etablissement_id = $1 AND e.bien_id = $2 AND {SANS_PRET_DEPUIS} ORDER BY e.cree_le DESC LIMIT 1"
    ))
    .bind(etab)
    .bind(bien)
    .fetch_optional(c)
    .await
    .map_err(db)
}

const SANS_PRET_DEPUIS: &str = "NOT EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = e.etablissement_id
    AND p.bien_id = e.bien_id AND (p.retour_le IS NULL OR p.cree_le > e.cree_le OR p.retour_le > e.efface_le))";

async fn journal(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    bien: Uuid,
    action: &str,
    detail: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(bien)
        .bind(action)
        .bind(detail)
        .bind(a.user_id)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

struct Bien {
    categorie: String,
    version: i32,
    proprietaire: Option<String>,
    proposee: bool,
}

/// Verrouille le bien ; un bien déjà sorti ne se modifie plus.
async fn verrouiller(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Bien, EntDbError> {
    let (categorie, etat, version, proprietaire, proposee): (String, String, i32, Option<String>, bool) = sqlx::query_as(
        "SELECT categorie, etat, version, proprietaire, reforme_proposee_le IS NOT NULL FROM ent_materiel_bien
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etat == "reforme" {
        return Err(refus(
            RefusMetier::Conflit,
            "Ce bien est déjà sorti de l'inventaire.",
        ));
    }
    Ok(Bien {
        categorie,
        version,
        proprietaire,
        proposee,
    })
}

async fn marquer_proposee(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    id: Uuid,
    proposer: bool,
    geste: bool,
) -> Result<(), EntDbError> {
    // La marque posée par un refus de sortie ne change pas la version : l'écran garde la saisie et la renvoie telle quelle.
    sqlx::query("UPDATE ent_materiel_bien SET reforme_proposee_le = CASE WHEN $3 THEN now() END, version = version + $4::int, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
        .bind(a.etablissement_id)
        .bind(id)
        .bind(proposer)
        .bind(i32::from(geste))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    journal(
        c,
        a,
        id,
        if proposer {
            "sortie_proposee"
        } else {
            "proposition_retiree"
        },
        None,
    )
    .await
}

#[derive(sqlx::FromRow)]
struct LigneSortie {
    id: Uuid,
    etiquette: String,
    libelle: String,
    categorie: String,
    etat: String,
    version: i32,
    proprietaire: Option<String>,
    reforme_proposee: bool,
    efface_le: Option<NaiveDate>,
    prete: bool,
}

impl From<LigneSortie> for SortieBienDto {
    fn from(l: LigneSortie) -> Self {
        Self {
            numerique: regles::numerique(&l.categorie),
            id: l.id,
            etiquette: l.etiquette,
            libelle: l.libelle,
            categorie: l.categorie,
            etat: l.etat,
            version: l.version,
            proprietaire: l.proprietaire,
            reforme_proposee: l.reforme_proposee,
            efface_le: l.efface_le,
            prete: l.prete,
        }
    }
}

async fn lignes(
    c: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<SortieBienDto>, EntDbError> {
    Ok(sqlx::query_as::<_, LigneSortie>(&format!(
        "SELECT b.id, b.etiquette, b.libelle, b.categorie, b.etat, b.version, b.proprietaire,
                b.reforme_proposee_le IS NOT NULL AS reforme_proposee,
                (SELECT e.efface_le FROM ent_materiel_sortie_effacement e WHERE e.etablissement_id = b.etablissement_id
                    AND e.bien_id = b.id AND {SANS_PRET_DEPUIS} ORDER BY e.cree_le DESC LIMIT 1) AS efface_le,
                EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = b.etablissement_id AND p.bien_id = b.id
                    AND p.retour_le IS NULL) AS prete
           FROM ent_materiel_bien b
          WHERE b.etablissement_id = $1 AND b.etat <> 'reforme' AND ($2::uuid IS NULL OR b.id = $2)
          ORDER BY (b.reforme_proposee_le IS NULL), b.etiquette LIMIT 1000"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?
    .into_iter()
    .map(Into::into)
    .collect())
}

async fn ligne(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<SortieBienDto, EntDbError> {
    lignes(c, etab, Some(id))
        .await?
        .pop()
        .ok_or_else(introuvable)
}

impl PgEnt {
    /// Les biens encore à l'inventaire, les « proposés à la réforme » en tête (gestionnaire).
    pub async fn materiel_sortie_biens(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SortieBienDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = lignes(&mut t, a.etablissement_id, None).await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn materiel_sortie_reglages(
        &self,
        a: &Acteur<'_>,
    ) -> Result<SortieReglagesDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let r = reglages(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Réglage des exigences : la direction seule (sinon la dérogation se contournerait en décochant).
    pub async fn materiel_sortie_reglages_definir(
        &self,
        a: &Acteur<'_>,
        s: SortieReglagesDto,
    ) -> Result<SortieReglagesDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !direction(a) {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_sortie_reglage (etablissement_id, exiger_decision, exiger_effacement, exiger_proprietaire, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id) DO UPDATE SET exiger_decision = $2, exiger_effacement = $3, exiger_proprietaire = $4,
                 modifie_par_user_id = $5, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.exiger_decision)
        .bind(s.exiger_effacement)
        .bind(s.exiger_proprietaire)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Renseigne le propriétaire. Retirer un bien à la collectivité ou à l'organisme est réservé à la direction.
    pub async fn materiel_proprietaire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        proprietaire: &str,
    ) -> Result<SortieBienDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !PROPRIETAIRES.contains(&proprietaire) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let b = verrouiller(&mut t, a.etablissement_id, id).await?;
        let protege = matches!(
            b.proprietaire.as_deref(),
            Some("collectivite" | "organisme_gestion")
        );
        if protege && b.proprietaire.as_deref() != Some(proprietaire) && !direction(a) {
            return Err(refus(
                RefusMetier::Interdit,
                "Seule la direction change le propriétaire d'un bien de la collectivité ou de l'organisme de gestion.",
            ));
        }
        sqlx::query("UPDATE ent_materiel_bien SET proprietaire = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(proprietaire)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journal(&mut t, a, id, "proprietaire", Some(proprietaire)).await?;
        let v = ligne(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Propose un bien à la réforme, ou retire la proposition. Le bien reste à l'inventaire.
    pub async fn materiel_reforme_proposer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        proposer: bool,
    ) -> Result<SortieBienDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let b = verrouiller(&mut t, a.etablissement_id, id).await?;
        if b.proposee != proposer {
            marquer_proposee(&mut t, a, id, proposer, true).await?;
        }
        let v = ligne(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Atteste l'effacement des données d'un bien qui n'est prêté à personne.
    pub async fn materiel_effacement_attester(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        methode: &str,
        efface_le: NaiveDate,
    ) -> Result<SortieBienDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !METHODES_EFFACEMENT.contains(&methode) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        verrouiller(&mut t, a.etablissement_id, id).await?;
        // Le prêt ouvert, ou un retour postérieur à la date attestée, rendrait l'attestation sans valeur.
        let gene: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_pret WHERE etablissement_id = $1 AND bien_id = $2
                AND (retour_le IS NULL OR retour_le > $3))",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(efface_le)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if gene {
            return Err(refus(
                RefusMetier::Conflit,
                "L'effacement s'atteste après le retour du bien : ce bien est prêté, ou rendu après la date saisie.",
            ));
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if efface_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La date d'effacement ne peut pas être dans le futur.",
            ));
        }
        sqlx::query("INSERT INTO ent_materiel_sortie_effacement (id, etablissement_id, bien_id, methode, efface_le, par_user_id, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(id)
            .bind(methode)
            .bind(efface_le)
            .bind(a.user_id)
            .bind(Utc::now())
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journal(&mut t, a, id, "efface", Some(methode)).await?;
        let v = ligne(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Sort un bien de l'inventaire. S'il manque une exigence sans dérogation, le bien est marqué « proposé à la
    /// réforme » et le refus dit ce qui manque.
    pub async fn materiel_sortir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SortieSaisieDto,
    ) -> Result<SortieTraceDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !DEVENIRS.contains(&s.devenir.as_str()) {
            return Err(invalide());
        }
        let reference = texte_opt(s.decision_reference.as_deref(), 120)?;
        let motif = texte_opt(s.derogation_motif.as_deref(), 500)?;
        let decision = match (s.decision_type.as_deref(), reference, s.decision_date) {
            (None, None, None) => None,
            (Some(t), Some(r), Some(d)) if DECISIONS.contains(&t) => Some((t.to_string(), r, d)),
            _ => return Err(refus(
                RefusMetier::Invalide,
                "La décision de sortie se donne en entier : qui a décidé, la référence et la date.",
            )),
        };
        let mut t = tx(self, a).await?;
        let b = verrouiller(&mut t, a.etablissement_id, id).await?;
        if b.version != s.version {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce bien a changé entre-temps : rechargez la page.",
            ));
        }
        let (prete, reserve): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_pret WHERE etablissement_id = $1 AND bien_id = $2 AND retour_le IS NULL),
                    EXISTS (SELECT 1 FROM ent_materiel_reservation WHERE etablissement_id = $1 AND bien_id = $2 AND statut = 'confirmee' AND fin > now())",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if prete {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce bien est prêté : enregistrez d'abord son retour ou sa perte.",
            ));
        }
        if reserve {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce bien a des réservations à venir : annulez-les d'abord.",
            ));
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if decision.as_ref().is_some_and(|(_, _, d)| *d > jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "La date de la décision ne peut pas être dans le futur.",
            ));
        }
        let r = reglages(&mut t, a.etablissement_id).await?;
        let effacement = effacement_valable(&mut t, a.etablissement_id, id).await?;
        let mut manques: Vec<&str> = Vec::new();
        if r.exiger_decision && decision.is_none() {
            manques.push("decision");
        }
        if r.exiger_proprietaire {
            match b.proprietaire.as_deref() {
                None => manques.push("proprietaire"),
                Some(p) => {
                    let admise = match &decision {
                        Some((t, _, _)) => regles::decision_admise(p, t),
                        // Sans décision : un bien d'un tiers exige la sienne, même si la délibération n'est pas exigée.
                        None => r.exiger_decision || p == "etablissement",
                    };
                    if !admise {
                        manques.push("decision_proprietaire");
                    }
                }
            }
        }
        if r.exiger_effacement && regles::numerique(&b.categorie) && effacement.is_none() {
            manques.push("effacement");
        }
        let motif = if manques.is_empty() {
            None
        } else {
            let Some(m) = motif else {
                if !b.proposee {
                    marquer_proposee(&mut t, a, id, true, false).await?;
                }
                t.commit().await.map_err(db)?;
                return Err(refus(RefusMetier::Conflit, regles::message_refus(&manques)));
            };
            if !direction(a) {
                return Err(refus(
                    RefusMetier::Interdit,
                    "La dérogation est réservée à la direction.",
                ));
            }
            if m.chars().count() < 10 {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Motivez la dérogation (10 caractères au moins).",
                ));
            }
            Some(m)
        };
        let (dt, dr, dd) = match decision {
            Some((t, r, d)) => (Some(t), Some(r), Some(d)),
            None => (None, None, None),
        };
        sqlx::query(
            "INSERT INTO ent_materiel_sortie_bien (id, etablissement_id, bien_id, devenir, sorti_le, proprietaire, decision_type,
                decision_reference, decision_date, effacement_id, manques, derogation_motif, par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&s.devenir)
        .bind(jour)
        .bind(&b.proprietaire)
        .bind(&dt)
        .bind(&dr)
        .bind(dd)
        .bind(effacement.map(|(i, _)| i))
        .bind(&manques)
        .bind(&motif)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_materiel_bien SET etat = 'reforme', reservable = false, reforme_proposee_le = NULL, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journal(&mut t, a, id, "sorti", Some(&s.devenir)).await?;
        let v = traces(&mut t, a.etablissement_id, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Registre des sorties, les plus récentes d'abord (gestionnaire).
    pub async fn materiel_sorties(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SortieTraceDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = traces(&mut t, a.etablissement_id, None).await?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }
}

#[derive(sqlx::FromRow)]
struct LigneTrace {
    bien_id: Uuid,
    etiquette: String,
    libelle: String,
    devenir: String,
    sorti_le: NaiveDate,
    proprietaire: Option<String>,
    decision_type: Option<String>,
    decision_reference: Option<String>,
    decision_date: Option<NaiveDate>,
    manques: Vec<String>,
    derogation_motif: Option<String>,
}

async fn traces(
    c: &mut PgConnection,
    etab: Uuid,
    bien: Option<Uuid>,
) -> Result<Vec<SortieTraceDto>, EntDbError> {
    let l = sqlx::query_as::<_, LigneTrace>(
        "SELECT s.bien_id, b.etiquette, b.libelle, s.devenir, s.sorti_le, s.proprietaire, s.decision_type, s.decision_reference,
                s.decision_date, s.manques, s.derogation_motif
           FROM ent_materiel_sortie_bien s JOIN ent_materiel_bien b ON b.etablissement_id = s.etablissement_id AND b.id = s.bien_id
          WHERE s.etablissement_id = $1 AND ($2::uuid IS NULL OR s.bien_id = $2)
          ORDER BY s.cree_le DESC LIMIT 1000",
    )
    .bind(etab)
    .bind(bien)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|l| SortieTraceDto {
            bien_id: l.bien_id,
            etiquette: l.etiquette,
            libelle: l.libelle,
            devenir: l.devenir,
            sorti_le: l.sorti_le,
            proprietaire: l.proprietaire,
            decision_type: l.decision_type,
            decision_reference: l.decision_reference,
            decision_date: l.decision_date,
            manques: l.manques,
            derogation_motif: l.derogation_motif,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::regles::*;

    #[test]
    fn decisions_et_numerique() {
        assert!(decision_admise("collectivite", "decision_collectivite"));
        assert!(!decision_admise("collectivite", "deliberation_ca"));
        assert!(decision_admise("etablissement", "deliberation_ca"));
        assert!(!decision_admise("etablissement", "decision_collectivite"));
        assert!(!decision_admise("organisme_gestion", "deliberation_ca"));
        assert!(numerique("informatique") && numerique("audiovisuel") && !numerique("mobilier"));
    }
}
