//! Enseignements transversaux : programme par niveau, positionnement des intervenants classe par classe, validation.
//!
//! Tout le personnel lit le programme. La direction et l'administration créent les domaines et nomment les
//! responsables ; un responsable tient les séances de son domaine, positionne un collègue et décide. Chacun se
//! positionne selon la règle de la séance (libre, discipline enseignée, santé, ou association : responsable seul).

use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::transversaux::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations::refus;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

/// Programme d'éducation à la vie affective proposé à l'installation (modifiable ensuite) :
/// (niveau, numéro, thème, intervenant, qui, mixte).
type Modele = (
    &'static str,
    i16,
    &'static str,
    &'static str,
    &'static str,
    bool,
);

const COLLEGE: [Modele; 12] = [
    (
        "6e",
        1,
        "La puberté et les transformations du corps",
        "Professeurs de SVT",
        "discipline",
        true,
    ),
    (
        "6e",
        2,
        "Construire des relations (famille, amis, amour)",
        "Association",
        "association",
        false,
    ),
    (
        "6e",
        3,
        "Trouver sa place dans la société ; être libre et responsable",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "5e",
        1,
        "Le sexe biologique et l'orientation sexuelle",
        "Professeurs de SVT",
        "discipline",
        true,
    ),
    (
        "5e",
        2,
        "Choisir ses relations et comprendre ses préférences",
        "Psychologue ou infirmière",
        "sante",
        false,
    ),
    (
        "5e",
        3,
        "Vie privée et vie publique, liberté sur les réseaux sociaux",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "4e",
        1,
        "La sexualité, une réalité complexe (plaisir, amour, reproduction)",
        "Professeurs de SVT",
        "discipline",
        true,
    ),
    (
        "4e",
        2,
        "Compréhension critique des relations et santé sexuelle",
        "Association",
        "association",
        false,
    ),
    (
        "4e",
        3,
        "Représentations de la sexualité dans l'espace public et égalité",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "3e",
        1,
        "Liens entre bonheur, émotions et sexualité",
        "Professeurs de SVT",
        "discipline",
        true,
    ),
    (
        "3e",
        2,
        "Relations égalitaires ; repérer le danger et la vulnérabilité",
        "Psychologue ou infirmière",
        "sante",
        false,
    ),
    (
        "3e",
        3,
        "La sexualité dans la définition des droits humains",
        "Au choix des professeurs",
        "libre",
        true,
    ),
];

const LYCEE: [Modele; 9] = [
    (
        "2nde",
        1,
        "Image, estime et confiance en soi",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "2nde",
        2,
        "Reconnaître et comprendre ses émotions",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "2nde",
        3,
        "L'intimité à l'ère des réseaux sociaux",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "1ere",
        1,
        "Plaisir, excès et conduites à risques : faire des choix éclairés",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "1ere",
        2,
        "Savoir dire oui ou non : le consentement",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "1ere",
        3,
        "Accueillir la diversité",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "tle",
        1,
        "Comprendre les enjeux de la pornographie",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "tle",
        2,
        "Développer une relation saine",
        "Au choix des professeurs",
        "libre",
        true,
    ),
    (
        "tle",
        3,
        "Ma place dans le monde : oser être soi",
        "Au choix des professeurs",
        "libre",
        true,
    ),
];

/// Niveau du programme reconnu dans un code ou libellé de niveau ; les voies pro et le post-bac n'en ont pas.
fn niveau_programme(brut: &str) -> Option<&'static str> {
    let n = brut.trim().to_uppercase();
    if n.contains("BTS") || n.contains("CAP") || n.contains("PRO") {
        return None;
    }
    let debut = |p: &[&str]| p.iter().any(|x| n.starts_with(x));
    match () {
        () if debut(&["6"]) => Some("6e"),
        () if debut(&["5"]) => Some("5e"),
        () if debut(&["4"]) => Some("4e"),
        () if debut(&["3"]) => Some("3e"),
        () if debut(&["2", "SECONDE"]) => Some("2nde"),
        () if debut(&["1", "PREM"]) => Some("1ere"),
        () if debut(&["T"]) => Some("tle"),
        () => None,
    }
}

fn borne(s: &str, max: usize, quoi: &'static str) -> Result<String, EntDbError> {
    let s = s.trim();
    if s.chars().count() > max {
        return Err(refus(quoi));
    }
    Ok(s.to_string())
}

fn administre(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Admin | Role::Direction))
}

fn personnel(role: &str) -> Result<Role, EntDbError> {
    Role::parse(role)
        .filter(|r| r.is_staff())
        .ok_or(EntDbError::Forbidden)
}

async fn pilote(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    domaine: Uuid,
) -> Result<bool, EntDbError> {
    if administre(role) {
        return Ok(true);
    }
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_trv_responsable WHERE etablissement_id = $1 AND domaine_id = $2 AND user_id = $3)",
    )
    .bind(etab)
    .bind(domaine)
    .bind(acteur)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Disciplines enseignées par la personne (codes et libellés de ses services), en minuscules.
async fn disciplines(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<(String, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT lower(m.code), lower(m.libelle)
           FROM ent_service_enseignement s
           JOIN ent_matiere m ON m.id = s.matiere_id AND m.etablissement_id = s.etablissement_id
           JOIN ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id
          WHERE s.etablissement_id = $1 AND s.prof_user_id = $2 AND y.date_fin >= ent_aujourdhui_etab($1)",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn ouverte(qui: &str, discipline: Option<&str>, role: Role, enseigne: &[(String, String)]) -> bool {
    match qui {
        "libre" => true,
        "sante" => matches!(role, Role::Psy | Role::Infirmerie),
        "discipline" => discipline.is_some_and(|d| {
            let d = d.trim().to_lowercase();
            enseigne.iter().any(|(code, libelle)| {
                *code == d
                    || libelle.contains(&d)
                    || (d == "svt" && libelle.starts_with("sciences de la vie"))
            })
        }),
        _ => false,
    }
}

async fn est_personnel_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Option<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT role FROM ent_membership
          WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') AND etat = 'ouvert'
            AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// Année en cours, sinon la plus récente.
async fn annee_courante(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Option<(Uuid, NaiveDate, NaiveDate)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1
          ORDER BY (date_debut <= ent_aujourdhui_etab($1) AND date_fin >= ent_aujourdhui_etab($1)) DESC, date_debut DESC
          LIMIT 1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

#[derive(sqlx::FromRow)]
struct LigneSeance {
    id: Uuid,
    domaine_id: Uuid,
    niveau: String,
    numero: i16,
    theme: String,
    intervenant: String,
    qui: String,
    discipline: Option<String>,
    mixte: bool,
}

#[derive(sqlx::FromRow)]
struct LignePositionnement {
    id: Uuid,
    seance_id: Uuid,
    classe_id: Uuid,
    classe: String,
    user_id: Uuid,
    nom: String,
    idee: String,
    date_seance: Option<NaiveDate>,
    etat: String,
    commentaire: String,
}

impl PgEnt {
    /// L'écran entier : domaines, séances, positionnements sur les classes de l'année.
    pub async fn transversaux_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EcranTransversauxDto, EntDbError> {
        let r = personnel(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let annee = annee_courante(&mut tx, etab).await?.map(|a| a.0);
        let domaines: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, libelle, description FROM ent_trv_domaine
              WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY cree_le, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let responsables: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT r.domaine_id, u.id, coalesce(u.display_name, 'Sans nom') FROM ent_trv_responsable r
               JOIN ent_user u ON u.id = r.user_id WHERE r.etablissement_id = $1 ORDER BY 3",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let seances: Vec<LigneSeance> = sqlx::query_as(
            "SELECT id, domaine_id, niveau, numero, theme, intervenant, qui, discipline, mixte FROM ent_trv_seance
              WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY numero",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let positions: Vec<LignePositionnement> = sqlx::query_as(
            "SELECT p.id, p.seance_id, p.classe_id, c.code AS classe, p.user_id,
                    coalesce(u.display_name, 'Sans nom') AS nom, p.idee, p.date_seance, p.etat, p.commentaire
               FROM ent_trv_positionnement p
               JOIN ent_classe c ON c.id = p.classe_id AND c.etablissement_id = p.etablissement_id
               JOIN ent_user u ON u.id = p.user_id
              WHERE p.etablissement_id = $1 AND c.annee_id = $2 AND p.etat <> 'retire'
              ORDER BY c.code, 6",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT c.id, c.code, coalesce(n.code, c.niveau, c.code) FROM ent_classe c
               LEFT JOIN ent_niveau n ON n.id = c.niveau_id AND n.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 ORDER BY c.code",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let enseigne = disciplines(&mut tx, etab, acteur).await?;
        let admin = administre(role);
        let domaines: Vec<DomaineTrvDto> = domaines
            .into_iter()
            .map(|(id, libelle, description)| {
                let resp: Vec<PersonneTrvDto> = responsables
                    .iter()
                    .filter(|x| x.0 == id)
                    .map(|x| PersonneTrvDto {
                        user_id: x.1,
                        nom: x.2.clone(),
                    })
                    .collect();
                let je_pilote = admin || resp.iter().any(|p| p.user_id == acteur);
                let seances = seances
                    .iter()
                    .filter(|s| s.domaine_id == id)
                    .map(|s| SeanceTrvDto {
                        id: s.id,
                        niveau: s.niveau.clone(),
                        numero: s.numero,
                        theme: s.theme.clone(),
                        intervenant: s.intervenant.clone(),
                        qui: s.qui.clone(),
                        discipline: s.discipline.clone(),
                        mixte: s.mixte,
                        ouverte_a_moi: ouverte(&s.qui, s.discipline.as_deref(), r, &enseigne),
                        positionnements: positions
                            .iter()
                            .filter(|p| p.seance_id == s.id)
                            .map(|p| PositionnementDto {
                                id: p.id,
                                classe_id: p.classe_id,
                                classe: p.classe.clone(),
                                user_id: p.user_id,
                                nom: p.nom.clone(),
                                idee: p.idee.clone(),
                                date_seance: p.date_seance,
                                etat: p.etat.clone(),
                                // Le motif d'une décision ne regarde que l'intervenant et le responsable.
                                commentaire: if je_pilote || p.user_id == acteur {
                                    p.commentaire.clone()
                                } else {
                                    String::new()
                                },
                                mien: p.user_id == acteur,
                            })
                            .collect(),
                    })
                    .collect();
                DomaineTrvDto {
                    id,
                    libelle,
                    description,
                    responsables: resp,
                    je_pilote,
                    seances,
                }
            })
            .collect();
        let personnels = if domaines.iter().any(|d| d.je_pilote) || admin {
            sqlx::query_as::<_, (Uuid, String)>(
                "SELECT u.id, coalesce(u.display_name, 'Sans nom') FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                  WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND m.etat = 'ouvert'
                    AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1))
                  ORDER BY 2",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .map(|(user_id, nom)| PersonneTrvDto { user_id, nom })
            .collect()
        } else {
            vec![]
        };
        tx.commit().await.map_err(db)?;
        Ok(EcranTransversauxDto {
            domaines,
            classes: classes
                .into_iter()
                .map(|(classe_id, code, niveau)| ClasseTrvDto {
                    classe_id,
                    code,
                    niveau: niveau_programme(&niveau).map(String::from),
                })
                .collect(),
            personnels,
            administre: admin,
        })
    }

    /// Crée (`id` absent) ou modifie un domaine et ses responsables. Direction et administration.
    pub async fn enregistrer_domaine_transversal_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        id: Option<Uuid>,
        body: &DomaineTrvBody,
    ) -> Result<Uuid, EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let libelle = borne(&body.libelle, 120, "nom trop long (120 caractères)")?;
        if libelle.is_empty() {
            return Err(refus("donnez un nom au domaine"));
        }
        let description = borne(
            &body.description,
            600,
            "description trop longue (600 caractères)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let id = match id {
            Some(id) => {
                let n = sqlx::query(
                    "UPDATE ent_trv_domaine SET libelle = $3, description = $4, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
                )
                .bind(etab)
                .bind(id)
                .bind(&libelle)
                .bind(&description)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                if n.rows_affected() == 0 {
                    return Err(introuvable());
                }
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_trv_domaine (id, etablissement_id, libelle, description) VALUES ($1,$2,$3,$4)")
                    .bind(id)
                    .bind(etab)
                    .bind(&libelle)
                    .bind(&description)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                id
            }
        };
        // Seuls les nouveaux responsables sont vérifiés : on doit pouvoir retirer un par un des personnes parties.
        let anciens: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_trv_responsable WHERE etablissement_id = $1 AND domaine_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_trv_responsable WHERE etablissement_id = $1 AND domaine_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for user in &body.responsables {
            if !anciens.contains(user) && est_personnel_actif(&mut tx, etab, *user).await?.is_none()
            {
                return Err(refus(
                    "un responsable doit être un membre actif du personnel",
                ));
            }
            sqlx::query(
                "INSERT INTO ent_trv_responsable (etablissement_id, domaine_id, user_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Installe les deux programmes d'éducation à la vie affective (collège, lycée), s'ils n'y sont pas déjà.
    pub async fn installer_programme_transversal_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        for (libelle, seances) in [
            ("Vie affective et relationnelle, collège", &COLLEGE[..]),
            (
                "Vie affective, relationnelle et à la sexualité, lycée",
                &LYCEE[..],
            ),
        ] {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_trv_domaine WHERE etablissement_id = $1 AND libelle = $2 AND retire_le IS NULL)",
            )
            .bind(etab)
            .bind(libelle)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if existe {
                continue;
            }
            let domaine = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_trv_domaine (id, etablissement_id, libelle) VALUES ($1,$2,$3)",
            )
            .bind(domaine)
            .bind(etab)
            .bind(libelle)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for (niveau, numero, theme, intervenant, qui, mixte) in seances {
                sqlx::query(
                    "INSERT INTO ent_trv_seance (id, etablissement_id, domaine_id, niveau, numero, theme, intervenant, qui, discipline, mixte)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(domaine)
                .bind(niveau)
                .bind(numero)
                .bind(theme)
                .bind(intervenant)
                .bind(qui)
                .bind((*qui == "discipline").then_some("SVT"))
                .bind(mixte)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Crée ou modifie une séance d'un domaine qu'on pilote.
    pub async fn enregistrer_seance_transversale_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Option<Uuid>,
        body: &SeanceTrvBody,
    ) -> Result<Uuid, EntDbError> {
        personnel(role)?;
        if !NIVEAUX.contains(&body.niveau.as_str()) {
            return Err(refus("niveau inconnu"));
        }
        if !matches!(
            body.qui.as_str(),
            "libre" | "discipline" | "sante" | "association"
        ) {
            return Err(refus("règle d'intervention inconnue"));
        }
        if !(1..=20).contains(&body.numero) {
            return Err(refus("numéro de séance entre 1 et 20"));
        }
        let theme = borne(&body.theme, 200, "thème trop long (200 caractères)")?;
        if theme.is_empty() {
            return Err(refus("donnez le thème de la séance"));
        }
        let intervenant = borne(
            &body.intervenant,
            120,
            "intervenant trop long (120 caractères)",
        )?;
        let discipline = match body.qui.as_str() {
            "discipline" => Some(
                body.discipline
                    .as_deref()
                    .map(|d| borne(d, 60, "discipline trop longue (60 caractères)"))
                    .transpose()?
                    .filter(|d| !d.is_empty())
                    .ok_or(refus("précisez la discipline"))?,
            ),
            _ => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let domaine: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_trv_domaine WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL)",
        )
        .bind(etab)
        .bind(body.domaine_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !domaine {
            return Err(introuvable());
        }
        if !pilote(&mut tx, etab, acteur, role, body.domaine_id).await? {
            return Err(EntDbError::Forbidden);
        }
        let prise: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_trv_seance WHERE etablissement_id = $1 AND domaine_id = $2 AND niveau = $3
                    AND numero = $4 AND retire_le IS NULL AND id IS DISTINCT FROM $5)",
        )
        .bind(etab)
        .bind(body.domaine_id)
        .bind(&body.niveau)
        .bind(body.numero)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if prise {
            return Err(refus("ce numéro de séance existe déjà pour ce niveau"));
        }
        let sql = if id.is_some() {
            "UPDATE ent_trv_seance SET niveau = $4, numero = $5, theme = $6, intervenant = $7, qui = $8, discipline = $9,
                    mixte = $10, modifie_le = now()
              WHERE id = $1 AND etablissement_id = $2 AND domaine_id = $3 AND retire_le IS NULL"
        } else {
            "INSERT INTO ent_trv_seance (id, etablissement_id, domaine_id, niveau, numero, theme, intervenant, qui, discipline, mixte)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"
        };
        let id = id.unwrap_or_else(Uuid::new_v4);
        let n = sqlx::query(sql)
            .bind(id)
            .bind(etab)
            .bind(body.domaine_id)
            .bind(&body.niveau)
            .bind(body.numero)
            .bind(&theme)
            .bind(&intervenant)
            .bind(&body.qui)
            .bind(&discipline)
            .bind(body.mixte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Retire une séance du programme (l'historique des positionnements reste).
    pub async fn retirer_seance_transversale_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        personnel(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let domaine: Uuid = sqlx::query_scalar(
            "SELECT domaine_id FROM ent_trv_seance WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !pilote(&mut tx, etab, acteur, role, domaine).await? {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("UPDATE ent_trv_seance SET retire_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Se positionner, ou positionner un collègue (responsable : validé d'office).
    pub async fn positionner_transversal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &PositionnerBody,
    ) -> Result<Uuid, EntDbError> {
        let r = personnel(role)?;
        let idee = borne(&body.idee, 2000, "idée trop longue (2000 caractères)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (domaine, niveau, qui, discipline): (Uuid, String, String, Option<String>) = sqlx::query_as(
            "SELECT s.domaine_id, s.niveau, s.qui, s.discipline FROM ent_trv_seance s
               JOIN ent_trv_domaine d ON d.id = s.domaine_id AND d.etablissement_id = s.etablissement_id
              WHERE s.etablissement_id = $1 AND s.id = $2 AND s.retire_le IS NULL AND d.retire_le IS NULL",
        )
        .bind(etab)
        .bind(body.seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let pilote = pilote(&mut tx, etab, acteur, role, domaine).await?;
        let intervenant = body.intervenant_id.unwrap_or(acteur);
        if intervenant != acteur {
            if !pilote {
                return Err(EntDbError::Forbidden);
            }
            if est_personnel_actif(&mut tx, etab, intervenant)
                .await?
                .is_none()
            {
                return Err(refus("choisissez un membre actif du personnel"));
            }
        } else if !pilote {
            let enseigne = disciplines(&mut tx, etab, acteur).await?;
            if !ouverte(&qui, discipline.as_deref(), r, &enseigne) {
                return Err(refus(
                    "cette séance ne vous est pas ouverte : voyez le responsable du domaine",
                ));
            }
        }
        let annee = annee_courante(&mut tx, etab)
            .await?
            .ok_or_else(introuvable)?;
        let classe: (String,) = sqlx::query_as(
            "SELECT coalesce(n.code, c.niveau, c.code) FROM ent_classe c
               LEFT JOIN ent_niveau n ON n.id = c.niveau_id AND n.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.id = $2 AND c.annee_id = $3",
        )
        .bind(etab)
        .bind(body.classe_id)
        .bind(annee.0)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if niveau_programme(&classe.0).is_some_and(|n| n != niveau) {
            return Err(refus("cette classe n'est pas du niveau de la séance"));
        }
        if body.date_seance.is_some_and(|d| d < annee.1 || d > annee.2) {
            return Err(refus("la date doit être dans l'année scolaire"));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_trv_positionnement WHERE etablissement_id = $1 AND seance_id = $2
                    AND classe_id = $3 AND user_id = $4 AND etat NOT IN ('refuse', 'retire'))",
        )
        .bind(etab)
        .bind(body.seance_id)
        .bind(body.classe_id)
        .bind(intervenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(refus(
                "cette personne est déjà positionnée sur cette séance pour cette classe",
            ));
        }
        let id = Uuid::new_v4();
        let office = pilote && intervenant != acteur;
        sqlx::query(
            "INSERT INTO ent_trv_positionnement (id, etablissement_id, seance_id, classe_id, user_id, idee, date_seance,
                    etat, decide_par, decide_le, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, CASE WHEN $9::uuid IS NULL THEN NULL ELSE now() END, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(body.seance_id)
        .bind(body.classe_id)
        .bind(intervenant)
        .bind(&idee)
        .bind(body.date_seance)
        .bind(if office { "valide" } else { "en_attente" })
        .bind(office.then_some(acteur))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(id)
    }

    /// L'intervenant revoit son idée (ce qui la remet à valider) ; lui ou un responsable change la date.
    pub async fn modifier_positionnement_transversal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        body: &ModifierPositionnementBody,
    ) -> Result<(), EntDbError> {
        personnel(role)?;
        let idee = borne(&body.idee, 2000, "idée trop longue (2000 caractères)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (domaine, user, ancienne, etat): (Uuid, Uuid, String, String) = sqlx::query_as(
            "SELECT s.domaine_id, p.user_id, p.idee, p.etat FROM ent_trv_positionnement p
               JOIN ent_trv_seance s ON s.id = p.seance_id AND s.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.etat <> 'retire' FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let mien = user == acteur;
        if !mien && !pilote(&mut tx, etab, acteur, role, domaine).await? {
            return Err(EntDbError::Forbidden);
        }
        let change = idee != ancienne;
        if change && !mien {
            return Err(refus("seul l'intervenant modifie son idée de séance"));
        }
        if change && etat == "valide" && !ancienne.is_empty() {
            return Err(refus(
                "ce positionnement est validé : son idée ne change plus",
            ));
        }
        if let Some(d) = body.date_seance {
            let annee = annee_courante(&mut tx, etab)
                .await?
                .ok_or_else(introuvable)?;
            if d < annee.1 || d > annee.2 {
                return Err(refus("la date doit être dans l'année scolaire"));
            }
        }
        sqlx::query(
            "UPDATE ent_trv_positionnement SET idee = $3, date_seance = $4, modifie_le = now(),
                    etat = CASE WHEN $5 THEN 'en_attente' ELSE etat END,
                    commentaire = CASE WHEN $5 THEN '' ELSE commentaire END,
                    decide_par = CASE WHEN $5 THEN NULL ELSE decide_par END,
                    decide_le = CASE WHEN $5 THEN NULL ELSE decide_le END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&idee)
        .bind(body.date_seance)
        .bind(change)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Décision du responsable : valider, demander des changements ou refuser (commentaire obligatoire).
    pub async fn decider_positionnement_transversal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        body: &DecisionTrvBody,
    ) -> Result<(), EntDbError> {
        personnel(role)?;
        let commentaire = borne(
            &body.commentaire,
            600,
            "commentaire trop long (600 caractères)",
        )?;
        let etat = match body.action.as_str() {
            "valider" => "valide",
            "a_modifier" => "a_modifier",
            "refuser" => "refuse",
            _ => return Err(refus("décision inconnue")),
        };
        if etat != "valide" && commentaire.is_empty() {
            return Err(refus("indiquez un commentaire pour cette décision"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (domaine, idee, qui): (Uuid, String, String) = sqlx::query_as(
            "SELECT s.domaine_id, p.idee, s.qui FROM ent_trv_positionnement p
               JOIN ent_trv_seance s ON s.id = p.seance_id AND s.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.etat NOT IN ('retire', 'refuse') FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !pilote(&mut tx, etab, acteur, role, domaine).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat == "valide" && idee.is_empty() && qui != "association" {
            return Err(refus(
                "l'intervenant doit d'abord proposer une idée de séance",
            ));
        }
        sqlx::query(
            "UPDATE ent_trv_positionnement SET etat = $3, commentaire = $4, decide_par = $5, decide_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .bind(if etat == "valide" { String::new() } else { commentaire })
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Retrait par l'intervenant ou un responsable.
    pub async fn retirer_positionnement_transversal_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        personnel(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (domaine, user): (Uuid, Uuid) = sqlx::query_as(
            "SELECT s.domaine_id, p.user_id FROM ent_trv_positionnement p
               JOIN ent_trv_seance s ON s.id = p.seance_id AND s.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.etat <> 'retire' FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if user != acteur && !pilote(&mut tx, etab, acteur, role, domaine).await? {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("UPDATE ent_trv_positionnement SET etat = 'retire', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niveau_reconnu_et_regle_d_intervention() {
        for (brut, n) in [
            ("6E", Some("6e")),
            ("3EME", Some("3e")),
            ("2NDE", Some("2nde")),
            ("TLE", Some("tle")),
            ("2NDE PRO", None),
            ("BTS1", None),
        ] {
            assert_eq!(niveau_programme(brut), n, "{brut}");
        }
        let svt = vec![(
            "svt".to_string(),
            "sciences de la vie et de la terre".to_string(),
        )];
        assert!(ouverte("discipline", Some("SVT"), Role::Prof, &svt));
        assert!(!ouverte("discipline", Some("SVT"), Role::Prof, &[]));
        assert!(ouverte("sante", None, Role::Infirmerie, &[]));
        assert!(!ouverte("sante", None, Role::Prof, &[]));
        assert!(!ouverte("association", None, Role::Prof, &svt));
    }
}
