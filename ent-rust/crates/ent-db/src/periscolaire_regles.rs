//! Socle 43, PS1 : entités organisatrices, critères d'accès, payeur et accord des titulaires d'une activité ; réglage
//! d'attribution de l'établissement (PS7). L'accord s'appuie sur le moteur d'accords du socle 18 : une activité qui
//! exige un objet d'accord ne place l'élève que si le verdict l'autorise (règle « un » ou « tous » portée par l'objet).

use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
use ent_types::periscolaire_regles::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accords::{DemandeVerification, Sujet};
use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::{activite_tx, journal_tx};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const NATURES_ORGANISATEUR: [&str; 5] = [
    "etablissement",
    "association",
    "ogec",
    "collectivite",
    "prestataire",
];
const PAYEURS: [&str; 3] = ["famille", "etablissement", "organisateur"];
const ATTRIBUTIONS: [&str; 2] = ["arrivee", "tirage"];
pub(crate) const PRIORITES: [&str; 2] = ["reconduit", "sans_autre_activite"];
const REGIMES: [&str; 3] = ["demi_pensionnaire", "interne", "externe"];

/// Ce que les règles imposent au placement d'un élève.
#[derive(Debug)]
pub(crate) struct ReglePlacement {
    /// Tirage pas encore fait : on reste en liste d'attente quel que soit le nombre de places.
    pub(crate) attend_tirage: bool,
    /// L'accord exigé n'est pas (ou plus) donné.
    pub(crate) accord_manquant: bool,
    /// Une ligne à facturer est due (la famille paie).
    pub(crate) facturer: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct LigneRegles {
    organisateur_id: Option<Uuid>,
    payeur: String,
    accord_objet_code: Option<String>,
    accord_usage_code: Option<String>,
    attribution: Option<String>,
    attribuee_le: Option<chrono::DateTime<chrono::Utc>>,
}

async fn ligne_regles_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<LigneRegles, EntDbError> {
    sqlx::query_as(
        "SELECT organisateur_id, payeur, accord_objet_code, accord_usage_code, attribution, attribuee_le
           FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab).bind(activite).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

pub(crate) async fn reglage_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglagePeriscolaireDto, EntDbError> {
    let l: Option<(String, Vec<String>)> = sqlx::query_as(
        "SELECT attribution, priorites FROM ent_per_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (attribution, priorites) = l.unwrap_or_else(|| ("arrivee".to_string(), Vec::new()));
    Ok(ReglagePeriscolaireDto {
        attribution,
        priorites,
    })
}

pub(crate) async fn attribution_effective_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<(String, bool), EntDbError> {
    let l = ligne_regles_tx(&mut *conn, etab, activite).await?;
    let mode = match l.attribution {
        Some(m) => m,
        None => reglage_tx(conn, etab).await?.attribution,
    };
    Ok((mode, l.attribuee_le.is_some()))
}

pub(crate) async fn regle_placement_tx(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
    eleve: Uuid,
) -> Result<ReglePlacement, EntDbError> {
    let l = ligne_regles_tx(&mut *conn, etab, activite).await?;
    let mode = match &l.attribution {
        Some(m) => m.clone(),
        None => reglage_tx(&mut *conn, etab).await?.attribution,
    };
    let accord_manquant = match (l.accord_objet_code, l.accord_usage_code) {
        (Some(objet_code), Some(usage_code)) => {
            let demande = DemandeVerification {
                objet_code,
                usage_code,
                sujets: vec![Sujet::Eleve(eleve)],
                jour: None,
            };
            // Aucun verdict favorable par défaut : une réponse vide vaut refus.
            !ent.verifier_interne(conn, etab, &demande)
                .await?
                .first()
                .is_some_and(|v| v.verdict.permet())
        }
        _ => false,
    };
    Ok(ReglePlacement {
        attend_tirage: mode == "tirage" && l.attribuee_le.is_none(),
        accord_manquant,
        facturer: l.payeur == "famille",
    })
}

fn age_au(naissance: NaiveDate, jour: NaiveDate) -> i32 {
    let avant = (jour.month(), jour.day()) < (naissance.month(), naissance.day());
    jour.year() - naissance.year() - i32::from(avant)
}

/// Premier critère non rempli à la date donnée (code de la nature), ou `None`.
pub(crate) async fn critere_manquant_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Option<&'static str>, EntDbError> {
    let criteres: Vec<(String, Option<Uuid>, Option<String>)> = sqlx::query_as(
        "SELECT nature, reference_id, valeur FROM ent_per_critere WHERE etablissement_id = $1 AND activite_id = $2",
    )
    .bind(etab).bind(activite).fetch_all(&mut *conn).await.map_err(db)?;
    if criteres.is_empty() {
        return Ok(None);
    }
    let refs = |n: &str| {
        criteres
            .iter()
            .filter(|c| c.0 == n)
            .filter_map(|c| c.1)
            .collect::<Vec<Uuid>>()
    };
    for (nature, sql) in [
        ("niveau", "SELECT EXISTS (SELECT 1 FROM ent_affectation a JOIN ent_classe c ON c.id = a.classe_id AND c.etablissement_id = a.etablissement_id
                     WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) AND c.niveau_id = ANY($4))"),
        ("classe", "SELECT EXISTS (SELECT 1 FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3) AND classe_id = ANY($4))"),
        ("groupe", "SELECT EXISTS (SELECT 1 FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3) AND groupe_id = ANY($4))"),
    ] {
        let ids = refs(nature);
        if ids.is_empty() {
            continue;
        }
        let ok: bool = sqlx::query_scalar(sql).bind(etab).bind(eleve).bind(jour).bind(&ids).fetch_one(&mut *conn).await.map_err(db)?;
        if !ok {
            return Ok(Some(match nature { "niveau" => "niveau", "classe" => "classe", _ => "groupe" }));
        }
    }
    let regimes: Vec<&str> = criteres
        .iter()
        .filter(|c| c.0 == "regime")
        .filter_map(|c| c.2.as_deref())
        .collect();
    let borne = |n: &str| {
        criteres
            .iter()
            .find(|c| c.0 == n)
            .and_then(|c| c.2.as_deref())
            .and_then(|v| v.parse::<i32>().ok())
    };
    let (min, max) = (borne("age_min"), borne("age_max"));
    if regimes.is_empty() && min.is_none() && max.is_none() {
        return Ok(None);
    }
    let (regime, naissance): (Option<String>, Option<NaiveDate>) = sqlx::query_as(
        "SELECT ent_regime_vers_code(regime), date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab).bind(eleve).fetch_one(conn).await.map_err(db)?;
    if !regimes.is_empty() {
        // « interne » couvre aussi l'interne-externé.
        let code = regime
            .as_deref()
            .map(|r| if r == "interne_externe" { "interne" } else { r });
        if !code.is_some_and(|c| regimes.contains(&c)) {
            return Ok(Some("regime"));
        }
    }
    if min.is_some() || max.is_some() {
        let Some(n) = naissance else {
            return Ok(Some("age_inconnu"));
        };
        let age = age_au(n, jour);
        if min.is_some_and(|m| age < m) || max.is_some_and(|m| age > m) {
            return Ok(Some("age"));
        }
    }
    Ok(None)
}

pub(crate) fn message_critere(code: &str) -> &'static str {
    match code {
        "niveau" => "Cette activité n'est pas ouverte au niveau de l'élève.",
        "classe" => "Cette activité n'est pas ouverte à la classe de l'élève.",
        "groupe" => "Cette activité est réservée à un groupe dont l'élève ne fait pas partie.",
        "regime" => "Cette activité n'est pas ouverte au régime de l'élève.",
        "age_inconnu" => {
            "Date de naissance inconnue : la condition d'âge ne peut pas être vérifiée."
        }
        _ => "L'élève n'a pas l'âge requis pour cette activité.",
    }
}

async fn valider_critere_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    c: &CritereDto,
) -> Result<(), EntDbError> {
    let err = || invalide("Critère d'accès invalide.");
    let table = match c.nature.as_str() {
        "niveau" => {
            Some("SELECT EXISTS (SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $2)")
        }
        "classe" => {
            Some("SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)")
        }
        "groupe" => {
            Some("SELECT EXISTS (SELECT 1 FROM ent_groupe WHERE etablissement_id = $1 AND id = $2)")
        }
        _ => None,
    };
    if let Some(sql) = table {
        let (Some(id), None) = (c.reference_id, c.valeur.as_ref()) else {
            return Err(err());
        };
        let ok: bool = sqlx::query_scalar(sql)
            .bind(etab)
            .bind(id)
            .fetch_one(conn)
            .await
            .map_err(db)?;
        return if ok { Ok(()) } else { Err(introuvable()) };
    }
    let (None, Some(v)) = (c.reference_id, c.valeur.as_deref()) else {
        return Err(err());
    };
    let ok = match c.nature.as_str() {
        "regime" => REGIMES.contains(&v),
        "age_min" | "age_max" => v.parse::<i32>().is_ok_and(|a| (2..=99).contains(&a)),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(err())
    }
}

async fn regles_dto_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<ReglesActiviteDto, EntDbError> {
    let l = ligne_regles_tx(&mut *conn, etab, activite).await?;
    let criteres: Vec<(String, Option<Uuid>, Option<String>)> = sqlx::query_as(
        "SELECT nature, reference_id, valeur FROM ent_per_critere WHERE etablissement_id = $1 AND activite_id = $2 ORDER BY nature, valeur, reference_id",
    )
    .bind(etab).bind(activite).fetch_all(&mut *conn).await.map_err(db)?;
    let (eleves_par_encadrant, accueil_mineurs): (Option<i16>, Option<String>) = sqlx::query_as(
        "SELECT eleves_par_encadrant, accueil_mineurs FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab).bind(activite).fetch_one(&mut *conn).await.map_err(db)?;
    let (attribution_effective, attribuee) = attribution_effective_tx(conn, etab, activite).await?;
    Ok(ReglesActiviteDto {
        activite_id: activite,
        regles: ReglesActiviteBody {
            organisateur_id: l.organisateur_id,
            payeur: l.payeur,
            accord_objet_code: l.accord_objet_code,
            accord_usage_code: l.accord_usage_code,
            attribution: l.attribution,
            criteres: criteres
                .into_iter()
                .map(|(nature, reference_id, valeur)| CritereDto {
                    nature,
                    reference_id,
                    valeur,
                })
                .collect(),
            eleves_par_encadrant,
            accueil_mineurs,
        },
        attribution_effective,
        attribuee,
    })
}

impl PgEnt {
    pub async fn creer_organisateur_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerOrganisateurBody,
    ) -> Result<OrganisateurDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let libelle = b.libelle.trim();
        let code_ok = !b.code.is_empty()
            && b.code.len() <= 40
            && b.code
                .chars()
                .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_');
        if !code_ok
            || libelle.is_empty()
            || libelle.chars().count() > 100
            || !NATURES_ORGANISATEUR.contains(&b.nature.as_str())
        {
            return Err(invalide("Organisateur invalide (code, libellé ou nature)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_per_organisateur (id, etablissement_id, code, libelle, nature, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(&b.code).bind(libelle).bind(&b.nature).bind(actor)
            .execute(&mut *tx).await
            .map_err(|e| {
                if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Un organisateur porte déjà ce code.") } else { ecriture(e) }
            })?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_organisateur",
            "Organisateur créé",
            json!({ "organisateur_id": id, "code": b.code }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(OrganisateurDto {
            id,
            code: b.code.clone(),
            libelle: libelle.to_string(),
            nature: b.nature.clone(),
            actif: true,
        })
    }

    pub async fn organisateurs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<OrganisateurDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, bool)> = sqlx::query_as(
            "SELECT id, code, libelle, nature, actif FROM ent_per_organisateur WHERE etablissement_id = $1 ORDER BY libelle, id",
        )
        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, code, libelle, nature, actif)| OrganisateurDto {
                id,
                code,
                libelle,
                nature,
                actif,
            })
            .collect())
    }

    pub async fn regles_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite: Uuid,
    ) -> Result<ReglesActiviteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        regles_dto_tx(&mut tx, etab, activite).await
    }

    /// Remplace les règles d'une activité. Les inscriptions déjà placées ne sont pas remises en cause.
    pub async fn definir_regles_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite: Uuid,
        b: &ReglesActiviteBody,
    ) -> Result<ReglesActiviteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        if !PAYEURS.contains(&b.payeur.as_str())
            || b.attribution
                .as_deref()
                .is_some_and(|a| !ATTRIBUTIONS.contains(&a))
            || b.accord_objet_code.is_some() != b.accord_usage_code.is_some()
            || b.criteres.len() > 100
            || b.eleves_par_encadrant
                .is_some_and(|n| !(1..=200).contains(&n))
            || b.accueil_mineurs
                .as_deref()
                .is_some_and(|m| !["acm", "acm_pedt"].contains(&m))
        {
            return Err(invalide(
                "Règles invalides (payeur, attribution, accord ou critères).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, activite, true).await?;
        if a.etat == "annulee" {
            return Err(conflit("Cette activité est annulée."));
        }
        if b.payeur == "organisateur" && b.organisateur_id.is_none() {
            return Err(invalide("Désignez l'organisateur qui encaisse."));
        }
        if let Some(o) = b.organisateur_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_per_organisateur WHERE etablissement_id = $1 AND id = $2 AND actif)")
                .bind(etab).bind(o).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        if let (Some(objet), Some(usage)) = (&b.accord_objet_code, &b.accord_usage_code) {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_acc_objet o JOIN ent_acc_usage u ON u.etablissement_id = o.etablissement_id AND u.objet_id = o.id
                  WHERE o.etablissement_id = $1 AND o.code = $2 AND u.code = $3 AND o.actif)",
            )
            .bind(etab).bind(objet).bind(usage).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(invalide("Objet ou usage d'accord inconnu ou désactivé."));
            }
        }
        for c in &b.criteres {
            valider_critere_tx(&mut tx, etab, c).await?;
        }
        sqlx::query(
            "UPDATE ent_per_activite SET organisateur_id = $3, payeur = $4, accord_objet_code = $5, accord_usage_code = $6, attribution = $7, eleves_par_encadrant = $8, accueil_mineurs = $9
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab).bind(activite).bind(b.organisateur_id).bind(&b.payeur).bind(&b.accord_objet_code).bind(&b.accord_usage_code).bind(&b.attribution)
        .bind(b.eleves_par_encadrant).bind(&b.accueil_mineurs)
        .execute(&mut *tx).await.map_err(ecriture)?;
        sqlx::query("DELETE FROM ent_per_critere WHERE etablissement_id = $1 AND activite_id = $2")
            .bind(etab)
            .bind(activite)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        for c in &b.criteres {
            sqlx::query("INSERT INTO ent_per_critere (id, etablissement_id, activite_id, nature, reference_id, valeur) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(Uuid::new_v4()).bind(etab).bind(activite).bind(&c.nature).bind(c.reference_id).bind(&c.valeur)
                .execute(&mut *tx).await.map_err(ecriture)?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_regles",
            "Règles d'activité modifiées",
            json!({ "activite_id": activite, "payeur": b.payeur }),
            actor,
        )
        .await?;
        let dto = regles_dto_tx(&mut tx, etab, activite).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn reglage_periscolaire_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglagePeriscolaireDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        reglage_tx(&mut tx, etab).await
    }

    pub async fn definir_reglage_periscolaire_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglagePeriscolaireDto,
    ) -> Result<ReglagePeriscolaireDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut vues = std::collections::HashSet::new();
        if !ATTRIBUTIONS.contains(&b.attribution.as_str())
            || b.priorites
                .iter()
                .any(|p| !PRIORITES.contains(&p.as_str()) || !vues.insert(p))
        {
            return Err(invalide("Réglage invalide (mode ou priorités)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_per_reglage (etablissement_id, attribution, priorites, modifie_par) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id) DO UPDATE SET attribution = EXCLUDED.attribution, priorites = EXCLUDED.priorites, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab).bind(&b.attribution).bind(&b.priorites).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_reglage",
            "Attribution des places réglée",
            json!({ "attribution": b.attribution }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(b.clone())
    }

    /// Reprend les inscriptions en attente d'accord d'une activité : celles dont l'accord est désormais donné sont
    /// placées (ou rejoignent la liste d'attente). Rend le nombre d'inscriptions qui ont avancé.
    pub async fn actualiser_accords_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite: Uuid,
    ) -> Result<i64, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, activite, true).await?;
        if a.etat != "ouverte" {
            return Err(conflit(
                "Les inscriptions ne sont pas ouvertes pour cette activité.",
            ));
        }
        if ligne_regles_tx(&mut tx, etab, activite)
            .await?
            .accord_objet_code
            .is_none()
        {
            return Err(conflit(
                "Cette activité n'exige pas d'accord du socle des formulaires.",
            ));
        }
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'attente_autorisation' ORDER BY created_at, id",
        )
        .bind(etab).bind(activite).fetch_all(&mut *tx).await.map_err(db)?;
        let mut n = 0;
        for (id, eleve) in l {
            if regle_placement_tx(self, &mut tx, etab, activite, eleve)
                .await?
                .accord_manquant
            {
                continue;
            }
            sqlx::query(
                "UPDATE ent_per_inscription SET autorisee_le = coalesce(autorisee_le, $3), autorisation_source = coalesce(autorisation_source, 'famille')
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab).bind(id).bind(jour).execute(&mut *tx).await.map_err(ecriture)?;
            crate::periscolaire::placer_tx(self, &mut tx, etab, &a, id, eleve).await?;
            n += 1;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_accords_actualises",
            "Accords relus",
            json!({ "activite_id": activite, "avancees": n }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_en_annees_revolues() {
        let n = NaiveDate::from_ymd_opt(2015, 9, 2).unwrap();
        assert_eq!(age_au(n, NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()), 10);
        assert_eq!(age_au(n, NaiveDate::from_ymd_opt(2026, 9, 2).unwrap()), 11);
    }
}
