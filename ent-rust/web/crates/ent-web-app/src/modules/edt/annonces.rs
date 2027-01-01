//! EDT-157 : son emploi du temps à venir, pendant l'annonce aux personnels, et le signalement d'une erreur.
//! Rien ne s'affiche s'il n'y a pas d'annonce (ou si le compte n'est pas un personnel).

use ent_types::edt_t5::AnnonceEdtDto;
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_longue;

const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

#[component]
pub fn AnnoncesEdt() -> impl IntoView {
    let annonces = LocalResource::new(|| async {
        session::client()
            .edt_mes_annonces()
            .await
            .unwrap_or_default()
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| annonces.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || annonces.get().unwrap_or_default().into_iter().map(|a| view! { <Annonce a=a ecr=ecr/> }).collect_view()}
    }
}

#[component]
fn Annonce(a: AnnonceEdtDto, ecr: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let version = a.version_id;
    let titre = match a.effet {
        Some(d) => format!(
            "Emploi du temps annoncé « {} », à partir du {}",
            a.libelle,
            date_longue(d)
        ),
        None => format!("Emploi du temps annoncé « {} »", a.libelle),
    };
    let id = format!("annonce-{version}");
    let signaler = move |_| {
        let t = texte.get_untracked();
        if t.trim().is_empty() {
            return;
        }
        ecr.lancer(async move {
            session::client().edt_signaler(version, t).await?;
            Ok("Erreur signalée.".to_string())
        });
    };
    view! {
        <section class="ui-carte">
            <h2 class="vs-section-titre">{titre}</h2>
            {a.lignes.is_empty().then(|| view! { <p class="texte-attenue">"Aucun cours à votre nom dans cette version."</p> })}
            <ul class="ui-liste">
                {a.lignes.into_iter().map(|l| {
                    let jour = JOURS.get(usize::try_from(l.jour_semaine - 1).unwrap_or(0)).copied().unwrap_or("");
                    let semaine = if l.semaine_type == "toutes" { String::new() } else { format!(" (semaine {})", l.semaine_type) };
                    let creneau = l.creneau_debut_code.unwrap_or_default();
                    let salles = l.salles.map(|s| format!(", {s}")).unwrap_or_default();
                    view! { <li class="ui-liste__element">{format!("{jour} {creneau}{semaine} : {} · {}{salles}", l.public, l.cours)}</li> }
                }).collect_view()}
            </ul>
            <ul class="ui-liste">
                {a.signalements.into_iter().map(|s| {
                    let suite = match (s.traite_le, s.reponse) {
                        (None, _) => "en attente".to_string(),
                        (Some(_), Some(r)) => format!("traité : {r}"),
                        (Some(_), None) => "traité".to_string(),
                    };
                    view! { <li class="ui-liste__element">{format!("Signalé : {} ({suite})", s.texte)}</li> }
                }).collect_view()}
            </ul>
            <ChampTexte id=id libelle="Une erreur ? Décrivez-la" valeur=texte/>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(signaler)>"Signaler"</Bouton>
        </section>
    }
}
