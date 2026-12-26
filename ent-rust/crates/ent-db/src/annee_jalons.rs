//! Calendrier de l'année (I-029, migration 7042). **Il n'exécute aucune action** (ni campagne, ni envoi) : il
//! rappelle. Une date saisie à la main n'est jamais déplacée.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_types::annee_jalons::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::afaire_files::file_declaree;
use crate::annee_jalons_modeles::{modele, ModeleJalon, Preuve, Source, MODELES};
use crate::personnels::{conflit, db, introuvable, invalide};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// File d'à-faire d'une fonction.
pub(crate) fn file_de_fonction(fonction: &str) -> &'static str {
    match fonction {
        "secretariat" => crate::afaire::FILE_ANNEE_SECRETARIAT,
        "vie_scolaire" => crate::afaire::FILE_ANNEE_VIE_SCOLAIRE,
        "comptabilite" => crate::afaire::FILE_ANNEE_COMPTABILITE,
        "orientation" => crate::afaire::FILE_ANNEE_ORIENTATION,
        "examens" => crate::afaire::FILE_ANNEE_EXAMENS,
        _ => crate::afaire::FILE_ANNEE_DIRECTION,
    }
}

#[derive(Clone)]
struct Annee {
    id: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
}

async fn annee_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Annee, EntDbError> {
    let r: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (debut, fin) = r.ok_or_else(introuvable)?;
    Ok(Annee { id, debut, fin })
}

/// Libellé attendu de l'année suivante (`2027-2028`), celui des campagnes.
fn annee_suivante(a: &Annee) -> String {
    format!("{}-{}", a.fin.year(), a.fin.year() + 1)
}

/// La date que la source d'un modèle donne aujourd'hui ; `None` = à saisir.
async fn date_calculee(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &Annee,
    code: &str,
) -> Result<Option<NaiveDate>, EntDbError> {
    let Some((m, periode)) = modele(code) else {
        return Ok(None);
    };
    Ok(match m.source {
        Source::ASaisir => None,
        Source::DebutAnnee(n) => a.debut.checked_add_signed(Duration::days(n)),
        Source::FinPeriode(n) => {
            let fin: Option<NaiveDate> = sqlx::query_scalar(
                "SELECT max(date_fin) FROM ent_periode WHERE etablissement_id = $1 AND annee_id = $2 AND code = $3",
            )
            .bind(etab)
            .bind(a.id)
            .bind(periode)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            fin.and_then(|d| d.checked_add_signed(Duration::days(n)))
        }
        Source::DernierConseil(n) => {
            let dernier: Option<NaiveDate> = sqlx::query_scalar(
                "SELECT max(ent_aujourdhui_etab($1, c.debut)) FROM cns_conseil c
                   JOIN ent_periode p ON p.etablissement_id = c.etablissement_id AND p.id = c.periode_id
                  WHERE c.etablissement_id = $1 AND p.annee_id = $2 AND p.code = $3 AND c.etat <> 'annule'",
            )
            .bind(etab)
            .bind(a.id)
            .bind(periode)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            dernier.and_then(|d| d.checked_add_signed(Duration::days(n)))
        }
        Source::CampagneOuverture | Source::CampagneCloture => {
            let colonne = if m.source == Source::CampagneOuverture {
                "date_ouverture"
            } else {
                "date_cloture"
            };
            sqlx::query_scalar::<_, Option<NaiveDate>>(&format!(
                "SELECT max({colonne}) FROM ent_inscription_campagne
                  WHERE etablissement_id = $1 AND nature = 'reinscription' AND annee_cible = $2"
            ))
            .bind(etab)
            .bind(annee_suivante(a))
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?
        }
    })
}

/// R-JAL3 : la preuve de fin, seulement quand elle est certaine.
async fn preuve_acquise(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &Annee,
    code: &str,
) -> Result<bool, EntDbError> {
    let Some((m, periode)) = modele(code) else {
        return Ok(false);
    };
    match m.preuve {
        Preuve::Aucune => Ok(false),
        Preuve::CampagneOuverte => sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inscription_campagne WHERE etablissement_id = $1
                             AND nature = 'reinscription' AND annee_cible = $2 AND statut <> 'brouillon')",
        )
        .bind(etab)
        .bind(annee_suivante(a))
        .fetch_one(&mut *conn)
        .await
        .map_err(db),
        // Toutes les classes de l'année ont un conseil (non annulé) pour la période.
        Preuve::ConseilsTousPlanifies => sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_classe k WHERE k.etablissement_id = $1 AND k.annee_id = $2)
                AND NOT EXISTS (
                    SELECT 1 FROM ent_classe k WHERE k.etablissement_id = $1 AND k.annee_id = $2
                       AND NOT EXISTS (SELECT 1 FROM cns_conseil c
                            JOIN ent_periode p ON p.etablissement_id = c.etablissement_id AND p.id = c.periode_id
                           WHERE c.etablissement_id = $1 AND c.classe_id = k.id AND p.code = $3
                             AND p.annee_id = $2 AND c.etat <> 'annule'))",
        )
        .bind(etab)
        .bind(a.id)
        .bind(periode)
        .fetch_one(&mut *conn)
        .await
        .map_err(db),
    }
}

/// Modèles applicables à l'établissement, avec un code par période quand il le faut.
async fn applicables(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &Annee,
) -> Result<Vec<(String, String, &'static ModeleJalon)>, EntDbError> {
    let profil: Option<(Vec<String>, String)> = sqlx::query_as(
        "SELECT degres, secteur FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let periodes: Vec<(String, String)> = sqlx::query_as(
        "SELECT code, min(libelle) FROM ent_periode WHERE etablissement_id = $1 AND annee_id = $2
          GROUP BY code ORDER BY min(date_debut), code",
    )
    .bind(etab)
    .bind(a.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for m in MODELES {
        if let Some((degres, secteur)) = &profil {
            if !m.degres.is_empty()
                && !degres.is_empty()
                && !m.degres.iter().any(|d| degres.iter().any(|x| x == d))
            {
                continue;
            }
            if m.prive_seulement && secteur == "public" {
                continue;
            }
        } else if m.prive_seulement {
            continue;
        }
        if m.par_periode() {
            for (code, libelle) in &periodes {
                out.push((
                    format!("{}:{code}", m.code),
                    format!("{} — {libelle}", m.libelle),
                    m,
                ));
            }
        } else {
            out.push((m.code.to_string(), m.libelle.to_string(), m));
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
async fn journal(
    conn: &mut PgConnection,
    etab: Uuid,
    jalon: Uuid,
    action: &str,
    echeance: Option<NaiveDate>,
    par: Option<Uuid>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_jalon_journal (etablissement_id, jalon_id, action, date_echeance, par_user_id)
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(etab)
    .bind(jalon)
    .bind(action)
    .bind(echeance)
    .bind(par)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn etape_inserer(
    conn: &mut PgConnection,
    etab: Uuid,
    jalon: Uuid,
    rang: usize,
    libelle: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_jalon_etape (etablissement_id, jalon_id, rang, libelle) VALUES ($1,$2,$3,$4)",
    )
    .bind(etab)
    .bind(jalon)
    .bind(i32::try_from(rang).unwrap_or(1))
    .bind(libelle)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn personnel_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<PersonneChoixDto>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT p.user_id, trim(concat(p.prenom, ' ', p.nom)) FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id IS NOT NULL AND a.fusionne_dans_agent_id IS NULL
            AND p.fusionnee_dans IS NULL AND ent_agent_etat(a.etablissement_id, a.id, $2) = 'actif'
          ORDER BY lower(p.nom), lower(COALESCE(p.prenom, ''))",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle)| PersonneChoixDto { id, libelle })
        .collect())
}

struct Saisie {
    libelle: String,
    consigne: Option<String>,
    lien: Option<String>,
}

async fn verifier_saisie(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    b: &JalonBody,
) -> Result<Saisie, EntDbError> {
    let libelle = b.libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 160 {
        return Err(invalide("Libellé vide ou trop long (160 caractères)."));
    }
    let facultatif = |s: &Option<String>| {
        s.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let consigne = facultatif(&b.consigne);
    if consigne.as_ref().is_some_and(|c| c.chars().count() > 500) {
        return Err(invalide("Consigne trop longue (500 caractères)."));
    }
    let lien = facultatif(&b.lien);
    if lien
        .as_ref()
        .is_some_and(|l| !l.starts_with("/web/") || l.len() > 200 || l.contains(".."))
    {
        return Err(invalide("Le lien doit être une page de l'ENT (/web/…)."));
    }
    if !FONCTIONS.iter().any(|(f, _)| *f == b.fonction) {
        return Err(invalide("Fonction inconnue."));
    }
    if !(0..=120).contains(&b.avance_jours) {
        return Err(invalide("Avance entre 0 et 120 jours."));
    }
    if let Some(r) = b.responsable_user_id {
        if !personnel_actif(conn, etab, jour)
            .await?
            .iter()
            .any(|p| p.id == r)
        {
            return Err(invalide(
                "La personne responsable doit être un membre du personnel en poste.",
            ));
        }
    }
    Ok(Saisie {
        libelle: libelle.to_string(),
        consigne,
        lien,
    })
}

impl PgEnt {
    /// Personnel seulement (`referentiel.lire`).
    async fn jalons_lecteur(&self, a: &Acteur<'_>) -> Result<NaiveDate, EntDbError> {
        let staff = Role::parse(a.role).is_some_and(|r| r.is_staff());
        if !staff
            || !self
                .a_action_etablissement(
                    a.etablissement_id,
                    a.user_id,
                    a.role,
                    Action::ReferentielLire,
                )
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.aujourdhui_etablissement(a.etablissement_id).await
    }

    async fn jalons_gerant(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        self.a_action_etablissement(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::ReferentielGerer,
        )
        .await
    }

    async fn jalons_exiger_gerant(&self, a: &Acteur<'_>) -> Result<NaiveDate, EntDbError> {
        let jour = self.jalons_lecteur(a).await?;
        if !self.jalons_gerant(a).await? {
            return Err(EntDbError::Forbidden);
        }
        Ok(jour)
    }

    /// Files de fonction dont la personne est membre (droit de la file).
    async fn jalons_files_du_lecteur(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<&'static str>, EntDbError> {
        let mut out = Vec::new();
        for (f, _) in FONCTIONS {
            let Some(file) = file_declaree(file_de_fonction(f)) else {
                continue;
            };
            if self
                .a_droit_file(a.etablissement_id, a.user_id, a.role, file.decider)
                .await?
            {
                out.push(*f);
            }
        }
        Ok(out)
    }

    pub async fn jalons_for_actor(
        &self,
        a: &Acteur<'_>,
        annee: Option<Uuid>,
    ) -> Result<CalendrierAnneeDto, EntDbError> {
        let jour = self.jalons_lecteur(a).await?;
        let gerant = self.jalons_gerant(a).await?;
        let files = self.jalons_files_du_lecteur(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annees: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT id, libelle, courante FROM ent_annee_scolaire WHERE etablissement_id = $1 ORDER BY date_debut DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let choisie = match annee {
            Some(id) if annees.iter().any(|a| a.0 == id) => Some(id),
            Some(_) => return Err(introuvable()),
            None => annees
                .iter()
                .find(|a| a.2)
                .or_else(|| annees.first())
                .map(|a| a.0),
        };
        let mut jalons = Vec::new();
        if let Some(an) = choisie {
            let annee = annee_tx(&mut tx, etab, an).await?;
            let lignes = sqlx::query(
                "SELECT j.id, j.modele_code, j.libelle, j.consigne, j.lien, j.date_echeance, j.date_origine,
                        j.ancienne_date, j.avance_jours, j.fonction, j.responsable_user_id, j.actif, j.fait_le,
                        j.version,
                        (SELECT trim(concat(p.prenom, ' ', p.nom)) FROM ent_personne p
                          WHERE p.etablissement_id = j.etablissement_id AND p.user_id = j.responsable_user_id
                            AND p.fusionnee_dans IS NULL LIMIT 1)
                   FROM ent_jalon j WHERE j.etablissement_id = $1 AND j.annee_id = $2
                  ORDER BY j.date_echeance NULLS FIRST, lower(j.libelle), j.id",
            )
            .bind(etab)
            .bind(an)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let etapes: Vec<(Uuid, i32, String, bool)> = sqlx::query_as(
                "SELECT e.jalon_id, e.rang, e.libelle, e.fait_le IS NOT NULL FROM ent_jalon_etape e
                   JOIN ent_jalon j ON j.etablissement_id = e.etablissement_id AND j.id = e.jalon_id
                  WHERE e.etablissement_id = $1 AND j.annee_id = $2 ORDER BY e.rang",
            )
            .bind(etab)
            .bind(an)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for r in lignes {
                let id: Uuid = r.get(0);
                let code: Option<String> = r.get(1);
                let echeance: Option<NaiveDate> = r.get(5);
                let origine: String = r.get(6);
                let fonction: String = r.get(9);
                let responsable: Option<Uuid> = r.get(10);
                let fait_le: Option<NaiveDate> = r.get(12);
                let preuve = match &code {
                    Some(c) if fait_le.is_none() => {
                        preuve_acquise(&mut tx, etab, &annee, c).await?
                    }
                    _ => false,
                };
                let date_calculee = match &code {
                    Some(c) if origine != "calculee" => date_calculee(&mut tx, etab, &annee, c)
                        .await?
                        .filter(|d| Some(*d) != echeance),
                    _ => None,
                };
                let actif: bool = r.get(11);
                let mienne = responsable == Some(a.user_id)
                    || (responsable.is_none() && files.contains(&fonction.as_str()));
                jalons.push(JalonDto {
                    id,
                    modele_code: code,
                    libelle: r.get(2),
                    consigne: r.get(3),
                    lien: r.get(4),
                    date_echeance: echeance,
                    date_origine: origine,
                    date_calculee,
                    ancienne_date: r.get(7),
                    avance_jours: r.get(8),
                    peut_cocher: gerant
                        || responsable == Some(a.user_id)
                        || files.contains(&fonction.as_str()),
                    mienne,
                    fonction,
                    responsable_user_id: responsable,
                    responsable_nom: r.get(14),
                    actif,
                    fait_le: fait_le.or_else(|| preuve.then_some(jour)),
                    en_retard: actif
                        && !preuve
                        && fait_le.is_none()
                        && echeance.is_some_and(|d| d < jour),
                    version: r.get(13),
                    etapes: etapes
                        .iter()
                        .filter(|e| e.0 == id)
                        .map(|e| EtapeDto {
                            rang: e.1,
                            libelle: e.2.clone(),
                            fait: e.3,
                        })
                        .collect(),
                });
            }
        }
        let personnels = if gerant {
            personnel_actif(&mut tx, etab, jour).await?
        } else {
            Vec::new()
        };
        tx.commit().await.map_err(db)?;
        Ok(CalendrierAnneeDto {
            aujourdhui: jour,
            annees: annees
                .into_iter()
                .map(|(id, libelle, courante)| AnneeChoixDto {
                    id,
                    libelle,
                    courante,
                })
                .collect(),
            annee_id: choisie,
            peut_gerer: gerant,
            jalons,
            personnels,
        })
    }

    pub async fn jalons_modeles_for_actor(
        &self,
        a: &Acteur<'_>,
        annee: Uuid,
    ) -> Result<Vec<ModeleJalonDto>, EntDbError> {
        self.jalons_exiger_gerant(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let an = annee_tx(&mut tx, etab, annee).await?;
        let deja: Vec<String> = sqlx::query_scalar(
            "SELECT modele_code FROM ent_jalon WHERE etablissement_id = $1 AND annee_id = $2 AND modele_code IS NOT NULL",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (code, libelle, m) in applicables(&mut tx, etab, &an).await? {
            let date = date_calculee(&mut tx, etab, &an, &code).await?;
            out.push(ModeleJalonDto {
                deja: deja.contains(&code),
                code,
                libelle,
                fonction: m.fonction.to_string(),
                avance_jours: m.avance,
                date_proposee: date,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// R-JAL1 : rien n'est créé sans ce geste ; appliquer deux fois ne duplique rien.
    pub async fn jalons_appliquer_for_actor(
        &self,
        a: &Acteur<'_>,
        b: &AppliquerJalonsBody,
    ) -> Result<CalendrierAnneeDto, EntDbError> {
        self.jalons_exiger_gerant(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let an = annee_tx(&mut tx, etab, b.annee_id).await?;
        let dispo = applicables(&mut tx, etab, &an).await?;
        for code in &b.codes {
            let (_, libelle, m) = dispo
                .iter()
                .find(|(c, _, _)| c == code)
                .ok_or_else(|| invalide("Modèle inconnu ou sans objet pour cet établissement."))?;
            let date = date_calculee(&mut tx, etab, &an, code).await?;
            let origine = if m.source == Source::ASaisir {
                "saisie"
            } else {
                "calculee"
            };
            let id = Uuid::new_v4();
            let n = sqlx::query(
                "INSERT INTO ent_jalon (id, etablissement_id, annee_id, modele_code, libelle, lien, date_echeance,
                     date_origine, avance_jours, fonction)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT (etablissement_id, annee_id, modele_code) DO NOTHING",
            )
            .bind(id)
            .bind(etab)
            .bind(b.annee_id)
            .bind(code)
            .bind(libelle)
            .bind(m.lien)
            .bind(date)
            .bind(origine)
            .bind(m.avance)
            .bind(m.fonction)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                continue;
            }
            for (i, e) in m.etapes.iter().enumerate() {
                etape_inserer(&mut tx, etab, id, i + 1, e).await?;
            }
            journal(&mut tx, etab, id, "cree", date, Some(a.user_id)).await?;
        }
        tx.commit().await.map_err(db)?;
        self.jalons_for_actor(a, Some(b.annee_id)).await
    }

    pub async fn jalon_creer_for_actor(
        &self,
        a: &Acteur<'_>,
        b: &JalonBody,
    ) -> Result<CalendrierAnneeDto, EntDbError> {
        let jour = self.jalons_exiger_gerant(a).await?;
        let etab = a.etablissement_id;
        let annee = b.annee_id.ok_or_else(|| invalide("Année manquante."))?;
        let etapes: Vec<&str> = b
            .etapes
            .iter()
            .map(|e| e.trim())
            .filter(|e| !e.is_empty())
            .collect();
        if etapes.len() > 15 || etapes.iter().any(|e| e.chars().count() > 200) {
            return Err(invalide("15 étapes au plus, de 200 caractères."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_tx(&mut tx, etab, annee).await?;
        let s = verifier_saisie(&mut tx, etab, jour, b).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_jalon (id, etablissement_id, annee_id, libelle, consigne, lien, date_echeance,
                 avance_jours, fonction, responsable_user_id, actif)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(annee)
        .bind(&s.libelle)
        .bind(&s.consigne)
        .bind(&s.lien)
        .bind(b.date_echeance)
        .bind(b.avance_jours)
        .bind(&b.fonction)
        .bind(b.responsable_user_id)
        .bind(b.actif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, e) in etapes.iter().enumerate() {
            etape_inserer(&mut tx, etab, id, i + 1, e).await?;
        }
        journal(&mut tx, etab, id, "cree", b.date_echeance, Some(a.user_id)).await?;
        tx.commit().await.map_err(db)?;
        self.jalons_for_actor(a, Some(annee)).await
    }

    pub async fn jalon_modifier_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: &JalonBody,
    ) -> Result<CalendrierAnneeDto, EntDbError> {
        let jour = self.jalons_exiger_gerant(a).await?;
        let etab = a.etablissement_id;
        let version = b
            .version
            .ok_or_else(|| invalide("Version lue manquante."))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Option<String>, Option<NaiveDate>, String, bool)> = sqlx::query_as(
            "SELECT annee_id, modele_code, date_echeance, date_origine, actif FROM ent_jalon
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, code, ancienne, origine, actif) = r.ok_or_else(introuvable)?;
        let s = verifier_saisie(&mut tx, etab, jour, b).await?;
        let (echeance, origine) = if b.reprendre_calculee {
            let an = annee_tx(&mut tx, etab, annee).await?;
            let d = match &code {
                Some(c) => date_calculee(&mut tx, etab, &an, c).await?,
                None => None,
            };
            (
                Some(d.ok_or_else(|| invalide("Aucune date calculée à reprendre."))?),
                "calculee".to_string(),
            )
        } else if b.date_echeance != ancienne {
            (b.date_echeance, "saisie".to_string())
        } else {
            (ancienne, origine)
        };
        let n = sqlx::query(
            "UPDATE ent_jalon SET libelle = $3, consigne = $4, lien = $5, date_echeance = $6, date_origine = $7,
                 avance_jours = $8, fonction = $9, responsable_user_id = $10, actif = $11,
                 version = version + 1, maj_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND version = $12",
        )
        .bind(etab)
        .bind(id)
        .bind(&s.libelle)
        .bind(&s.consigne)
        .bind(&s.lien)
        .bind(echeance)
        .bind(&origine)
        .bind(b.avance_jours)
        .bind(&b.fonction)
        .bind(b.responsable_user_id)
        .bind(b.actif)
        .bind(version)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "Cette échéance a été modifiée entre-temps : rechargez la page.",
            ));
        }
        if echeance != ancienne {
            let action = if ancienne.is_none() {
                "date"
            } else {
                "deplace"
            };
            journal(&mut tx, etab, id, action, echeance, Some(a.user_id)).await?;
        }
        if actif && !b.actif {
            journal(&mut tx, etab, id, "desactive", echeance, Some(a.user_id)).await?;
        }
        tx.commit().await.map_err(db)?;
        self.jalons_for_actor(a, Some(annee)).await
    }

    /// Cocher « Fait » (ou rouvrir) : le responsable désigné, un membre de la file ou un gestionnaire.
    /// `rang` : une étape, sinon le jalon.
    pub async fn jalon_fait_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        rang: Option<i32>,
        fait: bool,
    ) -> Result<CalendrierAnneeDto, EntDbError> {
        let jour = self.jalons_lecteur(a).await?;
        let gerant = self.jalons_gerant(a).await?;
        let files = self.jalons_files_du_lecteur(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String, Option<Uuid>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT annee_id, fonction, responsable_user_id, date_echeance FROM ent_jalon
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee, fonction, responsable, echeance) = r.ok_or_else(introuvable)?;
        if !(gerant || responsable == Some(a.user_id) || files.contains(&fonction.as_str())) {
            return Err(EntDbError::Forbidden);
        }
        let (le, par) = if fait {
            (Some(jour), Some(a.user_id))
        } else {
            (None, None)
        };
        if let Some(rang) = rang {
            let n = sqlx::query(
                "UPDATE ent_jalon_etape SET fait_le = $4, fait_par = $5
                  WHERE etablissement_id = $1 AND jalon_id = $2 AND rang = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(rang)
            .bind(le)
            .bind(par)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        } else {
            sqlx::query(
                "UPDATE ent_jalon SET fait_le = $3, fait_par = $4, version = version + 1, maj_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(le)
            .bind(par)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let action = if fait { "fait" } else { "rouvert" };
            journal(&mut tx, etab, id, action, echeance, Some(a.user_id)).await?;
        }
        tx.commit().await.map_err(db)?;
        self.jalons_for_actor(a, Some(annee)).await
    }

    /// R-JAL5 : réglages reconduits, dates saisies remises « à dater » avec l'ancienne en rappel.
    pub async fn jalons_reconduire_for_actor(
        &self,
        a: &Acteur<'_>,
        b: &ReconduireBody,
    ) -> Result<CalendrierAnneeDto, EntDbError> {
        self.jalons_exiger_gerant(a).await?;
        let etab = a.etablissement_id;
        if b.de == b.vers {
            return Err(invalide("Choisissez deux années différentes."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_tx(&mut tx, etab, b.de).await?;
        let vers = annee_tx(&mut tx, etab, b.vers).await?;
        let source: Vec<(
            Uuid,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            Option<NaiveDate>,
            i32,
            String,
            Option<Uuid>,
            bool,
        )> = sqlx::query_as(
            "SELECT id, modele_code, libelle, consigne, lien, date_echeance, avance_jours, fonction,
                    responsable_user_id, actif FROM ent_jalon WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(b.de)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (ancien, code, libelle, consigne, lien, date, avance, fonction, responsable, actif) in
            source
        {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_jalon WHERE etablissement_id = $1 AND annee_id = $2
                   AND (($3::text IS NOT NULL AND modele_code = $3) OR ($3::text IS NULL AND modele_code IS NULL AND libelle = $4)))",
            )
            .bind(etab)
            .bind(b.vers)
            .bind(&code)
            .bind(&libelle)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if existe {
                continue;
            }
            let calculable = code
                .as_deref()
                .and_then(modele)
                .is_some_and(|(m, _)| m.source != Source::ASaisir);
            let (echeance, origine) = match &code {
                Some(c) if calculable => {
                    (date_calculee(&mut tx, etab, &vers, c).await?, "calculee")
                }
                _ => (None, "reconduite"),
            };
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_jalon (id, etablissement_id, annee_id, modele_code, libelle, consigne, lien,
                     date_echeance, date_origine, ancienne_date, avance_jours, fonction, responsable_user_id, actif)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
            )
            .bind(id)
            .bind(etab)
            .bind(b.vers)
            .bind(&code)
            .bind(&libelle)
            .bind(&consigne)
            .bind(&lien)
            .bind(echeance)
            .bind(origine)
            .bind(date)
            .bind(avance)
            .bind(&fonction)
            .bind(responsable)
            .bind(actif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_jalon_etape (etablissement_id, jalon_id, rang, libelle)
                 SELECT etablissement_id, $3, rang, libelle FROM ent_jalon_etape
                  WHERE etablissement_id = $1 AND jalon_id = $2",
            )
            .bind(etab)
            .bind(ancien)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journal(&mut tx, etab, id, "cree", echeance, Some(a.user_id)).await?;
        }
        tx.commit().await.map_err(db)?;
        self.jalons_for_actor(a, Some(b.vers)).await
    }

    /// Recalcul de nuit des dates `calculee` d'un établissement (R-JAL2). Automatisme coupé : rien.
    pub async fn jalons_recalculer(&self, etab: Uuid) -> Result<u32, EntDbError> {
        if !self.automatisme_actif(etab, "annee.jalons").await? {
            return Ok(0);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT j.id, j.annee_id, j.modele_code, j.date_echeance FROM ent_jalon j
               JOIN ent_annee_scolaire an ON an.etablissement_id = j.etablissement_id AND an.id = j.annee_id
              WHERE j.etablissement_id = $1 AND j.date_origine = 'calculee' AND j.modele_code IS NOT NULL
                AND j.fait_le IS NULL AND an.date_fin >= $2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (id, annee, code, ancienne) in l {
            let an = annee_tx(&mut tx, etab, annee).await?;
            let d = date_calculee(&mut tx, etab, &an, &code).await?;
            if d != ancienne {
                sqlx::query(
                    "UPDATE ent_jalon SET date_echeance = $3, version = version + 1, maj_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(d)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                journal(&mut tx, etab, id, "deplace", d, None).await?;
                n += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Tâche de fond `annee.jalons`.
    pub async fn jalons_passage_quotidien(
        &self,
        _maintenant: DateTime<Utc>,
    ) -> Result<u32, EntDbError> {
        let mut total = 0;
        for etab in
            etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("annee_jalons"))
                .await
                .map_err(db)?
        {
            match self.jalons_recalculer(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(etablissement = %etab, "calendrier de l'année : {e}"),
            }
        }
        Ok(total)
    }
}

/// Jalons dont la tâche doit être ouverte : dans leur fenêtre, actifs, non faits (ni à la main, ni par preuve),
/// automatisme non coupé. Pour chacun, le destinataire : le responsable en poste, sinon la file de la fonction.
pub(crate) async fn jalons_a_rappeler(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<(Uuid, String, NaiveDate, &'static str, Option<Uuid>)>, EntDbError> {
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let l: Vec<(Uuid, Uuid, Option<String>, String, NaiveDate, i32, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT j.id, j.annee_id, j.modele_code, j.libelle, j.date_echeance, j.avance_jours, j.fonction,
                (SELECT p.user_id FROM ent_agent a
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                  WHERE a.etablissement_id = $1 AND p.user_id = j.responsable_user_id AND a.fusionne_dans_agent_id IS NULL
                    AND ent_agent_etat(a.etablissement_id, a.id, $2) = 'actif' LIMIT 1)
           FROM ent_jalon j
           JOIN ent_annee_scolaire an ON an.etablissement_id = j.etablissement_id AND an.id = j.annee_id
          WHERE j.etablissement_id = $1 AND j.actif AND j.fait_le IS NULL AND j.date_echeance IS NOT NULL
            AND j.date_echeance - j.avance_jours <= $2
            -- L'été laissé pour finir ; au-delà, une année passée ne relance plus personne.
            AND GREATEST(an.date_fin, j.date_echeance) + 62 >= $2
            AND NOT EXISTS (SELECT 1 FROM ent_auto_reglage r WHERE r.etablissement_id = $1
                             AND r.automatisme_code = 'annee.jalons' AND NOT r.actif)
          ORDER BY j.date_echeance, j.id LIMIT 500",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (id, annee, code, libelle, date, _, fonction, responsable) in l {
        if let Some(c) = &code {
            let an = annee_tx(conn, etab, annee).await?;
            if preuve_acquise(conn, etab, &an, c).await? {
                continue;
            }
        }
        out.push((id, libelle, date, file_de_fonction(&fonction), responsable));
    }
    Ok(out)
}

/// Une tâche par année dont des jalons actifs n'ont pas encore de date (objet : l'année).
pub(crate) async fn annees_a_dater(
    conn: &mut PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<(Uuid, i64)>, EntDbError> {
    sqlx::query_as(
        "SELECT j.annee_id, count(*) FROM ent_jalon j
           JOIN ent_annee_scolaire an ON an.etablissement_id = j.etablissement_id AND an.id = j.annee_id
          WHERE j.etablissement_id = $1 AND j.actif AND j.fait_le IS NULL AND j.date_echeance IS NULL
            AND an.date_fin >= ent_aujourdhui_etab($1) AND ($2::uuid[] IS NULL OR j.annee_id = ANY($2))
            AND NOT EXISTS (SELECT 1 FROM ent_auto_reglage r WHERE r.etablissement_id = $1
                             AND r.automatisme_code = 'annee.jalons' AND NOT r.actif)
          GROUP BY j.annee_id ORDER BY j.annee_id",
    )
    .bind(etab)
    .bind(objets)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}
