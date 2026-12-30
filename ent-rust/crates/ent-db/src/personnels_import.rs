//! Import de la liste du personnel (copier-coller depuis un tableur) : un **aperçu** d'abord, sans rien
//! écrire ; puis la création des seuls agents absents. Une ressemblance avec une personne déjà connue n'est
//! jamais tranchée d'office : la ligne reste « à vérifier ». Aucune invitation n'est envoyée.

use ent_auth::Action;
use ent_types::personnels::{
    AgentFonctionBody, CreerAgentBody, EngagementBody, ImportPersonnelBody, LigneImportDto,
    ModifierIdentiteBody, PersonneAgentBody, ResultatImportPersonnelDto,
};
use uuid::Uuid;

use crate::personnels::{invalide, ResultatCreationAgent};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Au-delà, l'import se fait en plusieurs fois.
const LIGNES_MAX: usize = 500;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Saisie {
    nom: String,
    prenom: String,
    email: String,
    fonction: String,
    matricule: String,
    telephone: String,
}

/// Découpe une ligne en cellules, guillemets doublés compris.
pub(crate) fn cellules(ligne: &str, sep: char) -> Vec<String> {
    let mut v = Vec::new();
    let mut courant = String::new();
    let mut entre = false;
    let mut it = ligne.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if entre && it.peek() == Some(&'"') => {
                courant.push('"');
                it.next();
            }
            '"' => entre = !entre,
            c if c == sep && !entre => v.push(std::mem::take(&mut courant).trim().to_string()),
            c => courant.push(c),
        }
    }
    v.push(courant.trim().to_string());
    v
}

pub(crate) fn sans_accents(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Lit le tableau collé : la première ligne nomme les colonnes (« nom » obligatoire).
fn lire(contenu: &str) -> Result<Vec<(u32, Saisie)>, &'static str> {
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
    let nom = colonne(&["nom", "nom de famille", "nom d'usage"])
        .ok_or("La première ligne doit contenir une colonne « Nom ».")?;
    let prenom = colonne(&["prenom"]);
    let email = colonne(&[
        "email",
        "e-mail",
        "mail",
        "courriel",
        "adresse mail",
        "adresse e-mail",
    ]);
    let fonction = colonne(&["fonction", "poste", "metier"]);
    let matricule = colonne(&["matricule", "matricule interne"]);
    let telephone = colonne(&["telephone", "tel", "portable", "mobile"]);
    let mut v = Vec::new();
    for (i, l) in lignes {
        if v.len() == LIGNES_MAX {
            return Err("500 lignes au plus : importez en plusieurs fois.");
        }
        let c = cellules(l, sep);
        let lu = |k: Option<usize>| k.and_then(|k| c.get(k)).cloned().unwrap_or_default();
        v.push((
            u32::try_from(i + 1).unwrap_or(u32::MAX),
            Saisie {
                nom: lu(Some(nom)),
                prenom: lu(prenom),
                email: lu(email).to_lowercase(),
                fonction: lu(fonction),
                matricule: lu(matricule),
                telephone: lu(telephone),
            },
        ));
    }
    if v.is_empty() {
        return Err("Le tableau n'a aucune ligne sous les titres.");
    }
    Ok(v)
}

/// Libellés courants des fichiers d'établissement qui ne sont pas ceux du catalogue. Seulement les
/// cas sans ambiguïté (« secrétaire » seul reste à préciser : direction ou scolarité).
const SYNONYMES_FONCTION: &[(&str, &str)] = &[
    ("professeur", "enseignant"),
    ("professeure", "enseignant"),
    ("prof", "enseignant"),
    ("professeur des ecoles", "enseignant"),
    ("enseignante", "enseignant"),
    ("infirmiere", "infirmier"),
    ("surveillante", "surveillant"),
    ("directrice d'ecole", "directeur_ecole"),
    ("conseillere principale d'education", "cpe"),
    ("assistante d'education", "aed"),
];

const A_COMPLETER: &str = "Fiche existante sans adresse : l'adresse du fichier y sera ajoutée.";

const A_VERIFIER: &str =
    "Ressemble à une personne déjà connue : à créer depuis « Accueillir un agent ».";

/// Le message d'un refus métier ; jamais le détail technique d'une panne.
fn motif(e: EntDbError) -> String {
    match e {
        EntDbError::Sqlx(_) => {
            "Erreur interne : réessayez, ou créez cet agent à la main.".to_string()
        }
        e => e.to_string(),
    }
}

fn identite(s: &Saisie) -> PersonneAgentBody {
    let opt = |v: &str| Some(v.to_string()).filter(|v| !v.is_empty());
    PersonneAgentBody {
        nom: s.nom.clone(),
        prenom: opt(&s.prenom),
        email: opt(&s.email),
        telephone: opt(&s.telephone),
        ..Default::default()
    }
}

impl PgEnt {
    /// Aperçu (`appliquer = false`) ou création des agents absents.
    pub async fn importer_personnel_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        body: &ImportPersonnelBody,
    ) -> Result<ResultatImportPersonnelDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let saisies = lire(&body.contenu).map_err(invalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab)
            .await
            .map_err(crate::personnels::db)?;
        let connus: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT lower(p.email), a.matricule_interne FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(crate::personnels::db)?;
        let fonctions: Vec<(String, String)> = sqlx::query_as(
            "SELECT code, libelle FROM ent_fonction
              WHERE archivee_le IS NULL AND (etablissement_id IS NULL OR etablissement_id = $1)",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(crate::personnels::db)?;
        tx.commit().await.map_err(crate::personnels::db)?;

        let mut r = ResultatImportPersonnelDto::default();
        let mut vus: Vec<String> = Vec::new();
        for (ligne, s) in saisies {
            let code = if s.fonction.is_empty() {
                Ok(None)
            } else {
                let mut cherche = sans_accents(&s.fonction);
                if let Some((_, code)) = SYNONYMES_FONCTION.iter().find(|(l, _)| *l == cherche) {
                    cherche = (*code).to_string();
                }
                fonctions
                    .iter()
                    .find(|(c, l)| sans_accents(c) == cherche || sans_accents(l) == cherche)
                    .map(|(c, _)| Some(c.clone()))
                    .ok_or(())
            };
            let cle = if s.email.is_empty() {
                sans_accents(&format!("{} {}", s.nom, s.prenom))
            } else {
                s.email.clone()
            };
            let deja = connus.iter().any(|(e, m)| {
                (!s.email.is_empty() && e.as_deref() == Some(s.email.as_str()))
                    || (!s.matricule.is_empty() && m.as_deref() == Some(s.matricule.as_str()))
            });
            let (statut, detail) = if s.nom.is_empty() {
                ("erreur", "Nom manquant.".to_string())
            } else if vus.contains(&cle) {
                ("erreur", "En double dans le tableau.".to_string())
            } else if deja {
                ("deja_present", "Déjà dans le personnel.".to_string())
            } else if let Ok(code) = &code {
                if let Some(agent_id) = self.agent_a_completer(etab, &s).await? {
                    if body.appliquer {
                        self.completer_une_ligne(
                            etab,
                            actor,
                            role,
                            body,
                            agent_id,
                            &s,
                            code.clone(),
                        )
                        .await
                    } else {
                        ("a_completer", A_COMPLETER.to_string())
                    }
                } else if body.appliquer {
                    self.importer_une_ligne(etab, actor, role, body, &s, code.clone())
                        .await
                } else {
                    self.apercu_une_ligne(etab, &s).await
                }
            } else {
                ("erreur", format!("Fonction inconnue : {}.", s.fonction))
            };
            vus.push(cle);
            match statut {
                "a_creer" | "cree" => r.crees += 1,
                "deja_present" => r.deja_presents += 1,
                "a_verifier" => r.a_verifier += 1,
                "a_completer" | "complete" => r.completes += 1,
                _ => r.erreurs += 1,
            }
            r.lignes.push(LigneImportDto {
                ligne,
                nom: s.nom,
                prenom: s.prenom,
                email: s.email,
                statut: statut.to_string(),
                detail,
            });
        }
        r.applique = body.appliquer;
        Ok(r)
    }

    /// La fiche que cette ligne vient compléter : un seul agent de même nom et prénom, sans adresse
    /// ni compte (créé par l'import STS-web, par exemple). Deux candidats, ou une adresse déjà portée
    /// par une autre fiche (un parent, par exemple) : rien n'est deviné.
    async fn agent_a_completer(&self, etab: Uuid, s: &Saisie) -> Result<Option<Uuid>, EntDbError> {
        if s.email.is_empty() || s.prenom.is_empty() {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), etab)
            .await
            .map_err(crate::personnels::db)?;
        let adresse_prise: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_personne
              WHERE etablissement_id = $1 AND lower(email) = $2 AND fusionnee_dans IS NULL)",
        )
        .bind(etab)
        .bind(&s.email)
        .fetch_one(&mut *tx)
        .await
        .map_err(crate::personnels::db)?;
        if adresse_prise {
            return Ok(None);
        }
        let lignes: Vec<(Uuid, String, Option<String>, bool)> = sqlx::query_as(
            "SELECT a.id, p.nom, p.prenom,
                    (p.email IS NULL AND p.user_id IS NULL AND p.telephone IS NULL AND p.adresse IS NULL)
               FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL
                AND p.fusionnee_dans IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(crate::personnels::db)?;
        let cle = sans_accents(&format!("{} {}", s.nom, s.prenom));
        let mut memes = lignes.into_iter().filter(|(_, nom, prenom, _)| {
            sans_accents(&format!("{nom} {}", prenom.as_deref().unwrap_or(""))) == cle
        });
        Ok(match (memes.next(), memes.next()) {
            (Some((id, _, _, true)), None) => Some(id),
            _ => None,
        })
    }

    /// Ajoute l'adresse (et ce qui manque : téléphone, fonction) à la fiche existante.
    #[allow(clippy::too_many_arguments)]
    async fn completer_une_ligne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        body: &ImportPersonnelBody,
        agent_id: Uuid,
        s: &Saisie,
        fonction_code: Option<String>,
    ) -> (&'static str, String) {
        let fiche = match self
            .fiche_agent_for_actor(etab, actor, role, agent_id)
            .await
        {
            Ok(f) => f,
            Err(e) => return ("erreur", motif(e)),
        };
        // La fiche retenue n'a ni adresse, ni téléphone : rien n'est écrasé.
        let importe = identite(s);
        let mut corps = ModifierIdentiteBody {
            nom: fiche.identite.nom.clone(),
            prenom: fiche.identite.prenom.clone(),
            civilite: fiche.identite.civilite.clone(),
            email: importe.email,
            coordonnees_inchangees: importe.telephone.is_none() && importe.adresse.is_none(),
            telephone: importe.telephone,
            adresse: importe.adresse,
        };
        let mut ecrit = self
            .modifier_identite_agent_for_actor(etab, actor, role, agent_id, &corps)
            .await;
        // Le téléphone demande un droit de plus : l'adresse passe quand même.
        if matches!(ecrit, Err(EntDbError::Forbidden)) && corps.telephone.is_some() {
            corps.telephone = None;
            corps.coordonnees_inchangees = true;
            ecrit = self
                .modifier_identite_agent_for_actor(etab, actor, role, agent_id, &corps)
                .await;
        }
        if let Err(e) = ecrit {
            return ("erreur", motif(e));
        }
        if let Some(fonction_code) = fonction_code.filter(|_| fiche.fonctions.is_empty()) {
            let f = AgentFonctionBody {
                fonction_code,
                principale: true,
                du: None,
                au: None,
            };
            if let Err(e) = self
                .ajouter_fonction_agent_for_actor(etab, actor, role, agent_id, &f)
                .await
            {
                return (
                    "complete",
                    format!("Adresse ajoutée, fonction à saisir : {}", motif(e)),
                );
            }
        }
        if fiche.engagements.is_empty() {
            if let Err(e) = self
                .ajouter_engagement_importe(etab, actor, role, body, agent_id)
                .await
            {
                return (
                    "complete",
                    format!("Adresse ajoutée, engagement à saisir : {}", motif(e)),
                );
            }
        }
        if !s.matricule.is_empty()
            && fiche.matricule_interne.is_none()
            && !matches!(
                self.poser_matricule_agent(etab, agent_id, &s.matricule)
                    .await,
                Ok(true)
            )
        {
            return (
                "complete",
                format!("Adresse ajoutée ; matricule {} non repris.", s.matricule),
            );
        }
        (
            "complete",
            "Adresse ajoutée à la fiche existante.".to_string(),
        )
    }

    /// Ce que ferait la création de cette ligne, sans rien écrire : la même recherche de ressemblances.
    async fn apercu_une_ligne(&self, etab: Uuid, s: &Saisie) -> (&'static str, String) {
        match self.personne_ressemblante(etab, &identite(s)).await {
            Ok(false) => ("a_creer", String::new()),
            Ok(true) => ("a_verifier", A_VERIFIER.into()),
            Err(e) => ("erreur", motif(e)),
        }
    }

    /// Une ligne : agent, puis engagement si une nature est choisie. Un refus n'arrête pas les autres lignes.
    async fn importer_une_ligne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        body: &ImportPersonnelBody,
        s: &Saisie,
        fonction_code: Option<String>,
    ) -> (&'static str, String) {
        let opt = |v: &str| Some(v.to_string()).filter(|v| !v.is_empty());
        let creation = CreerAgentBody {
            personne: Some(identite(s)),
            matricule_interne: opt(&s.matricule),
            fonction_code,
            ..Default::default()
        };
        let agent_id = match self
            .creer_agent_for_actor(etab, actor, role, &creation)
            .await
        {
            Ok(ResultatCreationAgent::Cree(a)) => a.agent_id,
            Ok(ResultatCreationAgent::AConfirmer(_)) => return ("a_verifier", A_VERIFIER.into()),
            Err(e) => return ("erreur", motif(e)),
        };
        match self
            .ajouter_engagement_importe(etab, actor, role, body, agent_id)
            .await
        {
            Ok(()) => ("cree", String::new()),
            Err(e) => (
                "cree",
                format!("Agent créé, engagement à saisir : {}", motif(e)),
            ),
        }
    }

    /// L'engagement choisi pour tout le tableau, si une nature est donnée.
    async fn ajouter_engagement_importe(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        body: &ImportPersonnelBody,
        agent_id: Uuid,
    ) -> Result<(), EntDbError> {
        let Some(nature) = body.nature.as_deref().filter(|n| !n.is_empty()) else {
            return Ok(());
        };
        let engagement = EngagementBody {
            du: body.du,
            nature: nature.to_string(),
            employeur_type: body.employeur_type.clone().unwrap_or_default(),
            ..Default::default()
        };
        self.ajouter_engagement_for_actor(etab, actor, role, agent_id, &engagement)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_collage_de_tableur_et_refuse_sans_colonne_nom() {
        let v =
            lire("\u{feff}Nom\tPrénom\tCourriel\tFonction\nDurand\tAna\tA@X.fr\tProfesseur\n\n")
                .unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].0, v[0].1.email.as_str()), (2, "a@x.fr"));
        let v = lire("nom;prenom\n\"Dupont; fils\";\"Jo\"\"e\"").unwrap();
        assert_eq!(
            (v[0].1.nom.as_str(), v[0].1.prenom.as_str()),
            ("Dupont; fils", "Jo\"e")
        );
        assert!(lire("prenom;email\nA;b@c.fr").is_err());
        assert!(lire("nom").is_err());
    }
}
