//! Protection, photo et coordonnées d'un élève.

use base64::Engine;
use ent_types::eleve_protection::{
    AjouterCoordonneeBody, DeposerPhotoBody, PoserConfidentialiteBody,
};
use ent_web_api::{adresse_contenu_photo, ApiError};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, Case, ChampTexte, EnTetePage, LienBouton, Niveau, Selection,
    Squelette, Variante, ZoneTexte,
};
use leptos::html::Input;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::{
    basculer_usage, date_facultative, jour, libelle_usages, MOTIFS_LEVEE, MOTIFS_PHOTO,
};
use crate::modules::cahier::fichiers::{lire_fichier_choisi, FichierChoisi, Lecture};
use crate::modules::eleves_gestion::modele::options;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn PageProtectionEleve() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Protection, photo et coordonnées"/>
        {move || match id.get() {
            Some(id) => view! { <Sections eleve=id/> }.into_any(),
            None => view! { <AccesRefuse message="Identifiant d'élève invalide."/> }.into_any(),
        }}
    }
}

#[component]
fn Sections(eleve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let a = move |action: &'static str| Signal::derive(move || moteur.get().a(action));
    let confidentiel = a("eleves.confidentiel.gerer");
    let photo = a("eleves.photo.gerer");
    let coordonnees = a("eleves.identite.modifier");
    let exporter = a("eleves.exporter");
    view! {
        <EnTetePage
            surtitre="Élève".to_string()
            titre="Protection, photo et coordonnées".to_string()
            sous_titre="Chaque geste est enregistré au journal.".to_string()
        >
            <LienBouton href=format!("{}/{eleve}", navigation::ELEVES) variante=Variante::Secondaire>
                "Retour à la fiche"
            </LienBouton>
        </EnTetePage>
        {move || confidentiel.get().then(|| view! { <Confidentialite eleve=eleve/> })}
        {move || photo.get().then(|| view! { <Photos eleve=eleve/> })}
        {move || coordonnees.get().then(|| view! { <Coordonnees eleve=eleve/> })}
        {move || exporter.get().then(|| view! { <Reversibilite eleve=eleve/> })}
    }
}

#[component]
fn Confidentialite(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let mesures = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().mesures_confidentialite(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let adresse = RwSignal::new(false);
    let trombinoscope = RwSignal::new(false);
    let alerte = RwSignal::new(false);
    let levee = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_vigueur = Signal::derive(move || {
        mesures
            .get()
            .and_then(Result::ok)
            .is_some_and(|l| l.iter().any(|m| m.leve_le.is_none()))
    });
    let poser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let texte = motif.get_untracked().trim().to_string();
        if texte.is_empty() {
            return erreur.set(Some("Indiquez le motif.".into()));
        }
        let (debut, fin) = match (
            date_facultative(&du.get_untracked()),
            date_facultative(&au.get_untracked()),
        ) {
            (Ok(d), Ok(f)) => (d, f),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        let mut demandees = Vec::new();
        for (coche, code) in [
            (adresse, "adresse_protegee"),
            (trombinoscope, "hors_trombinoscope_exporte"),
            (alerte, "alerte_consultation"),
        ] {
            if coche.get_untracked() {
                demandees.push(code.to_string());
            }
        }
        let body = PoserConfidentialiteBody {
            motif: texte,
            mesures: demandees,
            du: debut,
            au: fin,
        };
        let remplacer = en_vigueur.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .poser_confidentialite(eleve, &body, remplacer)
                .await?;
            motif.set(String::new());
            Ok("Mesure de confidentialité enregistrée.".to_string())
        });
    };
    let lever = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let code = levee.get_untracked();
        if code.is_empty() {
            return erreur.set(Some("Choisissez le motif de la levée.".into()));
        }
        ecriture.lancer(async move {
            session::client()
                .lever_confidentialite(eleve, &code)
                .await?;
            Ok("Mesure levée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="pr-conf">
            <h2 id="pr-conf">"Élève protégé"</h2>
            <p class="texte-attenue">
                "Un élève protégé disparaît de l'annuaire et des listes pour qui n'a pas de lien direct avec lui, et sa photo est masquée."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match mesures.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des mesures…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mesures.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune mesure pour cet élève."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|m| {
                            let periode = match m.au {
                                Some(f) => format!("du {} au {}", jour(m.du), jour(f)),
                                None => format!("depuis le {}", jour(m.du)),
                            };
                            let etat = if m.leve_le.is_some() { "levée" } else { "en vigueur" };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{etat} · {periode}")}</span>
                                        {m.motif.map(|t| view! { <span class="ui-liste__detail">{t}</span> })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=poser novalidate>
                <ZoneTexte id="pr-motif" libelle="Motif (visible de la direction seulement)" valeur=motif requis=true/>
                <ChampTexte id="pr-du" libelle="À partir du (vide : aujourd'hui)" valeur=du genre="date"/>
                <ChampTexte id="pr-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
                <Case id="pr-adresse" libelle="Protéger aussi l'adresse" coche=adresse/>
                <Case id="pr-trombi" libelle="Exclure des trombinoscopes exportés" coche=trombinoscope/>
                <Case id="pr-alerte" libelle="Alerter à chaque consultation" coche=alerte/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    {move || if en_vigueur.get() { "Remplacer la mesure" } else { "Protéger cet élève" }}
                </Bouton>
            </form>
            {move || en_vigueur.get().then(|| view! {
                <form class="pile" on:submit=lever novalidate>
                    <Selection id="pr-levee" libelle="Motif de la levée" valeur=levee options=options("Choisir…", &MOTIFS_LEVEE)/>
                    <Bouton variante=Variante::Danger soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                        "Lever la mesure"
                    </Bouton>
                </form>
            })}
        </section>
    }
}

#[component]
fn Photos(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let photos = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().photos_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let champ = NodeRef::<Input>::new();
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => fichier.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    input.set_value("");
                    erreur.set(Some(m));
                }
            }
        });
    };
    let deposer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fichier.get_untracked() else {
            return erreur.set(Some("Choisissez une image.".into()));
        };
        let body = DeposerPhotoBody {
            mime_type: f.mime.clone(),
            contenu_base64: base64::engine::general_purpose::STANDARD.encode(&f.octets),
            prise_le: None,
            valider_aussitot: true,
            photographe: false,
        };
        let input = champ.get_untracked();
        ecriture.lancer(async move {
            session::client().deposer_photo_eleve(eleve, &body).await?;
            fichier.set(None);
            if let Some(i) = input {
                i.set_value("");
            }
            Ok("Photo enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="pr-photo">
            <h2 id="pr-photo">"Photo"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="ph-motif" libelle="Motif (pour refuser ou retirer)" valeur=motif options=options("Choisir…", &MOTIFS_PHOTO)/>
            {move || match photos.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des photos…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| photos.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune photo déposée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            let proposee = p.statut == "proposee";
                            let visible = proposee || p.statut == "validee";
                            let libelle = format!(
                                "{} · déposée le {}",
                                match p.statut.as_str() {
                                    "proposee" => "À valider",
                                    "validee" => "Validée",
                                    "rejetee" => "Refusée",
                                    _ => "Retirée",
                                },
                                p.propose_le.format("%d/%m/%Y")
                            );
                            view! {
                                <li class="ui-liste__element">
                                    {visible.then(|| view! {
                                        <img class="fiche-photo__image" src=adresse_contenu_photo(id) alt="Photo de l'élève" width="96"/>
                                    })}
                                    <span class="ui-liste__titre">{libelle}</span>
                                    {proposee.then(|| view! {
                                        <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().valider_photo(id).await?;
                                            Ok("Photo validée.".to_string())
                                        }))>"Valider"</Bouton>
                                    })}
                                    {visible.then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            let code = motif.get_untracked();
                                            if code.is_empty() {
                                                return erreur.set(Some("Choisissez d'abord le motif.".into()));
                                            }
                                            ecriture.lancer(async move {
                                                session::client().ecarter_photo(id, proposee, &code).await?;
                                                Ok("Photo écartée.".to_string())
                                            });
                                        })>{if proposee { "Refuser" } else { "Retirer" }}</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=deposer novalidate>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="ph-fichier">"Nouvelle photo (JPEG, PNG ou WebP)"</label>
                    <input id="ph-fichier" class="ui-champ__controle" type="file" accept="image/jpeg,image/png,image/webp" node_ref=champ on:change=choisir/>
                </div>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Déposer la photo"</Bouton>
            </form>
            <div class="ui-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().regler_refus_photo(eleve, true).await?;
                    Ok("Refus de la photo enregistré.".to_string())
                }))>"Enregistrer un refus de photo"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().regler_refus_photo(eleve, false).await?;
                    Ok("Refus levé.".to_string())
                }))>"Lever le refus"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Coordonnees(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().coordonnees_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let type_ = RwSignal::new("mobile".to_string());
    let valeur = RwSignal::new(String::new());
    let notifications = RwSignal::new(true);
    let urgence = RwSignal::new(false);
    let code = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let v = valeur.get_untracked().trim().to_string();
        if v.is_empty() {
            return erreur.set(Some("Saisissez la coordonnée.".into()));
        }
        let mut usages = Vec::new();
        if notifications.get_untracked() {
            usages.push("notifications".to_string());
        }
        if urgence.get_untracked() {
            usages.push("urgence".to_string());
        }
        let body = AjouterCoordonneeBody {
            type_: type_.get_untracked(),
            valeur: v,
            usages,
        };
        ecriture.lancer(async move {
            session::client().ajouter_coordonnee(eleve, &body).await?;
            valeur.set(String::new());
            Ok("Coordonnée enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="pr-coord">
            <h2 id="pr-coord">"Coordonnées de l'élève"</h2>
            <p class="texte-attenue">
                "Propres à l'élève. Un envoi n'utilise que les coordonnées vérifiées : envoyez le code puis saisissez-le ci-dessous."
            </p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="co-code" libelle="Code reçu (pour vérifier)" valeur=code autocomplete="one-time-code"/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des coordonnées…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune coordonnée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            let proposee = c.statut == "proposee";
                            let active = c.statut == "active";
                            let verifiee = c.verifiee_le.is_some();
                            let etat = match c.statut.as_str() {
                                "proposee" => "proposée par la famille",
                                "active" if verifiee => "vérifiée",
                                "active" => "non vérifiée",
                                "refusee" => "refusée",
                                _ => "retirée",
                            };
                            let usages = StoredValue::new(c.usages.clone());
                            let mut bascules: Vec<(&'static str, String, String)> = Vec::new();
                            if active {
                                for (usage, nom) in [("notifications", "les notifications"), ("urgence", "l'urgence")] {
                                    let pris = c.usages.iter().any(|u| u == usage);
                                    // L'urgence exige une coordonnée vérifiée : pas de bouton qui échouerait.
                                    if !pris && usage == "urgence" && !verifiee {
                                        continue;
                                    }
                                    let texte = format!("{} pour {nom}", if pris { "Ne plus utiliser" } else { "Utiliser" });
                                    let lu = format!("{texte} : {}", c.valeur);
                                    bascules.push((usage, texte, lu));
                                }
                            }
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{c.valeur.clone()}</span>
                                        <span class="ui-liste__detail">{format!("{} · {etat} · {}", c.type_, libelle_usages(&c.usages))}</span>
                                    </div>
                                    {proposee.then(|| view! {
                                        <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().decider_coordonnee(id, true, None).await?;
                                            Ok("Proposition acceptée.".to_string())
                                        }))>"Accepter"</Bouton>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().decider_coordonnee(id, false, Some("non_conforme")).await?;
                                            Ok("Proposition refusée.".to_string())
                                        }))>"Refuser"</Bouton>
                                    })}
                                    {(active && !verifiee).then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().envoyer_code_coordonnee(id).await?;
                                            Ok("Code envoyé.".to_string())
                                        }))>"Envoyer le code"</Bouton>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            let saisi = code.get_untracked().trim().to_string();
                                            ecriture.lancer(async move {
                                                session::client().verifier_coordonnee(id, &saisi).await?;
                                                code.set(String::new());
                                                Ok("Coordonnée vérifiée.".to_string())
                                            });
                                        })>"Vérifier"</Bouton>
                                    })}
                                    {bascules.into_iter().map(|(usage, texte, lu)| view! {
                                        <Bouton variante=Variante::Secondaire libelle_accessible=lu
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_click=Callback::new(move |_| {
                                                let u = usages.with_value(|l| basculer_usage(l, usage));
                                                ecriture.lancer(async move {
                                                    session::client().modifier_usages_coordonnee(id, u).await?;
                                                    Ok("Usages de la coordonnée mis à jour.".to_string())
                                                });
                                            })>{texte}</Bouton>
                                    }).collect_view()}
                                    {active.then(|| view! {
                                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().retirer_coordonnee_eleve(id, "erreur_de_saisie").await?;
                                            Ok("Coordonnée retirée.".to_string())
                                        }))>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <form class="pile" on:submit=ajouter novalidate>
                <Selection id="co-type" libelle="Type" valeur=type_
                    options=vec![("mobile".to_string(), "Mobile".to_string()), ("email".to_string(), "E-mail".to_string())]/>
                <ChampTexte id="co-valeur" libelle="Numéro ou adresse" valeur=valeur autocomplete="off"/>
                <Case id="co-notif" libelle="Utiliser pour les notifications" coche=notifications/>
                <Case id="co-urgence" libelle="Utiliser en cas d'urgence" coche=urgence/>
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Ajouter"</Bouton>
            </form>
        </section>
    }
}

/// ITP-56 : dans quels exports cet élève figure (rien si l'on n'a pas le droit d'exporter).
#[component]
fn TracesExport(eleve: Uuid) -> impl IntoView {
    let l = LocalResource::new(move || async move { session::client().traces_eleve(eleve).await });
    view! {
        {move || l.get().and_then(Result::ok).map(|l| view! {
            <h3>"Exports qui contiennent cet élève"</h3>
            {if l.is_empty() {
                view! { <p class="texte-attenue">"Aucun."</p> }.into_any()
            } else {
                view! {
                    <ul>
                        {l.into_iter().map(|t| view! {
                            <li>{format!("{} : {}, par {}.", t.le.format("%d/%m/%Y"),
                                crate::modules::echanges_ecrans::libelle_export(&t.type_export),
                                t.par.unwrap_or_else(|| "compte supprimé".into()))}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        })}
    }
}

#[component]
fn Reversibilite(eleve: Uuid) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    view! {
        <section class="classe-section" aria-labelledby="pr-rev">
            <h2 id="pr-rev">"Export de réversibilité"</h2>
            <p class="texte-attenue">
                "Fichier structuré (JSON) : identité, identifiants, scolarité, coordonnées et responsables, dans la limite de vos droits. L'export est inscrit au journal."
            </p>
            <RetourEcriture ecriture=ecriture/>
            <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let octets = session::client()
                        .telecharger_export(&format!("/eleves/{eleve}/reversibilite.json"))
                        .await?;
                    enregistrer_telechargement(&format!("eleve-{eleve}.json"), "application/json", &octets)
                        .map_err(ApiError::Invalide)?;
                    Ok("Export téléchargé.".to_string())
                }))>"Télécharger"</Bouton>
            <TracesExport eleve=eleve/>
        </section>
    }
}
