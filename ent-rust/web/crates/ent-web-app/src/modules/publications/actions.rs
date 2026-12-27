//! Actions d'une ligne de publication : modifier, épingler, période d'affichage, corriger, historique, retirer.
//! Chaque action est une boîte repliable (`<details>`) à titre statique ; le serveur juge le droit, la portée et
//! l'état, l'écran contrôle la forme et traduit le refus.

use ent_types::publications::PublicationDto;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, Taille, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    correction, fin_affichage, fin_epingle, libelle_acte, libelle_type_correction, motif_valide,
    types_correction, verifier_texte,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

fn erreur_locale(e: RwSignal<Option<String>>) -> impl IntoView {
    move || {
        e.get()
            .map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })
    }
}

/// Retrait : le motif est obligatoire et reste au journal. Un brouillon s'« abandonne » (même route).
#[component]
pub fn RetraitPublication(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let brouillon = p.statut == "brouillon";
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let audience = RwSignal::new(false);
    let publiee = p.statut == "publiee";
    let retirer = Callback::new(move |_| match motif_valide(&motif.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(m) => {
            erreur.set(None);
            let erreur_audience = audience.get_untracked();
            ecriture.lancer(async move {
                if erreur_audience {
                    session::client()
                        .retirer_publication_erreur_audience(id, &m)
                        .await?;
                } else {
                    session::client().retirer_publication(id, &m).await?;
                }
                Ok(if brouillon {
                    "Brouillon abandonné : rien n'a été publié.".to_string()
                } else {
                    "Publication retirée : ce qui n'était pas encore parti est annulé.".to_string()
                })
            });
        }
    });
    let id_motif = format!("pub-motif-{id}");
    let titre_resume = if brouillon {
        format!("Abandonner « {} »", p.titre)
    } else {
        format!("Retirer « {} »", p.titre)
    };
    view! {
        <details>
            <summary>{titre_resume}</summary>
            <ChampTexte
                id=id_motif
                libelle="Motif (obligatoire, gardé au journal)"
                valeur=motif
                requis=true
            />
            {publiee.then(|| view! {
                <Case
                    id=format!("pub-retrait-audience-{id}")
                    libelle="Envoyée aux mauvaises personnes : n'avertir que l'auteur et la direction"
                    coche=audience
                />
            })}
            {erreur_locale(erreur)}
            <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours on_click=retirer>
                {if brouillon { "Abandonner le brouillon" } else { "Retirer la publication" }}
            </Bouton>
        </details>
    }
}

/// Modification du texte d'un brouillon ou d'une publication renvoyée (nouvelle version ; l'audience ne change pas).
#[component]
pub fn ModifierTexte(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let titre = RwSignal::new(p.titre.clone());
    let chapeau = RwSignal::new(p.chapeau.clone().unwrap_or_default());
    let corps = RwSignal::new(p.corps.clone());
    let erreur = RwSignal::new(None::<String>);
    let enregistrer = Callback::new(move |_| {
        match verifier_texte(
            &titre.get_untracked(),
            &chapeau.get_untracked(),
            &corps.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok((t, c, k)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .modifier_publication(id, &t, c.as_deref(), &k)
                        .await?;
                    Ok("Texte enregistré. Vérifiez les destinataires avant de publier ou de soumettre."
                        .to_string())
                });
            }
        }
    });
    let (id_t, id_c, id_k) = (
        format!("pub-mod-titre-{id}"),
        format!("pub-mod-chapeau-{id}"),
        format!("pub-mod-corps-{id}"),
    );
    view! {
        <details>
            <summary>"Modifier le texte"</summary>
            <ChampTexte id=id_t libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id=id_c libelle="Chapeau (facultatif)" valeur=chapeau/>
            <ZoneTexte id=id_k libelle="Texte" valeur=corps requis=true/>
            {erreur_locale(erreur)}
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=enregistrer>
                "Enregistrer le texte"
            </Bouton>
        </details>
    }
}

/// Épingle : en tête du fil jusqu'à la date choisie (30 jours au plus, deux épingles au plus par destinataire).
#[component]
pub fn Epingle(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let epinglee = p.epinglee_jusqu_au.is_some();
    let jour = RwSignal::new(
        p.epinglee_jusqu_au
            .map(|j| j.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let erreur = RwSignal::new(None::<String>);
    let poser = Callback::new(move |_| {
        let saisie = jour.get_untracked();
        if saisie.trim().is_empty() {
            erreur.set(Some("Choisissez le dernier jour de l'épingle.".into()));
            return;
        }
        match fin_epingle(&saisie, aujourdhui()) {
            Err(m) => erreur.set(Some(m)),
            Ok(fin) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().epingler_publication(id, fin).await?;
                    Ok("Publication épinglée en tête du fil.".to_string())
                });
            }
        }
    });
    let retirer = Callback::new(move |_| {
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().epingler_publication(id, None).await?;
            Ok("Épingle retirée.".to_string())
        });
    });
    view! {
        <details>
            <summary>{if epinglee { "Épingle" } else { "Épingler en tête du fil" }}</summary>
            <ChampTexte
                id=format!("pub-epingle-{id}")
                libelle="Épinglée jusqu'au (30 jours au plus)"
                valeur=jour
                genre="date"
            />
            {erreur_locale(erreur)}
            <div class="ra-actions">
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=poser>
                    "Épingler"
                </Bouton>
                {epinglee.then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=retirer>
                        "Retirer l'épingle"
                    </Bouton>
                })}
            </div>
        </details>
    }
}

/// Période d'affichage : passé le dernier jour, la publication sort du fil ; chacun la retrouve dans son historique.
#[component]
pub fn Affichage(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let jour = RwSignal::new(
        p.affichage_jusqu_au
            .map(|j| j.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let erreur = RwSignal::new(None::<String>);
    let regler = Callback::new(
        move |_| match fin_affichage(&jour.get_untracked(), aujourdhui()) {
            Err(m) => erreur.set(Some(m)),
            Ok(fin) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .regler_affichage_publication(id, fin)
                        .await?;
                    Ok(if fin.is_some() {
                        "Fin d'affichage enregistrée.".to_string()
                    } else {
                        "Affichage sans date de fin.".to_string()
                    })
                });
            }
        },
    );
    view! {
        <details>
            <summary>"Période d'affichage"</summary>
            <ChampTexte
                id=format!("pub-affichage-{id}")
                libelle="Affichée jusqu'au (vide : sans fin)"
                valeur=jour
                genre="date"
                aide="Ensuite, la publication sort du fil ; elle reste dans l'historique de chacun."
            />
            {erreur_locale(erreur)}
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=regler>
                "Enregistrer"
            </Bouton>
        </details>
    }
}

/// Correction après publication : nouvelle version avec motif, de forme (silencieuse) ou de fond (lecteurs prévenus).
#[component]
pub fn Corriger(p: PublicationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let titre = RwSignal::new(p.titre.clone());
    let chapeau = RwSignal::new(p.chapeau.clone().unwrap_or_default());
    let corps = RwSignal::new(p.corps.clone());
    let type_correction = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let original = StoredValue::new(p);
    let envoyer = Callback::new(move |_| {
        let resultat = original.with_value(|o| {
            correction(
                o,
                &titre.get_untracked(),
                &chapeau.get_untracked(),
                &corps.get_untracked(),
                &type_correction.get_untracked(),
                &motif.get_untracked(),
            )
        });
        match resultat {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                let fond = b.type_correction == "fond";
                ecriture.lancer(async move {
                    session::client().corriger_publication(id, &b).await?;
                    Ok(if fond {
                        "Correction de fond enregistrée : les lecteurs sont prévenus et relisent."
                            .to_string()
                    } else {
                        "Correction de forme enregistrée : personne n'est prévenu.".to_string()
                    })
                });
            }
        }
    });
    let mut options = vec![(String::new(), "— Choisir —".to_string())];
    options.extend(types_correction());
    view! {
        <details>
            <summary>"Corriger le texte publié"</summary>
            <p class="texte-attenue">
                "L'ancienne version reste lisible dans l'historique. Une correction de fond prévient les lecteurs par un avis neutre."
            </p>
            <ChampTexte id=format!("pub-corr-titre-{id}") libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id=format!("pub-corr-chapeau-{id}") libelle="Chapeau (facultatif)" valeur=chapeau/>
            <ZoneTexte id=format!("pub-corr-corps-{id}") libelle="Texte" valeur=corps requis=true/>
            <Selection
                id=format!("pub-corr-type-{id}")
                libelle="Nature de la correction"
                valeur=type_correction
                options=options
                requis=true
            />
            <ChampTexte
                id=format!("pub-corr-motif-{id}")
                libelle="Motif (obligatoire, gardé au journal)"
                valeur=motif
                requis=true
            />
            {erreur_locale(erreur)}
            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=envoyer>
                "Enregistrer la correction"
            </Bouton>
        </details>
    }
}

/// Historique : versions (l'ancienne reste lisible) et journal des actes ; chargé à la demande.
#[component]
pub fn Historique(id: Uuid) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <div>
            <Bouton
                variante=Variante::Secondaire
                taille=Taille::Compacte
                on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))
            >
                {move || if ouvert.get() { "Masquer l'historique" } else { "Historique" }}
            </Bouton>
            {move || ouvert.get().then(|| view! { <ContenuHistorique id=id/> })}
        </div>
    }
}

#[component]
fn ContenuHistorique(id: Uuid) -> impl IntoView {
    let h =
        LocalResource::new(
            move || async move { session::client().historique_publication(id).await },
        );
    view! {
        {move || match h.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de l'historique…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| h.refetch())/>
            }
            .into_any(),
            Some(Ok(h)) if h.versions.is_empty() && h.actes.is_empty() => view! {
                <EtatVide titre="Rien à afficher" message="Aucune version ni acte enregistré."/>
            }
            .into_any(),
            Some(Ok(h)) => view! {
                <h3 class="vs-section-titre">"Versions"</h3>
                <ol>
                    {h.versions.into_iter().map(|v| {
                        let nature = v.type_correction.as_deref().map(libelle_type_correction);
                        view! {
                            <li>
                                <strong>{format!("Version {}", v.numero)}</strong>
                                {v.courante.then(|| view! { <Badge libelle="En ligne" ton=TonEtat::Ok/> })}
                                <span class="texte-attenue">
                                    {format!(" — {}", date_heure_paris(v.cree_le))}
                                    {nature.map(|n| format!(" · {n}"))}
                                    {v.motif.clone().map(|m| format!(" : {m}"))}
                                </span>
                                <p><strong>{v.titre.clone()}</strong></p>
                                {v.chapeau.clone().map(|c| view! { <p>{c}</p> })}
                                <p class="texte-multiligne">{v.corps.clone()}</p>
                            </li>
                        }
                    }).collect_view()}
                </ol>
                <h3 class="vs-section-titre">"Journal"</h3>
                <ul>
                    {h.actes.into_iter().map(|a| view! {
                        <li>
                            {format!("{} — {}", date_heure_paris(a.le), libelle_acte(&a.acte))}
                            {a.motif.map(|m| format!(" : {m}"))}
                        </li>
                    }).collect_view()}
                </ul>
            }
            .into_any(),
        }}
    }
}
