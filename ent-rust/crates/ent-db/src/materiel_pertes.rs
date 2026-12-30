//! Socle 44, lot RM6 (migration 7487) : barèmes avec leur décision, pertes et dégradations, décision humaine avant tout
//! montant, transmission à la facturation en **mode suivi** (export, aucune facture émise : R-RM37), contestation.
//!
//! - **Droits** : gérer (`agenda.lieux.gerer`) pour barèmes, décisions, transmission et revue. Déclarer et contester :
//!   la personne concernée (personnel emprunteur, responsable de l'élève, élève pour lui-même ; contester : majeur).
//! - Contestation : par défaut, la personne qui a facturé ne la juge pas (réglage) ; la réponse est notifiée aux
//!   responsables ayant l'autorité parentale et à l'élève majeur, sans détail.
//! - R-RM14 : sans constat de remise, aucune dégradation facturée. R-RM16 : le système propose, le gestionnaire décide,
//!   jamais au-delà du barème. Un personnel n'est pas facturé ici.

use chrono::{Datelike, NaiveDate};
use ent_types::materiel_pertes::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::materiel_m1::CATEGORIES;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{interdit, texte, texte_opt, tx};

const PROTEGE: &str = "Identité protégée";
const NATURES: [&str; 3] = ["perte", "vol", "degradation"];
const GRAVITES: [&str; 3] = ["leger", "moyen", "fort"];

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

/// Règles pures.
pub mod regles {
    use super::*;

    /// Année scolaire d'une date, désignée par son année de septembre (bascule au 1er août).
    pub fn annee_scolaire(d: NaiveDate) -> i32 {
        if d.month() >= 8 {
            d.year()
        } else {
            d.year() - 1
        }
    }

    /// Taux selon l'année d'usage ; année inconnue : le plus favorable à la famille (4e et plus, R-RM13).
    pub fn taux_annee(paliers: [i16; 4], service: Option<i32>, perte: NaiveDate) -> i16 {
        let Some(service) = service else {
            return paliers[3];
        };
        match annee_scolaire(perte) - service {
            i32::MIN..=0 => paliers[0],
            1 => paliers[1],
            2 => paliers[2],
            _ => paliers[3],
        }
    }

    /// Valeur × taux de l'année × fraction de dégradation (100 pour une perte), arrondi au centime.
    pub fn montant(valeur_centimes: i64, taux: i16, fraction: i16) -> i64 {
        (valeur_centimes * i64::from(taux) * i64::from(fraction) + 5_000) / 10_000
    }

    /// Champ de tableur : guillemets doublés, formules neutralisées.
    pub fn champ_csv(s: &str) -> String {
        let prefixe = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            "'"
        } else {
            ""
        };
        format!("\"{prefixe}{}\"", s.replace('"', "\"\""))
    }
}

#[derive(FromRow)]
struct LigneBareme {
    id: Uuid,
    categorie: String,
    decision_type: String,
    reference: String,
    decision_le: NaiveDate,
    applicable_du: NaiveDate,
    pct_annee1: i16,
    pct_annee2: i16,
    pct_annee3: i16,
    pct_annee4: i16,
    pct_leger: i16,
    pct_moyen: i16,
    pct_fort: i16,
}

const SELECT_BAREME: &str = "SELECT id, categorie, decision_type, reference, decision_le, applicable_du, pct_annee1,
    pct_annee2, pct_annee3, pct_annee4, pct_leger, pct_moyen, pct_fort FROM ent_materiel_pertes_bareme";

#[derive(FromRow)]
struct LigneDossier {
    id: Uuid,
    etiquette: String,
    libelle: String,
    categorie: String,
    eleve_id: Option<Uuid>,
    user_id: Option<Uuid>,
    personne: Option<String>,
    nature: String,
    gravite: Option<String>,
    description: Option<String>,
    declare_le: NaiveDate,
    constat_remise: bool,
    annee_service: Option<i16>,
    valeur_neuf_centimes: Option<i64>,
    decision: Option<String>,
    montant_centimes: Option<i64>,
    motif: Option<String>,
    transmis_le: Option<NaiveDate>,
    transmis_ref: Option<String>,
    contestation: Option<String>,
    issue: Option<String>,
    reponse: Option<String>,
    dans_le_delai: bool,
    version: i32,
}

const SELECT_DOSSIER: &str = "SELECT d.id, b.etiquette, b.libelle, b.categorie, d.eleve_id, d.user_id,
    COALESCE(e.nom || ' ' || COALESCE(e.prenom, ''),
      (SELECT p.nom || ' ' || COALESCE(p.prenom, '') FROM ent_personne p WHERE p.etablissement_id = d.etablissement_id
         AND p.user_id = d.user_id AND p.fusionnee_dans IS NULL LIMIT 1)) AS personne,
    d.nature, d.gravite, d.description, ent_aujourdhui_etab($1, d.declare_le) AS declare_le,
    (pr.etat_depart IS NOT NULL) AS constat_remise, d.annee_service, d.valeur_neuf_centimes, d.decision,
    d.montant_centimes, d.motif, ent_aujourdhui_etab($1, d.transmis_le) AS transmis_le, d.transmis_ref, d.contestation,
    d.issue, d.reponse,
    COALESCE(ent_aujourdhui_etab($1) <= ent_aujourdhui_etab($1, d.decide_le) + COALESCE((SELECT contestation_jours::int
       FROM ent_materiel_pertes_reglage g WHERE g.etablissement_id = d.etablissement_id), 30), false) AS dans_le_delai,
    d.version
    FROM ent_materiel_pertes_dossier d
    JOIN ent_materiel_bien b ON b.etablissement_id = d.etablissement_id AND b.id = d.bien_id
    JOIN ent_materiel_pret pr ON pr.id = d.pret_id
    LEFT JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id";

/// Les élèves de l'acteur : ceux dont il a l'autorité parentale (R-M6 : un simple contact n'y voit rien), et lui-même.
async fn mes_eleves(c: &mut PgConnection, a: &Acteur<'_>) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT eleve_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale
         UNION SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(a.etablissement_id)
    .bind(a.user_id)
    .fetch_all(c)
    .await
    .map_err(db)
}

/// Un gestionnaire ne tranche pas le dossier de son propre enfant : un collègue le fait.
async fn interdit_sur_les_siens(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    eleve: Option<Uuid>,
) -> Result<(), EntDbError> {
    if eleve.is_some() && mes_eleves(c, a).await?.iter().any(|e| Some(*e) == eleve) {
        return Err(refus(
            "Ce dossier concerne votre enfant : un collègue doit le traiter.",
        ));
    }
    Ok(())
}

/// L'élève connecté et mineur ne conteste pas lui-même : l'autorité parentale le fait.
async fn eleve_mineur_soi(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3
                         AND NOT ent_internat_eleve_majeur($1, $3, ent_aujourdhui_etab($1)))",
    )
    .bind(a.etablissement_id)
    .bind(a.user_id)
    .bind(eleve)
    .fetch_one(c)
    .await
    .map_err(db)
}

#[derive(FromRow)]
struct Verrou {
    pret_id: Uuid,
    bien_id: Uuid,
    eleve_id: Option<Uuid>,
    user_id: Option<Uuid>,
    categorie: String,
    nature: String,
    gravite: Option<String>,
    declare_le: NaiveDate,
    acquis_le: Option<NaiveDate>,
    constat_remise: bool,
    decision: Option<String>,
    montant_centimes: Option<i64>,
    conteste: bool,
    issue: Option<String>,
    decide_par: Option<Uuid>,
    dans_le_delai: bool,
    version: i32,
}

async fn verrouiller(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Verrou, EntDbError> {
    sqlx::query_as::<_, Verrou>(
        "SELECT d.pret_id, d.bien_id, d.eleve_id, d.user_id, b.categorie, d.nature, d.gravite,
                ent_aujourdhui_etab($1, d.declare_le) AS declare_le, b.acquis_le, (pr.etat_depart IS NOT NULL) AS constat_remise,
                d.decision, d.montant_centimes, (d.conteste_le IS NOT NULL) AS conteste,
                d.issue, d.decide_par,
                COALESCE(ent_aujourdhui_etab($1) <= ent_aujourdhui_etab($1, d.decide_le) + COALESCE((SELECT contestation_jours::int
                   FROM ent_materiel_pertes_reglage g WHERE g.etablissement_id = $1), 30), false) AS dans_le_delai,
                d.version
           FROM ent_materiel_pertes_dossier d
           JOIN ent_materiel_bien b ON b.etablissement_id = d.etablissement_id AND b.id = d.bien_id
           JOIN ent_materiel_pret pr ON pr.id = d.pret_id
          WHERE d.etablissement_id = $1 AND d.id = $2 FOR UPDATE OF d",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Prévient la famille qu'une contestation est tranchée. Élève mineur : les responsables ayant l'autorité parentale.
/// Élève majeur : l'élève, et un parent seulement s'il est le payeur (l'autorité parentale cesse à la majorité). Jamais un
/// lien suspendu, interdit ou « ne pas solliciter ». Le texte ne dit ni le bien, ni la somme, ni l'issue (écran
/// verrouillé, boîte partagée).
async fn aviser_reponse(
    c: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let comptes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT l.user_id FROM ent_eleve_lien_famille_sollicitable l
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL
            AND CASE WHEN ent_internat_eleve_majeur($1, $2, ent_aujourdhui_etab($1)) THEN l.est_payeur ELSE l.autorite_parentale END
         UNION SELECT ec.user_id FROM ent_eleve_compte ec
          WHERE ec.etablissement_id = $1 AND ec.eleve_id = $2 AND ec.user_id IS NOT NULL
            AND ent_internat_eleve_majeur($1, $2, ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let avis = Avis {
        etablissement_id: etab,
        kind: "materiel.contestation",
        titre: "Réponse à une contestation",
        corps: "Une réponse a été apportée à une contestation concernant le matériel prêté. Consultez-la dans ScolIA.",
        eleve_id: Some(eleve),
        objet_id: dossier,
        cle: format!("materiel:contestation:{dossier}"),
    };
    notifier_comptes(c, &avis, &comptes).await?;
    Ok(())
}

/// Proposition au barème en vigueur à la date de la déclaration ; refus sans décision enregistrée.
async fn proposer(
    c: &mut PgConnection,
    etab: Uuid,
    d: &Verrou,
    valeur: i64,
    annee: Option<i16>,
    gravite: Option<&str>,
) -> Result<(Uuid, String, i64), EntDbError> {
    if !(1..=100_000_000).contains(&valeur) {
        return Err(invalide());
    }
    let b = sqlx::query_as::<_, LigneBareme>(&format!(
        "{SELECT_BAREME} WHERE etablissement_id = $1 AND categorie = $2 AND applicable_du <= $3
          ORDER BY applicable_du DESC, cree_le DESC LIMIT 1"
    ))
    .bind(etab)
    .bind(&d.categorie)
    .bind(d.declare_le)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(|| refus("Aucun barème avec sa délibération ou décision pour cette catégorie."))?;
    let fraction = if d.nature == "degradation" {
        if !d.constat_remise {
            return Err(refus(
                "Sans constat de remise, aucune dégradation n'est facturée.",
            ));
        }
        match gravite {
            Some("leger") => b.pct_leger,
            Some("moyen") => b.pct_moyen,
            Some("fort") => b.pct_fort,
            _ => return Err(invalide()),
        }
    } else {
        100
    };
    let service = annee
        .map(i32::from)
        .or_else(|| d.acquis_le.map(regles::annee_scolaire));
    let taux = regles::taux_annee(
        [b.pct_annee1, b.pct_annee2, b.pct_annee3, b.pct_annee4],
        service,
        d.declare_le,
    );
    Ok((b.id, b.reference, regles::montant(valeur, taux, fraction)))
}

impl PgEnt {
    /// Dossiers, barèmes et prêts : tout pour un gestionnaire, ce qui me concerne sinon (R-RM11).
    pub async fn pertes_tableau(&self, a: &Acteur<'_>) -> Result<PertesTableauDto, EntDbError> {
        let gerer = self.materiel_gerer(a).await.is_ok();
        let mut t = tx(self, a).await?;
        if gerer {
            crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "pertes", None, None)
                .await?;
        }
        let miens = mes_eleves(&mut t, a).await?;
        let lignes = sqlx::query_as::<_, LigneDossier>(&format!(
            "{SELECT_DOSSIER} WHERE d.etablissement_id = $1 AND ($2 OR d.user_id = $3 OR d.eleve_id = ANY($4))
             ORDER BY d.declare_le DESC LIMIT 500"
        ))
        .bind(a.etablissement_id)
        .bind(gerer)
        .bind(a.user_id)
        .bind(&miens)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let prets: Vec<(Uuid, String, String, Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT p.id, b.etiquette, b.libelle, p.eleve_id, e.nom || ' ' || COALESCE(e.prenom, '')
               FROM ent_materiel_pret p
               JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND (p.retour_le IS NULL OR ($2 AND p.retour_le > ent_aujourdhui_etab($1) - 30))
                AND ($2 OR p.user_id = $3 OR p.eleve_id = ANY($4))
                AND NOT EXISTS (SELECT 1 FROM ent_materiel_pertes_dossier d WHERE d.etablissement_id = p.etablissement_id AND d.pret_id = p.id)
              ORDER BY b.etiquette LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(gerer)
        .bind(a.user_id)
        .bind(&miens)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let baremes = if gerer {
            sqlx::query_as::<_, LigneBareme>(&format!(
                "{SELECT_BAREME} WHERE etablissement_id = $1 ORDER BY categorie, applicable_du DESC, cree_le DESC"
            ))
            .bind(a.etablissement_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        let reglage: Option<(i16, bool)> = sqlx::query_as(
            "SELECT contestation_jours, autre_personne_decide FROM ent_materiel_pertes_reglage WHERE etablissement_id = $1",
        )
        .bind(a.etablissement_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let mut mineurs = std::collections::HashSet::new();
        for e in &miens {
            if eleve_mineur_soi(&mut t, a, *e).await? {
                mineurs.insert(*e);
            }
        }
        t.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = lignes
            .iter()
            .filter_map(|l| l.eleve_id)
            .chain(prets.iter().filter_map(|p| p.3))
            .collect();
        let caches = if gerer {
            self.eleves_caches_au_tiers(a.etablissement_id, a.user_id, a.role, &ids)
                .await?
        } else {
            Default::default()
        };
        let nom = |eleve: Option<Uuid>, n: Option<String>| {
            if eleve.is_some_and(|e| caches.contains(&e)) {
                PROTEGE.to_string()
            } else {
                n.map(|n| n.trim().to_string())
                    .unwrap_or_else(|| "Personnel".to_string())
            }
        };
        Ok(PertesTableauDto {
            gerer,
            reglage: reglage.map_or_else(
                ReglagePertesDto::default,
                |(contestation_jours, autre_personne_decide)| ReglagePertesDto {
                    contestation_jours,
                    autre_personne_decide,
                },
            ),
            baremes: baremes
                .into_iter()
                .map(|b| BaremeSaisieDto {
                    categorie: b.categorie,
                    decision_type: b.decision_type,
                    reference: b.reference,
                    decision_le: b.decision_le,
                    applicable_du: b.applicable_du,
                    pct_annee1: b.pct_annee1,
                    pct_annee2: b.pct_annee2,
                    pct_annee3: b.pct_annee3,
                    pct_annee4: b.pct_annee4,
                    pct_leger: b.pct_leger,
                    pct_moyen: b.pct_moyen,
                    pct_fort: b.pct_fort,
                })
                .collect(),
            dossiers: lignes
                .into_iter()
                .map(|l| {
                    let concerne = l.user_id == Some(a.user_id)
                        || l.eleve_id
                            .is_some_and(|e| miens.contains(&e) && !mineurs.contains(&e));
                    DossierPerteDto {
                        id: l.id,
                        etiquette: l.etiquette,
                        libelle: l.libelle,
                        categorie: l.categorie,
                        personne: nom(l.eleve_id, l.personne),
                        eleve: l.eleve_id.is_some(),
                        nature: l.nature,
                        gravite: l.gravite,
                        description: l.description,
                        declare_le: l.declare_le,
                        constat_remise: l.constat_remise,
                        annee_service: l.annee_service,
                        valeur_neuf_centimes: l.valeur_neuf_centimes,
                        contestable: concerne
                            && l.decision.as_deref() == Some("facturer")
                            && l.contestation.is_none()
                            && l.dans_le_delai,
                        avoir_a_emettre: l.transmis_le.is_some()
                            && matches!(l.issue.as_deref(), Some("reduite" | "annulee")),
                        decision: l.decision,
                        montant_centimes: l.montant_centimes,
                        motif: l.motif,
                        transmis_le: l.transmis_le,
                        transmis_ref: l.transmis_ref,
                        contestation: l.contestation,
                        issue: l.issue,
                        reponse: l.reponse,
                        version: l.version,
                    }
                })
                .collect(),
            prets: prets
                .into_iter()
                .map(|p| PretConcerneDto {
                    pret_id: p.0,
                    etiquette: p.1,
                    libelle: p.2,
                    personne: nom(p.3, p.4),
                })
                .collect(),
        })
    }

    pub async fn pertes_reglage(
        &self,
        a: &Acteur<'_>,
        s: ReglagePertesDto,
    ) -> Result<ReglagePertesDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !(1..=180).contains(&s.contestation_jours) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        // Seule la direction lève le double regard : sinon celui qu'il vise le décocherait.
        if !s.autre_personne_decide
            && !matches!(
                ent_auth::Role::parse(a.role),
                Some(ent_auth::Role::Direction | ent_auth::Role::Admin)
            )
        {
            let actuel: Option<bool> = sqlx::query_scalar(
                "SELECT autre_personne_decide FROM ent_materiel_pertes_reglage WHERE etablissement_id = $1",
            )
            .bind(a.etablissement_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            if actuel.unwrap_or(true) {
                return Err(refus("Seule la direction permet à une même personne de décider puis de juger la contestation."));
            }
        }
        sqlx::query(
            "INSERT INTO ent_materiel_pertes_reglage (etablissement_id, contestation_jours, modifie_par, autre_personne_decide)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id) DO UPDATE SET contestation_jours = $2, modifie_par = $3,
                autre_personne_decide = $4, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.contestation_jours)
        .bind(a.user_id)
        .bind(s.autre_personne_decide)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Enregistre un barème avec sa délibération ou décision (jamais réécrit).
    pub async fn pertes_bareme(
        &self,
        a: &Acteur<'_>,
        s: BaremeSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.materiel_gerer(a).await?;
        let reference = texte(&s.reference, 120)?;
        let pct = [
            s.pct_annee1,
            s.pct_annee2,
            s.pct_annee3,
            s.pct_annee4,
            s.pct_leger,
            s.pct_moyen,
            s.pct_fort,
        ];
        if !CATEGORIES.contains(&s.categorie.as_str())
            || !["deliberation_ca", "decision_organisme"].contains(&s.decision_type.as_str())
            || pct.iter().any(|p| !(0..=100).contains(p))
        {
            return Err(invalide());
        }
        let id = Uuid::new_v4();
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_pertes_bareme (id, etablissement_id, categorie, decision_type, reference, decision_le,
             applicable_du, pct_annee1, pct_annee2, pct_annee3, pct_annee4, pct_leger, pct_moyen, pct_fort, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&s.categorie)
        .bind(&s.decision_type)
        .bind(reference)
        .bind(s.decision_le)
        .bind(s.applicable_du)
        .bind(s.pct_annee1)
        .bind(s.pct_annee2)
        .bind(s.pct_annee3)
        .bind(s.pct_annee4)
        .bind(s.pct_leger)
        .bind(s.pct_moyen)
        .bind(s.pct_fort)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Déclare une perte ou un vol (personne concernée ou gestionnaire), ou constate une dégradation (gestionnaire).
    pub async fn pertes_declarer(
        &self,
        a: &Acteur<'_>,
        s: DeclarationPerteDto,
    ) -> Result<Uuid, EntDbError> {
        let gerer = self.materiel_gerer(a).await.is_ok();
        let description = texte_opt(s.description.as_deref(), 500)?;
        if !NATURES.contains(&s.nature.as_str())
            || s.gravite.as_deref().is_some_and(|g| !GRAVITES.contains(&g))
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (bien, eleve, user): (Uuid, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
            "SELECT bien_id, eleve_id, user_id FROM ent_materiel_pret WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(s.pret_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !gerer {
            let miens = mes_eleves(&mut t, a).await?;
            if user != Some(a.user_id) && !eleve.is_some_and(|e| miens.contains(&e)) {
                return Err(introuvable());
            }
            if s.nature == "degradation" {
                return Err(interdit());
            }
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_materiel_pertes_dossier (id, etablissement_id, pret_id, bien_id, eleve_id, user_id, nature, gravite, description, declare_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT (etablissement_id, pret_id) DO NOTHING",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(s.pret_id)
        .bind(bien)
        .bind(eleve)
        .bind(user)
        .bind(&s.nature)
        .bind(&s.gravite)
        .bind(description)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("Un dossier existe déjà pour ce prêt."));
        }
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Calcule la proposition au barème, sans rien écrire.
    pub async fn pertes_calculer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: CalculPerteDto,
    ) -> Result<PropositionPerteDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let d = verrouiller(&mut t, a.etablissement_id, id).await?;
        let gravite = s.gravite.as_deref().or(d.gravite.as_deref());
        let (_, bareme_reference, montant_centimes) = proposer(
            &mut t,
            a.etablissement_id,
            &d,
            s.valeur_neuf_centimes,
            s.annee_service,
            gravite,
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(PropositionPerteDto {
            montant_centimes,
            bareme_reference,
        })
    }

    /// Décision humaine : facturer (au plus la proposition), remise gracieuse (motivée), recherche ou retrouvé.
    pub async fn pertes_decider(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: DecisionPerteDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let motif = texte_opt(s.motif.as_deref(), 500)?;
        if !["facturer", "remise_gracieuse", "recherche", "retrouve"].contains(&s.decision.as_str())
            || (s.decision == "remise_gracieuse" && motif.is_none())
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let d = verrouiller(&mut t, a.etablissement_id, id).await?;
        // Une décision est définitive, sauf « recherche ».
        if d.version != s.version || d.decision.as_deref().is_some_and(|x| x != "recherche") {
            return Err(conflit());
        }
        interdit_sur_les_siens(&mut t, a, d.eleve_id).await?;
        let gravite = s.gravite.clone().or_else(|| d.gravite.clone());
        if gravite.as_deref().is_some_and(|g| !GRAVITES.contains(&g)) {
            return Err(invalide());
        }
        let mut bareme = None;
        let mut montant = None;
        if s.decision == "facturer" {
            if d.eleve_id.is_none() || d.user_id.is_some() {
                return Err(refus("Seul un prêt à un élève peut être facturé ici."));
            }
            let (Some(valeur), Some(decide)) = (s.valeur_neuf_centimes, s.montant_centimes) else {
                return Err(invalide());
            };
            let (b, _, plafond) = proposer(
                &mut t,
                a.etablissement_id,
                &d,
                valeur,
                s.annee_service,
                gravite.as_deref(),
            )
            .await?;
            if decide < 1 || decide > plafond {
                return Err(refus("Le montant décidé dépasse le barème ou est nul."));
            }
            bareme = Some(b);
            montant = Some(decide);
        }
        sqlx::query(
            "UPDATE ent_materiel_pertes_dossier SET decision = $3, motif = $4, montant_centimes = $5, bareme_id = $6,
             valeur_neuf_centimes = $7, annee_service = $8, gravite = $9, decide_par = $10, decide_le = now(), version = version + 1
             WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&s.decision)
        .bind(motif)
        .bind(montant)
        .bind(bareme)
        .bind(s.valeur_neuf_centimes)
        .bind(s.annee_service)
        .bind(gravite)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        // Perte ou vol tranché : le prêt se solde (R-RM9) et le bien est noté perdu.
        if d.nature != "degradation"
            && matches!(s.decision.as_str(), "facturer" | "remise_gracieuse")
        {
            let solde = sqlx::query("UPDATE ent_materiel_pret SET retour_le = GREATEST(debut, ent_aujourdhui_etab($1)), etat_retour = 'perdu' WHERE etablissement_id = $1 AND id = $2 AND retour_le IS NULL")
                .bind(a.etablissement_id)
                .bind(d.pret_id)
                .execute(&mut *t)
                .await
                .map_err(db)?
                .rows_affected();
            if solde > 0 {
                sqlx::query("UPDATE ent_materiel_bien SET etat = 'perdu', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(a.etablissement_id)
                    .bind(d.bien_id)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,'etat_change','perdu',$4)")
                    .bind(Uuid::new_v4())
                    .bind(a.etablissement_id)
                    .bind(d.bien_id)
                    .bind(a.user_id)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
            }
        }
        t.commit().await.map_err(db)
    }

    /// Conteste une facturation dans le délai.
    pub async fn pertes_contester(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: ContestationPerteDto,
    ) -> Result<(), EntDbError> {
        let contestation = texte(&s.texte, 1000)?;
        let mut t = tx(self, a).await?;
        let d = verrouiller(&mut t, a.etablissement_id, id).await?;
        let miens = mes_eleves(&mut t, a).await?;
        let concerne = match d.eleve_id {
            Some(e) => miens.contains(&e) && !eleve_mineur_soi(&mut t, a, e).await?,
            None => d.user_id == Some(a.user_id),
        };
        if !concerne {
            return Err(introuvable());
        }
        if d.version != s.version || d.decision.as_deref() != Some("facturer") || d.conteste {
            return Err(conflit());
        }
        if !d.dans_le_delai {
            return Err(refus("Le délai de contestation est dépassé."));
        }
        sqlx::query("UPDATE ent_materiel_pertes_dossier SET contestation = $3, conteste_le = now(), conteste_par = $4, version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(contestation)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)
    }

    /// Répond à une contestation : maintenue, réduite ou annulée.
    pub async fn pertes_revoir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: RevuePerteDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let reponse = texte(&s.reponse, 1000)?;
        if !["maintenue", "reduite", "annulee"].contains(&s.issue.as_str()) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let d = verrouiller(&mut t, a.etablissement_id, id).await?;
        if d.version != s.version || !d.conteste || d.issue.is_some() {
            return Err(conflit());
        }
        interdit_sur_les_siens(&mut t, a, d.eleve_id).await?;
        let meme_personne = d.decide_par == Some(a.user_id);
        if meme_personne {
            let autre: Option<bool> = sqlx::query_scalar(
                "SELECT autre_personne_decide FROM ent_materiel_pertes_reglage WHERE etablissement_id = $1",
            )
            .bind(a.etablissement_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            if autre.unwrap_or(true) {
                return Err(refus("Vous avez décidé cette facturation : une autre personne doit juger la contestation."));
            }
        }
        let montant = if s.issue == "reduite" {
            match s.montant_centimes {
                Some(m) if m >= 1 && d.montant_centimes.is_some_and(|x| m < x) => Some(m),
                _ => return Err(invalide()),
            }
        } else {
            d.montant_centimes
        };
        sqlx::query("UPDATE ent_materiel_pertes_dossier SET issue = $3, reponse = $4, montant_centimes = $5, revue_par = $6, revue_le = now(), version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(&s.issue)
            .bind(reponse)
            .bind(montant)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        if meme_personne {
            sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,'contestation_meme_personne',$4,$5)")
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(d.bien_id)
                .bind(format!("dossier {id} : {}", s.issue))
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        if let Some(eleve) = d.eleve_id {
            aviser_reponse(&mut t, a.etablissement_id, id, eleve).await?;
        }
        t.commit().await.map_err(db)
    }

    /// Transmet à la facturation (mode suivi) : export tableur et marque, tout ou rien.
    pub async fn pertes_transmettre(
        &self,
        a: &Acteur<'_>,
        s: TransmissionPerteDto,
    ) -> Result<ExportPertesDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let reference = texte(&s.reference, 120)?;
        if s.dossier_ids.is_empty() || s.dossier_ids.len() > 500 {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let lignes = sqlx::query_as::<_, LigneDossier>(&format!(
            "{SELECT_DOSSIER} WHERE d.etablissement_id = $1 AND d.id = ANY($2)"
        ))
        .bind(a.etablissement_id)
        .bind(&s.dossier_ids)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        // Masquage des identités protégées, hors transaction (F7).
        let ids: Vec<Uuid> = lignes.iter().filter_map(|l| l.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers(a.etablissement_id, a.user_id, a.role, &ids)
            .await?;
        let mut t = tx(self, a).await?;
        crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "pertes", None, None).await?;
        let mut csv =
            String::from("dossier;eleve_id;eleve;etiquette;bien;nature;montant_euros;bareme\n");
        for id in &s.dossier_ids {
            let ligne: Option<(Uuid, i64, String)> = sqlx::query_as(
                "UPDATE ent_materiel_pertes_dossier d SET transmis_le = now(), transmis_ref = $3, version = version + 1
                   FROM ent_materiel_pertes_bareme b
                  WHERE d.etablissement_id = $1 AND d.id = $2 AND b.id = d.bareme_id AND d.decision = 'facturer'
                    AND d.transmis_le IS NULL AND d.issue IS DISTINCT FROM 'annulee'
                    AND (d.conteste_le IS NULL OR d.issue IS NOT NULL)
                  RETURNING d.eleve_id, d.montant_centimes, b.reference",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(&reference)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            let (eleve, montant, bareme) = ligne.ok_or_else(|| {
                refus("Un dossier n'est pas transmissible (non décidé, contesté, annulé ou déjà transmis).")
            })?;
            let d = lignes
                .iter()
                .find(|d| d.id == *id)
                .ok_or_else(introuvable)?;
            let personne = match d.eleve_id {
                Some(e) if caches.contains(&e) => PROTEGE,
                _ => d.personne.as_deref().map(str::trim).unwrap_or("Personnel"),
            };
            csv.push_str(&format!(
                "{id};{eleve};{};{};{};{};{},{:02};{}\n",
                regles::champ_csv(personne),
                regles::champ_csv(&d.etiquette),
                regles::champ_csv(&d.libelle),
                d.nature,
                montant / 100,
                montant % 100,
                regles::champ_csv(&bareme),
            ));
        }
        t.commit().await.map_err(db)?;
        Ok(ExportPertesDto {
            csv,
            lignes: s.dossier_ids.len() as i64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::regles::*;
    use chrono::NaiveDate;

    #[test]
    fn bareme_degressif() {
        let j = |a, m| NaiveDate::from_ymd_opt(a, m, 15).unwrap();
        let p = [100, 50, 30, 20];
        assert_eq!(taux_annee(p, Some(2026), j(2027, 6)), 100);
        assert_eq!(taux_annee(p, Some(2026), j(2027, 9)), 50);
        assert_eq!(taux_annee(p, Some(2020), j(2027, 9)), 20);
        assert_eq!(taux_annee(p, None, j(2027, 9)), 20);
        assert_eq!(montant(2_500, 50, 100), 1_250);
        assert_eq!(montant(999, 30, 50), 150);
        assert_eq!(champ_csv("=1+1"), "\"'=1+1\"");
    }
}
