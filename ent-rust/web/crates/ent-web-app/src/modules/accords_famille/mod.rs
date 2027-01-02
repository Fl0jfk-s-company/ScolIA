//! Autorisations à signer (socle 18), côté famille et élève : `/web/autorisations`. Dont l'autorisation annuelle de
//! sortie d'internat, sans laquelle aucune sortie ne peut être demandée.

pub mod coherence;
mod modele;
pub mod reglages;
pub mod suivi;

use ent_types::documents_signature::{SignerCodeDto, SignerPasskeyDto};
use ent_web_api::{
    lien_document_a_signer, AccordsDuSujet, ApiError, DemandeSignatureAccord, MonAccordFamille,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{choix_initial, decisions, etat, nom_langue, se_signe, traduction};

#[component]
pub fn PageAutorisationsFamille() -> impl IntoView {
    let liste: LocalResource<Result<Vec<AccordsDuSujet>, ApiError>> =
        LocalResource::new(|| async { session::client().mes_accords().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Autorisations à signer"/>
        <EnTetePage titre="Autorisations à signer".to_string()
            sous_titre="Votre réponse reste la vôtre : l'autre responsable ne la voit pas.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        <p><a href=format!("{}/renouvellement", crate::noyau::navigation::FORMULAIRES_FRM)>"Reprendre mes choix de l'an dernier"</a></p>
        <UsagesDeMesAccords/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des autorisations…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let sujets: Vec<_> = l.into_iter().filter(|s| !s.accords.is_empty()).collect();
                if sujets.is_empty() {
                    view! { <EtatVide titre="Aucune autorisation" message="L'établissement ne vous en demande aucune pour le moment."/> }.into_any()
                } else {
                    sujets.into_iter().map(|s| view! {
                        <section class="pile">
                            <h2 class="vs-section-titre">{if s.eleve_id.is_some() { s.prenom.clone() } else { "Pour moi".to_string() }}</h2>
                            {s.accords.into_iter().map(|a| view! { <CarteAccord eleve_id=s.eleve_id accord=a ecriture=ecriture/> }).collect_view()}
                        </section>
                    }).collect_view().into_any()
                }
            }
        }}
    }
}

/// « Où mes accords servent » (FRM-217) : rien n'est affiché tant qu'aucun usage n'est déclaré.
#[component]
fn UsagesDeMesAccords() -> impl IntoView {
    let usages = LocalResource::new(|| async { session::client().accords_mes_usages().await });
    view! {
        {move || usages.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="pile">
                <h2 class="vs-section-titre">"Où vos accords sont utilisés"</h2>
                <ul class="jvs-liste">
                    {l.into_iter().map(|u| view! {
                        <li class="jvs-ligne">
                            {format!(
                                "{} : {} ({}, {}), depuis le {}",
                                u.prenom, u.intitule, u.objet, u.usage,
                                u.depuis.format("%d/%m/%Y")
                            )}
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn CarteAccord(
    eleve_id: Option<Uuid>,
    accord: MonAccordFamille,
    ecriture: Ecriture,
) -> impl IntoView {
    let base = format!(
        "accord-{}-{}",
        eleve_id.map_or_else(|| "moi".to_string(), |e| e.simple().to_string()),
        accord.objet_code
    );
    let choix: Vec<RwSignal<String>> = accord
        .usages
        .iter()
        .map(|u| RwSignal::new(choix_initial(u.ma_decision, u.a_renouveler).to_string()))
        .collect();
    let ouvert = RwSignal::new(false);
    let manque = RwSignal::new(false);
    let lus = {
        let choix = choix.clone();
        move || choix.iter().map(|c| c.get_untracked()).collect::<Vec<_>>()
    };
    let a_envoyer = {
        let accord = accord.clone();
        let lus = lus.clone();
        move || decisions(&accord, &lus())
    };
    let verifier = {
        let a_envoyer = a_envoyer.clone();
        move |_| {
            let ok = a_envoyer().is_some();
            manque.set(!ok);
            ouvert.set(ok);
        }
    };
    // FRM-119 et FRM-282 : prévenir l'établissement sans changer la réponse.
    let code = accord.objet_code.clone();
    let signaler = move |nature: &'static str, fait: &'static str| {
        let code = code.clone();
        Callback::new(move |_| {
            let code = code.clone();
            ecriture.lancer(async move {
                session::client()
                    .accords_signaler(&code, eleve_id, nature)
                    .await?;
                Ok(fait.to_string())
            });
        })
    };
    let signature = se_signe(&accord);
    // La préparation n'a pas de rechargement : la carte doit garder la demande à l'écran.
    let preparation = Ecriture::nouveau(Callback::new(|_| {}));
    let demande = RwSignal::new(None::<DemandeSignatureAccord>);
    // Un choix changé périme le document préparé : la demande (et le code qui l'accompagne) disparaît.
    Effect::new({
        let choix = choix.clone();
        move |avant: Option<Vec<String>>| {
            let v: Vec<String> = choix.iter().map(|c| c.get()).collect();
            if avant.is_some_and(|a| a != v) {
                demande.set(None);
            }
            v
        }
    });
    let recapitulatif = {
        let libelles: Vec<String> = accord.usages.iter().map(|u| u.libelle.clone()).collect();
        let choix = choix.clone();
        move || {
            libelles
                .iter()
                .zip(&choix)
                .map(|(l, c)| {
                    let reponse = match c.get().as_str() {
                        "oui" => "j'autorise",
                        "non" => "je refuse",
                        _ => "sans réponse",
                    };
                    view! { <li>{format!("{l} : {reponse}")}</li> }
                })
                .collect_view()
        }
    };
    let enregistrer = {
        let code = accord.objet_code.clone();
        let lus = lus.clone();
        Callback::new(move |_| {
            let Some(usages) = a_envoyer() else {
                return;
            };
            if signature {
                let code = code.clone();
                let (lus, envoyes) = (lus.clone(), lus());
                preparation.lancer(async move {
                    let d = session::client()
                        .preparer_signature_accord(&code, eleve_id, &usages)
                        .await?;
                    let phrase = if d.enregistree {
                        ecriture.lancer(async { Ok("Votre refus est enregistré.".to_string()) });
                        "Votre refus est enregistré."
                    } else if lus() != envoyes {
                        "Vos choix ont changé : signez à nouveau."
                    } else {
                        demande.set(Some(d));
                        "Relisez le document puis signez-le."
                    };
                    Ok(phrase.to_string())
                });
                return;
            }
            let code = code.clone();
            ecriture.lancer(async move {
                session::client()
                    .decider_accord(&code, eleve_id, &usages)
                    .await?;
                Ok("Votre réponse est enregistrée.".to_string())
            });
        })
    };
    let statut = etat(&accord);
    let ton = if statut == "Répondu" {
        TonEtat::Ok
    } else {
        TonEtat::Avertissement
    };
    let champs = accord
        .usages
        .iter()
        .zip(choix)
        .enumerate()
        .map(|(i, (u, valeur))| {
            let options = vec![
                (String::new(), "Choisir…".to_string()),
                ("oui".to_string(), "J'autorise".to_string()),
                ("non".to_string(), "Je refuse".to_string()),
            ];
            view! { <Selection id=format!("{base}-{i}") libelle=u.libelle.clone() valeur=valeur options=options requis=true/> }
        })
        .collect_view();
    view! {
        <article class="pile carte">
            <h3>{accord.libelle.clone()}</h3>
            <p><Badge libelle=statut ton=ton/></p>
            <Texte accord=accord.clone() base=base.clone()/>
            {champs}
            {move || manque.get().then(|| view! { <p class="ui-champ__erreur" role="alert">"Répondez à chaque ligne."</p> })}
            <div class="abs-carte__actions">
                <Bouton on_click=Callback::new(verifier)>"Signer ma réponse"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=signaler("erreur", "Erreur signalée à l'établissement.")>"Signaler une erreur"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=signaler("refus", "L'établissement est prévenu de votre refus.")>"Faire respecter mon refus"</Bouton>
            </div>
            <RetourEcriture ecriture=preparation/>
            {move || demande.get().map(|d| view! {
                <p>"Réponses qui seront signées :"</p>
                <ul class="jvs-liste">{recapitulatif()}</ul>
                <Signature demande=d ecriture=ecriture/>
            })}
            <Confirmation ouvert=ouvert id=format!("{base}-confirmer") titre="Signer votre réponse ?"
                message="Elle est datée et conservée. Vous pourrez la changer ici."
                libelle_confirmer="Signer" libelle_annuler="Relire" on_confirmer=enregistrer/>
        </article>
    }
}

/// Le texte de l'accord : la traduction choisie, et le français, qui fait foi, toujours à portée.
#[component]
fn Texte(accord: MonAccordFamille, base: String) -> impl IntoView {
    let francais = accord.texte.clone();
    if francais.is_empty() {
        return ().into_any();
    }
    if accord.traductions.is_empty() {
        return view! { <p class="msg__corps">{francais}</p> }.into_any();
    }
    let langue = RwSignal::new(
        accord
            .langue_preferee
            .clone()
            .unwrap_or_else(|| "fr".to_string()),
    );
    let mut options = vec![("fr".to_string(), nom_langue("fr"))];
    options.extend(
        accord
            .traductions
            .iter()
            .map(|t| (t.langue.clone(), nom_langue(&t.langue))),
    );
    view! {
        <Selection id=format!("{base}-langue") libelle="Langue du texte" valeur=langue options=options/>
        {move || {
            let l = langue.get();
            match traduction(&accord, &l) {
                None => view! { <p class="msg__corps">{francais.clone()}</p> }.into_any(),
                Some(t) => view! {
                    <p class="ui-champ__aide">
                        "Traduction pour information ; le texte français et le document signé font foi."
                    </p>
                    <p class="msg__corps" lang=l.clone() dir="auto">{t.to_string()}</p>
                    <details>
                        <summary>"Texte français (il fait foi)"</summary>
                        <p class="msg__corps" lang="fr">{francais.clone()}</p>
                    </details>
                }.into_any(),
            }
        }}
    }
    .into_any()
}

/// Signature du document préparé : clé d'accès, ou code par SMS quand l'accord l'admet. La réponse n'est enregistrée
/// qu'une fois le document signé.
#[component]
fn Signature(demande: DemandeSignatureAccord, ecriture: Ecriture) -> impl IntoView {
    let (Some(demande_id), Some(signataire)) = (demande.demande_id, demande.signataire_id) else {
        return ().into_any();
    };
    let par_passkey = demande.modes.iter().any(|m| m == "passkey");
    let par_code = demande.modes.iter().any(|m| m == "code_sms");
    let defi_code = RwSignal::new(None::<Uuid>);
    let code = RwSignal::new(String::new());
    let signer_passkey = move |_| {
        ecriture.lancer(async move {
            let defi = session::client().signature_defi_passkey(signataire).await?;
            let credential = crate::noyau::webauthn::signer_defi(&defi.options)
                .await
                .map_err(ApiError::Invalide)?;
            session::client()
                .signature_passkey(&SignerPasskeyDto {
                    defi_id: defi.defi_id,
                    credential,
                })
                .await?;
            session::client()
                .conclure_signature_accord(demande_id)
                .await?;
            Ok("Votre réponse est signée et enregistrée.".to_string())
        });
    };
    let envoyer = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer_code = move |_| {
        envoyer.lancer(async move {
            let d = session::client().signature_envoyer_code(signataire).await?;
            defi_code.set(Some(d.defi_id));
            Ok(format!("Un code vient d'être envoyé à {}.", d.canal_masque))
        });
    };
    let signer_code = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(defi_id) = defi_code.get_untracked() else {
            return;
        };
        let saisi = code.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client()
                .signature_code(
                    signataire,
                    &SignerCodeDto {
                        defi_id,
                        code: saisi,
                    },
                )
                .await?;
            session::client()
                .conclure_signature_accord(demande_id)
                .await?;
            Ok("Votre réponse est signée et enregistrée.".to_string())
        });
    };
    let conclure = move |_| {
        ecriture.lancer(async move {
            session::client()
                .conclure_signature_accord(demande_id)
                .await?;
            Ok("Votre réponse est signée et enregistrée.".to_string())
        });
    };
    if demande.signee {
        return view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(conclure)>"Enregistrer ma réponse signée"</Bouton>
        }
        .into_any();
    }
    view! {
        <div class="abs-carte__actions">
            <a class="ui-btn ui-btn--secondaire" href=lien_document_a_signer(signataire)>"Lire le document à signer"</a>
            {par_passkey.then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer_passkey)>"Signer avec ma clé d'accès"</Bouton>
            })}
            {par_code.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=envoyer.en_cours on_click=Callback::new(envoyer_code)>"Recevoir un code"</Bouton>
            })}
        </div>
        <RetourEcriture ecriture=envoyer/>
        {move || defi_code.get().map(|_| view! {
            <form class="ra-formulaire" on:submit=signer_code novalidate>
                <ChampTexte id=format!("acc-code-{signataire}") libelle="Code reçu" valeur=code inputmode="numeric" autocomplete="one-time-code"/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Valider le code"</Bouton>
            </form>
        })}
    }
    .into_any()
}
