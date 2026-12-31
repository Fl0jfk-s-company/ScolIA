//! Images (droit à l'image), signalements, traductions relues et courriers d'une publication (AN5, AN7).
//! Le serveur juge à chaque affichage si une image peut être montrée ; l'écran n'en décide rien.

use base64::Engine;
use ent_web_api::{adresse_image_publication, lien_courriers_publication, FiltreListeEleves};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Taille, Variante, ZoneTexte};
use leptos::html::Input;
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::cahier::fichiers::{lire_fichier_choisi, FichierChoisi, Lecture};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "visible" => "Affichée",
        "masquee" => "Masquée à la suite d'un signalement",
        _ => "Non affichée : il manque un accord d'image",
    }
}

/// Côté auteur : images (ajout tant que la publication est un brouillon), langues et courriers.
#[component]
pub fn MediasAuteur(id: Uuid, modifiable: bool, courriers: bool) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <div>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                "Images, langues et papier"
            </Bouton>
            {move || ouvert.get().then(|| view! {
                <ImagesAuteur id=id modifiable=modifiable/>
                <LanguesAuteur id=id/>
                {courriers.then(|| view! {
                    <p>
                        <a href=lien_courriers_publication(id) rel="external">
                            "Courriers pour les familles sans accès en ligne (PDF)"
                        </a>
                        " · "
                        <a href=ent_web_api::adresse_affiche_publication(id) rel="external">
                            "Affiche à imprimer avec code à flasher (PDF, A4 ou A3)"
                        </a>
                    </p>
                })}
            })}
        </div>
    }
}

#[component]
fn ImagesAuteur(id: Uuid, modifiable: bool) -> impl IntoView {
    let images =
        LocalResource::new(move || async move { session::client().images_publication(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| images.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match images.get() {
            Some(Ok(l)) => view! {
                <ul>
                    {l.into_iter().map(|i| {
                        let image = i.id;
                        view! {
                            <li>
                                {(i.etat == "visible").then(|| view! {
                                    <img src=adresse_image_publication(id, image) alt=i.texte_alternatif.clone() width="240"/>
                                })}
                                <p class="texte-attenue">{format!("{} — {}", i.texte_alternatif, libelle_etat(&i.etat))}</p>
                                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().supprimer_image_publication(id, image).await?;
                                            Ok("Image supprimée.".to_string())
                                        });
                                    })>
                                    "Supprimer l'image"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
            _ => ().into_any(),
        }}
        {modifiable.then(|| view! { <AjoutImage id=id ecriture=ecriture/> })}
    }
}

#[component]
fn AjoutImage(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let alt = RwSignal::new(String::new());
    let aucune = RwSignal::new(false);
    let production = RwSignal::new(false);
    let classe = RwSignal::new(String::new());
    let choisis = RwSignal::new(Vec::<(Uuid, String)>::new());
    let erreur = RwSignal::new(None::<String>);
    let champ: NodeRef<Input> = NodeRef::new();
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let eleves = LocalResource::new(move || {
        let c = classe.get();
        async move {
            if c.is_empty() {
                return Vec::new();
            }
            let f = FiltreListeEleves {
                classe: c,
                statut: "actif".into(),
                limite: 100,
                ..Default::default()
            };
            session::client()
                .eleves_liste(&f)
                .await
                .map(|l| l.eleves)
                .unwrap_or_default()
        }
    });
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Aucun => fichier.set(None),
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let envoyer = Callback::new(move |_| {
        let Some(f) = fichier.get_untracked() else {
            erreur.set(Some("Choisissez une image (JPEG, PNG ou WebP).".into()));
            return;
        };
        let texte = alt.get_untracked();
        let sans = aucune.get_untracked();
        let de_production = production.get_untracked();
        let choix: Vec<Uuid> = choisis.get_untracked().iter().map(|(i, _)| *i).collect();
        let ids: Vec<Uuid> = if sans { Vec::new() } else { choix.clone() };
        if de_production && choix.is_empty() {
            erreur.set(Some("Cochez les élèves auteurs de la production.".into()));
            return;
        }
        if texte.trim().chars().count() < 3 {
            erreur.set(Some("Décrivez l'image (texte alternatif).".into()));
            return;
        }
        if !sans && ids.is_empty() {
            erreur.set(Some(
                "Indiquez les élèves reconnaissables, ou attestez qu'aucune personne ne l'est."
                    .into(),
            ));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            let contenu = base64::engine::general_purpose::STANDARD.encode(&f.octets);
            let i = session::client()
                .ajouter_image_publication(id, &f.mime, &contenu, &texte, sans, &ids)
                .await?;
            if de_production {
                session::client()
                    .declarer_auteurs_image(id, i.id, &choix)
                    .await?;
            }
            choisis.set(Vec::new());
            Ok(format!("Image ajoutée. {}.", libelle_etat(&i.etat)))
        });
    });
    let id_fichier = format!("pub-image-{id}");
    view! {
        <fieldset>
            <legend>"Ajouter une image"</legend>
            <label for=id_fichier.clone()>"Fichier (JPEG, PNG ou WebP)"</label>
            <input id=id_fichier class="ui-champ__controle" type="file" accept="image/jpeg,image/png,image/webp" node_ref=champ on:change=choisir/>
            <ChampTexte id=format!("pub-image-alt-{id}") libelle="Texte alternatif (ce que montre l'image)" valeur=alt requis=true/>
            <Case id=format!("pub-image-aucune-{id}") libelle="J'atteste qu'aucune personne n'est reconnaissable" coche=aucune/>
            <Case id=format!("pub-image-production-{id}") libelle="L'image montre un travail d'élèves : cocher ses auteurs (accord de publication requis)" coche=production/>
            {move || (!aucune.get() || production.get()).then(|| {
                let mut options = vec![(String::new(), "— Choisir une classe —".to_string())];
                if let Some(Ok(l)) = classes.get() {
                    options.extend(l.into_iter().map(|c| (c.libelle.clone(), c.libelle)));
                }
                view! {
                    <p>"Élèves reconnaissables sur l'image, ou auteurs de la production"</p>
                    <Selection id=format!("pub-image-classe-{id}") libelle="Classe" valeur=classe options=options/>
                    <ul>
                        {move || eleves.get().unwrap_or_default().into_iter().map(|e| {
                            let eleve = e.id;
                            let nom = format!("{} {}", e.prenom, e.nom);
                            let pour_liste = nom.clone();
                            view! {
                                <li>
                                    <label>
                                        <input type="checkbox"
                                            prop:checked=move || choisis.with(|c| c.iter().any(|(i, _)| *i == eleve))
                                            on:change=move |_| {
                                                let nom = pour_liste.clone();
                                                choisis.update(|c| {
                                                    if let Some(p) = c.iter().position(|(i, _)| *i == eleve) {
                                                        c.remove(p);
                                                    } else {
                                                        c.push((eleve, nom));
                                                    }
                                                });
                                            }/>
                                        {nom}
                                    </label>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <p class="texte-attenue" role="status">
                        {move || choisis.with(|c| format!(
                            "Déclarés : {}",
                            c.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>().join(", ")
                        ))}
                    </p>
                }
            })}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=envoyer>
                "Ajouter l'image"
            </Bouton>
        </fieldset>
    }
}

#[component]
fn LanguesAuteur(id: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().traductions_publication(id).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let langue = RwSignal::new(String::new());
    let falc = RwSignal::new(false);
    let titre = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    let saisir = Callback::new(move |_| {
        let (l, f, t, c) = (
            langue.get_untracked(),
            falc.get_untracked(),
            titre.get_untracked(),
            corps.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .saisir_traduction_publication(id, &l, f, &t, &c)
                .await?;
            Ok(
                "Enregistrée. Elle reste invisible des destinataires tant qu'elle n'est pas relue."
                    .to_string(),
            )
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            Some(Ok(l)) => view! {
                <ul>
                    {l.into_iter().map(|t| {
                        let traduction = t.id;
                        let nom = format!("{}{}", t.langue, if t.falc { " (version simple)" } else { "" });
                        view! {
                            <li>
                                <details>
                                    <summary>{format!("{nom} — {}", if t.relue { "relue" } else { "à relire" })}</summary>
                                    <p><strong>{t.titre.clone()}</strong></p>
                                    <p class="texte-multiligne">{t.corps.clone()}</p>
                                </details>
                                {(!t.relue).then(|| view! {
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().relire_traduction_publication(id, traduction).await?;
                                                Ok("Relecture attestée.".to_string())
                                            });
                                        })>
                                        "J'ai relu : la rendre lisible"
                                    </Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
            _ => ().into_any(),
        }}
        <details>
            <summary>"Ajouter une traduction ou une version simple"</summary>
            <ChampTexte id=format!("pub-trad-langue-{id}") libelle="Langue (fr, en, ar, tr…)" valeur=langue requis=true/>
            <Case id=format!("pub-trad-falc-{id}") libelle="Version simple (facile à lire)" coche=falc/>
            <ChampTexte id=format!("pub-trad-titre-{id}") libelle="Titre" valeur=titre requis=true/>
            <ZoneTexte id=format!("pub-trad-corps-{id}") libelle="Texte" valeur=corps requis=true/>
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=saisir>
                "Enregistrer"
            </Bouton>
        </details>
    }
}

/// Côté destinataire : images autorisées (avec signalement) et traductions relues, chargées à la demande.
#[component]
pub fn MediasFil(id: Uuid) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            "Images et autres langues"
        </Bouton>
        {move || ouvert.get().then(|| view! { <ContenuFil id=id/> })}
    }
}

#[component]
fn ContenuFil(id: Uuid) -> impl IntoView {
    let images =
        LocalResource::new(move || async move { session::client().images_publication(id).await });
    let traductions =
        LocalResource::new(
            move || async move { session::client().traductions_publication(id).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| images.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match images.get() {
            Some(Ok(l)) => l.into_iter().map(|i| {
                let image = i.id;
                view! {
                    <figure>
                        <img src=adresse_image_publication(id, image) alt=i.texte_alternatif.clone() width="480"/>
                        {[("mon_enfant_y_est", "Mon enfant y est"), ("je_suis_dessus", "Je suis dessus"), ("erreur", "Signaler une erreur")]
                            .into_iter()
                            .map(|(motif, libelle)| view! {
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().signaler_image_publication(id, image, motif).await?;
                                            Ok("Signalement transmis à l'établissement.".to_string())
                                        });
                                    })>
                                    {libelle}
                                </Bouton>
                            })
                            .collect_view()}
                    </figure>
                }
            }).collect_view().into_any(),
            _ => ().into_any(),
        }}
        {move || match traductions.get() {
            Some(Ok(l)) => l.into_iter().filter(|t| t.relue).map(|t| view! {
                <details>
                    <summary>{format!("{}{}", t.langue, if t.falc { " — version simple" } else { "" })}</summary>
                    <p><strong>{t.titre.clone()}</strong></p>
                    {t.chapeau.clone().map(|c| view! { <p>{c}</p> })}
                    <p class="texte-multiligne" lang=t.langue.clone()>{t.corps.clone()}</p>
                </details>
            }).collect_view().into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Signalements d'images à examiner (direction) ; la section reste absente pour les autres.
#[component]
pub fn SectionSignalements() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().signalements_images().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="pub-signalements">
                    <h2 id="pub-signalements" class="vs-section-titre">{format!("Images signalées ({})", l.len())}</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|s| {
                            let sid = s.id;
                            let detail = format!(
                                "{}{}{}",
                                s.motif_code.replace('_', " "),
                                if s.masque_image { " · image masquée" } else { "" },
                                s.commentaire.map(|c| format!(" · {c}")).unwrap_or_default()
                            );
                            view! {
                                <li class="jvs-ligne">
                                    <div><strong>{s.titre}</strong><span class="texte-attenue">{format!(" — {detail}")}</span></div>
                                    {[(false, "Retirer l'image"), (true, "Maintenir l'image")].into_iter().map(|(maintenir, libelle)| view! {
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().traiter_signalement_image(sid, maintenir).await?;
                                                    Ok("Décision enregistrée.".to_string())
                                                });
                                            })>
                                            {libelle}
                                        </Bouton>
                                    }).collect_view()}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
