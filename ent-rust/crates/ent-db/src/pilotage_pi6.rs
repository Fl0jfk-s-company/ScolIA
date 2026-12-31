//! Socle 47 (pilotage), lots PI5 et PI6 : rapports aux instances et campagnes d'enquête. Les chiffres viennent de la porte unique, avec les
//! droits de la personne qui remplit ou fige ; une cellule non diffusable n'est jamais recopiée. Une valeur calculée ne se corrige pas à
//! la main (R-PI17) : on la corrige dans le module d'origine puis on ouvre une nouvelle version.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::pilotage::Diffusion;
use domain_eleve::DomainError;
use ent_auth::Action;
use std::collections::HashMap;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Trames de rapport prêtes : (code, libellé, sections (titre, indicateur)).
pub const TRAMES: [(&str, &str, &[(&str, Option<&str>)]); 4] = [
    (
        "pedagogique",
        "Rapport annuel sur le fonctionnement pédagogique",
        &[
            ("Effectifs", Some("effectifs.au_jour")),
            ("Structure", Some("structure.divisions")),
            ("Assiduité", Some("assiduite.taux_absence")),
            ("Climat et vie de l'élève", None),
            ("Projet d'établissement et perspectives", None),
        ],
    ),
    (
        "tutelle",
        "Bilan annuel à l'OGEC et à la tutelle",
        &[
            ("Effectifs", Some("effectifs.au_jour")),
            ("Entrées en cours d'année", Some("effectifs.entrees")),
            ("Sorties en cours d'année", Some("effectifs.sorties")),
            ("Assiduité", Some("assiduite.taux_absence")),
            ("Finances et perspectives", None),
        ],
    ),
    (
        "absenteisme",
        "Bilan de l'absentéisme",
        &[("Taux d'absentéisme", Some("assiduite.taux_absenteisme_depp")), ("Actions engagées", None)],
    ),
    ("rentree", "Bilan de rentrée", &[("Effectifs", Some("effectifs.au_jour")), ("Divisions", Some("structure.divisions")), ("Organisation", None)]),
];

/// Modèles d'enquête : (code, libellé, indicateurs qui pré-remplissent).
pub const ENQUETES: [(&str, &str, &[&str]); 4] = [
    ("EQ-01", "Constat de rentrée (effectifs)", &["effectifs.au_jour", "structure.divisions"]),
    ("EQ-02", "Absentéisme (DEPP)", &["assiduite.taux_absenteisme_depp"]),
    ("EQ-07", "Bilan de l'absentéisme au conseil", &["assiduite.taux_absence"]),
    ("EQ-12", "Enquête ponctuelle (rubriques saisies)", &[]),
];

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Rapport {
    pub id: Uuid,
    pub trame: String,
    pub titre: String,
    pub periode_id: Uuid,
    pub etat: String,
    pub fige_le: Option<DateTime<Utc>>,
    pub instance_libelle: Option<String>,
    pub seance_le: Option<NaiveDate>,
    pub reference_deliberation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Section {
    pub id: Uuid,
    pub titre: String,
    pub texte: String,
    pub indicateur_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RapportDetail {
    pub rapport: Rapport,
    /// Sections et leurs chiffres (figés si le rapport l'est, sinon du moment).
    pub sections: Vec<(Section, Vec<(String, String)>)>,
    pub errata: Vec<(String, DateTime<Utc>)>,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Campagne {
    pub id: Uuid,
    pub modele: String,
    pub libelle: String,
    pub echeance: NaiveDate,
    pub etat: String,
    pub version: i32,
    pub transmise_le: Option<NaiveDate>,
    pub canal: Option<String>,
    pub date_reference: Option<NaiveDate>,
    /// Élèves arrivés et partis depuis la date de référence : hors des chiffres, présentés à part.
    pub entres_apres: i64,
    pub sortis_apres: i64,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct LigneEnquete {
    pub id: Uuid,
    pub rubrique: String,
    pub valeur: Option<String>,
    pub source: String,
    pub explication: Option<String>,
    /// La même rubrique dans la campagne précédente du même modèle.
    pub precedent: Option<String>,
}

const SELECT_RAPPORT: &str =
    "SELECT id, trame, titre, periode_id, etat, fige_le, instance_libelle, seance_le, reference_deliberation FROM pil_rapport";

fn echappe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl PgEnt {
    async fn pi6_exiger(&self, etab: Uuid, acteur: Uuid, role: &str, actions: &[Action]) -> Result<(), EntDbError> {
        for a in actions {
            if self.a_action_etablissement(etab, acteur, role, *a).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    /// Cellules affichables d'un indicateur : (nom de cellule, texte de la valeur ou `None` si non diffusable).
    async fn pi6_cellules(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, periode: Uuid) -> Result<Vec<(String, Option<String>)>, EntDbError> {
        let valeurs = self.pilotage_valeur(etab, acteur, role, code, periode).await?;
        let ids: Vec<Uuid> = valeurs.iter().filter_map(|v| v.modalite_1).collect();
        let noms: HashMap<Uuid, String> = self.pilotage_modalites_libelles(etab, acteur, role, &ids).await?.into_iter().collect();
        Ok(valeurs
            .iter()
            .filter(|v| v.modalite_2.is_none())
            .map(|v| {
                let nom = v.modalite_1.and_then(|m| noms.get(&m).cloned()).unwrap_or_else(|| "Établissement".into());
                let texte = (v.diffusion == Diffusion::Publiable)
                    .then(|| v.taux.as_ref().map(|t| t.texte()).or_else(|| v.numerateur.map(|n| format!("{n}").replace('.', ","))))
                    .flatten();
                (nom, texte)
            })
            .collect())
    }

    async fn pi6_libelle(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str) -> Result<Option<String>, EntDbError> {
        Ok(self.pilotage_catalogue(etab, acteur, role).await?.into_iter().find(|i| i.code == code).map(|i| i.libelle))
    }

    // ── Rapports ──

    pub async fn pilotage_rapports(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Rapport>, EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageRapportsLire]).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!("{SELECT_RAPPORT} WHERE etablissement_id = $1 ORDER BY cree_le DESC LIMIT 100"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    pub async fn pilotage_rapport_creer(&self, etab: Uuid, acteur: Uuid, role: &str, trame: &str, periode: Uuid) -> Result<Uuid, EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageRapportsRediger]).await?;
        let (_, titre, sections) = TRAMES.iter().find(|t| t.0 == trame).ok_or_else(|| refus("trame inconnue"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO pil_rapport (id, etablissement_id, trame, titre, periode_id) \
             SELECT $1, $2, $3, $4, p.id FROM pil_periode p WHERE p.etablissement_id = $2 AND p.id = $5",
        )
        .bind(id)
        .bind(etab)
        .bind(trame)
        .bind(*titre)
        .bind(periode)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        for (ordre, (t, code)) in sections.iter().enumerate() {
            sqlx::query("INSERT INTO pil_rapport_section (id, etablissement_id, rapport_id, ordre, titre, indicateur_code) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(ordre as i32)
                .bind(*t)
                .bind(*code)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Modifie le texte d'une section, la retire, ou en ajoute une (`section = None`). Rapport en brouillon seulement.
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_rapport_section(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        rapport: Uuid,
        section: Option<Uuid>,
        titre: &str,
        texte: &str,
        indicateur: Option<&str>,
        retirer: bool,
    ) -> Result<(), EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageRapportsRediger]).await?;
        let titre = titre.trim();
        if !retirer && (titre.is_empty() || titre.chars().count() > 200 || texte.chars().count() > 5000) {
            return Err(refus("titre requis ; 5 000 caractères au plus"));
        }
        if let Some(c) = indicateur {
            if self.pi6_libelle(etab, acteur, role, c).await?.is_none() {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let brouillon: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM pil_rapport WHERE etablissement_id = $1 AND id = $2 AND etat = 'brouillon' FOR UPDATE")
                .bind(etab)
                .bind(rapport)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if brouillon.is_none() {
            return Err(introuvable());
        }
        let n = match section {
            Some(s) if retirer => sqlx::query("UPDATE pil_rapport_section SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND rapport_id = $3")
                .bind(etab)
                .bind(s)
                .bind(rapport)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected(),
            Some(s) => sqlx::query(
                "UPDATE pil_rapport_section SET titre = $4, texte = $5, indicateur_code = $6, modifie_le = now() \
                  WHERE etablissement_id = $1 AND id = $2 AND rapport_id = $3 AND retire_le IS NULL",
            )
            .bind(etab)
            .bind(s)
            .bind(rapport)
            .bind(titre)
            .bind(texte)
            .bind(indicateur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected(),
            None => sqlx::query(
                "INSERT INTO pil_rapport_section (id, etablissement_id, rapport_id, ordre, titre, texte, indicateur_code) \
                 SELECT $1, $2, $3, COALESCE(max(ordre), -1) + 1, $4, $5, $6 FROM pil_rapport_section WHERE etablissement_id = $2 AND rapport_id = $3",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(rapport)
            .bind(titre)
            .bind(texte)
            .bind(indicateur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected(),
        };
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Le rapport et ses chiffres. Brouillon : valeurs du moment avec les droits du lecteur. Figé : la copie faite à la validation.
    pub async fn pilotage_rapport(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<RapportDetail, EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageRapportsLire]).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rapport: Rapport = sqlx::query_as(&format!("{SELECT_RAPPORT} WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let sections: Vec<Section> = sqlx::query_as(
            "SELECT id, titre, texte, indicateur_code FROM pil_rapport_section WHERE etablissement_id = $1 AND rapport_id = $2 AND retire_le IS NULL ORDER BY ordre",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let figes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT c.section_id, c.cellule, c.valeur FROM pil_rapport_chiffre c \
               JOIN pil_rapport_section s ON s.etablissement_id = c.etablissement_id AND s.id = c.section_id \
              WHERE c.etablissement_id = $1 AND s.rapport_id = $2 ORDER BY c.ordre",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let errata: Vec<(String, DateTime<Utc>)> =
            sqlx::query_as("SELECT texte, cree_le FROM pil_rapport_erratum WHERE etablissement_id = $1 AND rapport_id = $2 ORDER BY cree_le")
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        drop(tx);
        let visibles = self.pilotage_catalogue(etab, acteur, role).await?;
        let mut sortie = Vec::with_capacity(sections.len());
        for s in sections {
            let chiffres = match &s.indicateur_code {
                // Un indicateur que le lecteur ne voit pas ne lui est pas montré, même figé.
                Some(c) if !visibles.iter().any(|i| &i.code == c) => Vec::new(),
                _ if rapport.etat == "fige" => figes.iter().filter(|f| f.0 == s.id).map(|f| (f.1.clone(), f.2.clone())).collect(),
                Some(c) => self
                    .pi6_cellules(etab, acteur, role, c, rapport.periode_id)
                    .await?
                    .into_iter()
                    .map(|(n, v)| (n, v.unwrap_or_else(|| "non diffusé".into())))
                    .collect(),
                None => Vec::new(),
            };
            sortie.push((s, chiffres));
        }
        Ok(RapportDetail { rapport, sections: sortie, errata })
    }

    /// Fige les chiffres et le texte : plus rien ne se modifie ensuite, seuls des errata datés s'ajoutent.
    pub async fn pilotage_rapport_figer(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageRapportsValider]).await?;
        let detail = self.pilotage_rapport(etab, acteur, role, id).await?;
        if detail.rapport.etat != "brouillon" {
            return Err(refus("ce rapport est déjà figé"));
        }
        for (s, chiffres) in &detail.sections {
            if let Some(c) = &s.indicateur_code {
                if chiffres.is_empty() && self.pi6_libelle(etab, acteur, role, c).await?.is_none() {
                    return Err(refus("une section porte un indicateur que vous ne pouvez pas lire : retirez-la ou faites figer par une autre personne"));
                }
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE pil_rapport SET etat = 'fige', fige_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'brouillon'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        for (s, chiffres) in &detail.sections {
            for (ordre, (cellule, valeur)) in chiffres.iter().enumerate() {
                sqlx::query("INSERT INTO pil_rapport_chiffre (id, etablissement_id, section_id, ordre, cellule, valeur) VALUES ($1,$2,$3,$4,$5,$6)")
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(s.id)
                    .bind(ordre as i32)
                    .bind(cellule)
                    .bind(valeur)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)
    }

    /// Rattache un rapport figé à une séance d'instance, ou ajoute un erratum.
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_rapport_suite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        instance: Option<&str>,
        seance: Option<NaiveDate>,
        reference: Option<&str>,
        erratum: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageRapportsValider]).await?;
        let propre = |s: Option<&str>| s.map(str::trim).filter(|x| !x.is_empty()).map(str::to_string);
        let (instance, reference, erratum) = (propre(instance), propre(reference), propre(erratum));
        if instance.as_ref().is_some_and(|x| x.chars().count() > 120)
            || reference.as_ref().is_some_and(|x| x.chars().count() > 120)
            || erratum.as_ref().is_some_and(|x| x.chars().count() > 1000)
        {
            return Err(refus("texte trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE pil_rapport SET instance_libelle = COALESCE($3, instance_libelle), seance_le = COALESCE($4, seance_le), \
                    reference_deliberation = COALESCE($5, reference_deliberation), modifie_le = now() \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'fige'",
        )
        .bind(etab)
        .bind(id)
        .bind(instance)
        .bind(seance)
        .bind(reference)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        if let Some(t) = erratum {
            sqlx::query("INSERT INTO pil_rapport_erratum (id, etablissement_id, rapport_id, texte, auteur_user_id) VALUES ($1,$2,$3,$4,$5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(t)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    /// Page HTML autonome du rapport, à imprimer ou enregistrer en PDF depuis le navigateur.
    pub async fn pilotage_rapport_html(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<String, EntDbError> {
        let d = self.pilotage_rapport(etab, acteur, role, id).await?;
        let mut h = format!(
            "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><title>{t}</title><style>body{{font-family:sans-serif;max-width:48rem;margin:2rem auto}}td,th{{border:1px solid #999;padding:.2rem .6rem;text-align:left}}table{{border-collapse:collapse}}p{{white-space:pre-wrap}}</style><h1>{t}</h1>",
            t = echappe(&d.rapport.titre)
        );
        if d.rapport.etat != "fige" {
            h.push_str("<p><strong>Brouillon : chiffres non figés.</strong></p>");
        }
        if let Some(i) = &d.rapport.instance_libelle {
            h.push_str(&format!("<p>Présenté à : {}</p>", echappe(i)));
        }
        for (s, chiffres) in &d.sections {
            h.push_str(&format!("<h2>{}</h2><p>{}</p>", echappe(&s.titre), echappe(&s.texte)));
            if !chiffres.is_empty() {
                h.push_str("<table><tr><th>Cellule</th><th>Valeur</th></tr>");
                for (c, v) in chiffres {
                    h.push_str(&format!("<tr><td>{}</td><td>{}</td></tr>", echappe(c), echappe(v)));
                }
                h.push_str("</table>");
            }
        }
        for (t, date) in &d.errata {
            h.push_str(&format!("<p><strong>Erratum du {} :</strong> {}</p>", date.format("%d/%m/%Y"), echappe(t)));
        }
        h.push_str("</html>");
        Ok(h)
    }

    // ── Enquêtes ──

    pub async fn pilotage_campagnes(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Campagne>, EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageEnquetesLire]).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT c.id, c.modele, c.libelle, c.echeance, c.etat, c.version, c.transmise_le, c.canal, c.date_reference, \
                    (SELECT count(DISTINCT a.eleve_id) FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id \
                        AND a.date_debut > c.date_reference AND a.date_debut <= $2 AND NOT EXISTS (SELECT 1 FROM ent_affectation b \
                        WHERE b.etablissement_id = a.etablissement_id AND b.eleve_id = a.eleve_id AND b.annee_id = a.annee_id AND b.date_debut <= c.date_reference)) AS entres_apres, \
                    (SELECT count(DISTINCT a.eleve_id) FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id \
                        AND a.date_debut <= c.date_reference AND a.date_fin >= c.date_reference AND a.date_fin < $2 AND NOT EXISTS (SELECT 1 FROM ent_affectation b \
                        WHERE b.etablissement_id = a.etablissement_id AND b.eleve_id = a.eleve_id AND b.date_debut > c.date_reference \
                          AND b.date_debut <= a.date_fin + 1)) AS sortis_apres \
               FROM pil_enquete_campagne c \
              WHERE c.etablissement_id = $1 AND c.etat <> 'remplacee' ORDER BY c.echeance DESC, c.cree_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(domain_eleve::horloge::jour_paris())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Ouvre une campagne et la pré-remplit à la date de référence (la période), avec les droits de la personne qui l'ouvre.
    /// `precedent` : correction d'une réponse transmise (motif requis), l'ancienne reste.
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_campagne_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        modele: &str,
        periode: Uuid,
        echeance: NaiveDate,
        precedent: Option<Uuid>,
        motif: Option<&str>,
    ) -> Result<Uuid, EntDbError> {
        let droit = if precedent.is_some() { Action::PilotageEnquetesValider } else { Action::PilotageEnquetesGerer };
        self.pi6_exiger(etab, acteur, role, &[droit]).await?;
        let (_, libelle, codes) = ENQUETES.iter().find(|m| m.0 == modele).ok_or_else(|| refus("modèle inconnu"))?;
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if precedent.is_some() && motif.is_none() {
            return Err(refus("le motif de la correction est requis"));
        }
        let mut lignes: Vec<(String, Option<String>)> = Vec::new();
        for code in *codes {
            let Some(nom) = self.pi6_libelle(etab, acteur, role, code).await? else {
                return Err(refus("un indicateur de ce modèle ne vous est pas accessible"));
            };
            for (cellule, valeur) in self.pi6_cellules(etab, acteur, role, code, periode).await? {
                lignes.push((format!("{nom} · {cellule}"), valeur));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version = match precedent {
            Some(p) => {
                let v: Option<(i32,)> = sqlx::query_as(
                    "UPDATE pil_enquete_campagne SET etat = 'remplacee', modifie_le = now() \
                      WHERE etablissement_id = $1 AND id = $2 AND etat = 'transmise' AND modele = $3 RETURNING version",
                )
                .bind(etab)
                .bind(p)
                .bind(modele)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                v.ok_or_else(introuvable)?.0 + 1
            }
            None => 1,
        };
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO pil_enquete_campagne (id, etablissement_id, modele, libelle, periode_id, echeance, version, precedent_id, motif, date_reference) \
             SELECT $1, $2, $3, $4, p.id, $6, $7, $8, $9, LEAST(p.fin, $10) FROM pil_periode p WHERE p.etablissement_id = $2 AND p.id = $5",
        )
        .bind(id)
        .bind(etab)
        .bind(modele)
        .bind(*libelle)
        .bind(periode)
        .bind(echeance)
        .bind(version)
        .bind(precedent)
        .bind(motif)
        .bind(domain_eleve::horloge::jour_paris())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        for (ordre, (rubrique, valeur)) in lignes.iter().enumerate() {
            sqlx::query("INSERT INTO pil_enquete_ligne (id, etablissement_id, campagne_id, ordre, rubrique, valeur, source) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(ordre as i32)
                .bind(rubrique)
                .bind(valeur)
                .bind(if valeur.is_some() { "calcul" } else { "saisie" })
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// **Passage quotidien** : à 15 puis 3 jours de l'échéance d'une réponse non transmise, prévient ceux qui préparent les
    /// enquêtes. Rend le nombre de campagnes rappelées.
    pub async fn pilotage_enquetes_rappels_systeme(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dues: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, libelle, echeance FROM pil_enquete_campagne \
              WHERE etablissement_id = $1 AND etat IN ('en_preparation', 'a_valider', 'validee') AND (echeance - $2::date) IN (15, 3)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if dues.is_empty() {
            return Ok(0);
        }
        let comptes = crate::acces_controle::comptes_avec_action(self, &mut tx, etab, jour, Action::PilotageEnquetesPreparer).await?;
        for (id, libelle, echeance) in &dues {
            let corps = format!("Réponse à transmettre avant le {}.", echeance.format("%d/%m/%Y"));
            crate::notif_modules::notifier_comptes(
                &mut tx,
                &crate::notif_modules::Avis {
                    etablissement_id: etab,
                    kind: "pilotage.enquete_echeance",
                    titre: libelle,
                    corps: &corps,
                    eleve_id: None,
                    objet_id: *id,
                    cle: format!("pilotage.enquete_echeance:{id}:{jour}"),
                },
                &comptes,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(dues.len())
    }

    pub async fn pilotage_campagne_lignes(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<Vec<LigneEnquete>, EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageEnquetesPreparer, Action::PilotageEnquetesValider]).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT l.id, l.rubrique, l.valeur, l.source, l.explication, \
                    (SELECT a.valeur FROM pil_enquete_ligne a JOIN pil_enquete_campagne p ON p.etablissement_id = a.etablissement_id AND p.id = a.campagne_id \
                      WHERE a.etablissement_id = l.etablissement_id AND a.rubrique = l.rubrique AND p.modele = c.modele AND p.etat <> 'remplacee' \
                        AND p.periode_id <> c.periode_id AND p.cree_le < c.cree_le ORDER BY p.cree_le DESC LIMIT 1) AS precedent \
               FROM pil_enquete_ligne l JOIN pil_enquete_campagne c ON c.etablissement_id = l.etablissement_id AND c.id = l.campagne_id \
              WHERE l.etablissement_id = $1 AND l.campagne_id = $2 ORDER BY l.ordre",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Saisit une rubrique non calculée, ajoute une rubrique (`ligne = None`), ou explique un chiffre calculé sans le changer.
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_campagne_saisir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        ligne: Option<Uuid>,
        rubrique: Option<&str>,
        valeur: Option<&str>,
        explication: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.pi6_exiger(etab, acteur, role, &[Action::PilotageEnquetesPreparer]).await?;
        let propre = |s: Option<&str>| s.map(str::trim).filter(|x| !x.is_empty()).map(str::to_string);
        let (rubrique, valeur, explication) = (propre(rubrique), propre(valeur), propre(explication));
        if rubrique.as_ref().is_some_and(|x| x.chars().count() > 300)
            || valeur.as_ref().is_some_and(|x| x.chars().count() > 200)
            || explication.as_ref().is_some_and(|x| x.chars().count() > 500)
        {
            return Err(refus("texte trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouverte: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM pil_enquete_campagne WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_preparation' FOR UPDATE",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte.is_none() {
            return Err(introuvable());
        }
        let n = match ligne {
            Some(l) => sqlx::query(
                "UPDATE pil_enquete_ligne SET valeur = CASE WHEN source = 'saisie' THEN COALESCE($4, valeur) ELSE valeur END, \
                        explication = COALESCE($5, explication), modifie_le = now() \
                  WHERE etablissement_id = $1 AND campagne_id = $2 AND id = $3 AND ($4::text IS NULL OR source = 'saisie')",
            )
            .bind(etab)
            .bind(campagne)
            .bind(l)
            .bind(valeur)
            .bind(explication)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected(),
            None => {
                let rubrique = rubrique.ok_or_else(|| refus("l'intitulé de la rubrique est requis"))?;
                sqlx::query(
                    "INSERT INTO pil_enquete_ligne (id, etablissement_id, campagne_id, ordre, rubrique, valeur, source, explication) \
                     SELECT $1, $2, $3, COALESCE(max(ordre), -1) + 1, $4, $5, 'saisie', $6 FROM pil_enquete_ligne WHERE etablissement_id = $2 AND campagne_id = $3",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(campagne)
                .bind(rubrique)
                .bind(valeur)
                .bind(explication)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected()
            }
        };
        if n == 0 {
            return Err(refus("un chiffre calculé ne se corrige pas ici : corrigez dans le module d'origine, puis rouvrez une campagne"));
        }
        tx.commit().await.map_err(db)
    }

    /// Avance la campagne : soumettre, valider, renvoyer, transmettre (date et canal), clore sans réponse.
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_campagne_etape(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etape: &str,
        date: Option<NaiveDate>,
        texte: Option<&str>,
    ) -> Result<(), EntDbError> {
        let (droit, depuis, vers) = match etape {
            "soumettre" => (Action::PilotageEnquetesPreparer, "en_preparation", "a_valider"),
            "valider" => (Action::PilotageEnquetesValider, "a_valider", "validee"),
            "renvoyer" => (Action::PilotageEnquetesValider, "a_valider", "en_preparation"),
            "transmettre" => (Action::PilotageEnquetesPreparer, "validee", "transmise"),
            "clore" => (Action::PilotageEnquetesGerer, "en_preparation", "close_sans_reponse"),
            _ => return Err(refus("étape inconnue")),
        };
        self.pi6_exiger(etab, acteur, role, &[droit]).await?;
        let texte = texte.map(str::trim).filter(|t| !t.is_empty());
        if texte.is_some_and(|t| t.chars().count() > 120) {
            return Err(refus("120 caractères au plus"));
        }
        if etape == "transmettre" && (date.is_none() || texte.is_none()) {
            return Err(refus("la date et le canal de transmission sont requis"));
        }
        if matches!(etape, "renvoyer" | "clore") && texte.is_none() {
            return Err(refus("le motif est requis"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if etape == "soumettre" {
            let (vides,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM pil_enquete_ligne WHERE etablissement_id = $1 AND campagne_id = $2 AND valeur IS NULL AND explication IS NULL",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if vides > 0 {
                return Err(refus("des rubriques sont vides sans explication"));
            }
        }
        let n = sqlx::query(
            "UPDATE pil_enquete_campagne SET etat = $4, modifie_le = now(), \
                    transmise_le = CASE WHEN $4 = 'transmise' THEN $5 ELSE transmise_le END, \
                    canal = CASE WHEN $4 = 'transmise' THEN $6 ELSE canal END, \
                    motif = CASE WHEN $4 IN ('en_preparation', 'close_sans_reponse') THEN $6 ELSE motif END \
              WHERE etablissement_id = $1 AND id = $2 AND etat = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(depuis)
        .bind(vers)
        .bind(date)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("la campagne n'est plus à cette étape"));
        }
        tx.commit().await.map_err(db)
    }
}
