//! EQ093 : pour chaque motif d'absence, dit-on à la famille qu'une pièce est attendue, et à partir de quand ?

use ent_types::assiduite::{MotifAsdDto, NatureMotifDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Phrase dite à la famille et au bureau pour un motif.
pub fn regle_piece(m: &MotifAsdDto) -> String {
    match (m.piece_demandee, m.sans_piece_jours) {
        (false, _) => "Aucune pièce demandée".into(),
        (true, 0) => "Pièce demandée".into(),
        (true, n) => format!("Pièce demandée au-delà de {n} jour(s)"),
    }
}

/// Code technique d'un nouveau motif : le libellé en minuscules sans accents, mots liés par « _ ».
pub fn code_du_libelle(libelle: &str) -> String {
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
        if code.len() >= 30 {
            break;
        }
    }
    code.trim_end_matches('_').to_string()
}

#[component]
pub fn PageMotifsAbsence() -> impl IntoView {
    let motifs = LocalResource::new(|| async { session::client().motifs_etablissement().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| motifs.refetch()));
    view! {
        <Title text="Motifs d'absence"/>
        <EnTetePage
            titre="Motifs d'absence".to_string()
            sous_titre="Pour chaque motif : la famille doit-elle fournir une pièce ?".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <NouveauMotif ecriture=ecriture/>
        {move || match motifs.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des motifs…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| motifs.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().filter(|m| m.actif).map(|m| view! { <LigneMotif motif=m ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn NouveauMotif(ecriture: Ecriture) -> impl IntoView {
    let natures = LocalResource::new(|| async { session::client().natures_motif().await });
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let nom = libelle.get_untracked().trim().to_string();
        let code = code_du_libelle(&nom);
        let nature_code = nature.get_untracked();
        if code.is_empty() || nature_code.is_empty() {
            erreur.set(Some("Indiquez un libellé et un classement.".to_string()));
            return;
        }
        erreur.set(None);
        let motif = MotifAsdDto {
            id: Uuid::nil(),
            code,
            nature_code,
            libelle: nom,
            libelle_famille: None,
            visible_famille: true,
            actif: true,
            piece_demandee: false,
            sans_piece_jours: 0,
        };
        ecriture.lancer(async move {
            session::client().creer_motif(&motif).await?;
            libelle.set(String::new());
            Ok("Motif ajouté.".to_string())
        });
    };
    view! {
        <form class="reg-parametre" on:submit=ajouter>
            <h2>"Ajouter un motif"</h2>
            <ChampTexte id="motif-libelle" libelle="Libellé" valeur=libelle/>
            {move || natures.get().and_then(Result::ok).map(|l: Vec<NatureMotifDto>| {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(l.into_iter().map(|n| (n.code, n.libelle)));
                view! { <Selection id="motif-nature" libelle="Classement" valeur=nature options=options/> }
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton soumettre=true variante=Variante::Secondaire>"Ajouter"</Bouton>
        </form>
    }
}

#[component]
fn LigneMotif(motif: MotifAsdDto, ecriture: Ecriture) -> impl IntoView {
    let demandee = RwSignal::new(motif.piece_demandee);
    let jours = RwSignal::new(motif.sans_piece_jours.to_string());
    let phrase = regle_piece(&motif);
    let libelle = motif.libelle.clone();
    let id = motif.id;
    let motif = StoredValue::new(motif);
    let enregistrer = move |_| {
        let mut m = motif.get_value();
        m.piece_demandee = demandee.get_untracked();
        m.sans_piece_jours = jours
            .get_untracked()
            .trim()
            .parse::<i16>()
            .unwrap_or(0)
            .clamp(0, 60);
        ecriture.lancer(async move {
            session::client().modifier_motif(&m).await?;
            Ok("Motif enregistré.".to_string())
        });
    };
    view! {
        <li class="ui-liste__element">
            <strong>{libelle}</strong>
            " : "
            {phrase}
            <label class="ui-case">
                <input type="checkbox" prop:checked=move || demandee.get()
                    on:change=move |ev| demandee.set(event_target_checked(&ev))/>
                " Pièce demandée"
            </label>
            <label for=format!("motif-jours-{id}")>"Jours d'absence admis sans pièce"</label>
            <input
                id=format!("motif-jours-{id}")
                type="number" min="0" max="60"
                prop:value=move || jours.get()
                on:input=move |ev| jours.set(event_target_value(&ev))
            />
            <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn le_code_vient_du_libelle() {
        assert_eq!(
            code_du_libelle("  Compétition sportive (UNSS) "),
            "competition_sportive_unss"
        );
        assert_eq!(code_du_libelle("?!"), "");
    }

    #[test]
    fn la_regle_se_dit_en_une_phrase() {
        let mut m = MotifAsdDto {
            id: Uuid::nil(),
            code: "maladie".into(),
            nature_code: "maladie".into(),
            libelle: "Maladie".into(),
            libelle_famille: None,
            visible_famille: true,
            actif: true,
            piece_demandee: false,
            sans_piece_jours: 2,
        };
        assert_eq!(regle_piece(&m), "Aucune pièce demandée");
        m.piece_demandee = true;
        assert_eq!(regle_piece(&m), "Pièce demandée au-delà de 2 jour(s)");
    }
}
