//! Espaces de travail des personnels (`/espaces/…`, socle 32) : dossiers, fichiers à envoi direct, versions, corbeille,
//! partages nominatifs, membres. Les droits sont tranchés par le serveur (rôle d'espace relu à chaque commande).

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{transport, ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct NoteVue {
    pub id: Uuid,
    pub nature: String,
    pub nom: String,
    pub url: Option<String>,
    pub texte: Option<String>,
    pub peut_modifier: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EspaceResume {
    pub id: Uuid,
    pub type_espace: String,
    #[serde(default)]
    pub etat: String,
    pub libelle: String,
    pub description: Option<String>,
    /// `lecteur`, `contributeur` ou `animateur`.
    pub role: String,
    pub nb_membres: i64,
    pub quota_octets: i64,
    pub octets_utilises: i64,
    pub derniere_activite_le: DateTime<Utc>,
    pub invitation_non_vue: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct MembreVue {
    pub personne_id: Uuid,
    pub nom_affiche: String,
    pub role: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EspaceDetail {
    pub espace: EspaceResume,
    pub membres: Vec<MembreVue>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Collegue {
    pub personne_id: Uuid,
    pub nom_affiche: String,
    pub fonction: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct DossierVue {
    pub id: Uuid,
    pub nom: String,
    pub parent_id: Option<Uuid>,
    pub nb_elements: i64,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ElementVue {
    pub id: Uuid,
    pub nom: String,
    /// `fichier`, `lien` ou `page`.
    #[serde(default)]
    pub nature: String,
    /// `analyse` tant que l'antivirus n'a pas rendu son verdict.
    pub etat: String,
    pub auteur_nom: String,
    pub taille: Option<i64>,
    pub version_numero: Option<i32>,
    pub modifie_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Contenu {
    pub espace_id: Uuid,
    pub dossier_id: Option<Uuid>,
    pub chemin: Vec<DossierVue>,
    pub dossiers: Vec<DossierVue>,
    pub elements: Vec<ElementVue>,
    pub role: Option<String>,
    pub peut_ecrire: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct VersionVue {
    pub numero: i32,
    pub auteur_nom: String,
    pub cree_le: DateTime<Utc>,
    pub taille: i64,
    pub courante: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LigneCorbeille {
    pub genre: String,
    pub id: Uuid,
    pub nom: String,
    pub supprime_le: DateTime<Utc>,
    pub auteur_nom: String,
    pub purge_le: DateTime<Utc>,
    pub figee: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ApercuCorbeilleDossier {
    pub nb_dossiers: i64,
    pub nb_elements: i64,
    pub elements_d_autrui: Vec<String>,
    pub fait: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PartageVue {
    pub id: Uuid,
    pub destinataire_nom: String,
    pub droit: String,
    pub fin: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PartageRecu {
    pub partage_id: Uuid,
    pub espace_id: Uuid,
    pub element_id: Option<Uuid>,
    pub dossier_id: Option<Uuid>,
    pub nom: String,
    pub de_nom: String,
    pub droit: String,
    pub fin: Option<NaiveDate>,
    pub vu: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Lien {
    pub url: String,
    pub nom: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct DepotAutorise {
    pub reservation_id: Uuid,
    pub url: String,
    pub en_tetes: Vec<(String, String)>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "resultat", rename_all = "snake_case")]
pub enum ReponseDepot {
    Autorise(DepotAutorise),
    NomDejaPris {
        element_id: Uuid,
        nom_propose: String,
    },
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ResultatDepot {
    pub etat: String,
}

fn id_ou_nul(v: Option<Uuid>) -> Value {
    v.map(|i| json!(i)).unwrap_or(Value::Null)
}

impl ApiClient {
    pub async fn espaces(&self) -> Result<Vec<EspaceResume>, ApiError> {
        self.appel(Methode::Get, "/espaces", None).await
    }

    pub async fn espaces_ouvrir_mon_espace(&self) -> Result<EspaceResume, ApiError> {
        self.appel(Methode::Post, "/espaces/mon-espace", None).await
    }

    pub async fn espaces_creer(&self, libelle: &str) -> Result<EspaceResume, ApiError> {
        self.appel(
            Methode::Post,
            "/espaces",
            Some(json!({ "libelle": libelle })),
        )
        .await
    }

    pub async fn espace_detail(&self, id: Uuid) -> Result<EspaceDetail, ApiError> {
        self.appel(Methode::Get, &format!("/espaces/{id}"), None)
            .await
    }

    pub async fn espace_contenu(
        &self,
        id: Uuid,
        dossier: Option<Uuid>,
        comme_eleve: bool,
    ) -> Result<Contenu, ApiError> {
        let q = match (dossier, comme_eleve) {
            (Some(d), true) => format!("?dossier_id={d}&comme_eleve=true"),
            (Some(d), false) => format!("?dossier_id={d}"),
            (None, true) => "?comme_eleve=true".to_string(),
            (None, false) => String::new(),
        };
        self.appel(Methode::Get, &format!("/espaces/{id}/contenu{q}"), None)
            .await
    }

    pub async fn espace_creer_dossier(
        &self,
        id: Uuid,
        parent: Option<Uuid>,
        nom: &str,
    ) -> Result<DossierVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{id}/dossiers"),
            Some(json!({ "parent_id": id_ou_nul(parent), "nom": nom })),
        )
        .await
    }

    /// `genre` : `dossiers` ou `elements`.
    #[allow(clippy::too_many_arguments)]
    pub async fn espaces_note_creer(
        &self,
        espace: Uuid,
        dossier: Option<Uuid>,
        nature: &str,
        nom: &str,
        url: Option<&str>,
        texte: Option<&str>,
    ) -> Result<NoteVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/notes"),
            Some(json!({ "nature": nature, "nom": nom, "dossier_id": dossier, "url": url, "texte": texte })),
        )
        .await
    }

    pub async fn espaces_note_lire(&self, element: Uuid) -> Result<NoteVue, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/espaces/elements/{element}/note"),
            None,
        )
        .await
    }

    pub async fn espaces_note_modifier(
        &self,
        element: Uuid,
        url: Option<&str>,
        texte: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/espaces/elements/{element}/note"),
            Some(json!({ "url": url, "texte": texte })),
        )
        .await
    }

    pub async fn espaces_renommer(&self, genre: &str, id: Uuid, nom: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{genre}/{id}/renommer"),
            Some(json!({ "nom": nom })),
        )
        .await
    }

    pub async fn espaces_deplacer(
        &self,
        genre: &str,
        id: Uuid,
        vers: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{genre}/{id}/deplacer"),
            Some(json!({ "vers": id_ou_nul(vers) })),
        )
        .await
    }

    pub async fn espaces_jeter_fichier(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/elements/{id}/corbeille"),
            None,
        )
        .await
    }

    /// `confirmer = false` : aperçu seul, rien n'est déplacé.
    pub async fn espaces_jeter_dossier(
        &self,
        id: Uuid,
        confirmer: bool,
    ) -> Result<ApercuCorbeilleDossier, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/dossiers/{id}/corbeille"),
            Some(json!({ "confirmer": confirmer })),
        )
        .await
    }

    pub async fn espaces_versions(&self, element: Uuid) -> Result<Vec<VersionVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/espaces/elements/{element}/versions"),
            None,
        )
        .await
    }

    pub async fn espaces_restaurer_version(
        &self,
        element: Uuid,
        numero: i32,
    ) -> Result<ResultatDepot, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/elements/{element}/versions/{numero}/restaurer"),
            None,
        )
        .await
    }

    pub async fn espaces_telechargement(
        &self,
        element: Uuid,
        version: Option<i32>,
    ) -> Result<Lien, ApiError> {
        let q = version.map(|v| format!("?version={v}")).unwrap_or_default();
        self.appel(
            Methode::Get,
            &format!("/espaces/elements/{element}/telechargement{q}"),
            None,
        )
        .await
    }

    /// Adresse à ouvrir : une adresse relative de l'API passe par la session (relais), une adresse de stockage est prise
    /// telle quelle.
    pub fn adresse_signee(&self, url: &str) -> String {
        if url.starts_with('/') {
            self.url(url)
        } else {
            url.to_string()
        }
    }

    /// Demande d'envoi d'un fichier : `409` porte la proposition « nom déjà pris », jamais un écrasement.
    pub async fn espaces_demander_depot(
        &self,
        espace: Uuid,
        dossier: Option<Uuid>,
        nom: &str,
        taille: usize,
        mime: &str,
        si_existe: Option<&str>,
    ) -> Result<ReponseDepot, ApiError> {
        let corps = json!({
            "dossier_id": id_ou_nul(dossier),
            "nom": nom,
            "taille": taille,
            "mime": Some(mime).filter(|m| !m.is_empty()),
            "si_existe": si_existe,
        });
        let adresse = self.url(&format!("/espaces/{espace}/depots"));
        let (statut, texte) =
            transport::envoyer(Methode::Post, &adresse, self.auth(), Some(corps)).await?;
        match statut {
            200 | 409 => match serde_json::from_str::<ReponseDepot>(&texte) {
                Ok(r) => Ok(r),
                Err(_) if statut == 409 => Err(ApiError::depuis_statut(statut, texte.clone())),
                Err(e) => Err(ApiError::Decodage(e.to_string())),
            },
            s => Err(ApiError::depuis_statut(s, texte)),
        }
    }

    /// Envoie les octets à l'adresse signée, puis valide le dépôt (le serveur relit taille et type réel).
    pub async fn espaces_envoyer(
        &self,
        depot: &DepotAutorise,
        octets: &[u8],
    ) -> Result<ResultatDepot, ApiError> {
        let adresse = self.adresse_signee(&depot.url);
        // Une adresse de stockage externe porte sa propre preuve : ni cookie ni jeton ne l'accompagnent.
        let auth = if depot.url.starts_with('/') {
            self.auth()
        } else {
            transport::Auth::Aucun
        };
        let statut = transport::envoyer_contenu(&adresse, auth, &depot.en_tetes, octets).await;
        match statut {
            Ok(s) if (200..300).contains(&s) => {
                self.appel(
                    Methode::Post,
                    &format!("/espaces/depots/{}/finaliser", depot.reservation_id),
                    None,
                )
                .await
            }
            autre => {
                // La place réservée est rendue tout de suite.
                let _: Result<(), ApiError> = self
                    .appel(
                        Methode::Delete,
                        &format!("/espaces/depots/{}", depot.reservation_id),
                        None,
                    )
                    .await;
                Err(match autre {
                    Ok(s) => ApiError::depuis_statut(s, "envoi refusé".into()),
                    Err(e) => e,
                })
            }
        }
    }

    pub async fn espaces_corbeille(&self, id: Uuid) -> Result<Vec<LigneCorbeille>, ApiError> {
        self.appel(Methode::Get, &format!("/espaces/{id}/corbeille"), None)
            .await
    }

    pub async fn espaces_vider_corbeille(&self, id: Uuid) -> Result<(usize, usize), ApiError> {
        self.appel(Methode::Delete, &format!("/espaces/{id}/corbeille"), None)
            .await
    }

    pub async fn espaces_restaurer(&self, genre: &str, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/espaces/corbeille/restaurer",
            Some(json!({ "genre": genre, "id": id })),
        )
        .await
    }

    pub async fn espaces_collegues(&self, q: &str) -> Result<Vec<Collegue>, ApiError> {
        let q: String = q
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect();
        self.appel(Methode::Get, &format!("/espaces/collegues?q={q}"), None)
            .await
    }

    pub async fn espaces_ajouter_membre(
        &self,
        espace: Uuid,
        personne: Uuid,
        role: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/membres"),
            Some(json!({ "personne_id": personne, "role": role })),
        )
        .await
    }

    pub async fn espaces_retirer_membre(
        &self,
        espace: Uuid,
        personne: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/espaces/{espace}/membres/{personne}"),
            None,
        )
        .await
    }

    pub async fn espaces_quitter(&self, espace: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/espaces/{espace}/quitter"), None)
            .await
    }

    pub async fn espaces_partages_avec_moi(&self) -> Result<Vec<PartageRecu>, ApiError> {
        self.appel(Methode::Get, "/espaces/partages/avec-moi", None)
            .await
    }

    pub async fn espaces_partages_de(
        &self,
        genre: &str,
        id: Uuid,
    ) -> Result<Vec<PartageVue>, ApiError> {
        let cle = if genre == "dossiers" {
            "dossier_id"
        } else {
            "element_id"
        };
        self.appel(Methode::Get, &format!("/espaces/partages?{cle}={id}"), None)
            .await
    }

    pub async fn espaces_partager(
        &self,
        genre: &str,
        id: Uuid,
        destinataire: Uuid,
        droit: &str,
        fin: Option<NaiveDate>,
    ) -> Result<Vec<PartageVue>, ApiError> {
        let cle = if genre == "dossiers" {
            "dossier_id"
        } else {
            "element_id"
        };
        let mut corps = json!({
            "destinataires": [{ "destinataire_personne_id": destinataire, "droit": droit }],
            "fin": fin,
        });
        corps[cle] = json!(id);
        self.appel(Methode::Post, "/espaces/partages", Some(corps))
            .await
    }

    pub async fn espaces_retirer_partage(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/espaces/partages/{id}"), None)
            .await
    }

    pub async fn espaces_marquer_vu(&self) -> Result<i64, ApiError> {
        self.appel(Methode::Post, "/espaces/invitations/vu", None)
            .await
    }
}
