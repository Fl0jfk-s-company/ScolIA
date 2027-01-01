//! STR-37 — importer des matières de la nomenclature nationale depuis un fichier de l'établissement
//! (export STS-web ou liste « code;libellé ») : aperçu, choix, puis création.

use base64::Engine as _;
use ent_types::structure_offre::{ImporterMatieresDto, RapportImportMatieresDto};
use ent_web_ui::{Alerte, Bouton, Niveau, Variante};
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::modules::absences_personnels::fichiers::{lire_piece_choisie, Lecture};
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;

#[component]
pub(super) fn Nationale(ecriture: Ecriture) -> impl IntoView {
    let fichier = NodeRef::<html::Input>::new();
    let apercu = RwSignal::new(None::<(String, RapportImportMatieresDto)>);
    let retenus = RwSignal::new(Vec::<String>::new());
    let erreur = RwSignal::new(None::<String>);
    let lire = Callback::new(move |_| {
        let Some(input) = fichier.get_untracked() else {
            return;
        };
        erreur.set(None);
        apercu.set(None);
        spawn_local(async move {
            let contenu = match lire_piece_choisie(&input).await {
                Lecture::Fichier(p) => base64::engine::general_purpose::STANDARD.encode(p.octets),
                Lecture::Aucun => {
                    erreur.try_set(Some("Choisissez d'abord le fichier.".to_string()));
                    return;
                }
                Lecture::Refuse(m) => {
                    erreur.try_set(Some(m));
                    return;
                }
            };
            let demande = ImporterMatieresDto {
                contenu_base64: contenu.clone(),
                codes: None,
                apercu: true,
            };
            match session::client().importer_matieres(&demande).await {
                Ok(r) => {
                    retenus.try_set(nouvelles(&r));
                    apercu.try_set(Some((contenu, r)));
                }
                Err(e) => {
                    erreur.try_set(Some(message_echec(e)));
                }
            }
        });
    });
    let confirmer = Callback::new(move |_| {
        let Some((contenu, _)) = apercu.get_untracked() else {
            return;
        };
        let codes = retenus.get_untracked();
        ecriture.lancer(async move {
            let r = session::client()
                .importer_matieres(&ImporterMatieresDto {
                    contenu_base64: contenu,
                    codes: Some(codes),
                    apercu: false,
                })
                .await?;
            apercu.try_set(None);
            Ok(format!("{} matière(s) créée(s).", r.creees))
        });
    });
    view! {
        <details class="stl-ajout">
            <summary>"Importer des matières de la nomenclature nationale"</summary>
            <p class="texte-attenue">"Choisissez l'export STS-web de l'établissement, ou un fichier texte « code;libellé » (une matière par ligne)."</p>
            <input type="file" accept=".xml,.csv,.txt" aria-label="Fichier de nomenclature" node_ref=fichier/>
            <Bouton variante=Variante::Secondaire on_click=lire>"Voir les matières du fichier"</Bouton>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || apercu.get().map(|(_, r)| {
                let neuves = nouvelles(&r).len();
                let deja = r.lignes.len() - neuves;
                view! {
                    <p>{format!("{neuves} nouvelle(s) matière(s), {deja} écartée(s).")}</p>
                    <ul>
                        {r.lignes.into_iter().map(|l| {
                            let texte = format!("{} — {}", l.code, l.libelle);
                            match l.ecartee {
                                Some(m) => view! { <li class="texte-attenue">{format!("{texte} ({m})")}</li> }.into_any(),
                                None => {
                                    let (code, coche) = (l.code.clone(), l.code);
                                    view! {
                                        <li><label class="ra-case">
                                            <input type="checkbox"
                                                prop:checked=move || retenus.with(|s| s.contains(&coche))
                                                on:change=move |_| retenus.update(|s| match s.iter().position(|x| *x == code) {
                                                    Some(i) => { s.remove(i); }
                                                    None => s.push(code.clone()),
                                                })/>
                                            {texte}
                                        </label></li>
                                    }.into_any()
                                }
                            }
                        }).collect_view()}
                    </ul>
                    {(neuves > 0).then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=confirmer>"Créer les matières cochées"</Bouton>
                    })}
                }
            })}
        </details>
    }
}

/// Codes que le serveur créerait.
fn nouvelles(r: &RapportImportMatieresDto) -> Vec<String> {
    r.lignes
        .iter()
        .filter(|l| l.ecartee.is_none())
        .map(|l| l.code.clone())
        .collect()
}
