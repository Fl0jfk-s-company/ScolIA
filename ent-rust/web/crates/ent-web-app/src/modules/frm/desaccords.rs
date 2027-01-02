//! Désaccords d'accord sur un élève (socle 18, lot FO3) : liste, déclaration, levée. Un désaccord ouvert rend le verdict
//! « désaccord » (jamais autorisé). La levée n'est possible que par une pièce du dossier de l'élève et un motif ; le serveur
//! contrôle droits, pièce et état.

use ent_types::frm::{DeclarerDesaccordBody, DesaccordFrm, LeverDesaccordBody};
use ent_web_api::{ApiError, PieceEleve};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{composer_levee, libelle_objet_desaccord, libelle_source_desaccord};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageDesaccords() -> impl IntoView {
    let params = use_params_map();
    let eleve = Memo::new(move |_| {
        params
            .with(|p| p.get("eleve"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let liste = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some(e) => session::client().frm_desaccords(e).await,
                None => Err(ApiError::Introuvable("élève invalide".into())),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    // Les pièces du dossier de l'élève : la levée s'appuie sur l'une d'elles.
    let pieces = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some(e) => session::client().pieces_eleve(e).await.unwrap_or_default(),
                None => Vec::new(),
            }
        }
    });
    let objet = RwSignal::new("image".to_string());
    view! {
        <Title text="Désaccords sur les accords"/>
        <EnTetePage
            surtitre="Formulaires".to_string()
            titre="Désaccords sur les accords".to_string()
            sous_titre="Un désaccord ouvert empêche toute autorisation pour l'objet visé, jusqu'à sa levée par une pièce du dossier.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des désaccords…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }
            .into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun désaccord" message="Aucun désaccord n'est enregistré pour cet élève."/>
            }
            .into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|d| view! { <LigneDesaccord d=d ecriture=ecriture pieces=pieces/> }).collect_view()}
                </ul>
            }
            .into_any(),
        }}
        <section class="ra-section" aria-labelledby="des-declarer">
            <h2 id="des-declarer" class="vs-section-titre">"Déclarer un désaccord de famille"</h2>
            <Selection
                id="des-objet"
                libelle="Objet"
                valeur=objet
                options=vec![
                    ("image".to_string(), libelle_objet_desaccord("image").to_string()),
                    ("sortie".to_string(), libelle_objet_desaccord("sortie").to_string()),
                    ("general".to_string(), libelle_objet_desaccord("general").to_string()),
                ]
            />
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                desactive=Signal::derive(move || eleve.get().is_none())
                on_click=Callback::new(move |_| {
                    if let Some(e) = eleve.get_untracked() {
                        let body = DeclarerDesaccordBody { eleve_id: e, objet: objet.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().frm_declarer_desaccord(&body).await?;
                            Ok("Désaccord déclaré.".to_string())
                        });
                    }
                })>"Déclarer"</Bouton>
        </section>
    }
}

#[component]
fn LigneDesaccord(
    d: DesaccordFrm,
    ecriture: Ecriture,
    pieces: LocalResource<Vec<PieceEleve>>,
) -> impl IntoView {
    let id = d.id;
    let ouvert = d.leve_le.is_none();
    let piece = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{libelle_objet_desaccord(&d.objet)}</strong>
                <span class="texte-attenue">
                    {format!(" · {} · déclaré le {}", libelle_source_desaccord(&d.source), d.declare_le.format("%d/%m/%Y"))}
                </span>
                {d.leve_le.map(|l| view! {
                    <p class="texte-attenue">{format!("Levé le {} : {}", l.format("%d/%m/%Y"), d.leve_motif.clone().unwrap_or_default())}</p>
                })}
            </div>
            <Badge libelle=if ouvert { "Ouvert" } else { "Levé" } ton=if ouvert { TonEtat::Mal } else { TonEtat::Ok }/>
            {ouvert.then(|| view! {
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    match composer_levee(&piece.get_untracked(), &motif.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok((p, m)) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client()
                                    .frm_lever_desaccord(id, &LeverDesaccordBody { piece_document_id: p, motif: m })
                                    .await?;
                                Ok("Désaccord levé.".to_string())
                            });
                        }
                    }
                }>
                    {move || {
                        let mut options = vec![(String::new(), "Choisir une pièce".to_string())];
                        options.extend(pieces.get().unwrap_or_default().into_iter().map(|p| (p.id.to_string(), p.titre)));
                        let vide = options.len() == 1;
                        view! {
                            <Selection id=format!("des-piece-{id}") libelle="Pièce du dossier qui justifie la levée" valeur=piece options=options/>
                            {vide.then(|| view! { <p class="texte-attenue">"Aucune pièce au dossier : déposez-la d'abord dans le dossier de l'élève."</p> })}
                        }
                    }}
                    <ChampTexte id=format!("des-motif-{id}") libelle="Motif de la levée" valeur=motif requis=true/>
                    {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte soumettre=true en_cours=ecriture.en_cours>"Lever"</Bouton>
                </form>
            })}
        </li>
    }
}
