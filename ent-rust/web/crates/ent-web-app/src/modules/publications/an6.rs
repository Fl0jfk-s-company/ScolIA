//! Lots AN2b et AN6 côté web : accord de l'auteur, modification par le valideur, délégation de validation, budget
//! d'attention, lettre d'information, résumé hebdomadaire. Le serveur juge les droits : une section refusée reste
//! absente sans bruit. La lettre n'est qu'un brouillon : elle part par l'aperçu et la confirmation habituels.

use ent_types::publications::{
    AssemblerLettreBody, CritereAudienceDto, NouvelleDelegationBody, PublicationDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Taille, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::apercu::SignalApercu;
use super::modele::publics_ouverts;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn AccordsAttendus(ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().accords_publications().await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="pub-accords">
                    <h2 id="pub-accords" class="vs-section-titre">"Modifiées par le valideur : votre accord"</h2>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|p| {
                            let (id, version) = (p.id, p.version);
                            view! {
                                <li class="jvs-ligne">
                                    <article>
                                        <h3>{p.titre.clone()}</h3>
                                        {p.renvoi_commentaire.clone().map(|c| view! { <p class="texte-attenue">{c}</p> })}
                                        {p.chapeau.clone().map(|c| view! { <p><strong>{c}</strong></p> })}
                                        <p class="texte-multiligne">{p.corps.clone()}</p>
                                    </article>
                                    <Bouton
                                        variante=Variante::Primaire
                                        taille=Taille::Compacte
                                        en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Accepter la version de « {} »", p.titre)
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().accepter_modification_publication(id, version).await?;
                                                liste.refetch();
                                                Ok("Version acceptée : publiez-la ou programmez-la depuis la liste.".to_string())
                                            });
                                        })
                                    >
                                        "J'accepte cette version"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn ModifierEtRenvoyer(
    p: PublicationDto,
    signal: SignalApercu,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = p.id;
    let titre = RwSignal::new(p.titre.clone());
    let chapeau = RwSignal::new(p.chapeau.clone().unwrap_or_default());
    let texte = RwSignal::new(p.corps.clone());
    let commentaire = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let (t, c, k, m) = (
            titre.get_untracked(),
            chapeau.get_untracked(),
            texte.get_untracked(),
            commentaire.get_untracked(),
        );
        ecriture.lancer(async move {
            let c = (!c.trim().is_empty()).then_some(c);
            session::client()
                .modifier_et_renvoyer_publication(id, &t, c.as_deref(), &k, &m)
                .await?;
            signal.set(None);
            Ok("Votre version est renvoyée à l'auteur pour accord.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Modifier moi-même et demander l'accord de l'auteur"</summary>
            <ChampTexte id="pub-val-titre" libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id="pub-val-chapeau" libelle="Chapeau (facultatif)" valeur=chapeau/>
            <ZoneTexte id="pub-val-texte" libelle="Texte" valeur=texte requis=true/>
            <ChampTexte id="pub-val-motif" libelle="Ce que vous avez changé" valeur=commentaire requis=true/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer>
                "Renvoyer ma version"
            </Bouton>
        </details>
    }
}

#[component]
pub fn Budget(id: Uuid) -> impl IntoView {
    let b =
        LocalResource::new(move || async move { session::client().budget_publication(id).await });
    view! {
        {move || match b.get() {
            Some(Ok(b)) if b.nb_au_dela > 0 => view! {
                <p class="texte-attenue" role="status">
                    {format!(
                        "{} destinataire(s) sur {} ont déjà reçu {} avis cette semaine : sans la marque « importante », cette publication n'enverra pas d'avis pour eux (elle figurera dans leur fil et leur résumé).",
                        b.nb_au_dela, b.nb_destinataires, b.seuil
                    )}
                </p>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn PreferenceResume(ecriture: Ecriture) -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().mon_resume_publications().await });
    view! {
        {move || match etat.get() {
            Some(Ok(r)) => {
                let recevoir = r.recevoir;
                view! {
                    <p class="texte-attenue">
                        {if recevoir {
                            "Vous recevez chaque semaine le résumé des informations non lues."
                        } else {
                            "Résumé hebdomadaire désactivé (les informations dues restent signalées)."
                        }}
                        " "
                        <Bouton
                            variante=Variante::Secondaire
                            taille=Taille::Compacte
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().definir_resume_publications(!recevoir).await?;
                                    etat.refetch();
                                    Ok("Choix enregistré.".to_string())
                                });
                            })
                        >
                            {if recevoir { "Ne plus le recevoir" } else { "Le recevoir" }}
                        </Bouton>
                    </p>
                }
                .into_any()
            }
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn Lettre(
    ecriture: Ecriture,
    classes: LocalResource<Result<Vec<ent_web_api::ClasseApi>, ent_web_api::ApiError>>,
) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let editorial = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(aujourdhui().to_string());
    let public_vise = RwSignal::new("responsables".to_string());
    let classe = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    // Publications choisies une à une ; aucune cochée : toutes celles de tout l'établissement.
    let choisies = RwSignal::new(Vec::<Uuid>::new());
    let candidats = LocalResource::new(move || {
        let dates = (
            du.get().parse::<chrono::NaiveDate>(),
            au.get().parse::<chrono::NaiveDate>(),
        );
        async move {
            match dates {
                (Ok(d), Ok(a)) => session::client()
                    .candidats_lettre(d, a)
                    .await
                    .unwrap_or_default(),
                _ => Vec::new(),
            }
        }
    });
    let assembler = Callback::new(move |_| {
        let dates = (
            du.get_untracked().parse::<chrono::NaiveDate>(),
            au.get_untracked().parse::<chrono::NaiveDate>(),
        );
        let (Ok(d), Ok(a)) = dates else {
            erreur.set(Some("Choisissez le début et la fin de la période.".into()));
            return;
        };
        erreur.set(None);
        let critere = match classe.get_untracked().parse::<Uuid>() {
            Ok(c) => CritereAudienceDto {
                sens: "inclure".into(),
                type_: "classe".into(),
                cible_id: Some(c),
            },
            Err(_) => CritereAudienceDto {
                sens: "inclure".into(),
                type_: "etablissement".into(),
                cible_id: None,
            },
        };
        let e = editorial.get_untracked();
        let body = AssemblerLettreBody {
            titre: titre.get_untracked(),
            editorial: (!e.trim().is_empty()).then_some(e),
            du: d,
            au: a,
            publications: choisies.get_untracked(),
            public_vise: public_vise.get_untracked(),
            criteres: vec![critere],
        };
        ecriture.lancer(async move {
            session::client().assembler_lettre(&body).await?;
            Ok(
                "Brouillon de lettre créé : relisez-le dans « Mes publications » avant de publier."
                    .to_string(),
            )
        });
    });
    view! {
        <details class="ra-section">
            <summary>"Lettre d'information : assembler les publications d'une période"</summary>
            <p class="texte-attenue">"Sans rien cocher, reprend les publications adressées à tout l'établissement pendant la période."</p>
            <ChampTexte id="pub-lettre-titre" libelle="Titre de la lettre" valeur=titre requis=true/>
            <ZoneTexte id="pub-lettre-edito" libelle="Éditorial (facultatif)" valeur=editorial/>
            <ChampTexte id="pub-lettre-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="pub-lettre-au" libelle="Au" valeur=au genre="date"/>
            {move || candidats.get().filter(|l| !l.is_empty()).map(|l| view! {
                <fieldset>
                    <legend>"Choisir les publications (facultatif)"</legend>
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <label class="ui-case">
                                <input
                                    type="checkbox"
                                    prop:checked=move || choisies.get().contains(&id)
                                    on:change=move |_| choisies.update(|v| {
                                        match v.iter().position(|x| *x == id) {
                                            Some(i) => {
                                                v.remove(i);
                                            }
                                            None => v.push(id),
                                        }
                                    })
                                />
                                " "
                                {c.titre}
                            </label>
                        }
                    }).collect_view()}
                </fieldset>
            })}
            <Selection
                id="pub-lettre-public"
                libelle="Qui la reçoit"
                valeur=public_vise
                options={publics_ouverts().into_iter().filter(|(v, _)| v != "personnels").collect::<Vec<_>>()}
            />
            {move || match classes.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Tout l'établissement".to_string())];
                    options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id="pub-lettre-classe" libelle="Destinataires" valeur=classe options=options/> }.into_any()
                }
                _ => ().into_any(),
            }}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=assembler>
                "Créer le brouillon"
            </Bouton>
        </details>
    }
}

/// Délégations de validation par rubrique (direction).
#[component]
pub fn Delegations(ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().delegations_validation().await });
    let rubrique = RwSignal::new("vie_scolaire".to_string());
    let personne = RwSignal::new(String::new());
    let debut = RwSignal::new(aujourdhui().to_string());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = Callback::new(move |_| {
        let saisie = (
            personne.get_untracked().parse::<Uuid>(),
            debut.get_untracked().parse::<chrono::NaiveDate>(),
            fin.get_untracked().parse::<chrono::NaiveDate>(),
        );
        let (Ok(user_id), Ok(d), Ok(f)) = saisie else {
            erreur.set(Some("Choisissez la personne et les deux dates.".into()));
            return;
        };
        erreur.set(None);
        let body = NouvelleDelegationBody {
            rubrique: rubrique.get_untracked().trim().to_string(),
            user_id,
            debut: d,
            fin: f,
        };
        ecriture.lancer(async move {
            session::client().deleguer_validation(&body).await?;
            donnees.refetch();
            Ok("Délégation enregistrée.".to_string())
        });
    });
    view! {
        {move || match donnees.get() {
            Some(Ok(d)) => {
                let mut options = vec![(String::new(), "— Choisir —".to_string())];
                options.extend(d.personnels.into_iter().map(|p| (p.user_id.to_string(), p.nom.unwrap_or_else(|| "Sans nom".into()))));
                view! {
                    <details class="ra-section">
                        <summary>"Déléguer la validation d'une rubrique"</summary>
                        <ul class="jvs-liste">
                            {d.delegations.into_iter().map(|x| {
                                let id = x.id;
                                view! {
                                    <li class="jvs-ligne">
                                        <span>{format!("{} : {} (du {} au {})", x.rubrique, x.nom.unwrap_or_default(), x.debut.format("%d/%m/%Y"), x.fin.format("%d/%m/%Y"))}</span>
                                        <Bouton
                                            variante=Variante::Secondaire
                                            taille=Taille::Compacte
                                            en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().revoquer_delegation_validation(id).await?;
                                                    donnees.refetch();
                                                    Ok("Délégation retirée.".to_string())
                                                });
                                            })
                                        >
                                            "Retirer"
                                        </Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <ChampTexte id="pub-deleg-rubrique" libelle="Code de la rubrique (ex. vie_scolaire)" valeur=rubrique requis=true/>
                        <Selection id="pub-deleg-personne" libelle="Personne" valeur=personne options=options/>
                        <ChampTexte id="pub-deleg-debut" libelle="Du" valeur=debut genre="date"/>
                        <ChampTexte id="pub-deleg-fin" libelle="Au" valeur=fin genre="date"/>
                        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ajouter>"Déléguer"</Bouton>
                    </details>
                }
                .into_any()
            }
            _ => ().into_any(),
        }}
    }
}
