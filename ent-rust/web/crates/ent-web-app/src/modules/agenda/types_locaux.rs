//! Types d'événements propres à l'établissement (socle 19, lot AG1, AGD-248) : en plus des types fournis.

use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Le code stocké vient du libellé : minuscules sans accent, `_` entre les mots, 40 caractères au plus.
pub fn code_de(libelle: &str) -> String {
    let mut code = String::new();
    for c in libelle.trim().to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            code.push(c);
        } else if !code.is_empty() && !code.ends_with('_') {
            code.push('_');
        }
    }
    // La base exige une lettre en tête et deux caractères au moins.
    if !code.starts_with(|c: char| c.is_ascii_lowercase()) || code.len() < 2 {
        return String::new();
    }
    code.truncate(40);
    code.trim_end_matches('_').to_string()
}

#[component]
pub fn TypesLocaux() -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let famille = RwSignal::new("reunion".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| libelle.set(String::new())));
    view! {
        <details class="agd-types">
            <summary>"Ajouter un type d'événement"</summary>
            <RetourEcriture ecriture=ecriture/>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let l = libelle.get_untracked().trim().to_string();
                let code = code_de(&l);
                if code.is_empty() {
                    ecriture.manque("Indiquez un code.");
                    return;
                }
                let f = famille.get_untracked();
                ecriture.lancer(async move {
                    session::client().agenda_creer_type(&code, &l, &f).await?;
                    Ok("Type ajouté.".to_string())
                });
            }>
                <ChampTexte id="agd-type-libelle" libelle="Nom du type" valeur=libelle requis=true/>
                <Selection id="agd-type-famille" libelle="Famille" valeur=famille options=vec![
                    ("reunion".to_string(), "Réunion".to_string()),
                    ("evenement".to_string(), "Événement".to_string()),
                    ("manifestation".to_string(), "Manifestation".to_string()),
                    ("journee".to_string(), "Journée particulière".to_string()),
                ]/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </form>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::code_de;

    #[test]
    fn code_sans_accent() {
        assert_eq!(code_de("  Conseil d'école  "), "conseil_d_ecole");
        assert_eq!(code_de("!!!"), "");
    }
}
