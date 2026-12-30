//! Socle 7, lot D3 : **rendu PDF des attestations** sur le moteur maison `ent-pdf` (D-062, lot D1) — branche du port
//! [`RenduDocument`]. Famille « attestation » (§9.3) : titre, phrase fixe, cartouche de données, lieu-date, mention
//! « par délégation », code de vérification et QR, pied de page de l'établissement.
//!
//! Le moteur ne reçoit que des **valeurs** : aucun texte venant des données n'est interprété. Le rendu est déterministe
//! (aucune date de création dans les métadonnées : même données, même fichier). Limites du moteur D1, reprises ici :
//! police TrueType incorporée en sous-ensemble (D1b : tout nom latin, grec ou cyrillique ; pas de PDF/A ni de PDF/UA),
//! français seul. Style, couleur et logo viennent de l'habillage de l'établissement (`documents_habillage`).

use ent_pdf::{Bloc, Contenu, Couleur, Gabarit, Habillage, Meta, Style};

use crate::documents::*;
use crate::documents_natures::{
    CLE_ANNEE, CLE_ENTREE, CLE_NAISSANCE, CLE_NIVEAU, CLE_NOM, CLE_PARCOURS, CLE_PRENOM,
    CLE_SORTIE, PREFIXE_LIGNE, PREFIXE_SIGNATAIRE,
};

/// Le moteur de rendu des natures de la famille « attestation » (certificat de scolarité, attestation d'inscription).
#[derive(Debug, Default, Clone, Copy)]
pub struct RenduPdfAttestation;

fn valeur<'a>(d: &'a DemandeRendu<'_>, cle: &str) -> Option<&'a str> {
    d.donnees
        .iter()
        .find(|x| x.cle == cle)
        .map(|x| x.valeur.as_str())
        .filter(|v| !v.trim().is_empty())
}

fn valeur_de(donnees: &[DonneeRendu], cle: &str) -> Option<String> {
    donnees
        .iter()
        .find(|x| x.cle == cle)
        .map(|x| x.valeur.clone())
}

/// `2012-03-10` → `10/03/2012` ; toute autre forme est rendue telle quelle.
fn date_fr(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    match p.as_slice() {
        [a, m, j] if a.len() == 4 && m.len() == 2 && j.len() == 2 => format!("{j}/{m}/{a}"),
        _ => iso.to_string(),
    }
}

impl RenduDocument for RenduPdfAttestation {
    fn rendre(&self, d: &DemandeRendu<'_>) -> Result<DocumentRendu, ErreurRendu> {
        if d.nature.famille != FamilleTrame::Attestation {
            return Err(ErreurRendu::Impossible(
                "famille de nature non prise en charge par ce moteur".into(),
            ));
        }
        let nom = valeur(d, CLE_NOM).ok_or_else(|| ErreurRendu::Impossible("nom absent".into()))?;
        let prenom =
            valeur(d, CLE_PRENOM).ok_or_else(|| ErreurRendu::Impossible("prénom absent".into()))?;
        let naissance = valeur(d, CLE_NAISSANCE)
            .map(date_fr)
            .ok_or_else(|| ErreurRendu::Impossible("naissance absente".into()))?;
        let meta = Meta {
            titre: d.nature.libelle.to_string(),
            auteur: d.entite_raison_sociale.to_string(),
            creation: None,
        };
        let mut h = match d.habillage {
            Some(h) => h.clone(),
            None => {
                let mut h = Habillage::simple(d.entite_raison_sociale);
                h.style = Style::depuis_code(d.style);
                h.couleur = d.couleur_principale.and_then(Couleur::depuis_hex);
                h.mentions_pied = d.mentions_pied.unwrap_or("").to_string();
                h
            }
        };
        // L'entité qui émet (établissement ou organisme de gestion) signe l'en-tête.
        h.etablissement = d.entite_raison_sociale.to_string();
        let phrase = if d.nature.code == CERTIFICAT_RADIATION.code {
            format!(
                "Nous certifions que {prenom} {} a été scolarisé(e) dans notre établissement et n'y est plus inscrit(e).",
                nom.to_uppercase()
            )
        } else if d.nature.code == CERTIFICAT_PARCOURS.code {
            format!(
                "Nous certifions que {prenom} {} a suivi le parcours « {} » dans notre établissement.",
                nom.to_uppercase(),
                valeur(d, CLE_PARCOURS).unwrap_or("")
            )
        } else if d.nature.code == ATTESTATION_INSCRIPTION.code {
            format!(
                "Nous attestons que {prenom} {} est inscrit(e) dans notre établissement.",
                nom.to_uppercase()
            )
        } else if d.nature.code == ATTESTATION_ASSIDUITE.code {
            format!(
                "Nous attestons l'assiduité de {prenom} {} dans les conditions suivantes.",
                nom.to_uppercase()
            )
        } else {
            format!("Nous certifions que {prenom} {} est scolarisé(e) dans notre établissement à la date de ce document.", nom.to_uppercase())
        };
        let mut champs = vec![
            ("Nom".to_string(), nom.to_uppercase()),
            ("Prénom".to_string(), prenom.to_string()),
            ("Date de naissance".to_string(), naissance),
        ];
        if let Some(n) = valeur(d, CLE_NIVEAU) {
            champs.push(("Niveau".to_string(), n.to_string()));
        }
        if let Some(a) = valeur(d, CLE_ANNEE) {
            champs.push(("Année scolaire".to_string(), a.to_string()));
        }
        if let Some(e) = valeur(d, CLE_ENTREE) {
            champs.push(("Date d'entrée".to_string(), date_fr(e)));
        }
        if let Some(s) = valeur(d, CLE_SORTIE) {
            champs.push(("Date de départ".to_string(), date_fr(s)));
        }
        let mut blocs = vec![Bloc::Paragraphe(phrase), Bloc::Champs(champs)];
        let suite = |prefixe: &str| -> Vec<String> {
            (0..)
                .map_while(|i| valeur_de(d.donnees, &format!("{prefixe}{i:02}")))
                .collect()
        };
        let lignes = suite(PREFIXE_LIGNE);
        if !lignes.is_empty() {
            blocs.push(Bloc::Liste(lignes));
        }
        let signataires = suite(PREFIXE_SIGNATAIRE);
        if !signataires.is_empty() {
            blocs.push(Bloc::SousTitre("Approuvé par".into()));
            blocs.push(Bloc::Liste(signataires));
        }
        blocs.extend(
            d.textes_encadres
                .iter()
                .map(|(_, t)| Bloc::Paragraphe(t.clone())),
        );
        if let Some(m) = d.motif {
            blocs.push(Bloc::Paragraphe(format!(
                "Cette version remplace la précédente. Motif : {m}."
            )));
        }
        if let Some(p) = d.par_delegation_de {
            blocs.push(Bloc::Paragraphe(format!("Par délégation de {p}.")));
        }
        if let Some(n) = d.destinataire_nom {
            blocs.push(Bloc::Paragraphe(format!("Exemplaire remis à : {n}.")));
        }
        if let (Some(code), Some(url)) = (d.code_verification, d.url_verification) {
            // Refusé ici plutôt qu'omis : un document à QR ne sort pas sans lui.
            ent_pdf::Qr::encoder(url.as_bytes())
                .map_err(|e| ErreurRendu::Impossible(ent_pdf::PdfErreur::from(e).to_string()))?;
            blocs.push(Bloc::Qr {
                donnees: url.to_string(),
                legende: format!("Vérifier l'authenticité de ce document : {url} — code {code}."),
            });
        }
        let contenu = Contenu {
            gabarit: Gabarit::Attestation,
            titre: d.nature.libelle.to_string(),
            reference: Some(format!(
                "N° {} — version {}",
                d.numero_affiche, d.numero_version
            )),
            lieu_date: Some(format!("Établi le {}.", date_fr(d.date_emission))),
            blocs,
            ..Contenu::default()
        };
        h.mentions_pied = if h.mentions_pied.is_empty() {
            format!("N° {}", d.numero_affiche)
        } else {
            format!("{} — N° {}", h.mentions_pied, d.numero_affiche)
        };
        let octets = ent_pdf::rendre_document(meta, &h, &contenu);
        let nb_pages = compter_pages(&octets);
        Ok(DocumentRendu {
            octets,
            nb_pages: nb_pages.max(1),
        })
    }
}

/// Nombre de pages : lecture du `/Count` de l'objet `/Pages` écrit par le moteur (jamais une panique).
pub(crate) fn compter_pages(pdf: &[u8]) -> u32 {
    let t = String::from_utf8_lossy(pdf);
    t.find("/Type /Pages")
        .and_then(|i| t[i..].find("/Count "))
        .and_then(|j| {
            let i = t.find("/Type /Pages")? + j + "/Count ".len();
            t[i..]
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_pdf::releve::{texte, verifier_structure};

    /// D1b : les noms de toutes langues sortent par la police incorporée (jamais « ? »).
    #[test]
    fn noms_de_toutes_langues_par_la_police_incorporee() {
        for (nom, prenom) in [
            ("Nguyễn", "Thị Hằng"),
            ("Wróblewski", "Łukasz"),
            ("Öztürk", "Şükrü"),
            ("Țăran", "Ștefan"),
            ("Ærøskøbing", "Ελένη"),
        ] {
            let donnees = vec![
                DonneeRendu {
                    cle: CLE_NOM.into(),
                    valeur: nom.into(),
                },
                DonneeRendu {
                    cle: CLE_PRENOM.into(),
                    valeur: prenom.into(),
                },
                DonneeRendu {
                    cle: CLE_NAISSANCE.into(),
                    valeur: "2012-03-10".into(),
                },
            ];
            let d = DemandeRendu {
                nature: &ATTESTATION_INSCRIPTION,
                style: "sobre",
                couleur_principale: None,
                mentions_pied: None,
                entite_raison_sociale: "Collège Saint-Étienne",
                entite_identifiants: &[],
                donnees: &donnees,
                textes_encadres: &[],
                numero_affiche: "2026-SCO-000001",
                code_verification: None,
                url_verification: None,
                numero_version: 1,
                motif: None,
                date_emission: "2026-11-15",
                par_delegation_de: None,
                destinataire_nom: None,
                destinataire_adresse: None,
                langue: "fr",
                habillage: None,
            };
            let pdf = RenduPdfAttestation.rendre(&d).unwrap().octets;
            verifier_structure(&pdf);
            let t = texte(&pdf);
            assert!(t.contains(&nom.to_uppercase()), "{nom} : {t}");
            assert!(t.contains(prenom), "{prenom} : {t}");
            assert!(!t.contains('?') && !t.contains('\u{fffd}'), "{t}");
            assert!(
                pdf.windows(10).any(|w| w == b"/FontFile2"),
                "police incorporée"
            );
        }
    }
}

/// Le moteur de rendu de toutes les familles prises en charge : attestations (D3) et bulletins de paie (RH16b).
#[derive(Debug, Default, Clone, Copy)]
pub struct RenduPdfDocuments;

impl RenduDocument for RenduPdfDocuments {
    fn rendre(&self, d: &DemandeRendu<'_>) -> Result<DocumentRendu, ErreurRendu> {
        match d.nature.famille {
            FamilleTrame::Attestation
                if d.nature.code == crate::documents::ATTESTATION_STAGE.code =>
            {
                let octets = crate::stages_attestation::rendre(d)?;
                let nb_pages = compter_pages(&octets);
                Ok(DocumentRendu {
                    octets,
                    nb_pages: nb_pages.max(1),
                })
            }
            FamilleTrame::Attestation => RenduPdfAttestation.rendre(d),
            FamilleTrame::Bulletin => {
                let octets =
                    match crate::paie_bulletin_fige::BulletinComplet::depuis_donnees(d.donnees) {
                        Some(c) => c.rendre(),
                        None => {
                            let b = crate::paie_rh16_depot::bulletin_depuis_donnees(d.donnees)
                                .ok_or_else(|| {
                                    ErreurRendu::Impossible(
                                        "données du bulletin incomplètes".into(),
                                    )
                                })?;
                            crate::paie_rh16_pdf::rendre_bulletin_pdf(&b, d.entite_raison_sociale)
                        }
                    };
                let nb_pages = compter_pages(&octets);
                Ok(DocumentRendu {
                    octets,
                    nb_pages: nb_pages.max(1),
                })
            }
            FamilleTrame::Contrat if d.nature.code == crate::documents::CONVENTION_STAGE.code => {
                let octets = crate::stages_convention_pdf::rendre(d)?;
                let nb_pages = compter_pages(&octets);
                Ok(DocumentRendu {
                    octets,
                    nb_pages: nb_pages.max(1),
                })
            }
            FamilleTrame::Contrat if d.nature.code == crate::documents::ETAT_SERVICE.code => {
                let octets = crate::personnels_etat_service_pdf::rendre(d)?;
                let nb_pages = compter_pages(&octets);
                Ok(DocumentRendu {
                    octets,
                    nb_pages: nb_pages.max(1),
                })
            }
            FamilleTrame::Contrat if d.nature.code == crate::documents::PV_INSTALLATION.code => {
                let octets = crate::personnels_installation_pdf::rendre(d)?;
                let nb_pages = compter_pages(&octets);
                Ok(DocumentRendu {
                    octets,
                    nb_pages: nb_pages.max(1),
                })
            }
            FamilleTrame::Contrat if d.nature.code == crate::documents::ACCORD_FAMILLE.code => {
                let octets = crate::accords_signature::rendre(d)?;
                let nb_pages = compter_pages(&octets);
                Ok(DocumentRendu {
                    octets,
                    nb_pages: nb_pages.max(1),
                })
            }
            _ => Err(ErreurRendu::Impossible(
                "famille de nature non prise en charge par ce moteur".into(),
            )),
        }
    }
}
