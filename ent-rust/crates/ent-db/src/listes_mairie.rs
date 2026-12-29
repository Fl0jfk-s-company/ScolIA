//! **Listes des élèves aux mairies** (migration 7931 ; code de l'éducation, art. L131-6 et R131-3) : liste de rentrée
//! des enfants soumis à l'obligation scolaire, par commune de résidence, puis état mensuel des mutations. L'ENT produit
//! la liste et garde la trace de l'envoi ; il n'envoie rien.
//!
//! **Adresses protégées et dossiers confidentiels** : jamais écrits dans une liste ; seulement comptés, pour que la
//! direction les traite à part. Droit : `eleves.exporter`.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::obligations::*;
use uuid::Uuid;

use crate::dossier_personnes::ligne_courrier;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const NATURES: [&str; 2] = ["rentree", "mutations"];

/// L'enfant est-il soumis à l'obligation scolaire au jour `d` ? De la rentrée de l'année civile de ses trois ans
/// jusqu'à ses seize ans révolus. `debut_annee` : premier jour de l'année scolaire de l'établissement, s'il est connu (la
/// rentrée tombe en août à La Réunion ou à Mayotte) ; sinon, septembre.
pub fn sous_obligation(naissance: NaiveDate, d: NaiveDate, debut_annee: Option<NaiveDate>) -> bool {
    let rentree = match debut_annee {
        Some(r) if d >= r => r.year(),
        Some(r) => r.year() - 1,
        None if d.month() >= 9 => d.year(),
        None => d.year() - 1,
    };
    let seize = naissance
        .checked_add_months(Months::new(16 * 12))
        .unwrap_or(NaiveDate::MAX);
    naissance.year() <= rentree - 3 && d < seize
}

/// Premier et dernier jour du mois de `d`.
pub fn mois_de(d: NaiveDate) -> (NaiveDate, NaiveDate) {
    let debut = d.with_day(1).unwrap_or(d);
    let fin = debut
        .checked_add_months(Months::new(1))
        .and_then(|s| s.pred_opt())
        .unwrap_or(d);
    (debut, fin)
}

#[derive(sqlx::FromRow)]
struct Eleve {
    id: Uuid,
    nom: String,
    prenom: String,
    date_naissance: Option<NaiveDate>,
    lieu: Option<String>,
    date_entree: Option<NaiveDate>,
    date_sortie: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct Adresse {
    eleve_id: Uuid,
    rang: i32,
    pub(crate) cog: Option<String>,
    numero: Option<String>,
    indice_repetition: Option<String>,
    voie: Option<String>,
    complement_1: Option<String>,
    complement_2: Option<String>,
    code_postal: Option<String>,
    pub(crate) commune_libelle: Option<String>,
    lignes_libres: Option<Vec<String>>,
}

impl Adresse {
    fn ligne(&self) -> String {
        ligne_courrier(
            [
                self.numero.as_deref(),
                self.indice_repetition.as_deref(),
                self.voie.as_deref(),
                self.complement_1.as_deref(),
                self.complement_2.as_deref(),
                self.code_postal.as_deref(),
                self.commune_libelle.as_deref(),
            ],
            self.lignes_libres.as_deref(),
        )
    }
}

/// Élèves à l'adresse protégée ou au dossier confidentiel. Pour tous, direction comprise : l'état sort de l'établissement.
pub(crate) async fn dossiers_a_part(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, EntDbError> {
    let caches: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.id = ANY($2) AND ent_eleve_confidentiel($1, e.id)
             UNION
             SELECT e.id FROM ent_eleve e
               JOIN ent_adresse_protegee a ON a.etablissement_id = e.etablissement_id
               JOIN ent_personne pp ON pp.etablissement_id = a.etablissement_id AND pp.id = a.personne_id
              WHERE e.etablissement_id = $1 AND e.id = ANY($2) AND (pp.eleve_id = e.id OR EXISTS (
                    SELECT 1 FROM ent_eleve_lien l WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
                       AND (l.personne_id = a.personne_id OR EXISTS (
                            SELECT 1 FROM ent_foyer_membre m WHERE m.etablissement_id = l.etablissement_id
                               AND m.foyer_id = l.foyer_id AND m.personne_id = a.personne_id AND m.au IS NULL)))
                 OR EXISTS (SELECT 1 FROM ent_eleve_residence r
                              JOIN ent_foyer_membre m ON m.etablissement_id = r.etablissement_id AND m.foyer_id = r.foyer_id
                             WHERE r.etablissement_id = e.etablissement_id AND r.eleve_id = e.id AND r.au IS NULL
                               AND m.personne_id = a.personne_id AND m.au IS NULL)
                 OR EXISTS (SELECT 1 FROM ent_personne pe
                              JOIN ent_foyer_membre me ON me.etablissement_id = pe.etablissement_id AND me.personne_id = pe.id
                               AND me.au IS NULL
                              JOIN ent_foyer_membre m ON m.etablissement_id = me.etablissement_id AND m.foyer_id = me.foyer_id
                             WHERE pe.etablissement_id = e.etablissement_id AND pe.eleve_id = e.id
                               AND m.personne_id = a.personne_id AND m.au IS NULL))",
        )
        .bind(etab)
        .bind(ids)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    Ok(caches.into_iter().collect())
}

/// Adresses de résidence de chaque élève au jour `jour`.
pub(crate) async fn adresses_a_la_date(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    ids: &[Uuid],
    jour: NaiveDate,
) -> Result<HashMap<Uuid, Vec<Adresse>>, EntDbError> {
    // Résidence : celle déclarée pour l'élève à la date (principale, ou les deux en alternance) ; à défaut son foyer ;
    // à défaut ceux de ses liens. La domiciliation l'emporte sur le lieu de vie (R-A5). Une résidence déclarée sans
    // adresse reste « sans commune » : on n'écrit pas l'enfant dans la commune d'un autre foyer.
    let adresses: Vec<Adresse> = sqlx::query_as(
            "SELECT DISTINCT ON (f.eleve_id, f.foyer_id)
                    f.eleve_id, f.rang, a.commune_cog AS cog, a.numero, a.indice_repetition, a.voie, a.complement_1,
                    a.complement_2, a.code_postal, a.commune_libelle, a.lignes_libres
               FROM (SELECT r.eleve_id, r.foyer_id, -1 AS rang FROM ent_eleve_residence r
                      WHERE r.etablissement_id = $1 AND r.eleve_id = ANY($2) AND r.mode IN ('principale', 'alternee')
                        AND r.du <= $3 AND (r.au IS NULL OR r.au >= $3)
                     UNION
                     SELECT p.eleve_id, m.foyer_id, 0 AS rang FROM ent_personne p
                       JOIN ent_foyer_membre m ON m.etablissement_id = p.etablissement_id AND m.personne_id = p.id
                        AND m.du <= $3 AND (m.au IS NULL OR m.au >= $3)
                      WHERE p.etablissement_id = $1 AND p.eleve_id = ANY($2) AND p.fusionnee_dans IS NULL
                     UNION
                     SELECT l.eleve_id, l.foyer_id, 1 FROM ent_eleve_lien l
                      WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2) AND l.foyer_id IS NOT NULL
                        AND l.autorite_parentale AND l.suspendu_le IS NULL AND (l.date_fin IS NULL OR l.date_fin >= $3)) f
               LEFT JOIN ent_foyer_adresse fa ON fa.etablissement_id = $1 AND fa.foyer_id = f.foyer_id
                AND fa.du <= $3 AND (fa.au IS NULL OR fa.au >= $3)
               LEFT JOIN ent_adresse a ON a.etablissement_id = fa.etablissement_id AND a.id = fa.adresse_id
              WHERE a.id IS NOT NULL OR f.rang = -1
              ORDER BY f.eleve_id, f.foyer_id, f.rang, (fa.usage = 'domiciliation') DESC, fa.du DESC",
        )
        .bind(etab)
        .bind(ids)
        .bind(jour)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    let mut par_eleve: HashMap<Uuid, Vec<Adresse>> = HashMap::new();
    for a in adresses {
        par_eleve.entry(a.eleve_id).or_default().push(a);
    }

    Ok(par_eleve)
}

/// Une adresse par commune, de la meilleure source connue.
pub(crate) fn communes_de(mut ads: Vec<Adresse>) -> Vec<Adresse> {
    if let Some(meilleur) = ads.iter().map(|a| a.rang).min() {
        ads.retain(|a| a.rang == meilleur);
    }
    let mut deja = HashSet::new();
    ads.retain(|a| a.cog.as_ref().is_some_and(|c| deja.insert(c.clone())));
    ads
}

impl PgEnt {
    /// La liste demandée à l'écran : chaque lecture laisse une trace, comme tout export nominatif d'élèves.
    pub async fn mairie_liste_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nature: &str,
        periode: NaiveDate,
    ) -> Result<ListeMairieDto, EntDbError> {
        let l = self
            .mairie_liste(etab, actor, role, nature, periode)
            .await?;
        let nb: usize = l.communes.iter().map(|c| c.enfants.len()).sum();
        let libelle = format!(
            "Liste des élèves pour les mairies ({nature}, {}, {nb} lignes)",
            l.periode
        );
        self.tracer_consultation(etab, actor, role, None, "liste_mairie", &libelle, false)
            .await?;
        Ok(l)
    }

    /// La liste d'une nature : `periode` est la date d'arrêt (rentrée) ou un jour du mois (mutations).
    async fn mairie_liste(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nature: &str,
        periode: NaiveDate,
    ) -> Result<ListeMairieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ElevesExporter)
            .await?;
        if !NATURES.contains(&nature) {
            return Err(refus("liste de rentrée ou mutations du mois"));
        }
        let mutations = nature == "mutations";
        let (debut, fin) = if mutations {
            mois_de(periode)
        } else {
            (periode, periode)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;

        // Au dernier jour du mois : l'écran renvoie le premier, qui peut précéder la rentrée.
        let rentree: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin \
              ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(fin)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Les arrivées du mois de la rentrée déjà portées par la liste de rentrée ne sont pas des mutations.
        let arret: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(periode) FROM ent_mairie_envoi WHERE etablissement_id = $1 AND nature = 'rentree' AND periode BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let depuis = arret
            .or(rentree.filter(|r| *r >= debut && *r <= fin))
            .and_then(|d| d.checked_add_days(Days::new(1)))
            .unwrap_or(debut);

        let eleves: Vec<Eleve> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.date_naissance, i.lieu, e.date_entree, e.date_sortie
               FROM ent_eleve e
               LEFT JOIN LATERAL (
                    SELECT COALESCE(naissance_commune, naissance_lieu_etranger) AS lieu FROM ent_eleve_identite
                     WHERE etablissement_id = e.etablissement_id AND eleve_id = e.id AND remplacee_par IS NULL
                       AND effet_du <= $3
                     ORDER BY effet_du DESC LIMIT 1) i ON TRUE
              WHERE e.etablissement_id = $1 AND e.status IN ('actif', 'sorti') AND e.fusionne_dans IS NULL
                AND (e.status = 'actif' OR e.date_sortie IS NOT NULL)
                AND CASE WHEN $4 THEN
                        (e.date_entree BETWEEN $2 AND $3) OR (e.date_sortie BETWEEN $5 AND $3)
                    ELSE
                        (e.date_entree IS NULL OR e.date_entree <= $3) AND (e.date_sortie IS NULL OR e.date_sortie >= $3)
                    END
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(depuis)
        .bind(fin)
        .bind(mutations)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;

        let ids: Vec<Uuid> = eleves.iter().map(|e| e.id).collect();
        let caches = dossiers_a_part(&mut tx, etab, &ids).await?;

        let mut par_eleve = adresses_a_la_date(&mut tx, etab, &ids, fin).await?;

        let responsables: Vec<(Uuid, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT l.eleve_id, p.nom, p.prenom, p.adresse FROM ent_eleve_lien l
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.fusionnee_dans IS NULL
              WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2) AND l.autorite_parentale
                AND l.suspendu_le IS NULL AND (l.date_fin IS NULL OR l.date_fin >= $3)
              ORDER BY p.nom, p.prenom",
        )
        .bind(etab)
        .bind(&ids)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut resp: HashMap<Uuid, Vec<ResponsableMairieDto>> = HashMap::new();
        for (e, nom, prenom, adresse) in responsables {
            resp.entry(e).or_default().push(ResponsableMairieDto {
                nom,
                prenom: prenom.unwrap_or_default(),
                adresse: adresse.unwrap_or_default(),
            });
        }

        let envois: Vec<(String, NaiveDate)> = sqlx::query_as(
            "SELECT commune_cog, max(envoye_le) FROM ent_mairie_envoi \
              WHERE etablissement_id = $1 AND nature = $2 AND periode = $3 GROUP BY commune_cog",
        )
        .bind(etab)
        .bind(nature)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let envois: HashMap<String, NaiveDate> = envois.into_iter().collect();
        tx.commit().await.map_err(db)?;

        let mut communes: BTreeMap<String, (String, Vec<EnfantMairieDto>)> = BTreeMap::new();
        let (mut sans_commune, mut sans_naissance, mut a_part) = (Vec::new(), Vec::new(), 0_i64);
        for e in eleves {
            let nom_complet = format!("{} {}", e.nom, e.prenom);
            let Some(naissance) = e.date_naissance else {
                if !caches.contains(&e.id) {
                    sans_naissance.push(nom_complet);
                } else {
                    a_part += 1;
                }
                continue;
            };
            let arrivee = mutations && e.date_entree.is_some_and(|d| d >= depuis && d <= fin);
            let depart = mutations && e.date_sortie.is_some_and(|d| d >= debut && d <= fin);
            let jour = match (depart, arrivee) {
                (true, _) => e.date_sortie.unwrap_or(fin),
                (false, true) => e.date_entree.unwrap_or(fin),
                _ => fin,
            };
            if !sous_obligation(naissance, jour, rentree) {
                continue;
            }
            if caches.contains(&e.id) {
                a_part += 1;
                continue;
            }
            let ads = communes_de(par_eleve.remove(&e.id).unwrap_or_default());
            if ads.is_empty() {
                sans_commune.push(nom_complet);
                continue;
            }
            for a in ads {
                // Une commune, une liste, même si son nom est écrit de plusieurs façons.
                let (libelle, enfants) = communes
                    .entry(a.cog.clone().unwrap_or_default())
                    .or_default();
                if libelle.is_empty() {
                    *libelle = a.commune_libelle.clone().unwrap_or_default();
                }
                enfants.push(EnfantMairieDto {
                    eleve_id: e.id,
                    nom: e.nom.clone(),
                    prenom: e.prenom.clone(),
                    date_naissance: naissance,
                    lieu_naissance: e.lieu.clone().unwrap_or_default(),
                    adresse: a.ligne(),
                    responsables: resp.get(&e.id).cloned().unwrap_or_default(),
                    mouvement: if depart {
                        Some("depart".to_string())
                    } else if arrivee {
                        Some("arrivee".to_string())
                    } else {
                        None
                    },
                    date_mouvement: (depart || arrivee).then_some(jour),
                });
            }
        }
        let echeance = if mutations {
            Some(fin)
        } else {
            rentree.and_then(|r| r.checked_add_days(Days::new(8)))
        };
        let mut communes: Vec<CommuneMairieDto> = communes
            .into_iter()
            .map(|(commune_cog, (commune, enfants))| CommuneMairieDto {
                envoye_le: envois.get(&commune_cog).copied(),
                commune_cog,
                commune,
                enfants,
            })
            .collect();
        communes.sort_by(|a, b| (&a.commune, &a.commune_cog).cmp(&(&b.commune, &b.commune_cog)));
        Ok(ListeMairieDto {
            nature: nature.to_string(),
            periode: debut,
            echeance,
            communes,
            sans_commune,
            sans_naissance,
            a_traiter_a_part: a_part,
        })
    }

    /// Note l'envoi d'une liste à une mairie ; le nombre d'enfants est recompté par le serveur.
    pub async fn mairie_noter_envoi_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EnvoiMairieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if b.envoye_le > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("la date d'envoi est passée ou du jour"));
        }
        let liste = self
            .mairie_liste(etab, actor, role, &b.nature, b.periode)
            .await?;
        let nb = liste
            .communes
            .iter()
            .find(|c| c.commune_cog == b.commune_cog)
            .map(|c| c.enfants.len())
            .ok_or_else(|| refus("cette commune n'a aucun enfant dans la liste"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_mairie_envoi (id, etablissement_id, nature, periode, commune_cog, nb_enfants, envoye_le, par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(&b.nature)
            .bind(liste.periode)
            .bind(&b.commune_cog)
            .bind(i32::try_from(nb).unwrap_or(i32::MAX))
            .bind(b.envoye_le)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).expect("date")
    }

    #[test]
    fn l_obligation_va_de_la_rentree_des_trois_ans_aux_seize_ans() {
        // Né en décembre 2023 : trois ans dans l'année civile 2026, soumis dès la rentrée 2026.
        assert!(sous_obligation(d(2023, 12, 31), d(2026, 9, 1), None));
        assert!(!sous_obligation(d(2024, 1, 1), d(2026, 9, 1), None));
        assert!(
            !sous_obligation(d(2023, 12, 31), d(2026, 6, 30), None),
            "année précédente"
        );
        assert!(sous_obligation(d(2010, 10, 2), d(2026, 10, 1), None));
        assert!(
            !sous_obligation(d(2010, 10, 1), d(2026, 10, 1), None),
            "seize ans révolus"
        );
        // Rentrée en août : les trois ans de l'année civile comptent dès ce jour, pas avant.
        let aout = Some(d(2026, 8, 17));
        assert!(sous_obligation(d(2023, 12, 31), d(2026, 8, 20), aout));
        assert!(!sous_obligation(d(2023, 12, 31), d(2026, 8, 16), aout));
    }

    #[test]
    fn le_mois_va_du_premier_au_dernier_jour() {
        assert_eq!(mois_de(d(2028, 2, 10)), (d(2028, 2, 1), d(2028, 2, 29)));
        assert_eq!(mois_de(d(2026, 12, 31)), (d(2026, 12, 1), d(2026, 12, 31)));
    }
}
