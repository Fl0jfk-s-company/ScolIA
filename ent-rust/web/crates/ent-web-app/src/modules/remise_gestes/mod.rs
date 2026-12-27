//! Socle 4, lot A5 : procuration temporaire (famille puis secrétariat), carte de retrait (émission et vérification à
//! l'accueil) et fiche de secours. Le serveur décide de tout ; l'écran transporte et affiche.

pub mod modele;

use ent_types::remise_gestes::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    alertes_statut, chemin_qr, libelle_droit, libelle_statut, libelle_verdict, periode,
    saisie_demande, taille_vue, Demande, DROITS,
};

fn imprimer() {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = window().print();
    }
}

// ───────────────────────── Famille ─────────────────────────

#[component]
pub fn PageProcurationsFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    let liste = LocalResource::new(|| async { session::client().mes_procurations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Procurations"/>
        <EnTetePage titre="Procurations temporaires".to_string()
            sous_titre="Confier pour trois mois au plus les actes du quotidien. Le secrétariat vérifie avant que cela vaille.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun enfant rattaché à votre compte"/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> =
                    l.iter().map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom))).collect();
                view! { <NouvelleDemande enfants=options ecriture=ecriture/> }.into_any()
            }
        }}
        <h2>"Mes demandes"</h2>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune procuration"/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|p| view! { <MaProcuration p=p ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn NouvelleDemande(enfants: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let v = || RwSignal::new(String::new());
    let enfant = RwSignal::new(enfants.first().map(|e| e.0.clone()).unwrap_or_default());
    let (prenom, nom, tel, relation, du, au) = (v(), v(), v(), v(), v(), v());
    let coches: Vec<(&'static str, RwSignal<bool>)> = DROITS
        .iter()
        .map(|d| (*d, RwSignal::new(*d == "remise")))
        .collect();
    let choix = StoredValue::new(coches.clone());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = Callback::new(move |_| {
        let droits = choix.with_value(|c| {
            c.iter()
                .filter(|(_, s)| s.get_untracked())
                .map(|(d, _)| (*d).to_string())
                .collect()
        });
        let saisie = Demande {
            enfant: enfant.get_untracked(),
            prenom: prenom.get_untracked(),
            nom: nom.get_untracked(),
            telephone: tel.get_untracked(),
            relation: relation.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            droits,
        };
        match saisie_demande(&saisie) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .demander_procuration(&corps)
                        .await
                        .map(|()| "Demande envoyée au secrétariat.".to_string())
                });
            }
        }
    });
    view! {
        <section class="ui-carte" aria-label="Nouvelle procuration">
            <Selection id="procu-enfant" libelle="Enfant" valeur=enfant options=enfants/>
            <ChampTexte id="procu-prenom" libelle="Prénom de la personne" valeur=prenom requis=true/>
            <ChampTexte id="procu-nom" libelle="Nom de la personne" valeur=nom requis=true/>
            <ChampTexte id="procu-tel" libelle="Téléphone" genre="tel" valeur=tel/>
            <ChampTexte id="procu-relation" libelle="Lien avec l'enfant" valeur=relation requis=true/>
            <ChampTexte id="procu-du" libelle="Du" genre="date" valeur=du requis=true/>
            <ChampTexte id="procu-au" libelle="Au (trois mois au plus)" genre="date" valeur=au requis=true/>
            <fieldset>
                <legend>"Ce que la personne pourra faire"</legend>
                {coches.into_iter().map(|(d, s)| view! {
                    <Case id=format!("procu-droit-{d}") libelle=libelle_droit(d) coche=s/>
                }).collect_view()}
            </fieldset>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=envoyer>
                "Envoyer la demande"
            </Bouton>
        </section>
    }
}

#[component]
fn MaProcuration(p: ProcurationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let titre = format!("{} {} — {}", p.prenom, p.nom, p.eleve_nom);
    let motif = p
        .refus_motif
        .clone()
        .map(|m| format!(" · {m}"))
        .unwrap_or_default();
    let detail = format!(
        "{}{motif} · {}",
        libelle_statut(&p.statut),
        periode(p.du, p.au)
    );
    let en_cours = p.statut == "demandee" || p.statut == "active";
    let question = format!(
        "Retirer la procuration de {} {} pour {} ? L'effet est immédiat.",
        p.prenom, p.nom, p.eleve_nom
    );
    let ouvert = RwSignal::new(false);
    let retirer = Callback::new(move |()| {
        ecriture.lancer(async move {
            session::client()
                .retirer_procuration(id)
                .await
                .map(|()| "Procuration retirée.".to_string())
        });
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{titre}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            {en_cours.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| ouvert.set(true))>
                    "Retirer"
                </Bouton>
                <ConfirmationDetaillee ouvert=ouvert id=format!("procu-retirer-{id}") titre="Retirer cette procuration"
                    message=Signal::derive(move || question.clone()) libelle_confirmer="Retirer" danger=true on_confirmer=retirer/>
            })}
        </li>
    }
}

// ───────────────────────── Secrétariat ─────────────────────────

#[component]
pub fn PageProcurations() -> impl IntoView {
    let file = LocalResource::new(|| async { session::client().file_procurations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| file.refetch()));
    view! {
        <Title text="Procurations"/>
        <EnTetePage titre="Procurations temporaires".to_string()
            sous_titre="Vérifiez l'identité et les interdictions avant de valider.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match file.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des procurations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune procuration à traiter ni en cours"/> }.into_any(),
            Some(Ok(l)) => view! {
                <div>{l.into_iter().map(|p| view! { <ATraiter p=p ecriture=ecriture/> }).collect_view()}</div>
            }.into_any(),
        }}
    }
}

#[component]
fn ATraiter(p: ProcurationDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let titre = format!("{} {} pour {}", p.prenom, p.nom, p.eleve_nom);
    let droits: Vec<String> = p
        .droits
        .iter()
        .map(|d| libelle_droit(d).to_string())
        .collect();
    let tel = p
        .telephone
        .clone()
        .map(|t| format!(" · {t}"))
        .unwrap_or_default();
    let detail = format!(
        "{} · {}{tel} · {} · {}",
        libelle_statut(&p.statut),
        p.relation,
        periode(p.du, p.au),
        droits.join(", ")
    );
    let demandee = p.statut == "demandee";
    let interdiction = p.interdiction;
    let motif = RwSignal::new(String::new());
    let fiche = RwSignal::new(String::new());
    let mut fiches = vec![(String::new(), "Créer une nouvelle fiche".to_string())];
    fiches.extend(p.fiches_proches.iter().map(|f| {
        (
            f.personne_id.to_string(),
            format!("Rattacher à la fiche {} {}", f.prenom, f.nom),
        )
    }));
    let decider = move |accepter: bool| {
        let body = ProcurationDecisionDto {
            accepter,
            personne_id: fiche.get_untracked().parse::<Uuid>().ok(),
            motif: Some(motif.get_untracked()).filter(|m| !m.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client()
                .decider_procuration(id, &body)
                .await
                .map(|()| {
                    if accepter {
                        "Procuration validée.".to_string()
                    } else {
                        "Demande refusée.".to_string()
                    }
                })
        });
    };
    let actions = if demandee {
        let ident = format!("procu-fiche-{id}");
        let ident_motif = format!("procu-motif-{id}");
        view! {
            <Selection id=ident libelle="Fiche de la personne" valeur=fiche options=fiches/>
            <ChampTexte id=ident_motif libelle="Motif (si refus)" valeur=motif/>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get() || interdiction)
                on_click=Callback::new(move |_| decider(true))>"Valider"</Bouton>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
        }
        .into_any()
    } else {
        let question = format!(
            "Révoquer la procuration de {} {} pour {} ? L'effet est immédiat et les autres titulaires sont prévenus.",
            p.prenom, p.nom, p.eleve_nom
        );
        let ouvert = RwSignal::new(false);
        let revoquer = Callback::new(move |()| {
            ecriture.lancer(async move {
                session::client()
                    .revoquer_procuration(id)
                    .await
                    .map(|()| "Procuration révoquée.".to_string())
            });
        });
        view! {
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ouvert.set(true))>"Révoquer"</Bouton>
            <ConfirmationDetaillee ouvert=ouvert id=format!("procu-revoquer-{id}") titre="Révoquer cette procuration"
                message=Signal::derive(move || question.clone()) libelle_confirmer="Révoquer" danger=true on_confirmer=revoquer/>
        }
        .into_any()
    };
    view! {
        <section class="ui-carte" aria-label=titre.clone()>
            <h2>{titre.clone()}</h2>
            <p>{detail}</p>
            {interdiction.then(|| view! {
                <Alerte niveau=Niveau::Erreur titre="Une interdiction vise cette personne : ne pas valider, prévenir la direction"/>
            })}
            {actions}
        </section>
    }
}

// ───────────────────────── Cartes de retrait ─────────────────────────

#[component]
pub fn PageCartesRetrait() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Cartes de retrait"/>
        <EnTetePage titre="Cartes de retrait".to_string()
            sous_titre="Vérifier une carte présentée, ou en émettre une pour une personne autorisée.".to_string()/>
        <Verification/>
        <h2>"Émettre ou révoquer"</h2>
        <RechercheEleve id="carte-eleve" libelle="Élève"
            on_choisir=Callback::new(move |v| eleve.set(Some(v)))/>
        {move || eleve.get().map(|(id, nom)| view! { <Cartes eleve=id nom=nom/> })}
    }
}

#[component]
fn Verification() -> impl IntoView {
    let code = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<Result<CarteVerifieeDto, String>>);
    let en_cours = RwSignal::new(false);
    let verifier = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisi = code.get_untracked().trim().to_string();
        if saisi.is_empty() || en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        resultat.set(None);
        spawn_local(async move {
            let r = session::client().verifier_carte_retrait(saisi).await;
            en_cours.set(false);
            code.set(String::new());
            resultat.set(Some(r.map_err(message_echec)));
        });
    };
    view! {
        <section class="ui-carte" aria-labelledby="carte-verifier">
            <h2 id="carte-verifier">"Vérifier une carte"</h2>
            <form class="pile" on:submit=verifier novalidate>
                <ChampTexte id="carte-code" libelle="Code (saisir ou scanner)" valeur=code/>
                <Bouton soumettre=true en_cours=en_cours>"Vérifier"</Bouton>
            </form>
            <div aria-live="polite">
                {move || resultat.get().map(|r| match r {
                    Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                    Ok(c) => view! { <Verifiee c=c/> }.into_any(),
                })}
            </div>
        </section>
    }
}

#[component]
fn Verifiee(c: CarteVerifieeDto) -> impl IntoView {
    let ok = c.verdict == "autorisee" && !c.acces_interdit;
    let niveau = if ok { Niveau::Succes } else { Niveau::Erreur };
    let titre = libelle_verdict(&c.verdict).to_string();
    let classe = c
        .classe
        .clone()
        .map(|x| format!(" ({x})"))
        .unwrap_or_default();
    let relation = c
        .relation
        .clone()
        .map(|x| format!(" ({x})"))
        .unwrap_or_default();
    let eleve = format!("Élève : {} {}{classe}", c.eleve_prenom, c.eleve_nom);
    let personne = format!(
        "Porteur attendu : {} {}{relation}",
        c.personne_prenom, c.personne_nom
    );
    let statut = alertes_statut(&c);
    let dossier = format!("/web/eleves/{}/dossier", c.eleve_id);
    view! {
        <Alerte niveau=niveau titre=titre>
            <p>{eleve}</p>
            <p>{personne}</p>
            <ul>{statut.into_iter().map(|s| view! { <li>{s}</li> }).collect_view()}</ul>
            <p>"Vérifiez la pièce d'identité puis enregistrez la remise."</p>
            <p><a href=dossier>"Voir l'élève"</a>" · "<a href="/web/accueil-remise">"Remettre l'élève"</a></p>
        </Alerte>
    }
}

#[component]
fn Cartes(eleve: Uuid, nom: String) -> impl IntoView {
    let lu =
        LocalResource::new(move || async move { session::client().cartes_retrait(eleve).await });
    let emise = RwSignal::new(None::<CarteEmiseDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    view! {
        <section class="classe-section" aria-label=format!("Cartes de {nom}")>
            <RetourEcriture ecriture=ecriture/>
            {move || emise.get().map(|c| view! { <CarteAImprimer c=c/> })}
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des cartes…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <ListeCartes d=d ecriture=ecriture emise=emise/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeCartes(
    d: CartesEleveDto,
    ecriture: Ecriture,
    emise: RwSignal<Option<CarteEmiseDto>>,
) -> impl IntoView {
    let eleve = d.eleve_id;
    // Émettre remplace la carte en cours de la personne : elle ne servira plus.
    let en_cours: Vec<Uuid> = d
        .cartes
        .iter()
        .filter(|c| c.revoquee_le.is_none() && c.expire_le >= aujourdhui())
        .map(|c| c.personne_id)
        .collect();
    view! {
        <h3>"Personnes autorisées aujourd'hui"</h3>
        {d.eligibles.is_empty().then(|| view! { <p class="texte-attenue">"Aucune personne autorisée."</p> })}
        <ul class="ui-liste">
            {d.eligibles.into_iter().map(|p| {
                let personne_id = p.personne_id;
                let libelle = format!("{} {}", p.prenom, p.nom);
                let remplace = en_cours.contains(&personne_id);
                let action = if remplace { "Remplacer la carte" } else { "Émettre une carte" };
                let accessible = format!("{action} : {libelle}");
                let question = format!("{libelle} a déjà une carte : l'ancienne ne servira plus.");
                let ouvert = RwSignal::new(false);
                let emettre = Callback::new(move |()| {
                    ecriture.lancer(async move {
                        let c = session::client()
                            .emettre_carte_retrait(eleve, &CarteEmissionDto { personne_id, expire_le: None })
                            .await?;
                        emise.set(Some(c));
                        Ok::<String, ApiError>("Carte émise : imprimez-la maintenant.".to_string())
                    });
                });
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__principal">{libelle}</span>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=accessible
                            desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| if remplace { ouvert.set(true) } else { emettre.run(()) })>
                            {action}
                        </Bouton>
                        {remplace.then(|| view! {
                            <ConfirmationDetaillee ouvert=ouvert id=format!("carte-remplacer-{personne_id}")
                                titre="Remplacer la carte de retrait" message=Signal::derive(move || question.clone())
                                libelle_confirmer="Remplacer" on_confirmer=emettre/>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        <h3>"Cartes émises"</h3>
        {d.cartes.is_empty().then(|| view! { <p class="texte-attenue">"Aucune carte."</p> })}
        <ul class="ui-liste">
            {d.cartes.into_iter().map(|c| {
                let id = c.id;
                let expiree = c.expire_le < aujourdhui();
                let active = c.revoquee_le.is_none() && !expiree;
                let etat = if c.revoquee_le.is_some() {
                    "révoquée, échéance"
                } else if expiree {
                    "expirée le"
                } else {
                    "valable jusqu'au"
                };
                let question = format!("Révoquer la carte de {} {} ? Elle ne servira plus.", c.prenom, c.nom);
                let ouvert = RwSignal::new(false);
                let revoquer = Callback::new(move |()| {
                    emise.set(None);
                    ecriture.lancer(async move {
                        session::client().revoquer_carte_retrait(id).await.map(|()| "Carte révoquée.".to_string())
                    });
                });
                let libelle = format!("{} {} · {etat} {}", c.prenom, c.nom, c.expire_le.format("%d/%m/%Y"));
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__principal">{libelle}</span>
                        {active.then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| ouvert.set(true))>
                                "Révoquer"
                            </Bouton>
                            <ConfirmationDetaillee ouvert=ouvert id=format!("carte-revoquer-{id}") titre="Révoquer cette carte"
                                message=Signal::derive(move || question.clone()) libelle_confirmer="Révoquer" danger=true
                                on_confirmer=revoquer/>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Le code n'est montré qu'ici, à l'émission : le serveur ne le garde pas.
#[component]
fn CarteAImprimer(c: CarteEmiseDto) -> impl IntoView {
    let cote = taille_vue(&c.qr);
    let vue = format!("0 0 {cote} {cote}");
    let trace = chemin_qr(&c.qr);
    let cote_fond = cote.to_string();
    let hauteur_fond = cote_fond.clone();
    let validite = format!("Valable jusqu'au {}", c.expire_le.format("%d/%m/%Y"));
    view! {
        <section class="ui-carte" aria-label="Carte à imprimer">
            <h3>{format!("Carte de retrait : {} pour {}", c.personne, c.eleve)}</h3>
            <svg viewBox=vue width="240" height="240" role="img" aria-label="QR code de la carte de retrait">
                <rect x="0" y="0" width=cote_fond height=hauteur_fond fill="#ffffff"></rect>
                <path d=trace fill="#000000"></path>
            </svg>
            <p><code>{c.code.clone()}</code></p>
            <p>{validite}</p>
            <p class="texte-attenue">"Ce code ne sera plus affiché : imprimez maintenant ou réémettez une carte."</p>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
        </section>
    }
}
