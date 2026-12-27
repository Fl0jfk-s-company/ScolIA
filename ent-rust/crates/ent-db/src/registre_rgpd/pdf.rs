//! Le **registre des traitements** en PDF (article 30 du RGPD), rendu côté serveur par `ent-pdf`, à la demande, jamais
//! stocké. Mise en page pure et déterministe. Le document dit l'état de chaque fiche et ne se déclare jamais « conforme »
//! (R-RG9).

use super::{FicheRegistre, Registre, TraitementLocal};
use crate::conservation_regles::{texte_duree, EtatAffichage, Gouvernance};
use crate::gouvernance_rgpd::{base_legale_texte, SousTraitants};
use chrono::{DateTime, Utc};
use ent_pdf::{Align, Document, Meta, Police};

const PIED: &str =
    "Registre des activités de traitement (RGPD, art. 30). Document interne de l'établissement.";

fn etat_en_clair(etat: &str) -> &'static str {
    match etat {
        "valide" => "validée",
        "complete" => "complétée, à valider",
        "a_revoir" => "à revoir",
        _ => "proposée par ScolIA, à compléter",
    }
}

fn responsable(r: &str, libelle: Option<&str>) -> String {
    match (r, libelle) {
        ("etablissement", _) => "l'établissement".into(),
        ("ogec", Some(l)) => format!("OGEC : {l}"),
        (_, Some(l)) => l.to_string(),
        (_, None) => "non précisé".into(),
    }
}

fn ou_aucun(l: &[String]) -> String {
    if l.is_empty() {
        "aucun".into()
    } else {
        l.join(", ")
    }
}

fn rubrique(d: &mut Document, libelle: &str, texte: &str) {
    d.texte(libelle, Police::HelveticaGras, 10.5, Align::Gauche);
    d.paragraphe(texte);
    d.espace(3.0);
}

fn commun(
    d: &mut Document,
    base: &str,
    motif: Option<&str>,
    resp: &str,
    resp_libelle: Option<&str>,
) {
    let base = base_legale_texte(base);
    let base = match motif {
        Some(m) => format!("{base} ({m})"),
        None => base.to_string(),
    };
    rubrique(d, "Base légale", &base);
    rubrique(
        d,
        "Responsable du traitement",
        &responsable(resp, resp_libelle),
    );
}

fn fiche(d: &mut Document, f: &FicheRegistre, quand: &dyn Fn(DateTime<Utc>) -> String) {
    d.sous_titre(&f.fiche.libelle);
    let etat = match (f.version_validee, f.valide_le) {
        (Some(v), Some(le)) => format!(
            "Fiche {} (version {v} validée le {}).",
            etat_en_clair(&f.etat),
            quand(le)
        ),
        _ => format!("Fiche {}.", etat_en_clair(&f.etat)),
    };
    d.paragraphe(&etat);
    d.espace(3.0);
    rubrique(d, "Finalité", &f.fiche.finalite);
    commun(
        d,
        &f.base_legale,
        f.base_legale_motif.as_deref(),
        &f.responsable,
        f.responsable_libelle.as_deref(),
    );
    rubrique(d, "Personnes concernées", &ou_aucun(&f.fiche.personnes));
    rubrique(d, "Données", &ou_aucun(&f.fiche.categories_donnees));
    rubrique(
        d,
        "Destinataires dans l'établissement",
        &ou_aucun(&f.fiche.destinataires_internes),
    );
    rubrique(
        d,
        "Destinataires extérieurs",
        &ou_aucun(&f.fiche.destinataires_externes),
    );
    rubrique(d, "Sous-traitants", &ou_aucun(&f.fiche.soustraitants));
    d.texte(
        "Durées de conservation",
        Police::HelveticaGras,
        10.5,
        Align::Gauche,
    );
    for l in &f.fiche.durees {
        let reserve = match l.etat {
            EtatAffichage::Validee => "",
            _ => " (proposée, non validée)",
        };
        d.paragraphe(&format!(
            "• {} : utilité courante {}, conservation intermédiaire {}{reserve}",
            l.libelle,
            texte_duree(l.utilite_mois),
            texte_duree(l.intermediaire_mois)
        ));
    }
    d.espace(3.0);
}

fn local(d: &mut Document, t: &TraitementLocal) {
    d.sous_titre(&t.libelle);
    d.paragraphe(&format!("Fiche {}.", etat_en_clair(&t.etat)));
    d.espace(3.0);
    rubrique(d, "Finalité", &t.finalite);
    commun(
        d,
        &t.base_legale,
        t.base_legale_motif.as_deref(),
        &t.responsable,
        t.responsable_libelle.as_deref(),
    );
}

pub(super) fn rendre_registre(
    r: &Registre,
    s: &SousTraitants,
    g: &Gouvernance,
    etablissement: &str,
    edite_le: &str,
    quand: &dyn Fn(DateTime<Utc>) -> String,
) -> Vec<u8> {
    let mut d = Document::new(Meta {
        titre: "Registre des traitements".into(),
        auteur: "ScolIA".into(),
        creation: None,
    })
    .avec_en_tete(&format!("{etablissement} — registre des traitements"))
    .avec_pied(PIED);
    d.titre("Registre des traitements");
    d.paragraphe(&format!("{etablissement}. Document édité le {edite_le}."));
    d.paragraphe(&match (&g.dpo_nom, &g.dpo_contact) {
        (Some(n), Some(c)) => format!("Délégué à la protection des données : {n}, {c}."),
        _ => "Aucun délégué à la protection des données n'est désigné.".to_string(),
    });
    d.paragraphe(&r.synthese);
    d.espace(6.0);
    for f in r.fiches.iter().filter(|f| f.fiche.actif) {
        fiche(&mut d, f, quand);
    }
    if !r.traitements_hors_scolia.is_empty() {
        d.titre("Traitements hors ScolIA");
        for t in &r.traitements_hors_scolia {
            local(&mut d, t);
        }
    }
    if !s.locaux.is_empty() {
        d.sous_titre("Sous-traitants propres à l'établissement");
        for l in &s.locaux {
            let accord = if l.accord_connu {
                "accord de traitement connu"
            } else {
                "accord de traitement à obtenir"
            };
            d.paragraphe(&format!("• {} : {} ({accord})", l.nom, l.service));
        }
    }
    d.sous_titre("Mesures de sécurité et transferts");
    for m in super::MESURES_SECURITE {
        d.paragraphe(&format!("• {m}"));
    }
    d.paragraphe(super::TRANSFERTS_HORS_UE);
    d.octets()
}
