//! Socle 30 (assistant IA), lot CH7b : base documentaire de l'établissement (migration 2635).
//!
//! Des entrées de documentation (titre, public visé, extrait de texte public) que l'assistant peut citer. Une entrée n'est servie que
//! **validée par une autre personne que son auteur** et **non retirée**, et seulement au public visé : ce filtre est **dans la requête**
//! (clause `WHERE`), jamais appliqué après coup, et un retrait agit dès la requête suivante. Le texte d'une entrée est une donnée non
//! fiable : à la création, un texte qui contient des consignes adressées à un modèle est refusé. Droit de gestion : `ia.parametrer`.
//! La recherche est ouverte à toute personne qui a `ia.utiliser` (contrôlé par `ia_decider` côté route).

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use crate::ia_journal::{
    ia_journal_ecrire, AlerteIa, CapaciteJournal, DecisionJournal, EntreeJournal,
};
use ent_ia::fournisseur::{Fournisseur, FournisseurNul};
use ent_ia::orchestrateur::{executer_tache, AlerteOrchestrateur, Entree, Origine, VueLue};
use ent_ia::politique::Mode;
use ent_ia::{Profil, Refus, Sensibilite};
use uuid::Uuid;

pub const TITRE_MAX: usize = 200;
pub const TEXTE_MAX: usize = 20_000;
pub const PUBLICS: &[&str] = &["personnels", "familles", "eleves", "tous"];
/// Nombre de résultats au plus pour une recherche.
pub const RESULTATS_MAX: i64 = 5;
/// Nombre d'extraits transmis au modèle au plus.
pub const EXTRAITS_MODELE_MAX: usize = 3;
/// Taille de la fenêtre de texte (caractères) autour de la correspondance : affichée / transmise au modèle.
const FENETRE_AFFICHEE: usize = 300;
const FENETRE_MODELE: usize = 3000;

/// Publics servis à un profil : le public propre à ce profil et « tous ».
pub fn publics_du_profil(p: Profil) -> [&'static str; 2] {
    match p {
        Profil::Personnel => ["personnels", "tous"],
        Profil::Responsable => ["familles", "tous"],
        Profil::EleveMajeur | Profil::EleveMineur => ["eleves", "tous"],
    }
}

/// Minuscule sans accent, **un caractère pour un caractère** (les positions restent alignées sur le texte d'origine).
fn plier(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| {
            let l = c.to_lowercase().next().unwrap_or(c);
            match l {
                'à' | 'â' | 'ä' => 'a',
                'ç' => 'c',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' => 'i',
                'ô' | 'ö' => 'o',
                'ù' | 'û' | 'ü' => 'u',
                'œ' => 'o',
                x => x,
            }
        })
        .collect()
}


/// Mots de la question (≥ 4 lettres, minuscules sans accent, au plus 8) en requête de préfixes `mot:* | mot:*` : uniquement `[a-z0-9]`, donc
/// aucun opérateur de recherche ne peut venir de la saisie. Vide si aucun mot (la requête ne correspond alors à rien).
fn requete_prefixes(question: &str) -> String {
    let mut mots: Vec<String> = Vec::new();
    let mut courant = String::new();
    for c in plier(question).into_iter().chain(std::iter::once(' ')) {
        if c.is_ascii_alphanumeric() {
            courant.push(c);
        } else {
            if courant.len() >= 4 && !mots.contains(&courant) && mots.len() < 8 {
                mots.push(std::mem::take(&mut courant));
            }
            courant.clear();
        }
    }
    mots.iter()
        .map(|m| format!("{m}:*"))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Fenêtre de `largeur` caractères autour de la première occurrence d'un mot de la question (≥ 3 lettres) ; au début du texte sans occurrence.
pub fn fenetre_autour(texte: &str, question: &str, largeur: usize) -> String {
    let t = plier(texte);
    let q = plier(question);
    let mots: Vec<&[char]> = q
        .split(|c| !c.is_alphanumeric())
        .filter(|m| m.len() >= 4)
        .collect();
    let mut debut_match = None;
    'cherche: for i in 0..t.len() {
        for m in &mots {
            if t.len() - i >= m.len() && &t[i..i + m.len()] == *m {
                debut_match = Some(i);
                break 'cherche;
            }
        }
    }
    let originaux: Vec<char> = texte.chars().collect();
    let centre = debut_match.unwrap_or(0);
    let debut = centre.saturating_sub(largeur / 4);
    let fin = (debut + largeur).min(originaux.len());
    let mut s: String = originaux[debut..fin].iter().collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if debut > 0 {
        s = format!("… {s}");
    }
    if fin < originaux.len() {
        s.push_str(" …");
    }
    s
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTrouve {
    pub id: Uuid,
    pub titre: String,
    /// Court extrait pour l'affichage.
    pub extrait: String,
    /// Passage transmis au modèle (plus long, borné).
    pub passage: String,
}

#[derive(Debug, Clone)]
pub struct DocumentGere {
    pub id: Uuid,
    pub titre: String,
    pub public_vise: String,
    pub etat: &'static str,
    pub cree_par: Uuid,
    pub cree_le: DateTime<Utc>,
    pub validee_le: Option<DateTime<Utc>>,
    pub retiree_le: Option<DateTime<Utc>>,
}

impl PgEnt {
    async fn ia_doc_droit(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Crée une entrée (non validée, donc invisible de l'assistant). Refuse un texte vide ou trop long, un public inconnu, un texte qui
    /// contient des consignes adressées à un modèle.
    pub async fn ia_doc_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        titre: &str,
        public_vise: &str,
        texte: &str,
        document_source: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.ia_doc_droit(etab, acteur, role).await?;
        let (titre, texte) = (titre.trim(), texte.trim());
        if titre.is_empty() || titre.chars().count() > TITRE_MAX {
            return Err(refus("titre vide ou trop long"));
        }
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus("texte vide ou trop long"));
        }
        if !PUBLICS.contains(&public_vise) {
            return Err(refus("public visé inconnu"));
        }
        if ent_ia::encadrement::instruction_suspectee(texte)
            || ent_ia::encadrement::instruction_suspectee(titre)
        {
            return Err(refus(
                "ce texte contient des consignes adressées à une IA : il ne peut pas être publié",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_ia_documentation (id, etablissement_id, titre, public_vise, texte, document_source_id, cree_par) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(titre)
        .bind(public_vise)
        .bind(texte)
        .bind(document_source)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Une **autre** personne que l'auteur valide : l'entrée devient servie.
    pub async fn ia_doc_valider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ia_doc_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT cree_par, validee_le, retiree_le FROM ent_ia_documentation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((cree_par, validee, retiree)) = l else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        if retiree.is_some() || validee.is_some() {
            return Err(EntDbError::ConflitDossier("entrée déjà validée ou retirée"));
        }
        if cree_par == acteur {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "UPDATE ent_ia_documentation SET validee_par = $3, validee_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retire une entrée : elle disparaît des réponses dès la requête suivante.
    pub async fn ia_doc_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ia_doc_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_ia_documentation SET retiree_par = $3, retiree_le = now() \
             WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        Ok(())
    }

    /// Le texte d'une entrée, pour la personne qui doit la valider (`ia.parametrer`) : on ne valide pas ce qu'on n'a pas lu.
    pub async fn ia_doc_lire_texte(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        self.ia_doc_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let t: Option<String> = sqlx::query_scalar(
            "SELECT texte FROM ent_ia_documentation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        t.ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    }

    /// Les entrées de l'établissement (gestion), les plus récentes d'abord, 200 au plus. Le texte n'est pas renvoyé.
    pub async fn ia_doc_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DocumentGere>, EntDbError> {
        self.ia_doc_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Uuid,
            String,
            String,
            Uuid,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
        )> = sqlx::query_as(
            "SELECT id, titre, public_vise, cree_par, cree_le, validee_le, retiree_le FROM ent_ia_documentation \
             WHERE etablissement_id = $1 ORDER BY cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, titre, public_vise, cree_par, cree_le, validee_le, retiree_le)| {
                    let etat = if retiree_le.is_some() {
                        "retiree"
                    } else if validee_le.is_some() {
                        "validee"
                    } else {
                        "a_valider"
                    };
                    DocumentGere {
                        id,
                        titre,
                        public_vise,
                        etat,
                        cree_par,
                        cree_le,
                        validee_le,
                        retiree_le,
                    }
                },
            )
            .collect())
    }

    /// Recherche plein texte (français, sans accent) **dans les seules entrées validées, non retirées, du public du profil**. Le droit
    /// d'utiliser l'assistant est contrôlé par l'appelant (`ia_decider`). Les résultats sont classés par pertinence.
    pub async fn ia_doc_rechercher(
        &self,
        etab: Uuid,
        profil: Profil,
        question: &str,
        limite: i64,
    ) -> Result<Vec<DocumentTrouve>, EntDbError> {
        let question = question.trim();
        if question.is_empty() || question.chars().count() > 500 {
            return Err(refus("question vide ou trop longue"));
        }
        let publics: Vec<String> = publics_du_profil(profil)
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Recherche en deux temps, **dans la requête** : lexèmes français (ranking principal) ou mots entiers/préfixes (un pluriel, un accord
        // ou une conjugaison que le radical français sépare — « interdit » / « interdits » — ne doivent pas faire manquer le document).
        let prefixes = requete_prefixes(question);
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT d.id, d.titre, d.texte FROM ent_ia_documentation d, \
                    websearch_to_tsquery('french', ent_unaccent($3)) q, \
                    to_tsquery('simple', $5) qp \
             WHERE d.etablissement_id = $1 \
               AND d.validee_le IS NOT NULL AND d.retiree_le IS NULL \
               AND d.public_vise = ANY($2) \
               AND (to_tsvector('french', ent_unaccent(d.titre || ' ' || d.texte)) @@ q \
                    OR to_tsvector('simple', ent_unaccent(d.titre || ' ' || d.texte)) @@ qp) \
             ORDER BY (to_tsvector('french', ent_unaccent(d.titre || ' ' || d.texte)) @@ q) DESC, \
                      ts_rank(to_tsvector('french', ent_unaccent(d.titre || ' ' || d.texte)), q) DESC, \
                      ts_rank(to_tsvector('simple', ent_unaccent(d.titre || ' ' || d.texte)), qp) DESC, d.id \
             LIMIT $4",
        )
        .bind(etab)
        .bind(&publics)
        .bind(question)
        .bind(limite.clamp(1, RESULTATS_MAX))
        .bind(&prefixes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, titre, texte)| DocumentTrouve {
                id,
                extrait: fenetre_autour(&texte, question, FENETRE_AFFICHEE),
                passage: fenetre_autour(&texte, question, FENETRE_MODELE),
                titre,
            })
            .collect())
    }
}

/// Réponse d'une recherche ou d'une question sur les documents : le texte du modèle n'existe que s'il a répondu **et** que sa sortie a été
/// validée ; les sources sont toujours celles de la recherche (filtrée dans la requête), jamais un texte produit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReponseDocument {
    pub reponse: Option<String>,
    pub sources: Vec<DocumentTrouve>,
    pub avec_modele: bool,
}

/// Réponse fixe quand aucun document publié ne correspond : le modèle n'est alors pas appelé.
pub const RIEN_TROUVE: &str =
    "Je n'ai rien trouvé dans les documents publiés de l'établissement pour votre profil.";

/// Fiche de contexte d'une question : la question et les passages sont des **données** (le texte du modèle les voit encadrés par l'orchestrateur).
fn fiche_documents(question: &str, docs: &[DocumentTrouve]) -> String {
    let mut f = format!("Question : {}\n", question.trim());
    for (i, d) in docs.iter().enumerate() {
        f.push_str(&format!("\nDocument {} — {} :\n{}\n", i + 1, d.titre, d.passage));
    }
    f
}

impl PgEnt {
    /// Exécute `document.rechercher` (sans modèle) ou `document.repondre` (avec modèle, repli « sources seules »). Tout refus rend le même
    /// `Forbidden` neutre après une ligne de journal ; le journal ne contient ni la question ni les textes (R-CH14).
    pub async fn ia_doc_question(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
        question: &str,
    ) -> Result<ReponseDocument, EntDbError> {
        self.ia_doc_question_avec(etab, acteur, role, tache_code, question, &FournisseurNul)
            .await
    }

    /// Variante à fournisseur injecté (le simulé en test ; l'adaptateur réel arrive avec le lot CH8).
    pub async fn ia_doc_question_avec<F: Fournisseur + Sync>(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
        question: &str,
        fournisseur: &F,
    ) -> Result<ReponseDocument, EntDbError> {
        let tache = match ent_ia::tache(tache_code) {
            Some(t) if matches!(t.code, "document.rechercher" | "document.repondre") => t,
            _ => return Err(EntDbError::Forbidden),
        };
        let profil = if matches!(role, "parent" | "eleve") {
            Profil::Responsable
        } else {
            Profil::Personnel
        };
        let decision = match self.ia_decider(etab, acteur, role, profil, tache.code).await? {
            Ok(d) => d,
            Err(r) => {
                let d = match r {
                    Refus::IaDesactivee => DecisionJournal::Coupe,
                    Refus::ModeleIndisponible => DecisionJournal::Indisponible,
                    _ => DecisionJournal::RefuseDroit,
                };
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                ia_journal_ecrire(&mut tx, etab, &EntreeJournal::simple(acteur, profil, tache.code, d)).await?;
                tx.commit().await.map_err(db)?;
                return Err(EntDbError::Forbidden);
            }
        };
        let debut = std::time::Instant::now();
        let limite = if tache.avec_modele {
            EXTRAITS_MODELE_MAX as i64
        } else {
            RESULTATS_MAX
        };
        let docs = self.ia_doc_rechercher(etab, profil, question, limite).await?;
        let mut e = EntreeJournal::simple(acteur, profil, tache.code, DecisionJournal::Autorise);
        e.capacites = vec![CapaciteJournal {
            capacite_id: "document.rechercher",
            decision: DecisionJournal::Autorise,
            nb_resultats: docs.len() as u32,
            cible: None,
        }];
        e.donnees = vec![(Sensibilite::C0, docs.len() as u32)];
        let mut reponse = None;
        // Sans document trouvé, ou sans modèle autorisé : aucun appel au modèle (R-CH3, R-CH25).
        if docs.is_empty() {
            if tache.avec_modele {
                reponse = Some(RIEN_TROUVE.to_owned());
            }
        } else if tache.avec_modele && decision.mode == Mode::AvecModele {
            let lectures = [VueLue {
                capacite_id: "document.rechercher",
                texte: fiche_documents(question, &docs),
                non_fiable: true,
            }];
            let nonce = Uuid::new_v4().simple().to_string();
            let sortie = executer_tache(
                &Entree {
                    tache,
                    mode: decision.mode,
                    lectures: &lectures,
                    jetons_connus: &[],
                    nonce: &nonce,
                },
                fournisseur,
            );
            if sortie.origine == Origine::Modele {
                reponse = Some(sortie.texte);
                e.avec_modele = true;
                e.fournisseur_code = Some(fournisseur.code());
            }
            e.jetons_entree = sortie.jetons_entree;
            e.jetons_sortie = sortie.jetons_sortie;
            e.alertes = sortie
                .alertes
                .iter()
                .map(|a| match a {
                    AlerteOrchestrateur::InjectionSuspectee => AlerteIa::InjectionSuspectee,
                    AlerteOrchestrateur::SortieRejetee => AlerteIa::SortieRejetee,
                    AlerteOrchestrateur::BudgetDepasse => AlerteIa::BudgetDepasse,
                    AlerteOrchestrateur::FournisseurIndisponible => AlerteIa::FournisseurIndisponible,
                })
                .collect();
        }
        e.duree_ms = u32::try_from(debut.elapsed().as_millis()).unwrap_or(u32::MAX);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        ia_journal_ecrire(&mut tx, etab, &e).await?;
        tx.commit().await.map_err(db)?;
        let avec_modele = e.avec_modele;
        Ok(ReponseDocument {
            reponse,
            sources: docs,
            avec_modele,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publics_par_profil() {
        assert_eq!(publics_du_profil(Profil::Personnel), ["personnels", "tous"]);
        assert_eq!(publics_du_profil(Profil::Responsable), ["familles", "tous"]);
        assert_eq!(publics_du_profil(Profil::EleveMineur), ["eleves", "tous"]);
        assert_eq!(publics_du_profil(Profil::EleveMajeur), ["eleves", "tous"]);
    }

    #[test]
    fn fenetre_insensible_aux_accents_et_a_la_casse() {
        let texte = format!(
            "{} Les téléphones portables sont interdits en classe. {}",
            "a ".repeat(400),
            "b ".repeat(400)
        );
        let f = fenetre_autour(&texte, "TELEPHONE interdit", 300);
        assert!(f.contains("téléphones portables"), "{f}");
        assert!(f.starts_with('…') && f.ends_with('…'));
        assert!(f.chars().count() < 330);
    }

    #[test]
    fn requete_de_prefixes_sans_operateur() {
        assert_eq!(
            requete_prefixes("Téléphones interdits ? & | ! (cour)"),
            "telephones:* | interdits:* | cour:*"
        );
        assert_eq!(requete_prefixes("a le de"), "");
        assert_eq!(requete_prefixes("test test"), "test:*");
        assert_eq!(
            requete_prefixes("alpha beta gamma delta epsilon zeta theta iota kappa lambda")
                .matches(":*")
                .count(),
            8
        );
    }

    #[test]
    fn fenetre_sans_correspondance_prend_le_debut() {
        let f = fenetre_autour("Début du texte. Suite.", "zzz", 300);
        assert_eq!(f, "Début du texte. Suite.");
    }

    #[test]
    fn fenetre_ne_coupe_pas_un_caractere_accentue() {
        let texte = "é".repeat(1000);
        let f = fenetre_autour(&texte, "eee", 300);
        assert!(f.chars().filter(|c| *c == 'é').count() <= 300);
    }
}
