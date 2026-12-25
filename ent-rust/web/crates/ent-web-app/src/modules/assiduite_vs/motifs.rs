//! EQ093 : pour chaque motif d'absence, dit-on à la famille qu'une pièce est attendue, et à partir de quand ?

use ent_types::assiduite::MotifAsdDto;
use ent_web_ui::{Bouton, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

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
