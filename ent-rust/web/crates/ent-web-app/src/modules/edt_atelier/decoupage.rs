//! Volume et découpage d'un cours dans un brouillon (socle 10, T1).

use ent_types::edt_t1::{BesoinEdtDto, ReglerBesoinBody};
use ent_types::structure_cours::CoursDto;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{ecrire_decoupage, lire_decoupage};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Decoupage(version: Uuid, cours: Vec<CoursDto>, maj: Callback<()>) -> impl IntoView {
    let besoins =
        LocalResource::new(move || async move { session::client().besoins_edt(version).await });
    let choisi = RwSignal::new(String::new());
    let saisie = RwSignal::new(String::new());
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        besoins.refetch();
        maj.run(());
    }));
    let courant = move || -> Option<BesoinEdtDto> {
        let id = Uuid::parse_str(&choisi.get()).ok()?;
        besoins.get()?.ok()?.into_iter().find(|b| b.cours_id == id)
    };
    // Choisir un cours reprend son découpage actuel dans le champ.
    Effect::new(move |_| {
        saisie.set(courant().map_or_else(String::new, |b| ecrire_decoupage(&b.pieces)));
    });
    let envoyer = move |automatique: bool| {
        let Ok(id) = Uuid::parse_str(&choisi.get_untracked()) else {
            return;
        };
        let lu = lire_decoupage(&saisie.get_untracked());
        ecr.lancer(async move {
            let pieces = if automatique {
                Vec::new()
            } else if let Some(p) = lu {
                p
            } else {
                return Ok(
                    "Saisissez des durées séparées par « + », par exemple 2 + 1 + 1.".into(),
                );
            };
            session::client()
                .regler_besoin_edt(version, id, &ReglerBesoinBody { pieces })
                .await?;
            Ok("Découpage enregistré.".to_string())
        });
    };
    let mut options = vec![(String::new(), "Choisir un cours".to_string())];
    options.extend(cours.iter().map(|c| {
        (
            c.id.to_string(),
            format!("{} · {}", c.cible_code, c.libelle),
        )
    }));
    view! {
        <section class="ui-carte">
            <h3>"Découpage d'un cours"</h3>
            <Selection id="dec-cours" libelle="Cours" valeur=choisi options=options/>
            {move || besoins.get().and_then(Result::err).map(|e| view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| besoins.refetch())/> })}
            {move || courant().map(|b| view! {
                <p>{format!(
                    "{} h par semaine, {} séance(s) sur {} posée(s){}",
                    b.heures_hebdo,
                    b.pieces.iter().filter(|p| p.placee).count(),
                    b.pieces.len(),
                    if b.ajuste { ", découpage fixé à la main" } else { "" },
                )}</p>
            })}
            <ChampTexte id="dec-pieces" libelle="Durées des séances, en créneaux (ex. 2 + 1 + 1A)" valeur=saisie/>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| envoyer(false))>"Enregistrer le découpage"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| envoyer(true))>"Revenir au volume du cours"</Bouton>
            <RetourEcriture ecriture=ecr/>
        </section>
    }
}
