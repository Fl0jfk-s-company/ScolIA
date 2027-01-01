//! Socle 47 (pilotage), lots PI8 et PI11 : vigies de tendance et objectifs. Toute valeur lue sort de la porte unique `pilotage_valeur`,
//! pour la cellule « établissement » seulement ; une cellule masquée ne déclenche rien et ne nourrit aucune trajectoire (sinon le
//! déclenchement révélerait ce que le seuil protège). Une vigie ne vise jamais une personne.

use crate::acces_controle::comptes_avec_action;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::pilotage::Diffusion;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Vigie {
    pub id: Uuid,
    pub indicateur_code: String,
    pub sens: String,
    pub seuil: f64,
    pub active: bool,
    pub regle: String,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Declenchement {
    pub id: Uuid,
    pub indicateur_code: String,
    pub sens: String,
    pub seuil: f64,
    pub valeur: f64,
    pub etat: String,
    pub commentaire: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub cree_le: DateTime<Utc>,
    pub periode_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Objectif {
    pub id: Uuid,
    pub intitule: String,
    pub axe: String,
    pub responsable: String,
    pub indicateur_code: String,
    pub valeur_depart: Option<f64>,
    pub cible: f64,
    pub echeance: NaiveDate,
    pub statut: String,
    pub version: i32,
    pub adopte_le: Option<NaiveDate>,
    pub instance_reference: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NouvelObjectif {
    pub intitule: String,
    pub axe: String,
    pub responsable: String,
    pub indicateur_code: String,
    pub valeur_depart: Option<f64>,
    pub cible: f64,
    pub echeance: NaiveDate,
}

impl PgEnt {
    async fn pi8_exiger(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn pi8_indicateur_visible(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str) -> Result<(), EntDbError> {
        if self.pilotage_catalogue(etab, acteur, role).await?.iter().any(|i| i.code == code) {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Valeur de l'établissement pour un indicateur et une période : le taux en pourcentage quand il y en a un, sinon le nombre.
    /// `None` si rien n'est calculé ou si la cellule n'est pas diffusable.
    pub async fn pilotage_mesure(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, periode: Uuid) -> Result<Option<f64>, EntDbError> {
        let valeurs = self.pilotage_valeur(etab, acteur, role, code, periode).await?;
        Ok(valeurs
            .iter()
            .find(|v| v.modalite_1.is_none() && v.diffusion == Diffusion::Publiable)
            .and_then(|v| v.taux.as_ref().map(|t| t.dixiemes as f64 / 10.0).or(v.numerateur)))
    }

    /// La borne franchie par la valeur selon la règle de la vigie ; `None` si elle ne se déclenche pas, ou si le passé
    /// nécessaire n'est pas calculé ou pas diffusable.
    async fn pi8_borne(&self, etab: Uuid, acteur: Uuid, role: &str, v: &Vigie, periode: Uuid, valeur: f64) -> Result<Option<f64>, EntDbError> {
        let au_dessus = v.sens == "au_dessus";
        let franchit = |x: f64, borne: f64| if au_dessus { x > borne } else { x < borne };
        if v.regle == "seuil" {
            return Ok(franchit(valeur, v.seuil).then_some(v.seuil));
        }
        // Mêmes dates les trois années précédentes, ou les deux périodes précédentes de même nature.
        let requete = if v.regle == "ecart_3_ans" {
            "SELECT p.id FROM pil_periode c JOIN pil_periode p ON p.etablissement_id = c.etablissement_id AND p.nature = c.nature \
              WHERE c.etablissement_id = $1 AND c.id = $2 AND p.debut IN ((c.debut - interval '1 year')::date, (c.debut - interval '2 years')::date, (c.debut - interval '3 years')::date)"
        } else {
            "SELECT p.id FROM pil_periode c JOIN pil_periode p ON p.etablissement_id = c.etablissement_id AND p.nature = c.nature AND p.fin < c.debut \
              WHERE c.etablissement_id = $1 AND c.id = $2 ORDER BY p.debut DESC LIMIT 2"
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let passees: Vec<(Uuid,)> = sqlx::query_as(requete).bind(etab).bind(periode).fetch_all(&mut *tx).await.map_err(db)?;
        drop(tx);
        let mut mesures = Vec::new();
        for (p,) in passees {
            if let Some(x) = self.pilotage_mesure(etab, acteur, role, &v.indicateur_code, p).await? {
                mesures.push(x);
            }
        }
        if v.regle == "ecart_3_ans" {
            if mesures.is_empty() {
                return Ok(None);
            }
            let moyenne = mesures.iter().sum::<f64>() / mesures.len() as f64;
            let borne = if au_dessus { moyenne + v.seuil } else { moyenne - v.seuil };
            Ok(franchit(valeur, borne).then_some(borne))
        } else {
            let tient = mesures.len() == 2 && franchit(valeur, v.seuil) && mesures.iter().all(|x| franchit(*x, v.seuil));
            Ok(tient.then_some(v.seuil))
        }
    }

    // ── Vigies ──

    pub async fn pilotage_vigies(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Vigie>, EntDbError> {
        self.pi8_exiger(etab, acteur, role, Action::PilotageVigiesLire).await?;
        let visibles = self.pilotage_catalogue(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Vigie> = sqlx::query_as(
            "SELECT id, indicateur_code, sens, seuil, active, regle FROM pil_vigie WHERE etablissement_id = $1 ORDER BY indicateur_code, sens",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().filter(|v| visibles.iter().any(|i| i.code == v.indicateur_code)).collect())
    }

    /// Active ou règle une vigie (une par indicateur et par sens).
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_vigie_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        sens: &str,
        seuil: f64,
        active: bool,
        regle: &str,
    ) -> Result<(), EntDbError> {
        self.pi8_exiger(etab, acteur, role, Action::PilotageVigiesGerer).await?;
        if !matches!(sens, "au_dessus" | "en_dessous") || !matches!(regle, "seuil" | "ecart_3_ans" | "trois_periodes") || !seuil.is_finite() || seuil < 0.0 {
            return Err(refus("seuil ou sens invalide"));
        }
        self.pi8_indicateur_visible(etab, acteur, role, code).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO pil_vigie (id, etablissement_id, indicateur_code, sens, seuil, active, regle) VALUES ($1,$2,$3,$4,$5,$6,$7) \
             ON CONFLICT (etablissement_id, indicateur_code, sens) DO UPDATE SET seuil = $5, active = $6, regle = $7, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(code)
        .bind(sens)
        .bind(seuil)
        .bind(active)
        .bind(regle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Confronte les vigies actives à la période (idempotent : une alerte par vigie et par période), puis rend les alertes non closes
    /// et les closes de cette période, pour les seuls indicateurs que le lecteur voit.
    pub async fn pilotage_vigies_alertes(&self, etab: Uuid, acteur: Uuid, role: &str, periode: Uuid) -> Result<Vec<Declenchement>, EntDbError> {
        let vigies = self.pilotage_vigies(etab, acteur, role).await?;
        for v in vigies.iter().filter(|v| v.active) {
            let Some(valeur) = self.pilotage_mesure(etab, acteur, role, &v.indicateur_code, periode).await? else {
                continue;
            };
            let Some(borne) = self.pi8_borne(etab, acteur, role, v, periode, valeur).await? else {
                continue;
            };
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO pil_vigie_declenchement (id, etablissement_id, vigie_id, periode_id, valeur, seuil) VALUES ($1,$2,$3,$4,$5,$6) \
                 ON CONFLICT (etablissement_id, vigie_id, periode_id) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(v.id)
            .bind(periode)
            .bind(valeur)
            .bind(borne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Declenchement> = sqlx::query_as(
            "SELECT d.id, v.indicateur_code, v.sens, d.seuil, d.valeur, d.etat, d.commentaire, p.debut, p.fin, d.cree_le, d.periode_id \
               FROM pil_vigie_declenchement d \
               JOIN pil_vigie v ON v.etablissement_id = d.etablissement_id AND v.id = d.vigie_id \
               JOIN pil_periode p ON p.etablissement_id = d.etablissement_id AND p.id = d.periode_id \
              WHERE d.etablissement_id = $1 AND (d.etat <> 'close' OR d.periode_id = $2) ORDER BY d.cree_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        // La valeur d'une alerte est une copie : elle n'est rendue que si la cellule est encore diffusable (seuil relevé depuis).
        let mut diffusables: std::collections::HashMap<(String, Uuid), bool> = std::collections::HashMap::new();
        let mut sortie = Vec::with_capacity(l.len());
        for d in l {
            if !vigies.iter().any(|v| v.indicateur_code == d.indicateur_code) {
                continue;
            }
            let cle = (d.indicateur_code.clone(), d.periode_id);
            let visible = match diffusables.get(&cle) {
                Some(v) => *v,
                None => {
                    let v = self.pilotage_mesure(etab, acteur, role, &cle.0, cle.1).await?.is_some();
                    diffusables.insert(cle, v);
                    v
                }
            };
            if visible {
                sortie.push(d);
            }
        }
        Ok(sortie)
    }

    /// **Passage quotidien** : confronte les vigies actives au mois en cours sans attendre qu'on ouvre l'écran, et prévient
    /// ceux qui lisent les vigies quand un seuil vient d'être franchi (le message ne porte aucune valeur). Les droits sont
    /// ceux d'un compte qui règle les vigies. Rend le nombre d'alertes nouvelles.
    pub async fn pilotage_vigies_passage_systeme(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        let (periode, acteur, role) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let (actives,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM pil_vigie WHERE etablissement_id = $1 AND active)")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !actives {
                return Ok(0);
            }
            let periode: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM pil_periode WHERE etablissement_id = $1 AND nature = 'mois' AND debut <= $2 AND fin >= $2 LIMIT 1")
                .bind(etab)
                .bind(jour)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            let Some((periode,)) = periode else { return Ok(0) };
            let comptes = comptes_avec_action(self, &mut tx, etab, jour, Action::PilotageVigiesGerer).await?;
            let choisi: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT user_id, role FROM ent_membership WHERE etablissement_id = $1 AND user_id = ANY($2) ORDER BY (role = 'direction') DESC, user_id LIMIT 1",
            )
            .bind(etab)
            .bind(&comptes)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some((acteur, role)) = choisi else { return Ok(0) };
            (periode, acteur, role)
        };
        let avant = self.pilotage_alertes_de_periode(etab, periode).await?;
        self.pilotage_vigies_alertes(etab, acteur, &role, periode).await?;
        let apres = self.pilotage_alertes_de_periode(etab, periode).await?;
        let nouvelles = usize::try_from(apres - avant).unwrap_or(0);
        if nouvelles > 0 {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let lecteurs = comptes_avec_action(self, &mut tx, etab, jour, Action::PilotageVigiesLire).await?;
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "pilotage.vigie",
                    titre: "Seuil de vigilance franchi",
                    corps: "Un indicateur de pilotage a franchi le seuil que vous avez fixé : voyez les vigies.",
                    eleve_id: None,
                    objet_id: periode,
                    cle: format!("pilotage.vigie:{periode}:{jour}"),
                },
                &lecteurs,
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(nouvelles)
    }

    async fn pilotage_alertes_de_periode(&self, etab: Uuid, periode: Uuid) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM pil_vigie_declenchement WHERE etablissement_id = $1 AND periode_id = $2")
            .bind(etab)
            .bind(periode)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        Ok(n)
    }

    /// Accuse, commente, clôt ou rouvre une alerte. La clôture exige de dire ce qui a été fait.
    pub async fn pilotage_vigie_suivre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etat: &str,
        commentaire: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.pi8_exiger(etab, acteur, role, Action::PilotageVigiesLire).await?;
        if !matches!(etat, "ouverte" | "accusee" | "close") {
            return Err(refus("état inconnu"));
        }
        let commentaire = commentaire.map(str::trim).filter(|c| !c.is_empty());
        if commentaire.is_some_and(|c| c.chars().count() > 1000) {
            return Err(refus("commentaire de 1 000 caractères au plus"));
        }
        // On n'agit que sur l'alerte d'un indicateur qu'on voit.
        let mut lecture = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let code: Option<(String,)> = sqlx::query_as(
            "SELECT v.indicateur_code FROM pil_vigie_declenchement d \
               JOIN pil_vigie v ON v.etablissement_id = d.etablissement_id AND v.id = d.vigie_id \
              WHERE d.etablissement_id = $1 AND d.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *lecture)
        .await
        .map_err(db)?;
        drop(lecture);
        let (code,) = code.ok_or_else(introuvable)?;
        self.pi8_indicateur_visible(etab, acteur, role, &code).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE pil_vigie_declenchement SET etat = $3, commentaire = COALESCE($4, commentaire), modifie_le = now(), modifie_par_user_id = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND ($3 <> 'close' OR COALESCE($4, commentaire) IS NOT NULL)",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .bind(commentaire)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(if etat == "close" { refus("dites ce qui a été fait avant de clore") } else { introuvable() });
        }
        tx.commit().await.map_err(db)
    }

    // ── Objectifs ──

    /// Objectifs en vigueur et passés (les versions remplacées ne sont pas listées).
    pub async fn pilotage_objectifs(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Objectif>, EntDbError> {
        let visibles = self.pilotage_catalogue(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Objectif> = sqlx::query_as(
            "SELECT id, intitule, axe, responsable, indicateur_code, valeur_depart, cible, echeance, statut, version, adopte_le, instance_reference \
               FROM pil_objectif WHERE etablissement_id = $1 AND statut <> 'revise' ORDER BY axe, echeance, intitule",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().filter(|o| visibles.iter().any(|i| i.code == o.indicateur_code)).collect())
    }

    /// Crée un objectif, ou révise `precedent` : l'ancienne version reste en base, marquée révisée.
    pub async fn pilotage_objectif_fixer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: NouvelObjectif,
        precedent: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.pi8_exiger(etab, acteur, role, Action::PilotageObjectifsGerer).await?;
        let intitule = o.intitule.trim();
        if intitule.is_empty() || intitule.chars().count() > 200 || o.axe.chars().count() > 200 || o.responsable.chars().count() > 120 {
            return Err(refus("intitulé requis ; textes trop longs refusés"));
        }
        if !o.cible.is_finite() || o.cible < 0.0 || o.valeur_depart.is_some_and(|v| !v.is_finite()) {
            return Err(refus("cible invalide"));
        }
        self.pi8_indicateur_visible(etab, acteur, role, &o.indicateur_code).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version = match precedent {
            Some(p) => {
                let v: Option<(i32,)> = sqlx::query_as(
                    "UPDATE pil_objectif SET statut = 'revise', modifie_le = now() \
                      WHERE etablissement_id = $1 AND id = $2 AND statut IN ('propose', 'adopte') RETURNING version",
                )
                .bind(etab)
                .bind(p)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                v.ok_or_else(introuvable)?.0 + 1
            }
            None => 1,
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO pil_objectif (id, etablissement_id, intitule, axe, responsable, indicateur_code, valeur_depart, cible, echeance, version, precedent_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(intitule)
        .bind(o.axe.trim())
        .bind(o.responsable.trim())
        .bind(&o.indicateur_code)
        .bind(o.valeur_depart)
        .bind(o.cible)
        .bind(o.echeance)
        .bind(version)
        .bind(precedent)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Adoption (date et référence de la délibération), atteinte ou abandon (avec motif).
    pub async fn pilotage_objectif_statut(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        statut: &str,
        adopte_le: Option<NaiveDate>,
        texte: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.pi8_exiger(etab, acteur, role, Action::PilotageObjectifsGerer).await?;
        let texte = texte.map(str::trim).filter(|c| !c.is_empty());
        match statut {
            "adopte" if adopte_le.is_none() => return Err(refus("la date d'adoption est requise")),
            "abandonne" if texte.is_none() => return Err(refus("le motif d'abandon est requis")),
            "adopte" | "atteint" | "abandonne" => {}
            _ => return Err(refus("statut inconnu")),
        }
        if texte.is_some_and(|t| t.chars().count() > 200) {
            return Err(refus("200 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE pil_objectif SET statut = $3, adopte_le = CASE WHEN $3 = 'adopte' THEN $4 ELSE adopte_le END, \
                    instance_reference = CASE WHEN $3 = 'adopte' THEN $5 ELSE instance_reference END, \
                    motif = CASE WHEN $3 = 'abandonne' THEN $5 ELSE motif END, modifie_le = now() \
              WHERE etablissement_id = $1 AND id = $2 AND statut IN ('propose', 'adopte')",
        )
        .bind(etab)
        .bind(id)
        .bind(statut)
        .bind(adopte_le)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }
}
