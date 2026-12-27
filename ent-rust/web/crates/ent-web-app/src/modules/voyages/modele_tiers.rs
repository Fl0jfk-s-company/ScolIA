//! Lien prestataire de voyage / fournisseur de la comptabilité : libellés et phrases. **Aucune règle métier** : candidats,
//! dédoublonnage par SIREN ou par nom, droits de rattacher, de créer et de détacher : serveur. Aucun nom d'élève ici.

use ent_web_api::{CandidatFournisseurDto, CommandePrestataireDto, LienFournisseurDto};

use super::budget::modele::euros;
use super::modele_achats::libelle_statut_commande;
use super::modele_premier_degre::date_fr;
use crate::noyau::temps::a_paris;

pub fn libelle_origine(o: &str) -> &'static str {
    match o {
        "cree" => "créé depuis ce prestataire",
        _ => "rattaché à un fournisseur existant",
    }
}

pub fn libelle_etat_fournisseur(e: &str) -> &'static str {
    match e {
        "actif" => "actif",
        "bloque" => "bloqué",
        "archive" => "archivé",
        "fusionne" => "fusionné",
        _ => "état inconnu",
    }
}

pub fn libelle_motif(m: &str) -> &'static str {
    match m {
        "siren" => "même SIREN",
        _ => "même raison sociale",
    }
}

pub fn phrase_lien(l: &LienFournisseurDto) -> String {
    let mut s = format!("Fournisseur {} · {}", l.numero, l.raison_sociale);
    if let Some(n) = &l.siren {
        s.push_str(&format!(" · SIREN {n}"));
    }
    s.push_str(&format!(
        " · {} · {} le {}",
        libelle_etat_fournisseur(&l.etat),
        libelle_origine(&l.origine),
        date_fr(a_paris(l.lie_le).date())
    ));
    s
}

pub fn phrase_candidat(c: &CandidatFournisseurDto) -> String {
    let mut s = format!("{} · {}", c.numero, c.raison_sociale);
    if let Some(n) = &c.siren {
        s.push_str(&format!(" · SIREN {n}"));
    }
    s.push_str(&format!(
        " · {} · {}",
        libelle_etat_fournisseur(&c.etat),
        libelle_motif(&c.motif)
    ));
    if c.deja_lie {
        s.push_str(" · déjà relié à un autre prestataire");
    }
    s
}

/// Le serveur refuse tout rattachement d'un fournisseur déjà relié : le bouton n'est pas proposé.
pub fn rattachable(c: &CandidatFournisseurDto) -> bool {
    !c.deja_lie
}

pub fn ligne_commande(c: &CommandePrestataireDto) -> String {
    format!(
        "Commande n° {} · {} {} · {} · {} · du {} au {}",
        c.numero,
        c.sortie_reference,
        c.sortie_titre,
        libelle_statut_commande(&c.statut),
        euros(c.montant_centimes),
        date_fr(a_paris(c.debut_commande).date()),
        date_fr(a_paris(c.fin_commande).date())
    )
}

pub const MESSAGE_CREATION: &str = "Un fournisseur est créé dans la comptabilité avec la raison sociale et le SIREN de ce prestataire (ni courriel, ni téléphone, ni adresse, ni coordonnées bancaires). Il reçoit un numéro de fournisseur et un compte tiers ; il pourra être rattaché ou détaché ensuite.";
pub const MESSAGE_DETACHEMENT: &str = "Le prestataire et le fournisseur ne partagent plus la même identité. Le détachement est daté et tracé, jamais supprimé ; les commandes passées restent visibles.";

pub fn message_rattachement(c: &CandidatFournisseurDto) -> String {
    format!(
        "Le prestataire est relié au fournisseur {} ({}). Rien n'est copié : les adresses vérifiées restent dans l'annuaire des prestataires, les coordonnées bancaires dans la comptabilité.",
        c.numero, c.raison_sociale
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn cand(deja: bool) -> CandidatFournisseurDto {
        CandidatFournisseurDto {
            fournisseur_id: Uuid::nil(),
            numero: "F000012".into(),
            raison_sociale: "Cars Dupont".into(),
            siren: Some("123456782".into()),
            etat: "actif".into(),
            motif: "siren".into(),
            deja_lie: deja,
        }
    }

    #[test]
    fn candidats() {
        assert!(rattachable(&cand(false)) && !rattachable(&cand(true)));
        let p = phrase_candidat(&cand(true));
        assert!(p.contains("même SIREN") && p.contains("déjà relié"));
        assert!(message_rattachement(&cand(false)).contains("F000012"));
    }

    #[test]
    fn lien_et_commande() {
        let t = Utc.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        let l = LienFournisseurDto {
            fournisseur_id: Uuid::nil(),
            numero: "F000012".into(),
            raison_sociale: "Cars Dupont".into(),
            siren: None,
            etat: "bloque".into(),
            origine: "cree".into(),
            lie_le: t,
        };
        let p = phrase_lien(&l);
        assert!(
            p.contains("bloqué")
                && p.contains("créé depuis ce prestataire")
                && p.contains("02/03/2026")
        );
        let c = CommandePrestataireDto {
            commande_id: Uuid::nil(),
            numero: 4,
            sortie_id: Uuid::nil(),
            sortie_reference: "SV-26-001".into(),
            sortie_titre: "Rome".into(),
            statut: "confirmee".into(),
            montant_centimes: 123_456,
            debut_commande: t,
            fin_commande: t,
        };
        let s = ligne_commande(&c);
        assert!(s.starts_with("Commande n° 4 · SV-26-001 Rome · Confirmée"));
        assert!(s.contains("1\u{a0}234,56"));
    }

    #[test]
    fn messages_sans_donnees_en_trop() {
        assert!(MESSAGE_CREATION.contains("ni courriel"));
        assert!(MESSAGE_DETACHEMENT.contains("tracé"));
    }
}
