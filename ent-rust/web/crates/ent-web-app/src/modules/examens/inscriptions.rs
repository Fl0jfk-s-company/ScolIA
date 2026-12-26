//! Inscriptions aux examens nationaux (EX12) : `/web/examens/inscriptions` (secrétariat) et
//! `/web/examens/mes-inscriptions` (élève et titulaires de l'autorité parentale). Les états sont déclarés : rien n'est
//! transmis à Cyclades. Le serveur décide de tout (droits, états, qui peut signer).

use ent_web_api::{
    ConfirmationNonSignee, CorrectionInscription, InscriptionExamen, MonInscription,
    NouvelleInscription, OptionInscription,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::{DialogueMotif, GardeExamens};
use super::inscriptions_modele::{
    libelle_anomalie, libelle_correction, libelle_etat, libelle_examen, libelle_option,
    options_selection, EXAMENS_NATIONAUX, NATURES_CORRECTION, NATURES_OPTION,
};
use super::sujets_copies::empreinte_valide;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::examens_certifs::modele::controle_motif;
use crate::modules::examens_certifs::GardeFamille;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session as session_web;
use crate::noyau::temps::date_longue;

#[component]
pub fn PageInscriptionsExamens() -> impl IntoView {
    view! {
        <Title text="Inscriptions aux examens"/>
        <GardeExamens titre="Inscriptions aux examens" sous_titre="Préparer, contrôler, faire signer, puis déclarer le dépôt. Rien n'est envoyé à Cyclades.">
            <Gestion/>
        </GardeExamens>
    }
}

#[component]
fn Gestion() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session_web::client();
            Ok::<_, ent_web_api::ApiError>((
                c.examens_inscriptions().await?,
                c.examens_inscriptions_controle().await?,
                c.examens_inscriptions_non_signees().await?,
                c.examens_inscriptions_corrections().await?,
            ))
        }
    });
    let filtre = RwSignal::new(String::new());
    let filtres: Vec<(String, String)> = std::iter::once((String::new(), "Tous".to_string()))
        .chain(options_selection(&EXAMENS_NATIONAUX))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Preparation ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des inscriptions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((liste, anomalies, non_signees, corrections))) => {
                let nom = |id: Uuid| {
                    liste.iter().find(|i| i.id == id)
                        .map_or_else(|| "Inscription retirée".to_string(), nom_complet)
                };
                let anomalies: Vec<String> = anomalies.iter()
                    .map(|a| format!("{} : {}", nom(a.inscription_id), libelle_anomalie(&a.code)))
                    .collect();
                let non_signees: Vec<(String, ConfirmationNonSignee)> =
                    non_signees.into_iter().map(|n| (nom(n.inscription_id), n)).collect();
                let corrections: Vec<(String, CorrectionInscription)> =
                    corrections.into_iter().map(|c| (nom(c.inscription_id), c)).collect();
                view! {
                    {(!anomalies.is_empty()).then(|| view! {
                        <section aria-labelledby="exa-insc-controle">
                            <h2 id="exa-insc-controle" class="vs-section-titre">"À vérifier avant la saisie"</h2>
                            <ul>{anomalies.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}</ul>
                        </section>
                    })}
                    {(!non_signees.is_empty()).then(|| view! {
                        <section aria-labelledby="exa-insc-signer">
                            <h2 id="exa-insc-signer" class="vs-section-titre">"Confirmations non signées"</h2>
                            <ul class="jvs-liste">
                                {non_signees.into_iter().map(|(n, s)| view! { <LigneNonSignee nom=n s=s ecriture=ecriture/> }).collect_view()}
                            </ul>
                        </section>
                    })}
                    {(!corrections.is_empty()).then(|| view! {
                        <section aria-labelledby="exa-insc-corr">
                            <h2 id="exa-insc-corr" class="vs-section-titre">"Corrections demandées"</h2>
                            <ul class="jvs-liste">
                                {corrections.into_iter().map(|(n, c)| view! { <LigneCorrection nom=n c=c ecriture=ecriture/> }).collect_view()}
                            </ul>
                        </section>
                    })}
                    <section aria-labelledby="exa-insc-liste">
                        <h2 id="exa-insc-liste" class="vs-section-titre">"Inscriptions de l'année"</h2>
                        <Selection id="exa-insc-filtre" libelle="Examen" valeur=filtre options=filtres.clone()/>
                        {move || {
                            let f = filtre.get();
                            let l: Vec<InscriptionExamen> = liste.iter().filter(|i| f.is_empty() || i.examen == f).cloned().collect();
                            if l.is_empty() {
                                view! { <EtatVide titre="Aucune inscription" message="Préparez la première avec le formulaire ci-dessus."/> }.into_any()
                            } else {
                                view! { <ul class="jvs-liste">{l.into_iter().map(|i| view! { <LigneInscription i=i ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
                            }
                        }}
                    </section>
                }.into_any()
            }
        }}
    }
}

fn nom_complet(i: &InscriptionExamen) -> String {
    format!("{} {}", i.prenom, i.nom)
}

#[component]
fn Preparation(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let examen = RwSignal::new("dnb".to_string());
    let serie = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Préparer une inscription"</summary>
            <RechercheEleve id="exa-insc-eleve" libelle="Élève à inscrire"
                on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
            {move || eleve.get().map(|(_, n)| view! { <p>{format!("Élève choisi : {n}")}</p> })}
            <Selection id="exa-insc-examen" libelle="Examen" valeur=examen options=options_selection(&EXAMENS_NATIONAUX)/>
            <ChampTexte id="exa-insc-serie" libelle="Série ou spécialité du diplôme (si l'examen en a une)" valeur=serie/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Some((id, _)) = eleve.get_untracked() else {
                    return ecriture.erreur.set(Some("Choisissez un élève.".into()));
                };
                let s = serie.get_untracked().trim().to_string();
                let n = NouvelleInscription {
                    eleve_id: id,
                    examen: examen.get_untracked(),
                    serie: (!s.is_empty()).then_some(s),
                    options: Vec::new(),
                };
                ecriture.lancer(async move {
                    session_web::client().examens_inscription_preparer(&n).await?;
                    Ok("Inscription préparée. Ajoutez ses spécialités et options.".to_string())
                });
            })>"Préparer"</Bouton>
        </details>
    }
}

#[component]
fn LigneNonSignee(nom: String, s: ConfirmationNonSignee, ecriture: Ecriture) -> impl IntoView {
    let id = s.inscription_id;
    let limite = s.limite.map_or_else(
        || "Aucune date limite au calendrier".to_string(),
        |d| format!("Limite : {}", date_longue(d)),
    );
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{nom}</h3>
            {s.en_retard.then(|| view! { <Badge libelle="En retard" ton=TonEtat::Mal/> })}
            <p class="texte-attenue">{format!("{limite}. Signatures reçues : {}.", s.signatures)}</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                session_web::client().examens_inscription_relance(id).await?;
                Ok("Relance envoyée à l'élève et à ses responsables.".to_string())
            }))>"Relancer"</Bouton>
        </li>
    }
}

#[component]
fn LigneCorrection(nom: String, c: CorrectionInscription, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let reponse = RwSignal::new(String::new());
    let traiter = move |acceptee: bool| {
        let r = reponse.get_untracked().trim().to_string();
        if r.is_empty() {
            return ecriture.erreur.set(Some("Écrivez une réponse.".into()));
        }
        ecriture.lancer(async move {
            session_web::client()
                .examens_inscription_correction_traiter(id, acceptee, &r)
                .await?;
            Ok("Demande traitée.".to_string())
        });
    };
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{format!("{nom} : {}", libelle_correction(&c.nature))}</h3>
            <p>{c.texte.clone()}</p>
            <ChampTexte id=format!("exa-corr-{id}") libelle="Réponse à la famille" valeur=reponse/>
            <div class="exa-actions">
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| traiter(true))>"Corrigé"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| traiter(false))>"Refuser"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn LigneInscription(i: InscriptionExamen, ecriture: Ecriture) -> impl IntoView {
    let id = i.id;
    let etat = i.etat.clone();
    let titre = format!("{} : {}", nom_complet(&i), libelle_examen(&i.examen));
    let retrait = RwSignal::new(false);
    let depot = RwSignal::new(false);
    let vivante = etat != "retiree";
    let modifiable = etat == "preparee" || etat == "saisie";
    let options = i.options.clone();
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{titre}</h3>
            <Badge libelle=libelle_etat(&etat, i.signee) ton=TonEtat::Neutre/>
            {i.serie.clone().map(|s| view! { <p class="texte-attenue">{format!("Série : {s}")}</p> })}
            <ul>
                {options.into_iter().map(|o| {
                    let texte = libelle_option(&o);
                    let (nature, code) = o.split_once(':').map(|(n, c)| (n.to_string(), c.to_string())).unwrap_or_default();
                    view! {
                        <li>
                            {texte.clone()}
                            {vivante.then(|| view! {
                                " "
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    let o = OptionInscription { nature: nature.clone(), code: code.clone() };
                                    ecriture.lancer(async move {
                                        session_web::client().examens_inscription_option_retirer(id, &o).await?;
                                        Ok("Option retirée.".to_string())
                                    });
                                })>{format!("Retirer {texte}")}</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {modifiable.then(|| view! { <AjoutOption inscription=id ecriture=ecriture/> })}
            {(etat == "saisie").then(|| view! { <DepotConfirmation inscription=id ecriture=ecriture/> })}
            <div class="exa-actions">
                {(etat == "preparee").then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session_web::client().examens_inscription_saisie(id).await?;
                        Ok("Saisie dans Cyclades déclarée.".to_string())
                    }))>"Déclarer saisie dans Cyclades"</Bouton>
                })}
                {(etat == "confirmee").then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session_web::client().examens_inscription_reprise(id).await?;
                        Ok("Saisie reprise : il faudra déposer une nouvelle confirmation.".to_string())
                    }))>"Reprendre la saisie"</Bouton>
                })}
                {(etat == "confirmee" && i.signee).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| depot.set(true))>"Déclarer déposée dans Cyclades"</Bouton>
                })}
                {vivante.then(|| view! {
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| retrait.set(true))>"Retirer"</Bouton>
                })}
            </div>
            <Confirmation ouvert=depot id=format!("exa-depot-{id}") titre="Déclarer la confirmation déposée ?"
                message="Déclarez-le seulement après l'avoir déposée vous-même dans Cyclades." libelle_confirmer="Déclarer"
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session_web::client().examens_inscription_depot(id).await?;
                    Ok("Dépôt déclaré.".to_string())
                }))/>
            <DialogueMotif ouvert=retrait id=format!("exa-retrait-{id}") titre="Retirer cette inscription ?"
                libelle_confirmer="Retirer" message="C'est définitif." controle=controle_motif
                on_confirmer=Callback::new(move |m: String| ecriture.lancer(async move {
                    session_web::client().examens_inscription_retrait(id, &m).await?;
                    Ok("Inscription retirée.".to_string())
                }))/>
        </li>
    }
}

#[component]
fn AjoutOption(inscription: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("specialite".to_string());
    let code = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Ajouter une spécialité, une option ou une langue"</summary>
            <Selection id=format!("exa-opt-n-{inscription}") libelle="Nature" valeur=nature options=options_selection(&NATURES_OPTION)/>
            <ChampTexte id=format!("exa-opt-c-{inscription}") libelle="Intitulé" valeur=code/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let o = OptionInscription { nature: nature.get_untracked(), code: code.get_untracked().trim().to_string() };
                if o.code.is_empty() {
                    return ecriture.erreur.set(Some("Indiquez l'intitulé.".into()));
                }
                ecriture.lancer(async move {
                    session_web::client().examens_inscription_option_ajouter(inscription, &o).await?;
                    Ok("Option ajoutée.".to_string())
                });
            })>"Ajouter"</Bouton>
        </details>
    }
}

#[component]
fn DepotConfirmation(inscription: Uuid, ecriture: Ecriture) -> impl IntoView {
    let reference = RwSignal::new(String::new());
    let empreinte = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Déposer la confirmation reçue de Cyclades"</summary>
            <ChampTexte id=format!("exa-conf-r-{inscription}") libelle="Référence du fichier" valeur=reference/>
            <ChampTexte id=format!("exa-conf-e-{inscription}") libelle="Empreinte SHA-256 du PDF" valeur=empreinte/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let r = reference.get_untracked().trim().to_string();
                let e = empreinte.get_untracked().trim().to_lowercase();
                if r.is_empty() || !empreinte_valide(&e) {
                    return ecriture.erreur.set(Some("Indiquez la référence et une empreinte de 64 caractères hexadécimaux.".into()));
                }
                ecriture.lancer(async move {
                    session_web::client().examens_inscription_confirmation(inscription, &r, &e).await?;
                    Ok("Confirmation déposée : l'élève et ses responsables sont invités à la signer.".to_string())
                });
            })>"Déposer"</Bouton>
        </details>
    }
}

// ── Famille et élève ───────────────────────────────────────────────────────────────────────────

#[component]
pub fn PageMesInscriptions() -> impl IntoView {
    view! {
        <Title text="Mes inscriptions aux examens"/>
        <GardeFamille titre="Inscriptions aux examens" sous_titre="Vérifiez ce qui sera déclaré, puis signez la confirmation."
            contenu=|e, _| view! { <Miennes eleve=e/> }/>
    }
}

#[component]
fn Miennes(eleve: Signal<Option<Uuid>>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_mes_inscriptions().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des inscriptions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let l: Vec<MonInscription> = l.into_iter().filter(|i| Some(i.eleve_id) == eleve.get()).collect();
                if l.is_empty() {
                    view! { <EtatVide titre="Aucune inscription" message="Elles apparaissent ici quand le secrétariat les a préparées."/> }.into_any()
                } else {
                    view! { <ul class="jvs-liste">{l.into_iter().map(|i| view! { <MaLigne i=i ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn MaLigne(i: MonInscription, ecriture: Ecriture) -> impl IntoView {
    let id = i.inscription_id;
    let signer = RwSignal::new(false);
    let nature = RwSignal::new("etat_civil".to_string());
    let texte = RwSignal::new(String::new());
    let a_signer = i.a_signer.filter(|_| i.peut_signer);
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{libelle_examen(&i.examen)}</h3>
            <Badge libelle=libelle_etat(&i.etat, i.signee) ton=TonEtat::Neutre/>
            {i.serie.clone().map(|s| view! { <p class="texte-attenue">{format!("Série : {s}")}</p> })}
            <ul>{i.options.iter().map(|o| view! { <li>{libelle_option(o)}</li> }).collect_view()}</ul>
            {(i.deja_signee_par_moi && !i.signee).then(|| view! {
                <Alerte niveau=Niveau::Info titre="Vous avez signé. La signature d'un responsable ou de l'élève manque encore."/>
            })}
            {a_signer.map(|c| view! {
                <Bouton on_click=Callback::new(move |_| signer.set(true))>"Signer la confirmation"</Bouton>
                <Confirmation ouvert=signer id=format!("exa-signer-{id}") titre="Signer la confirmation d'inscription ?"
                    message="Vous attestez avoir vérifié la confirmation remise par l'établissement. Une erreur se signale avant de signer."
                    libelle_confirmer="Je signe"
                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                        let s = session_web::client().examens_confirmation_signer(c).await?;
                        Ok(if s.complete {
                            "Signature enregistrée : la confirmation est complète.".to_string()
                        } else {
                            "Signature enregistrée.".to_string()
                        })
                    }))/>
            })}
            <details>
                <summary>"Signaler une erreur"</summary>
                <Selection id=format!("exa-dem-n-{id}") libelle="Ce qui est faux" valeur=nature options=options_selection(&NATURES_CORRECTION)/>
                <ZoneTexte id=format!("exa-dem-t-{id}") libelle="Ce qu'il faut corriger" valeur=texte/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = texte.get_untracked().trim().to_string();
                    if t.is_empty() {
                        return ecriture.erreur.set(Some("Décrivez la correction.".into()));
                    }
                    let n = nature.get_untracked();
                    ecriture.lancer(async move {
                        session_web::client().examens_inscription_correction_demander(id, &n, &t).await?;
                        Ok("Demande envoyée au secrétariat.".to_string())
                    });
                })>"Envoyer"</Bouton>
            </details>
        </li>
    }
}
