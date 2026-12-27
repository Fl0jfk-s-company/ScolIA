//! Socle 44, lots RM10 (pilotage, déclaration CFC) et RM12 (conservation, droit d'accès, journal des consultations),
//! migration 7494 (conception 44 §15.3, §21.3, RSM-237, RSM-244, RSM-248, RSM-249).
//!
//! - **Droits** : indicateurs et CFC = gérer (`agenda.lieux.gerer`) ; compléter sa déclaration = tout le personnel ;
//!   données d'une autre personne et journal = `droits.traiter` ; ses propres données = soi ; purge =
//!   `conservation.lots.valider` (aucune destruction sans geste humain, R-RG2).
//! - La déclaration CFC ne porte ni élève ni enseignant : des références d'œuvres et des quantités.
//! - La purge respecte les gels (`cons_gel`, gel disciplinaire de l'élève). Elle ne touche ni les demandes
//!   d'intervention (suivi en ajout seul), ni le registre de sécurité, ni la reprographie (socle N1).

use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::materiel_pilotage::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{interdit, texte, texte_opt, tx};

/// Jours laissés pour compléter la déclaration après la fin de la période.
const COMPLEMENT_JOURS: u64 = 14;

/// Condition « non gelé » d'une ligne `x` qui porte `eleve_id` et `user_id`.
const NON_GELE: &str = "NOT EXISTS (SELECT 1 FROM cons_gel g WHERE g.etablissement_id = x.etablissement_id AND g.leve_le IS NULL
        AND g.objet_id IN (x.id, x.eleve_id, x.user_id,
            (SELECT pe.id FROM ent_personne pe WHERE pe.etablissement_id = x.etablissement_id AND pe.user_id = x.user_id LIMIT 1)))
    AND (x.eleve_id IS NULL OR NOT public.ent_dis_eleve_gele(x.etablissement_id, x.eleve_id))";

/// Cellule CSV : séparateur et guillemets échappés, formules de tableur neutralisées.
pub fn cellule(v: &str) -> String {
    let v = v.replace(['\r', '\n'], " ");
    let v = if v.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{v}")
    } else {
        v
    };
    if v.contains([';', '"']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v
    }
}

fn saisie(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

/// Note une consultation sensible dans la transaction de la lecture (avant qu'elle soit servie).
pub(crate) async fn materiel_pilotage_tracer(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    objet: &str,
    sujet: Option<Uuid>,
    detail: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_materiel_pilotage_consultation (id, etablissement_id, par_user_id, objet, sujet_id, detail) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(objet)
        .bind(sujet)
        .bind(detail)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

async fn annee_courante(c: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let l: Option<(NaiveDate, NaiveDate)> =
        sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante")
            .bind(etab)
            .fetch_optional(c)
            .await
            .map_err(db)?;
    Ok(l.unwrap_or((jour.checked_sub_months(Months::new(12)).unwrap_or(jour), jour)))
}

async fn periode(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<CfcPeriodeDto, EntDbError> {
    let (id, du, au, effectif_declare): (Uuid, NaiveDate, NaiveDate, i32) = sqlx::query_as(
        "SELECT id, du, au, effectif_declare FROM ent_materiel_pilotage_cfc_periode WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(CfcPeriodeDto { id, du, au, effectif_declare })
}

/// Période ouverte à la saisie le jour donné.
async fn periode_ouverte(c: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> Result<Option<CfcPeriodeDto>, EntDbError> {
    let l: Option<(Uuid, NaiveDate, NaiveDate, i32)> = sqlx::query_as(
        "SELECT id, du, au, effectif_declare FROM ent_materiel_pilotage_cfc_periode
          WHERE etablissement_id = $1 AND du <= $2 AND au + $3::int >= $2 ORDER BY du DESC LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .bind(COMPLEMENT_JOURS as i32)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(l.map(|(id, du, au, effectif_declare)| CfcPeriodeDto { id, du, au, effectif_declare }))
}

type LigneOeuvre = (Option<Uuid>, String, String, Option<String>, Option<String>, i32, i64);

/// Œuvres d'une période : pré-remplies depuis les tirages imprimés, puis compléments saisis. `auteur_saisie` borne aux
/// demandes et aux lignes d'une seule personne.
async fn oeuvres(c: &mut PgConnection, etab: Uuid, p: &CfcPeriodeDto, auteur_saisie: Option<Uuid>) -> Result<Vec<CfcOeuvreDto>, EntDbError> {
    let l: Vec<LigneOeuvre> = sqlx::query_as(
        "SELECT NULL::uuid, o.genre, o.titre, o.auteur, o.editeur, o.pages_copiees, sum(r.exemplaires_total)::bigint
           FROM ent_dem_repro r
           JOIN ent_dem_demande d ON d.etablissement_id = r.etablissement_id AND d.id = r.demande_id
           JOIN ent_dem_repro_oeuvre o ON o.etablissement_id = r.etablissement_id AND o.demande_id = r.demande_id
          WHERE r.etablissement_id = $1 AND r.etat IN ('prete', 'retiree')
            AND ent_aujourdhui_etab($1, r.prete_le) BETWEEN $2 AND $3
            AND ($4::uuid IS NULL OR d.demandeur_personne_id IN
                 (SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $4))
          GROUP BY o.genre, o.titre, o.auteur, o.editeur, o.pages_copiees
         UNION ALL
         SELECT x.id, x.genre, x.titre, x.auteur, x.editeur, x.pages_copiees, x.exemplaires::bigint
           FROM ent_materiel_pilotage_cfc_ligne x
          WHERE x.etablissement_id = $1 AND x.periode_id = $5 AND ($4::uuid IS NULL OR x.saisie_par_user_id = $4)
          ORDER BY 3, 6",
    )
    .bind(etab)
    .bind(p.du)
    .bind(p.au)
    .bind(auteur_saisie)
    .bind(p.id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(ligne_id, genre, titre, auteur, editeur, pages_copiees, exemplaires)| CfcOeuvreDto {
            ligne_id,
            genre,
            titre,
            auteur,
            editeur,
            pages_copiees,
            exemplaires,
        })
        .collect())
}

impl PgEnt {
    async fn materiel_pilotage_droit(&self, a: &Acteur<'_>, action: Action) -> Result<bool, EntDbError> {
        self.a_action_etablissement(a.etablissement_id, a.user_id, a.role, action).await
    }

    // ───────────────────────── RM10 : indicateurs ─────────────────────────

    pub async fn materiel_pilotage_indicateurs(&self, a: &Acteur<'_>) -> Result<IndicateursDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        let mut t = tx(self, a).await?;
        let (debut, _) = annee_courante(&mut t, a.etablissement_id, jour).await?;
        let c: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
              (SELECT count(*) FROM ent_materiel_cles_remise r JOIN ent_materiel_pret p ON p.id = r.pret_id AND p.etablissement_id = r.etablissement_id
                WHERE r.etablissement_id = $1 AND p.retour_le IS NULL),
              (SELECT count(*) FROM ent_materiel_cles_remise r JOIN ent_materiel_pret p ON p.id = r.pret_id AND p.etablissement_id = r.etablissement_id
                WHERE r.etablissement_id = $1 AND p.retour_le IS NULL AND p.retour_prevu < $2),
              (SELECT count(*) FROM ent_materiel_cles_casier WHERE etablissement_id = $1 AND etat = 'actif'),
              (SELECT count(*) FROM ent_materiel_cles_attribution WHERE etablissement_id = $1 AND au IS NULL),
              (SELECT count(*) FROM ent_materiel_securite_controle WHERE etablissement_id = $1 AND actif AND prochaine_le < $2),
              (SELECT count(*) FROM ent_materiel_securite_prescription WHERE etablissement_id = $1 AND levee_le IS NULL AND echeance < $2),
              (SELECT count(*) FROM ent_materiel_securite_dgi WHERE etablissement_id = $1 AND clos_le IS NULL)",
        )
        .bind(a.etablissement_id)
        .bind(jour)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let demandes: Vec<(String, i64, i64, Option<f64>)> = sqlx::query_as(
            "SELECT i.urgence,
                count(*) FILTER (WHERE i.etat IN ('ouverte', 'en_cours')),
                count(*) FILTER (WHERE i.etat IN ('ouverte', 'en_cours') AND ent_aujourdhui_etab($1, i.cree_le)
                    + (CASE i.urgence WHEN 'haute' THEN 2 WHEN 'normale' THEN 10 ELSE 30 END) < $2),
                (avg(extract(epoch FROM (s.resolue_le - i.cree_le))) FILTER (WHERE s.resolue_le > now() - interval '365 days') / 86400)::float8
              FROM ent_materiel_intervention i
              LEFT JOIN LATERAL (SELECT max(x.cree_le) AS resolue_le FROM ent_materiel_intervention_suivi x
                    WHERE x.etablissement_id = i.etablissement_id AND x.intervention_id = i.id AND x.vers_etat = 'resolue') s ON true
             WHERE i.etablissement_id = $1
             GROUP BY i.urgence ORDER BY CASE i.urgence WHEN 'haute' THEN 0 WHEN 'normale' THEN 1 ELSE 2 END",
        )
        .bind(a.etablissement_id)
        .bind(jour)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let copies: Vec<(NaiveDate, String, bool, i64, i64)> = sqlx::query_as(
            "SELECT date_trunc('month', ent_aujourdhui_etab($1, r.prete_le))::date, s.libelle, r.couleur,
                    count(*)::bigint, sum(r.copies_total)::bigint
               FROM ent_dem_repro r JOIN ent_site s ON s.etablissement_id = r.etablissement_id AND s.id = r.site_id
              WHERE r.etablissement_id = $1 AND r.etat IN ('prete', 'retiree') AND ent_aujourdhui_etab($1, r.prete_le) >= $2
              GROUP BY 1, 2, 3 ORDER BY 1 DESC, 2, 3",
        )
        .bind(a.etablissement_id)
        .bind(debut)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(IndicateursDto {
            cles_dehors: c.0,
            cles_en_retard: c.1,
            casiers_actifs: c.2,
            casiers_occupes: c.3,
            controles_echus: c.4,
            prescriptions_echues: c.5,
            dangers_ouverts: c.6,
            demandes: demandes
                .into_iter()
                .map(|(urgence, ouvertes, en_depassement, jours_moyens_resolution)| IndicateurDemandesDto {
                    urgence,
                    ouvertes,
                    en_depassement,
                    jours_moyens_resolution,
                })
                .collect(),
            copies: copies
                .into_iter()
                .map(|(mois, site, couleur, demandes, copies)| IndicateurCopiesDto { mois, site, couleur, demandes, copies })
                .collect(),
        })
    }

    // ───────────────────────── RM10 : déclaration CFC ─────────────────────────

    pub async fn materiel_pilotage_cfc(&self, a: &Acteur<'_>) -> Result<CfcTableauDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        let mut t = tx(self, a).await?;
        let (debut, fin) = annee_courante(&mut t, a.etablissement_id, jour).await?;
        let tranche: Option<i16> =
            sqlx::query_scalar("SELECT tranche_pages FROM ent_materiel_pilotage_cfc_reglage WHERE etablissement_id = $1")
                .bind(a.etablissement_id)
                .fetch_optional(&mut *t)
                .await
                .map_err(db)?;
        let compteurs: Vec<(String, i64)> = sqlx::query_as(
            "SELECT COALESCE(cl.libelle, g.libelle), sum(o.pages_copiees)::bigint
               FROM ent_dem_repro r
               JOIN ent_dem_repro_cible c ON c.etablissement_id = r.etablissement_id AND c.demande_id = r.demande_id
               JOIN ent_dem_repro_oeuvre o ON o.etablissement_id = r.etablissement_id AND o.demande_id = r.demande_id
               LEFT JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = c.etablissement_id AND g.id = c.groupe_id
              WHERE r.etablissement_id = $1 AND r.etat IN ('prete', 'retiree')
                AND ent_aujourdhui_etab($1, r.prete_le) BETWEEN $2 AND $3
                AND (cl.id IS NOT NULL OR g.id IS NOT NULL)
              GROUP BY c.classe_id, c.groupe_id, cl.libelle, g.libelle ORDER BY 2 DESC, 1",
        )
        .bind(a.etablissement_id)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let sans_classe: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dem_repro r
               JOIN ent_dem_repro_oeuvre o ON o.etablissement_id = r.etablissement_id AND o.demande_id = r.demande_id
              WHERE r.etablissement_id = $1 AND r.etat IN ('prete', 'retiree')
                AND ent_aujourdhui_etab($1, r.prete_le) BETWEEN $2 AND $3
                AND NOT EXISTS (SELECT 1 FROM ent_dem_repro_cible c WHERE c.etablissement_id = r.etablissement_id
                      AND c.demande_id = r.demande_id AND (c.classe_id IS NOT NULL OR c.groupe_id IS NOT NULL))",
        )
        .bind(a.etablissement_id)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let periodes: Vec<(Uuid, NaiveDate, NaiveDate, i32)> = sqlx::query_as(
            "SELECT id, du, au, effectif_declare FROM ent_materiel_pilotage_cfc_periode WHERE etablissement_id = $1 ORDER BY du DESC LIMIT 20",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(CfcTableauDto {
            tranche_pages: tranche.unwrap_or(100),
            compteurs: compteurs
                .into_iter()
                .map(|(libelle, pages_par_eleve)| CfcCompteurDto { libelle, pages_par_eleve })
                .collect(),
            extraits_sans_classe: sans_classe,
            periodes: periodes
                .into_iter()
                .map(|(id, du, au, effectif_declare)| CfcPeriodeDto { id, du, au, effectif_declare })
                .collect(),
        })
    }

    pub async fn materiel_pilotage_cfc_reglage(&self, a: &Acteur<'_>, s: CfcReglageDto) -> Result<CfcReglageDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !matches!(s.tranche_pages, 100 | 180) {
            return Err(saisie("La tranche est de 100 ou 180 pages."));
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_pilotage_cfc_reglage (etablissement_id, tranche_pages, modifie_par_user_id) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET tranche_pages = excluded.tranche_pages,
                modifie_par_user_id = excluded.modifie_par_user_id, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.tranche_pages)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Active une période de quatre semaines (établissement tiré dans l'échantillon, CRM-45).
    pub async fn materiel_pilotage_cfc_periode_creer(&self, a: &Acteur<'_>, s: CfcPeriodeSaisieDto) -> Result<CfcPeriodeDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !(1..=20000).contains(&s.effectif_declare) {
            return Err(saisie("Le nombre d'élèves déclaré est invalide."));
        }
        let au = s.du.checked_add_days(Days::new(27)).ok_or(saisie("La date est invalide."))?;
        let mut t = tx(self, a).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('materiel_cfc:' || $1::text, 0))")
            .bind(a.etablissement_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_pilotage_cfc_periode WHERE etablissement_id = $1 AND du <= $3 AND au >= $2)",
        )
        .bind(a.etablissement_id)
        .bind(s.du)
        .bind(au)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(conflit());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_materiel_pilotage_cfc_periode (id, etablissement_id, du, au, effectif_declare, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(s.du)
            .bind(au)
            .bind(s.effectif_declare)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(CfcPeriodeDto { id, du: s.du, au, effectif_declare: s.effectif_declare })
    }

    /// Ce que la personne connectée a déclaré pour la période ouverte.
    pub async fn materiel_pilotage_cfc_mes_oeuvres(&self, a: &Acteur<'_>) -> Result<CfcMesOeuvresDto, EntDbError> {
        self.materiel_signaler(a).await?;
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        let mut t = tx(self, a).await?;
        let p = periode_ouverte(&mut t, a.etablissement_id, jour).await?;
        let l = match &p {
            Some(p) => oeuvres(&mut t, a.etablissement_id, p, Some(a.user_id)).await?,
            None => Vec::new(),
        };
        t.commit().await.map_err(db)?;
        Ok(CfcMesOeuvresDto { periode: p, oeuvres: l })
    }

    pub async fn materiel_pilotage_cfc_ligne_ajouter(&self, a: &Acteur<'_>, s: CfcLigneSaisieDto) -> Result<Uuid, EntDbError> {
        self.materiel_signaler(a).await?;
        if !matches!(s.genre.as_str(), "livre" | "revue") {
            return Err(saisie("Le genre de l'œuvre est « livre » ou « revue »."));
        }
        if !(1..=5000).contains(&s.pages_copiees) || !(1..=5000).contains(&s.exemplaires) {
            return Err(saisie("Le nombre de pages et d'exemplaires doit être compris entre 1 et 5000."));
        }
        let titre = texte(&s.titre, 200)?;
        let auteur = texte_opt(s.auteur.as_deref(), 120)?;
        let editeur = texte_opt(s.editeur.as_deref(), 120)?;
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        let mut t = tx(self, a).await?;
        let p = periode_ouverte(&mut t, a.etablissement_id, jour)
            .await?
            .ok_or(saisie("Aucune période de déclaration n'est ouverte."))?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_materiel_pilotage_cfc_ligne (id, etablissement_id, periode_id, saisie_par_user_id, genre, titre, auteur, editeur, pages_copiees, exemplaires) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(p.id)
            .bind(a.user_id)
            .bind(&s.genre)
            .bind(titre)
            .bind(auteur)
            .bind(editeur)
            .bind(s.pages_copiees)
            .bind(s.exemplaires)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire une ligne ajoutée par soi, tant que la période est ouverte.
    pub async fn materiel_pilotage_cfc_ligne_retirer(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.materiel_signaler(a).await?;
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        let mut t = tx(self, a).await?;
        let p = periode_ouverte(&mut t, a.etablissement_id, jour).await?.ok_or_else(introuvable)?;
        let n = sqlx::query("DELETE FROM ent_materiel_pilotage_cfc_ligne WHERE etablissement_id = $1 AND id = $2 AND periode_id = $3 AND saisie_par_user_id = $4")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(p.id)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Export de la déclaration : œuvres et quantités, ni enseignant ni élève. Format du CFC non vérifié [NV].
    pub async fn materiel_pilotage_cfc_export(&self, a: &Acteur<'_>, id: Uuid) -> Result<CfcExportDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let p = periode(&mut t, a.etablissement_id, id).await?;
        let l = oeuvres(&mut t, a.etablissement_id, &p, None).await?;
        t.commit().await.map_err(db)?;
        let mut csv = String::from("genre;titre;auteur;editeur;pages_par_exemplaire;exemplaires;pages_totales\n");
        for o in &l {
            csv.push_str(&format!(
                "{};{};{};{};{};{};{}\n",
                o.genre,
                cellule(&o.titre),
                cellule(o.auteur.as_deref().unwrap_or("")),
                cellule(o.editeur.as_deref().unwrap_or("")),
                o.pages_copiees,
                o.exemplaires,
                i64::from(o.pages_copiees) * o.exemplaires
            ));
        }
        Ok(CfcExportDto { nom_fichier: format!("declaration-cfc-{}.csv", p.du.format("%Y-%m-%d")), csv })
    }

    // ───────────────────────── RM12 : droit d'accès ─────────────────────────

    /// Ce que le socle 44 garde sur une personne (RSM-248). Sans `compte` ni `eleve` : soi-même. Pour autrui :
    /// `droits.traiter`, et la lecture est journalisée avant d'être servie.
    pub async fn materiel_pilotage_donnees(
        &self,
        a: &Acteur<'_>,
        compte: Option<Uuid>,
        eleve: Option<Uuid>,
    ) -> Result<DonneesPersonneDto, EntDbError> {
        if compte.is_some() && eleve.is_some() {
            return Err(saisie("Indiquez un compte ou un élève, pas les deux."));
        }
        let autrui = eleve.is_some() || compte.is_some_and(|c| c != a.user_id);
        if autrui && !self.materiel_pilotage_droit(a, Action::DroitsTraiter).await? {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let (compte, eleve) = if autrui {
            materiel_pilotage_tracer(&mut t, a, "donnees_personne", compte.or(eleve), None).await?;
            (compte, eleve)
        } else {
            let soi: Option<Option<Uuid>> =
                sqlx::query_scalar("SELECT eleve_id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 LIMIT 1")
                    .bind(a.etablissement_id)
                    .bind(a.user_id)
                    .fetch_optional(&mut *t)
                    .await
                    .map_err(db)?;
            (Some(a.user_id), soi.flatten())
        };
        let requetes: [(&str, &str); 5] = [
            (
                "Prêts de matériel et de clés",
                "SELECT concat_ws(' · ', b.etiquette, b.libelle, 'remis le ' || p.debut, 'à rendre le ' || p.retour_prevu,
                        'rendu le ' || p.retour_le, 'état au départ : ' || p.etat_depart, 'état au retour : ' || p.etat_retour)
                   FROM ent_materiel_pret p JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
                  WHERE p.etablissement_id = $1 AND (p.user_id = $2 OR p.eleve_id = $3) ORDER BY p.debut DESC LIMIT 1000",
            ),
            (
                "Casiers",
                "SELECT concat_ws(' · ', 'casier ' || k.numero, 'du ' || x.du, 'au ' || x.au, 'entrée : ' || x.constat_entree,
                        x.observation_entree, 'sortie : ' || x.constat_sortie, x.observation_sortie)
                   FROM ent_materiel_cles_attribution x JOIN ent_materiel_cles_casier k ON k.etablissement_id = x.etablissement_id AND k.id = x.casier_id
                  WHERE x.etablissement_id = $1 AND (x.user_id = $2 OR x.eleve_id = $3) ORDER BY x.du DESC LIMIT 1000",
            ),
            (
                "Demandes d'intervention",
                "SELECT concat_ws(' · ', ent_aujourdhui_etab($1, i.cree_le)::text, i.nature, i.etat, i.description)
                   FROM ent_materiel_intervention i
                  WHERE i.etablissement_id = $1 AND i.demandeur_user_id = $2 AND $3::uuid IS DISTINCT FROM i.id ORDER BY i.cree_le DESC LIMIT 1000",
            ),
            (
                "Réservations de matériel",
                "SELECT concat_ws(' · ', ent_aujourdhui_etab($1, r.debut)::text, b.etiquette, r.intitule, r.statut)
                   FROM ent_materiel_reservation r JOIN ent_materiel_bien b ON b.etablissement_id = r.etablissement_id AND b.id = r.bien_id
                  WHERE r.etablissement_id = $1 AND r.demandeur_user_id = $2 AND $3::uuid IS DISTINCT FROM r.id ORDER BY r.debut DESC LIMIT 1000",
            ),
            (
                "Pertes de clés déclarées",
                "SELECT concat_ws(' · ', ent_aujourdhui_etab($1, x.declaree_le)::text, b.etiquette, x.circonstances)
                   FROM ent_materiel_cles_perte x JOIN ent_materiel_bien b ON b.etablissement_id = x.etablissement_id AND b.id = x.bien_id
                  WHERE x.etablissement_id = $1 AND x.declaree_par = $2 AND $3::uuid IS DISTINCT FROM x.id ORDER BY x.declaree_le DESC LIMIT 1000",
            ),
        ];
        let mut sections = Vec::new();
        for (titre, sql) in requetes {
            let lignes: Vec<String> = sqlx::query_scalar(sql)
                .bind(a.etablissement_id)
                .bind(compte)
                .bind(eleve)
                .fetch_all(&mut *t)
                .await
                .map_err(db)?;
            sections.push(DonneesSectionDto { titre: titre.to_string(), lignes });
        }
        t.commit().await.map_err(db)?;
        Ok(DonneesPersonneDto { sections })
    }

    // ───────────────────────── RM12 : purge ─────────────────────────

    pub async fn materiel_pilotage_purge_apercu(&self, a: &Acteur<'_>) -> Result<PurgeDto, EntDbError> {
        if !(self.materiel_pilotage_droit(a, Action::ConservationLotsValider).await?
            || self.materiel_pilotage_droit(a, Action::DroitsTraiter).await?)
        {
            return Err(interdit());
        }
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        let limite = jour.checked_sub_months(Months::new(12)).ok_or(saisie("La date est invalide."))?;
        let mut t = tx(self, a).await?;
        let c: (i64, i64, i64) = sqlx::query_as(&format!(
            "SELECT (SELECT count(*) FROM ent_materiel_pret x WHERE x.etablissement_id = $1 AND x.retour_le < $2 AND {NON_GELE}),
              (SELECT count(*) FROM ent_materiel_cles_attribution x WHERE x.etablissement_id = $1 AND x.au < $2 AND {NON_GELE}),
              (SELECT count(*) FROM (SELECT r.id, r.etablissement_id, NULL::uuid AS eleve_id, r.demandeur_user_id AS user_id, r.fin
                    FROM ent_materiel_reservation r) x
                 WHERE x.etablissement_id = $1 AND ent_aujourdhui_etab($1, x.fin) < $2 AND {NON_GELE})"
        ))
        .bind(a.etablissement_id)
        .bind(limite)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(PurgeDto { prets: c.0, casiers: c.1, reservations: c.2 })
    }

    /// Détruit ce que l'aperçu annonce (un an après le solde). Refusée si le total a changé depuis l'aperçu.
    pub async fn materiel_pilotage_purger(&self, a: &Acteur<'_>, s: PurgeConfirmationDto) -> Result<PurgeDto, EntDbError> {
        if !self.materiel_pilotage_droit(a, Action::ConservationLotsValider).await? {
            return Err(interdit());
        }
        let jour = self.jour_etablissement(a.etablissement_id).await?;
        self.materiel_pilotage_purger_au(a, jour, s.total_attendu).await
    }

    /// Cœur de la purge, droit déjà vérifié par l'appelant.
    pub(crate) async fn materiel_pilotage_purger_au(
        &self,
        a: &Acteur<'_>,
        jour: NaiveDate,
        total_attendu: i64,
    ) -> Result<PurgeDto, EntDbError> {
        let limite = jour.checked_sub_months(Months::new(12)).ok_or(saisie("La date est invalide."))?;
        let mut t = tx(self, a).await?;
        let prets: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT x.id FROM ent_materiel_pret x WHERE x.etablissement_id = $1 AND x.retour_le < $2 AND {NON_GELE} FOR UPDATE"
        ))
        .bind(a.etablissement_id)
        .bind(limite)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for sql in [
            "UPDATE ent_materiel_cles_perte SET pret_id = NULL WHERE etablissement_id = $1 AND pret_id = ANY($2)",
            "DELETE FROM ent_materiel_cles_remise WHERE etablissement_id = $1 AND pret_id = ANY($2)",
            "DELETE FROM ent_materiel_pret WHERE etablissement_id = $1 AND id = ANY($2)",
        ] {
            sqlx::query(sql)
                .bind(a.etablissement_id)
                .bind(&prets)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        let casiers = sqlx::query(&format!(
            "DELETE FROM ent_materiel_cles_attribution x WHERE x.etablissement_id = $1 AND x.au < $2 AND {NON_GELE}"
        ))
        .bind(a.etablissement_id)
        .bind(limite)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected() as i64;
        let reservations = sqlx::query(&format!(
            "DELETE FROM ent_materiel_reservation y WHERE y.etablissement_id = $1 AND y.id IN (
                SELECT x.id FROM (SELECT r.id, r.etablissement_id, NULL::uuid AS eleve_id, r.demandeur_user_id AS user_id, r.fin
                      FROM ent_materiel_reservation r) x
                 WHERE x.etablissement_id = $1 AND ent_aujourdhui_etab($1, x.fin) < $2 AND {NON_GELE})"
        ))
        .bind(a.etablissement_id)
        .bind(limite)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected() as i64;
        let bilan = PurgeDto { prets: prets.len() as i64, casiers, reservations };
        if bilan.total() != total_attendu {
            // La transaction est abandonnée : rien n'est détruit.
            return Err(conflit());
        }
        let detail = format!("prêts {}, casiers {}, réservations {}", bilan.prets, bilan.casiers, bilan.reservations);
        materiel_pilotage_tracer(&mut t, a, "purge", None, Some(&detail)).await?;
        t.commit().await.map_err(db)?;
        Ok(bilan)
    }

    // ───────────────────────── RM12 : journal des consultations ─────────────────────────

    pub async fn materiel_pilotage_consultations(&self, a: &Acteur<'_>) -> Result<Vec<ConsultationDto>, EntDbError> {
        if !self.materiel_pilotage_droit(a, Action::DroitsTraiter).await? {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let l: Vec<(DateTime<Utc>, String, String, Option<String>)> = sqlx::query_as(
            "SELECT c.cree_le, COALESCE((SELECT btrim(COALESCE(p.prenom, '') || ' ' || p.nom) FROM ent_personne p
                    WHERE p.etablissement_id = c.etablissement_id AND p.user_id = c.par_user_id LIMIT 1), 'compte sans fiche'),
                    c.objet, c.detail
               FROM ent_materiel_pilotage_consultation c WHERE c.etablissement_id = $1 ORDER BY c.cree_le DESC LIMIT 200",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(quand, qui, objet, detail)| ConsultationDto { quand, qui, objet, detail })
            .collect())
    }
}
