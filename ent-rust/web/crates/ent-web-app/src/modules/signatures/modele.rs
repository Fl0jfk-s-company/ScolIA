//! Règles d'affichage des signatures : libellés et choix des gestes. Le serveur reste l'autorité.

use ent_types::documents_signature::{CircuitDto, LigneASignerDto, SignataireDto};
use ent_web_ui::TonEtat;

/// Les natures que l'écran propose de faire signer (le serveur refuse les autres).
pub const NATURES_A_SIGNER: [&str; 5] = [
    "inscriptions.attestation_inscription",
    "inscriptions.finalisation_dossier",
    "discipline.convocation",
    "voyages.autorisation_parentale",
    "rh.contrat_travail",
];

/// Les attestations qui se corrigent par une nouvelle version au même numéro.
pub const NATURES_REEMETTABLES: [&str; 2] = [
    "eleve.certificat_scolarite",
    "inscriptions.attestation_inscription",
];

pub fn se_signe(nature: &str) -> bool {
    NATURES_A_SIGNER.contains(&nature)
}

pub fn se_reemet(nature: &str) -> bool {
    NATURES_REEMETTABLES.contains(&nature)
}

/// Peut-on signer en ligne avec ce mode ?
pub fn propose(ligne: &LigneASignerDto, mode: &str) -> bool {
    ligne.modes.iter().any(|m| m == mode)
}

/// Faute de mode en ligne, la personne est renvoyée vers l'établissement.
pub fn en_ligne(ligne: &LigneASignerDto) -> bool {
    propose(ligne, "passkey") || propose(ligne, "code_sms")
}

pub fn libelle_etat_circuit(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "ouvert" => ("En cours", TonEtat::Info),
        "complet" => ("Signé", TonEtat::Ok),
        "refuse" => ("Refusé", TonEtat::Mal),
        "annule" => ("Annulé", TonEtat::Neutre),
        "expire" => ("Expiré", TonEtat::Avertissement),
        "obsolete" => ("Document remplacé", TonEtat::Neutre),
        _ => ("Terminé", TonEtat::Neutre),
    }
}

pub fn libelle_signataire(s: &SignataireDto) -> String {
    let etat = match s.etat.as_str() {
        "attendu" => "pas encore son tour",
        "invite" => "à signer",
        "signe" => "a signé",
        "refuse" => "a refusé",
        "papier_depose" => "papier à contrôler",
        "remplace" => "remplacé",
        "expire" => "délai dépassé",
        _ => "non requis",
    };
    format!("{} ({}) : {etat}", s.nom, s.libelle_role)
}

/// L'agent peut constater au guichet : la personne doit signer et ce mode lui est ouvert.
pub fn constat_possible(s: &SignataireDto) -> bool {
    s.etat == "invite" && s.modes.iter().any(|m| m == "guichet")
}

pub fn papier_possible(s: &SignataireDto) -> bool {
    s.etat == "invite" && s.modes.iter().any(|m| m == "papier")
}

/// Seul un signataire « pour l'établissement » se remplace ici.
pub fn remplacable(s: &SignataireDto) -> bool {
    s.role == "etablissement" && matches!(s.etat.as_str(), "invite" | "attendu")
}

/// Types de pièce d'identité acceptés par le serveur.
pub fn identites_vues() -> Vec<(String, String)> {
    [
        ("carte_identite", "Carte d'identité"),
        ("passeport", "Passeport"),
        ("titre_sejour", "Titre de séjour"),
        ("permis", "Permis de conduire"),
        ("carte_professionnelle", "Carte professionnelle"),
        ("autre", "Autre pièce"),
    ]
    .into_iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect()
}

/// Combien ont signé sur combien.
pub fn avancement(c: &CircuitDto) -> String {
    let requis: Vec<&SignataireDto> = c.signataires.iter().filter(|s| s.requis).collect();
    let faits = requis.iter().filter(|s| s.etat == "signe").count();
    format!("{faits} signature(s) sur {}", requis.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn ligne(modes: &[&str]) -> LigneASignerDto {
        LigneASignerDto {
            signataire_id: Uuid::nil(),
            circuit_id: Uuid::nil(),
            document_id: Uuid::nil(),
            nature_code: "inscriptions.attestation_inscription".into(),
            titre: "t".into(),
            role: "titulaire".into(),
            echeance: None,
            modes: modes.iter().map(|m| m.to_string()).collect(),
            formule_delegation: None,
        }
    }

    #[test]
    fn papier_seul_renvoie_vers_l_etablissement() {
        assert!(!en_ligne(&ligne(&["papier", "guichet"])));
        assert!(en_ligne(&ligne(&["code_sms"])));
        assert!(propose(&ligne(&["passkey"]), "passkey"));
    }

    #[test]
    fn seules_les_natures_prevues_se_signent_et_se_reemettent() {
        assert!(se_signe("discipline.convocation"));
        assert!(!se_signe("eleve.certificat_scolarite"));
        assert!(se_reemet("eleve.certificat_scolarite"));
        assert!(!se_reemet("discipline.convocation"));
    }
}
