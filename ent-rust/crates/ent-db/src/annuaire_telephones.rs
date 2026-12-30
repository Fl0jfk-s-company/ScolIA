//! Annuaire « Qui appeler ? ». Tout le personnel lit ; qui gère les personnels tient la liste. Seuls des
//! numéros **professionnels** y sont saisis : les coordonnées personnelles restent sur la fiche de l'agent.

use ent_auth::Action;
use ent_types::annuaire_tel::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::personnels::{conflit, db, introuvable, invalide};
use crate::personnels_import::{cellules, sans_accents};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Au-delà, ce n'est plus un annuaire d'établissement.
const ENTREES_MAX: i64 = 1000;
const COLONNES: &str =
    "id, libelle, categorie, poste, ligne_directe, portable, synonymes, agent_id";

type Ligne = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Uuid>,
);

fn dto(l: Ligne) -> NumeroDto {
    NumeroDto {
        id: l.0,
        libelle: l.1,
        categorie: l.2,
        poste: l.3,
        ligne_directe: l.4,
        portable: l.5,
        synonymes: l.6,
        agent_id: l.7,
    }
}

fn numero(v: &Option<String>, max: usize) -> Result<Option<String>, &'static str> {
    let Some(n) = v.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if n.chars().count() > max
        || !n
            .chars()
            .all(|c| c.is_ascii_digit() || " +.-()".contains(c))
    {
        return Err(
            "Un numéro ne contient que des chiffres, des espaces, « + », « . » ou des parenthèses.",
        );
    }
    Ok(Some(n.to_string()))
}

fn normaliser(b: &EnregistrerNumeroBody) -> Result<EnregistrerNumeroBody, &'static str> {
    let libelle = b.libelle.trim().to_string();
    if libelle.is_empty() || libelle.chars().count() > 120 {
        return Err("Indiquez qui l'on joint (120 caractères au plus).");
    }
    let categorie = match b.categorie.trim() {
        "" => "service",
        c @ ("urgence" | "service" | "personne") => c,
        _ => return Err("Catégorie inconnue : urgence, service ou personne."),
    };
    let synonymes = b
        .synonymes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if synonymes.as_ref().is_some_and(|s| s.chars().count() > 300) {
        return Err("Mots de recherche : 300 caractères au plus.");
    }
    let n = EnregistrerNumeroBody {
        libelle,
        categorie: categorie.to_string(),
        poste: numero(&b.poste, 20)?,
        ligne_directe: numero(&b.ligne_directe, 30)?,
        portable: numero(&b.portable, 30)?,
        synonymes,
        agent_id: b.agent_id,
    };
    if n.poste.is_none() && n.ligne_directe.is_none() && n.portable.is_none() {
        return Err("Indiquez au moins un numéro.");
    }
    Ok(n)
}

/// Ajoute, ou met à jour l'entrée `id` ; rend `false` s'il n'y a rien à mettre à jour.
async fn ecrire(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
    b: &EnregistrerNumeroBody,
) -> Result<bool, sqlx::Error> {
    let sql = match id {
        Some(_) => "UPDATE ent_annuaire_tel SET libelle = $3, categorie = $4, poste = $5, ligne_directe = $6,
                           portable = $7, synonymes = $8, agent_id = $9, maj_le = now()
                     WHERE etablissement_id = $1 AND id = $2",
        None => "INSERT INTO ent_annuaire_tel (etablissement_id, id, libelle, categorie, poste, ligne_directe,
                        portable, synonymes, agent_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    };
    let n = sqlx::query(sql)
        .bind(etab)
        .bind(id.unwrap_or_else(Uuid::new_v4))
        .bind(&b.libelle)
        .bind(&b.categorie)
        .bind(&b.poste)
        .bind(&b.ligne_directe)
        .bind(&b.portable)
        .bind(&b.synonymes)
        .bind(b.agent_id)
        .execute(conn)
        .await?
        .rows_affected();
    Ok(n > 0)
}

fn refus_ecriture(e: sqlx::Error) -> EntDbError {
    match e.as_database_error().and_then(|d| d.constraint()) {
        Some("ent_annuaire_tel_libelle_uq") => conflit("Une entrée porte déjà ce nom."),
        Some("ent_annuaire_tel_agent_fk") => invalide("Cet agent n'existe pas."),
        _ => db(e),
    }
}

/// Colonnes présentes dans un tableau collé : une colonne absente laisse la valeur déjà enregistrée.
struct Colonnes {
    categorie: bool,
    poste: bool,
    ligne: bool,
    portable: bool,
    synonymes: bool,
}

impl Colonnes {
    /// Complète la ligne lue avec ce que le tableau ne dit pas. Le rattachement à un agent survit toujours.
    fn completer(&self, b: EnregistrerNumeroBody, existant: &NumeroDto) -> EnregistrerNumeroBody {
        let garder = |lue: bool, v: Option<String>, ancien: &Option<String>| {
            if lue {
                v
            } else {
                ancien.clone()
            }
        };
        EnregistrerNumeroBody {
            // Une case de catégorie vide ne rétrograde pas un numéro d'urgence.
            categorie: if self.categorie && !b.categorie.is_empty() {
                b.categorie
            } else {
                existant.categorie.clone()
            },
            poste: garder(self.poste, b.poste, &existant.poste),
            ligne_directe: garder(self.ligne, b.ligne_directe, &existant.ligne_directe),
            portable: garder(self.portable, b.portable, &existant.portable),
            synonymes: garder(self.synonymes, b.synonymes, &existant.synonymes),
            agent_id: existant.agent_id,
            libelle: b.libelle,
        }
    }
}

/// Lit le tableau collé : la première ligne nomme les colonnes (« libelle » ou « nom » obligatoire).
fn lire(contenu: &str) -> Result<(Colonnes, Vec<(usize, EnregistrerNumeroBody)>), &'static str> {
    let mut lignes = contenu
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let (_, entete) = lignes
        .next()
        .ok_or("Collez le tableau, avec sa ligne de titres.")?;
    let sep = ['\t', ';', ',']
        .into_iter()
        .find(|s| entete.contains(*s))
        .unwrap_or(';');
    let titres: Vec<String> = cellules(entete, sep)
        .iter()
        .map(|t| sans_accents(t))
        .collect();
    let colonne = |noms: &[&str]| titres.iter().position(|t| noms.contains(&t.as_str()));
    let libelle = colonne(&["libelle", "nom", "service", "qui"])
        .ok_or("La première ligne doit contenir une colonne « Libellé » ou « Nom ».")?;
    let categorie = colonne(&["categorie", "type"]);
    let poste = colonne(&["poste", "poste interne"]);
    let ligne = colonne(&["ligne directe", "ligne", "telephone", "tel", "fixe"]);
    let portable = colonne(&["portable", "mobile"]);
    let synonymes = colonne(&["synonymes", "mots", "mots cles", "mots-cles"]);
    let v: Vec<_> = lignes
        .map(|(i, l)| {
            let c = cellules(l, sep);
            let lu = |k: Option<usize>| k.and_then(|k| c.get(k)).cloned().filter(|v| !v.is_empty());
            (
                i + 1,
                EnregistrerNumeroBody {
                    libelle: lu(Some(libelle)).unwrap_or_default(),
                    categorie: lu(categorie).map(|c| sans_accents(&c)).unwrap_or_default(),
                    poste: lu(poste),
                    ligne_directe: lu(ligne),
                    portable: lu(portable),
                    synonymes: lu(synonymes),
                    agent_id: None,
                },
            )
        })
        .collect();
    if v.is_empty() {
        return Err("Le tableau n'a aucune ligne sous les titres.");
    }
    if v.len() > ENTREES_MAX as usize {
        return Err("1000 lignes au plus.");
    }
    let colonnes = Colonnes {
        categorie: categorie.is_some(),
        poste: poste.is_some(),
        ligne: ligne.is_some(),
        portable: portable.is_some(),
        synonymes: synonymes.is_some(),
    };
    Ok((colonnes, v))
}

impl PgEnt {
    pub async fn numeros_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<NumeroDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsAnnuaire)
            .await?;
        let gere = self
            .a_action_etablissement(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le numéro d'une personne partie n'est plus proposé aux collègues ; qui tient la liste le voit encore.
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_annuaire_tel t WHERE etablissement_id = $1
                AND ($2 OR agent_id IS NULL
                     OR ent_agent_etat(t.etablissement_id, t.agent_id, ent_jour_etablissement($1)) <> 'parti')
              ORDER BY (categorie <> 'urgence'), lower(libelle)"
        ))
        .bind(etab)
        .bind(gere)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(dto).collect())
    }

    /// `id = None` : nouvelle entrée.
    pub async fn enregistrer_numero_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Option<Uuid>,
        body: &EnregistrerNumeroBody,
    ) -> Result<Vec<NumeroDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let b = normaliser(body).map_err(invalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if id.is_none() {
            let n: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_annuaire_tel WHERE etablissement_id = $1",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n >= ENTREES_MAX {
                return Err(invalide("L'annuaire est plein (1000 entrées)."));
            }
        }
        if !ecrire(&mut tx, etab, id, &b)
            .await
            .map_err(refus_ecriture)?
        {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        self.numeros_for_actor(etab, actor, role).await
    }

    pub async fn supprimer_numero_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<NumeroDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_annuaire_tel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        self.numeros_for_actor(etab, actor, role).await
    }

    /// Ajoute ou met à jour (même libellé) ; une ligne refusée n'arrête pas les autres.
    pub async fn importer_numeros_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        body: &ImportNumerosBody,
    ) -> Result<ImportNumerosResultat, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let (colonnes, lignes) = lire(&body.contenu).map_err(invalide)?;
        let mut r = ImportNumerosResultat::default();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for (no, brute) in lignes {
            let existant: Option<Ligne> = sqlx::query_as(&format!(
                "SELECT {COLONNES} FROM ent_annuaire_tel WHERE etablissement_id = $1 AND lower(libelle) = lower($2)"
            ))
            .bind(etab)
            .bind(brute.libelle.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let existant = existant.map(dto);
            let complete = match &existant {
                Some(e) => colonnes.completer(brute, e),
                None => brute,
            };
            let b = match normaliser(&complete) {
                Ok(b) => b,
                Err(raison) => {
                    r.refusees.push(format!("Ligne {no} : {raison}"));
                    continue;
                }
            };
            ecrire(&mut tx, etab, existant.as_ref().map(|e| e.id), &b)
                .await
                .map_err(refus_ecriture)?;
            if existant.is_some() {
                r.mis_a_jour += 1;
            } else {
                r.ajoutes += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_tableau_et_refuse_les_numeros_douteux() {
        let (_, v) =
            lire("Libellé\tPoste\tPortable\tMots\nVie scolaire\t214\t\tCPE, absences\n").unwrap();
        let b = normaliser(&v[0].1).unwrap();
        assert_eq!(
            (b.libelle.as_str(), b.categorie.as_str(), b.poste.as_deref()),
            ("Vie scolaire", "service", Some("214"))
        );
        assert!(normaliser(&EnregistrerNumeroBody {
            libelle: "X".into(),
            ..Default::default()
        })
        .is_err());
        let douteux = EnregistrerNumeroBody {
            libelle: "X".into(),
            poste: Some("appeler Jo".into()),
            ..Default::default()
        };
        assert!(normaliser(&douteux).is_err());
        assert!(lire("Poste\n12").is_err());
    }
}
