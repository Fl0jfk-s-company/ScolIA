//! Photos de classe (socle 50) et liste de classe de l'ATSEM. Le droit à l'image est jugé par le serveur : un élève
//! sans autorisation ne peut pas être désigné, et un retrait masque la photo aux familles.

use std::collections::BTreeSet;

use base64::Engine as _;
use ent_types::ecole::PhotoClasseSaisieDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::import_siecle::octets_choisis;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Type de l'image d'après son nom de fichier.
pub fn type_image(nom: &str) -> Result<&'static str, String> {
    let n = nom.to_lowercase();
    if n.ends_with(".jpg") || n.ends_with(".jpeg") {
        Ok("image/jpeg")
    } else if n.ends_with(".png") {
        Ok("image/png")
    } else {
        Err("Choisissez une image JPEG ou PNG.".to_string())
    }
}

#[component]
pub fn PagePhotosClasse() -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes(aujourdhui()).await });
    let toutes =
        LocalResource::new(|| async { session::client().tableau_ecoles(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    view! {
        <Title text="Photos de classe"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Photos de classe".to_string()
            sous_titre="Visibles des seules familles de la classe, dans le respect du droit à l'image.".to_string()
        />
        {move || {
            // Le professeur voit ses classes ; la direction, toutes celles du tableau.
            let mut options: Vec<(String, String)> = vec![(String::new(), "Choisir".to_string())];
            if let Some(Ok(t)) = toutes.get() {
                options.extend(t.ecoles.iter().flat_map(|e| e.classes.iter().map(|c| (c.classe_id.to_string(), c.libelle.clone()))));
            } else if let Some(Ok(c)) = classes.get() {
                options.extend(c.iter().map(|c| (c.id.to_string(), c.libelle.clone())));
            }
            view! { <div class="ui-barre-filtres"><Selection id="ph-classe" libelle="Classe" valeur=classe options=options/></div> }
        }}
        {move || classe.get().parse::<Uuid>().ok().map(|id| view! { <Classe classe=id/> })}
    }
}

#[component]
fn Classe(classe: Uuid) -> impl IntoView {
    let eleves =
        LocalResource::new(
            move || async move { session::client().eleves_photo_classe(classe).await },
        );
    let photos =
        LocalResource::new(move || async move { session::client().photos_classe(classe).await });
    let coches = RwSignal::new(BTreeSet::<Uuid>::new());
    let legende = RwSignal::new(String::new());
    let attestation = RwSignal::new(false);
    let champ = NodeRef::<leptos::html::Input>::new();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| photos.refetch()));
    let publier = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = champ.get_untracked() else {
            return;
        };
        let (legende_texte, atteste) = (legende.get_untracked(), attestation.get_untracked());
        let eleves: Vec<Uuid> = coches.get_untracked().into_iter().collect();
        ecriture.lancer(async move {
            let (nom, octets) = octets_choisis(&c)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?
                .ok_or_else(|| ent_web_api::ApiError::Invalide("Choisissez une image.".into()))?;
            let mime = type_image(&nom).map_err(ent_web_api::ApiError::Invalide)?;
            session::client()
                .publier_photo_classe(
                    classe,
                    &PhotoClasseSaisieDto {
                        legende: legende_texte,
                        mime_type: mime.to_string(),
                        contenu_base64: base64::engine::general_purpose::STANDARD.encode(octets),
                        eleves,
                        attestation: atteste,
                    },
                )
                .await?;
            legende.set(String::new());
            attestation.set(false);
            coches.set(BTreeSet::new());
            c.set_value("");
            Ok("Photo publiée aux familles de la classe.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="ui-carte">
            <h2 class="ui-titre-section">"Ajouter une photo"</h2>
            <form class="fgc-formulaire" on:submit=publier novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="ph-fichier">"Image (JPEG ou PNG)"</label>
                    <input id="ph-fichier" class="ui-champ__controle" type="file" accept="image/jpeg,image/png" node_ref=champ/>
                </div>
                <ChampTexte id="ph-legende" libelle="Légende (facultative)" valeur=legende/>
                <fieldset>
                    <legend>"Élèves reconnaissables sur la photo"</legend>
                    {move || match eleves.get() {
                        None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
                        Some(Ok(l)) => l.into_iter().map(|e| {
                            let id = e.eleve_id;
                            let nom = format!("{} {}", e.nom.to_uppercase(), e.prenom);
                            if e.autorise {
                                view! {
                                    <label class="ui-case">
                                        <input type="checkbox" prop:checked=move || coches.with(|c| c.contains(&id))
                                            on:change=move |ev| coches.update(|c| if event_target_checked(&ev) { c.insert(id); } else { c.remove(&id); })/>
                                        {nom}
                                    </label>
                                }.into_any()
                            } else {
                                view! { <p>{nom}" "<Badge libelle="Pas d'autorisation : ne doit pas apparaître".to_string() ton=TonEtat::Mal/></p> }.into_any()
                            }
                        }).collect_view().into_any(),
                    }}
                </fieldset>
                <Case id="ph-atteste".to_string() libelle="Aucun autre enfant n'est reconnaissable sur cette photo" coche=attestation/>
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Publier"</Bouton></div>
            </form>
        </section>
        <section class="ui-carte">
            <h2 class="ui-titre-section">"Photos publiées"</h2>
            {move || match photos.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| photos.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune photo pour cette classe."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|p| {
                    let id = p.id;
                    let alt = if p.legende.is_empty() { "Photo de la classe".to_string() } else { p.legende.clone() };
                    view! {
                        <figure>
                            <img src=ent_web_api::lien_photo_classe(id, None) alt=alt loading="lazy" style="max-width:20rem;height:auto"/>
                            <figcaption>
                                {format!("{} ({}) ", p.legende, p.publiee_le.format("%d/%m/%Y"))}
                                {(!p.visible_familles).then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Autorisation retirée : les familles ne la voient plus.".to_string()/> })}
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().retirer_photo_classe(id).await?;
                                    Ok("Photo retirée et effacée.".to_string())
                                }))>"Retirer"</Bouton>
                            </figcaption>
                        </figure>
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}

fn aucune_classe() -> impl IntoView {
    view! { <EtatVide titre="Aucune classe" message="Vous n'êtes affecté à aucune classe aujourd'hui."/> }
}

#[component]
pub fn PageAtsem() -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().classes_atsem().await });
    view! {
        <Title text="Ma classe"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Ma classe (ATSEM)".to_string()
            sous_titre="Les enfants des classes où vous êtes affecté aujourd'hui.".to_string()
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            // Le serveur refuse une personne non affectée comme ATSEM aujourd'hui : c'est « aucune classe », pas une panne.
            Some(Err(ent_web_api::ApiError::Interdit(_))) => aucune_classe().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => aucune_classe().into_any(),
            Some(Ok(l)) => l.into_iter().map(|c| view! {
                <section class="ui-carte">
                    <h2 class="ui-titre-section">{format!("{} ({} enfants)", c.libelle, c.eleves.len())}</h2>
                    <ul>{c.eleves.into_iter().map(|e| view! { <li>{format!("{} {}", e.nom.to_uppercase(), e.prenom)}</li> }).collect_view()}</ul>
                </section>
            }).collect_view().into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_images_jpeg_et_png() {
        assert_eq!(type_image("IMG.JPG").unwrap(), "image/jpeg");
        assert_eq!(type_image("a.png").unwrap(), "image/png");
        assert!(type_image("a.heic").is_err());
    }
}
