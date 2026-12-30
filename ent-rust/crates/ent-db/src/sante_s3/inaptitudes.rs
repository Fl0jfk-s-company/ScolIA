//! Socle 34 santé, lot S4 : inaptitudes à l'EPS (`34_SANTE.md` §10.8, §14.10 ; SAN-237, SAN-240 à SAN-246 ; R-S21 ;
//! CS-30 à CS-32 ; R312-2, R312-3, D312-4). Migration 6415.
//!
//! - **Incapacités fonctionnelles, jamais un diagnostic** : une inaptitude est totale ou partielle ; la partielle porte
//!   des incapacités d'une **liste fermée** (course, saut, natation…, modèle de 1989). Aucun texte libre.
//! - **Non rétroactive** (D312-4, CS-30) : la période passée d'un certificat est écartée, l'inaptitude s'applique à
//!   partir de sa remise ; un certificat entièrement périmé est refusé. **Validité ≤ fin d'année scolaire** (R312-2).
//! - **Au-delà de 3 mois**, l'avis du médecin scolaire est demandé automatiquement (R312-3, SAN-244) : une file pour le
//!   médecin du cercle, un avis donné une fois.
//! - **Modification = nouvelle inaptitude** : l'ancienne est levée (datée) et la nouvelle la remplace ; rien ne se
//!   réécrit ni ne se supprime. Pas de chevauchement.
//! - **Qui lit** : le cercle (tout) ; le professeur d'EPS de l'élève (nature, incapacités, dates, sans origine ni avis) ;
//!   la direction qui gère l'accompagnement (nature et dates, **sans les incapacités**). Chaque lecture est tracée.
//! - **Port vers 12, 21, 38** : `sante_inaptitude_statuts_au` rend « dispensé » (nature seule), sans motif ni
//!   incapacités. **Reprise** des dispenses « médicales » actives de Vie scolaire (inaptitude totale « à régulariser »).
//! - **Dispense ponctuelle** demandée par la famille (CS-32) : socle 12, jamais une inaptitude.

use chrono::Months;

use super::*;

pub const NATURES_INAPTITUDE: [&str; 2] = ["totale", "partielle"];
/// Incapacités fonctionnelles (liste fermée, jamais un nom de maladie, d'organe ou de médicament : R-S4).
pub const INCAPACITES: [&str; 12] = [
    "course",
    "saut",
    "lancer",
    "port_de_charge",
    "effort_prolonge",
    "effort_intense",
    "contact",
    "natation",
    "sport_collectif",
    "gymnastique",
    "station_debout_prolongee",
    "exposition_chaleur_froid",
];
/// Au-delà de cette durée, l'avis du médecin scolaire est demandé (R312-3).
pub const AVIS_MOIS: u32 = 3;
/// Un certificat remis il y a plus de sept jours n'est plus « remis à la date » : la non-rétroactivité (D312-4) ne
/// se contourne pas par une date de remise antidatée.
pub const REMISE_TOLERANCE_JOURS: i64 = 7;

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerInaptitude {
    pub eleve_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub incapacites: Vec<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Date de remise du certificat : aujourd'hui par défaut, jamais dans le futur.
    #[serde(default)]
    pub remise_le: Option<NaiveDate>,
    /// Inaptitude que celle-ci remplace (nouveau certificat) : elle est levée.
    #[serde(default)]
    pub remplace_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatInaptitude {
    pub inaptitude: InaptitudeVue,
    /// Le début demandé tombait avant la remise : la période passée est écartée (CS-30).
    pub periode_passee_ecartee: bool,
    /// Plus de trois mois : l'avis du médecin scolaire est demandé (R312-3).
    pub avis_demande: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InaptitudeVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prenom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classe: Option<String>,
    pub matiere: &'static str,
    pub nature: String,
    /// Absent pour la direction (organisation seulement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incapacites: Option<Vec<String>>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `a_venir`, `en_cours`, `terminee` ou `levee`.
    pub etat: &'static str,
    pub lecture: &'static str,
    // Cercle seulement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remise_le: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origine: Option<String>,
    /// Reprise d'une dispense de Vie scolaire, à régulariser par un certificat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a_regulariser: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avis_demande: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avis_donne: Option<bool>,
}

/// Dispense sans motif pour les consommateurs (12, 21, 38) : la nature, jamais les incapacités.
#[derive(Debug, Clone, Serialize)]
pub struct StatutInaptitude {
    pub eleve_id: Uuid,
    pub nature: String,
}

#[derive(sqlx::FromRow)]
struct Brut {
    id: Uuid,
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    nature: String,
    incapacites: Vec<String>,
    du: NaiveDate,
    au: NaiveDate,
    remise_le: NaiveDate,
    origine: String,
    avis_demande_le: Option<DateTime<Utc>>,
    avis_donne_le: Option<DateTime<Utc>>,
    levee_le: Option<NaiveDate>,
}

const COLONNES: &str =
    "i.id, i.eleve_id, e.nom, e.prenom, e.classe, i.nature, i.incapacites, i.du, i.au, i.remise_le,
    i.origine, i.avis_demande_le, i.avis_donne_le, i.levee_le";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Vue {
    Cercle,
    Professeur,
    Direction,
}

impl Vue {
    fn code(self) -> &'static str {
        match self {
            Self::Cercle => "cercle",
            Self::Professeur => "professeur",
            Self::Direction => "direction",
        }
    }
}

pub mod regles_inaptitude {
    use super::*;

    /// État au jour `j` : levée, terminée, à venir ou en cours.
    pub fn etat(
        du: NaiveDate,
        au: NaiveDate,
        levee_le: Option<NaiveDate>,
        j: NaiveDate,
    ) -> &'static str {
        if levee_le.is_some_and(|l| l <= j) {
            "levee"
        } else if au < j {
            "terminee"
        } else if du > j {
            "a_venir"
        } else {
            "en_cours"
        }
    }

    /// Plus de trois mois (R312-3) : l'avis du médecin scolaire est demandé.
    pub fn avis_requis(du: NaiveDate, au: NaiveDate) -> bool {
        du.checked_add_months(Months::new(AVIS_MOIS))
            .is_some_and(|limite| au > limite)
    }

    /// Non-rétroactivité (D312-4) : le début est ramené à la remise ; `None` si plus rien ne s'applique.
    pub fn debut_effectif(
        du: NaiveDate,
        au: NaiveDate,
        remise: NaiveDate,
    ) -> Option<(NaiveDate, bool)> {
        let d = du.max(remise);
        (d <= au).then_some((d, d != du))
    }
}

fn en_vue(b: Brut, v: Vue, j: NaiveDate) -> InaptitudeVue {
    let cercle = v == Vue::Cercle;
    InaptitudeVue {
        id: b.id,
        eleve_id: b.eleve_id,
        nom: Some(b.nom),
        prenom: Some(b.prenom),
        classe: b.classe,
        matiere: "eps",
        nature: b.nature,
        incapacites: (v != Vue::Direction).then_some(b.incapacites),
        du: b.du,
        au: b.au,
        etat: regles_inaptitude::etat(b.du, b.au, b.levee_le, j),
        lecture: v.code(),
        remise_le: cercle.then_some(b.remise_le),
        a_regulariser: cercle.then_some(b.origine == "reprise"),
        origine: cercle.then_some(b.origine),
        avis_demande: cercle.then_some(b.avis_demande_le.is_some()),
        avis_donne: cercle.then_some(b.avis_donne_le.is_some()),
    }
}

async fn reprendre_inaptitudes(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query_scalar::<_, i32>("SELECT ent_san_inaptitude_reprendre($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// Élèves, parmi `eleves`, dont une inaptitude à l'EPS s'applique au jour `j` : nature seule, sans motif.
pub(crate) async fn statuts_au(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    j: NaiveDate,
) -> Result<Vec<StatutInaptitude>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (i.eleve_id) i.eleve_id, i.nature FROM ent_san_inaptitude i
          WHERE i.etablissement_id = $1 AND i.eleve_id = ANY ($2) AND i.matiere = 'eps'
            AND i.du <= $3 AND i.au >= $3 AND (i.levee_le IS NULL OR i.levee_le > $3)
          ORDER BY i.eleve_id, (i.nature = 'totale') DESC",
    )
    .bind(etab)
    .bind(eleves)
    .bind(j)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(eleve_id, nature)| StatutInaptitude { eleve_id, nature })
        .collect())
}

/// Le professeur enseigne l'EPS à cet élève (service de l'année × affectation de l'élève) au jour `j`.
async fn professeur_eps_de(
    conn: &mut PgConnection,
    etab: Uuid,
    prof: Uuid,
    eleve: Uuid,
    j: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM ent_service_enseignement s
              JOIN ent_annee_scolaire a ON a.id = s.annee_id AND $4 BETWEEN a.date_debut AND a.date_fin
              LEFT JOIN ent_matiere m ON m.id = s.matiere_id
              JOIN ent_affectation af ON af.etablissement_id = s.etablissement_id AND af.annee_id = s.annee_id
                   AND af.eleve_id = $3 AND af.date_debut <= $4 AND (af.date_fin IS NULL OR af.date_fin >= $4)
                   AND ((s.classe_id IS NOT NULL AND af.classe_id = s.classe_id)
                        OR (s.groupe_id IS NOT NULL AND af.groupe_id = s.groupe_id))
             WHERE s.etablissement_id = $1 AND s.prof_user_id = $2
               AND (upper(COALESCE(m.code, '')) = 'EPS' OR lower(btrim(s.matiere_libelle)) LIKE 'eps%'
                    OR lower(btrim(COALESCE(m.libelle, s.matiere_libelle))) LIKE 'éducation physique%'))",
    )
    .bind(etab)
    .bind(prof)
    .bind(eleve)
    .bind(j)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Trace d'une écriture déjà validée : un échec est journalisé sans masquer le succès (un réessai du client
    /// créerait un doublon) ; les lectures, elles, restent fermées sur échec de la trace (R-S8).
    async fn tracer_ecriture(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) {
        if let Err(e) = self
            .tracer_acces_sante(etab, acteur, role, Some(eleve), "consignes")
            .await
        {
            tracing::warn!(%etab, "inaptitude : trace d'écriture non posée ({e})");
        }
    }

    /// Qui lit les inaptitudes de cet élève, et comment.
    async fn s4_vue_eleve(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        j: NaiveDate,
    ) -> Result<Vue, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !r.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        if self
            .s3_soignant(conn, etab, acteur, role, &SOIGNANTS)
            .await?
        {
            return Ok(Vue::Cercle);
        }
        if professeur_eps_de(conn, etab, acteur, eleve, j).await? {
            return Ok(Vue::Professeur);
        }
        if r == Role::Direction {
            let autorises = self
                .eleves_autorises_conn(
                    conn,
                    etab,
                    acteur,
                    role,
                    ent_auth::Action::AccompagnementGerer,
                )
                .await?;
            let visible = match &autorises {
                Some(ens) => ens.contains(&eleve),
                None => true,
            };
            if visible {
                let profil = self.profil_champs_conn(conn, etab, acteur, role).await?;
                if !self
                    .proteges_caches_conn(conn, etab, role, &profil, &[eleve])
                    .await?
                    .contains(&eleve)
                {
                    return Ok(Vue::Direction);
                }
            }
        }
        Err(EntDbError::Forbidden)
    }

    /// Enregistrer une inaptitude d'après un certificat, ou en remplacer une (SAN-240, SAN-245).
    pub async fn sante_inaptitude_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        e: EnregistrerInaptitude,
    ) -> Result<ResultatInaptitude, EntDbError> {
        if !NATURES_INAPTITUDE.contains(&e.nature.as_str()) {
            return Err(invalide("Nature : totale ou partielle."));
        }
        let mut incapacites: Vec<String> = e.incapacites.clone();
        incapacites.sort();
        incapacites.dedup();
        if incapacites
            .iter()
            .any(|c| !INCAPACITES.contains(&c.as_str()))
        {
            return Err(invalide("Incapacité inconnue : choisissez dans la liste."));
        }
        if (e.nature == "partielle") == incapacites.is_empty() {
            return Err(invalide("Une inaptitude partielle nomme au moins une incapacité ; une totale n'en nomme aucune."));
        }
        if e.au < e.du {
            return Err(invalide("La fin ne précède pas le début."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        let remise = e.remise_le.unwrap_or(j);
        if remise > j || remise < j - Duration::days(REMISE_TOLERANCE_JOURS) {
            return Err(invalide(
                "La remise du certificat date d'aujourd'hui, ou de sept jours au plus.",
            ));
        }
        // Une saisie à la fois par élève : pas de chevauchement par deux écritures simultanées.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("san-inaptitude:{etab}:{}", e.eleve_id))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (du, ecartee) = regles_inaptitude::debut_effectif(e.du, e.au, remise)
            .ok_or(conflit(
            "Ce certificat est périmé : rien ne s'applique à partir de sa remise (non rétroactif).",
        ))?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(e.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        // Validité : l'année scolaire qui contient le début ; jamais au-delà de sa fin (R312-2).
        let fin_annee: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin
              ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(du)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let fin_annee = fin_annee.ok_or(conflit(
            "Aucune année scolaire ne couvre le début de cette inaptitude.",
        ))?;
        if e.au > fin_annee {
            return Err(invalide(
                "Une inaptitude ne dépasse pas la fin de l'année scolaire.",
            ));
        }
        reprendre_inaptitudes(&mut tx, etab).await?;
        if let Some(r) = e.remplace_id {
            let ancienne: Option<(Uuid, Option<NaiveDate>, NaiveDate)> = sqlx::query_as(
                "SELECT eleve_id, levee_le, au FROM ent_san_inaptitude WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(r)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match ancienne {
                Some((eleve, None, au)) if eleve == e.eleve_id => {
                    if au < j {
                        return Err(conflit("Cette inaptitude est terminée : saisissez le nouveau certificat sans remplacement."));
                    }
                }
                Some((eleve, Some(_), _)) if eleve == e.eleve_id => {
                    return Err(conflit("Cette inaptitude est déjà levée."))
                }
                _ => return Err(introuvable()),
            }
            sqlx::query("UPDATE ent_san_inaptitude SET levee_le = $3, levee_par = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(r)
                .bind(j)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        // Pas de chevauchement avec une inaptitude non levée (la remplacée vient d'être levée à aujourd'hui).
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_inaptitude
                             WHERE etablissement_id = $1 AND eleve_id = $2 AND matiere = 'eps'
                               AND du <= $4 AND au >= $3 AND (levee_le IS NULL OR levee_le > $3))",
        )
        .bind(etab)
        .bind(e.eleve_id)
        .bind(du)
        .bind(e.au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(conflit("Une inaptitude couvre déjà cette période : remplacez-la par le nouveau certificat."));
        }
        // Une chaîne de certificats qui se remplacent compte pour sa durée continue (R312-3, pas d'évitement par
        // tranches de moins de trois mois).
        let debut_chaine: NaiveDate = match e.remplace_id {
            Some(r) => sqlx::query_scalar(
                "WITH RECURSIVE c AS (
                    SELECT id, remplace_id, du FROM ent_san_inaptitude WHERE etablissement_id = $1 AND id = $2
                    UNION ALL
                    SELECT i.id, i.remplace_id, i.du FROM ent_san_inaptitude i JOIN c ON i.id = c.remplace_id
                     WHERE i.etablissement_id = $1)
                 SELECT min(du) FROM c",
            )
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            None => du,
        };
        let avis = regles_inaptitude::avis_requis(debut_chaine.min(du), e.au);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_inaptitude (id, etablissement_id, eleve_id, matiere, nature, incapacites, du, au,
                                             remise_le, origine, remplace_id, saisie_par, avis_demande_le)
             VALUES ($1, $2, $3, 'eps', $4, $5, $6, $7, $8, 'certificat', $9, $10, CASE WHEN $11 THEN now() END)",
        )
        .bind(id)
        .bind(etab)
        .bind(e.eleve_id)
        .bind(&e.nature)
        .bind(&incapacites)
        .bind(du)
        .bind(e.au)
        .bind(remise)
        .bind(e.remplace_id)
        .bind(acteur)
        .bind(avis)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let type_name = if e.remplace_id.is_some() {
            types::INAPTITUDE_MODIFIEE
        } else {
            types::INAPTITUDE_ENREGISTREE
        };
        evenement(&mut tx, etab, type_name, id, e.eleve_id,
                  serde_json::json!({ "id": id, "nature": e.nature, "du": du.to_string(), "au": e.au.to_string() }),
                  Some(acteur)).await?;
        if avis {
            evenement(
                &mut tx,
                etab,
                types::AVIS_DEMANDE,
                id,
                e.eleve_id,
                serde_json::json!({ "id": id }),
                Some(acteur),
            )
            .await?;
        }
        let brut: Brut = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_san_inaptitude i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id
              AND e.id = i.eleve_id WHERE i.etablissement_id = $1 AND i.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_ecriture(etab, acteur, role, e.eleve_id).await;
        Ok(ResultatInaptitude {
            inaptitude: en_vue(brut, Vue::Cercle, j),
            periode_passee_ecartee: ecartee,
            avis_demande: avis,
        })
    }

    /// Lever une inaptitude (SAN-245) : effective dès aujourd'hui, datée, une fois.
    pub async fn sante_inaptitude_lever_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<InaptitudeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        let ligne: Option<(Uuid, Option<NaiveDate>, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, levee_le, au FROM ent_san_inaptitude WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, levee, au) = ligne.ok_or_else(introuvable)?;
        if levee.is_some() || au < j {
            return Err(conflit("Cette inaptitude est déjà levée ou terminée."));
        }
        sqlx::query("UPDATE ent_san_inaptitude SET levee_le = $3, levee_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(j)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::INAPTITUDE_MODIFIEE,
            id,
            eleve,
            serde_json::json!({ "id": id, "levee": true }),
            Some(acteur),
        )
        .await?;
        let brut = brut_de(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_ecriture(etab, acteur, role, eleve).await;
        Ok(en_vue(brut, Vue::Cercle, j))
    }

    /// Inaptitudes d'un élève (SAN-242) : le cercle (tout), le professeur d'EPS de l'élève (celles qui s'appliquent ou
    /// s'appliqueront), la direction (nature et dates). Tracé avant d'être servi.
    pub async fn sante_inaptitudes_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<InaptitudeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        let j = jour(&mut tx, etab).await?;
        let v = self
            .s4_vue_eleve(&mut tx, etab, acteur, role, eleve_id, j)
            .await?;
        if v == Vue::Cercle {
            reprendre_inaptitudes(&mut tx, etab).await?;
        }
        // Hors cercle : ni les terminées ni les levées (le professeur ne lit que ce qui l'organise).
        let filtre = if v == Vue::Cercle {
            ""
        } else {
            " AND i.au >= $3 AND (i.levee_le IS NULL OR i.levee_le > $3)"
        };
        let l: Vec<Brut> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_san_inaptitude i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id
              AND e.id = i.eleve_id WHERE i.etablissement_id = $1 AND i.eleve_id = $2{filtre} ORDER BY i.du, i.cree_le"))
            .bind(etab)
            .bind(eleve_id)
            .bind(j)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(
            etab,
            acteur,
            role,
            Some(eleve_id),
            if v == Vue::Direction {
                "pai_organisation"
            } else {
                "consignes"
            },
        )
        .await?;
        Ok(l.into_iter().map(|b| en_vue(b, v, j)).collect())
    }

    /// Liste des inaptitudes de l'année scolaire en cours (SAN-246) : le cercle (tout) ou la direction (ses élèves,
    /// nature et dates) ; les inaptitudes levées n'y figurent pas.
    pub async fn sante_inaptitudes_annee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<InaptitudeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = jour(&mut tx, etab).await?;
        let (cercle, autorises) = self.s3b_lecteur(&mut tx, etab, acteur, role, false).await?;
        if cercle {
            reprendre_inaptitudes(&mut tx, etab).await?;
        }
        let l: Vec<Brut> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_san_inaptitude i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id
              AND e.id = i.eleve_id
             WHERE i.etablissement_id = $1 AND (i.levee_le IS NULL OR i.levee_le > $2){}
               AND EXISTS (SELECT 1 FROM ent_annee_scolaire a WHERE a.etablissement_id = i.etablissement_id
                            AND $2 BETWEEN a.date_debut AND a.date_fin AND i.au >= a.date_debut AND i.du <= a.date_fin)
             ORDER BY e.nom, e.prenom, i.du", if cercle { "" } else { " AND i.au >= $2" }))
            .bind(etab)
            .bind(j)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let l = self
            .s3b_filtrer(&mut tx, etab, acteur, role, cercle, &autorises, l, |b| {
                b.eleve_id
            })
            .await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(
            etab,
            acteur,
            role,
            None,
            if cercle {
                "consignes"
            } else {
                "pai_organisation"
            },
        )
        .await?;
        let v = if cercle { Vue::Cercle } else { Vue::Direction };
        Ok(l.into_iter().map(|b| en_vue(b, v, j)).collect())
    }

    /// File du médecin : inaptitudes de plus de trois mois dont l'avis n'est pas donné (SAN-237, SAN-244).
    pub async fn sante_inaptitudes_avis_a_donner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<InaptitudeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        if !self
            .s3_soignant(&mut tx, etab, acteur, role, &["medecin"])
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        reprendre_inaptitudes(&mut tx, etab).await?;
        let l: Vec<Brut> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_san_inaptitude i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id
              AND e.id = i.eleve_id
             WHERE i.etablissement_id = $1 AND i.avis_demande_le IS NOT NULL AND i.avis_donne_le IS NULL
               AND i.au >= $2 AND (i.levee_le IS NULL OR i.levee_le > $2) ORDER BY i.avis_demande_le"))
            .bind(etab)
            .bind(j)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "consignes")
            .await?;
        Ok(l.into_iter().map(|b| en_vue(b, Vue::Cercle, j)).collect())
    }

    /// Avis du médecin sur une inaptitude de plus de trois mois : donné une fois.
    pub async fn sante_inaptitude_avis_donner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<InaptitudeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        if !self
            .s3_soignant(&mut tx, etab, acteur, role, &["medecin"])
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_san_inaptitude WHERE etablissement_id = $1 AND id = $2 AND avis_demande_le IS NOT NULL
               AND avis_donne_le IS NULL AND levee_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(conflit("Aucun avis à donner pour cette inaptitude."))?;
        sqlx::query(
            "UPDATE ent_san_inaptitude SET avis_donne_le = now(), avis_donne_par = $3
                      WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::AVIS_DONNE,
            id,
            eleve,
            serde_json::json!({ "id": id }),
            Some(acteur),
        )
        .await?;
        let brut = brut_de(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_ecriture(etab, acteur, role, eleve).await;
        Ok(en_vue(brut, Vue::Cercle, j))
    }

    /// Port vers 12 (appel), 21 (notes) et 38 : élèves « dispensés d'EPS » au jour `j`, sans motif ni incapacités.
    /// L'appelant (socle consommateur) a déjà contrôlé le droit de lire ces élèves ; niveau N-1 exigé.
    pub async fn sante_inaptitude_statuts_au(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
        j: NaiveDate,
    ) -> Result<Vec<StatutInaptitude>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        reprendre_inaptitudes(&mut tx, etab).await?;
        let l = statuts_au(&mut tx, etab, eleves, j).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}

async fn brut_de(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Brut, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES} FROM ent_san_inaptitude i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id
          AND e.id = i.eleve_id WHERE i.etablissement_id = $1 AND i.id = $2"))
        .bind(etab)
        .bind(id)
        .fetch_one(conn)
        .await
        .map_err(db)
}

#[cfg(test)]
mod tests {
    use super::regles_inaptitude::*;
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn non_retroactive() {
        // CS-30 : certificat d'un an daté de septembre, remis en mars : à partir de la remise.
        assert_eq!(
            debut_effectif(d("2026-09-01"), d("2027-06-30"), d("2027-03-10")),
            Some((d("2027-03-10"), true))
        );
        assert_eq!(
            debut_effectif(d("2027-03-10"), d("2027-06-30"), d("2027-03-10")),
            Some((d("2027-03-10"), false))
        );
        assert_eq!(
            debut_effectif(d("2027-04-01"), d("2027-06-30"), d("2027-03-10")),
            Some((d("2027-04-01"), false))
        );
        assert_eq!(
            debut_effectif(d("2026-09-01"), d("2027-01-31"), d("2027-03-10")),
            None
        );
    }

    #[test]
    fn avis_au_dela_de_trois_mois() {
        assert!(!avis_requis(d("2026-09-01"), d("2026-12-01")));
        assert!(avis_requis(d("2026-09-01"), d("2026-12-02")));
        // CS-31 : quatre mois.
        assert!(avis_requis(d("2026-09-01"), d("2027-01-01")));
    }

    #[test]
    fn etats() {
        assert_eq!(
            etat(d("2026-10-01"), d("2026-12-01"), None, d("2026-11-01")),
            "en_cours"
        );
        assert_eq!(
            etat(d("2026-10-01"), d("2026-12-01"), None, d("2026-09-01")),
            "a_venir"
        );
        assert_eq!(
            etat(d("2026-10-01"), d("2026-12-01"), None, d("2026-12-02")),
            "terminee"
        );
        assert_eq!(
            etat(
                d("2026-10-01"),
                d("2026-12-01"),
                Some(d("2026-11-01")),
                d("2026-11-01")
            ),
            "levee"
        );
    }

    #[test]
    fn incapacites_sans_maladie() {
        for c in INCAPACITES {
            assert!(
                crate::sante_s2c::lint::mot_medical(&c.replace('_', " ")).is_none(),
                "{c}"
            );
        }
    }
}
