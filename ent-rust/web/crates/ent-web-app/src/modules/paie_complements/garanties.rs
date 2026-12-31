//! Garanties du personnel : chaque section ne s'affiche qu'à qui a le droit correspondant.

use chrono::Datelike;
use ent_types::paie_complements::*;
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::{date_saisie, jour};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageGarantiesPaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Garanties du personnel"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Garanties du personnel".to_string()
            sous_titre="Délégations, protections, cumuls, clés de sécurité, contrôles et attestations.".to_string()
        />
        {move || {
            if !droits.get().personnel {
                return view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any();
            }
            let m = moteur.get();
            view! {
                <EcheancesDeleguees/>
                {m.a("rh.parametrer").then(|| view! { <ReglageEtDelegations/> })}
                {m.a("rh.dossier.gerer").then(|| view! { <Cles/> <Protections signer=m.a("rh.contrat.signer")/> })}
                {(m.a("rh.dossier.gerer") && m.a("rh.echeances.lire")).then(|| view! { <Deleguer/> })}
                {m.a("rh.dossier.lire").then(|| view! { <Cumuls gerer=m.a("rh.dossier.gerer")/> })}
                {m.a("paie.variables.gerer").then(|| view! { <TempsPartiel/> })}
                {m.a("paie.iban.valider").then(|| view! { <IbansPartages/> })}
                {m.a("rh.rapports").then(|| view! { <Revue/> })}
                {(m.a("rh.sst.gerer") || m.a("rh.rapports")).then(|| view! {
                    <Attestations signer=m.a("rh.sst.gerer") recevoir=m.a("rh.rapports")/>
                })}
            }.into_any()
        }}
    }
}

fn trimestres() -> Vec<(String, String)> {
    (1..=4)
        .map(|t| (t.to_string(), format!("Trimestre {t}")))
        .collect()
}

fn outils() -> (RwSignal<u32>, Ecriture) {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    (version, ecriture)
}

/// Liste de salariés pour les formulaires (matricule et nom) ; vide si le droit de lecture manque.
#[component]
fn ChoixSalarie(id: &'static str, valeur: RwSignal<String>) -> impl IntoView {
    let liste = LocalResource::new(|| async {
        session::client()
            .paie_compl_lire::<Vec<PersonneChoixDto>>("/rh/garanties/salaries")
            .await
    });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir un salarié".to_string())];
                options.extend(l.into_iter().map(|p| (p.id.to_string(), p.libelle)));
                view! { <Selection id=id libelle="Salarié" valeur=valeur options=options/> }.into_any()
            }
            Some(Err(e)) => view! { <p role="alert">{e.message_utilisateur()}</p> }.into_any(),
            None => view! { <Squelette lignes=1 libelle="Chargement des salariés…"/> }.into_any(),
        }}
    }
}

fn salarie_choisi(s: &str) -> Result<Uuid, ent_web_api::ApiError> {
    s.parse()
        .map_err(|_| ent_web_api::ApiError::Invalide("Choisissez un salarié.".into()))
}

#[component]
fn EcheancesDeleguees() -> impl IntoView {
    let (version, ecriture) = outils();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<EcheanceDelegueeDto>>("/rh/garanties/echeances-deleguees")
                .await
        }
    });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="rhe-section">
                    <h2 class="vs-section-titre">"Échéances qui me sont confiées"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            let note = RwSignal::new(String::new());
                            view! {
                                <li class="rhe-ligne">
                                    <span>{format!("{} : {} {}", jour(e.le), e.nature, e.matricule.unwrap_or_default())}</span>
                                    <ChampTexte id=format!("fait-{id}") libelle="Ce qui a été fait" valeur=note/>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let n = note.get_untracked();
                                        ecriture.lancer(async move {
                                            session::client().rh_echeance_faite(id, &n).await?;
                                            Ok("Échéance marquée faite.".to_string())
                                        });
                                    })>"Marquer faite"</Bouton>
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

/// Délégation d'une échéance ouverte à une autre personne.
#[component]
fn Deleguer() -> impl IntoView {
    let (version, ecriture) = outils();
    let echeances = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_tableau_echeances(120).await }
    });
    let comptes = LocalResource::new(|| async {
        session::client()
            .paie_compl_lire::<Vec<PersonneChoixDto>>("/rh/garanties/comptes")
            .await
    });
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Déléguer une échéance"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match (echeances.get(), comptes.get()) {
                (Some(Ok(e)), Some(Ok(c))) => view! {
                    <ul class="rhe-liste">
                        {e.into_iter().take(40).map(|e| {
                            let id = e.id;
                            let choix = RwSignal::new(String::new());
                            let mut options = vec![(String::new(), "Personne (retirer)".to_string())];
                            options.extend(c.iter().map(|p| (p.id.to_string(), p.libelle.clone())));
                            view! {
                                <li class="rhe-ligne">
                                    <span>{format!("{} : {} {}", jour(e.le), e.nature, e.matricule.clone().unwrap_or_default())}</span>
                                    <Selection id=format!("ech-{id}") libelle="Confier à" valeur=choix options=options/>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let corps = DeleguerEcheanceBody { user_id: choix.get_untracked().parse().ok() };
                                        ecriture.lancer(async move {
                                            session::client().paie_compl_envoyer::<_, ()>(&format!("/rh/garanties/echeances/{id}/delegation"), &corps).await?;
                                            Ok("Délégation enregistrée.".to_string())
                                        });
                                    })>"Enregistrer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <p role="alert">{e.message_utilisateur()}</p> }.into_any(),
                _ => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ReglageEtDelegations() -> impl IntoView {
    let (version, ecriture) = outils();
    let toujours = RwSignal::new(false);
    let dpae = RwSignal::new(true);
    let reglage = LocalResource::new(|| async {
        session::client()
            .paie_compl_lire::<ReglageGarantiesDto>("/rh/garanties/reglage")
            .await
    });
    Effect::new(move |_| {
        if let Some(Ok(r)) = reglage.get() {
            toujours.set(r.delegation_toujours_exigee);
            dpae.set(r.arrete_exige_dpae);
        }
    });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<DelegationPouvoirDto>>("/rh/garanties/delegations")
                .await
        }
    });
    let comptes = LocalResource::new(|| async {
        session::client()
            .paie_compl_lire::<Vec<PersonneChoixDto>>("/rh/garanties/comptes")
            .await
    });
    let (qui, du, au, piece) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let objet = RwSignal::new("tous".to_string());
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Règles et délégations de pouvoir"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Case id="gar-toujours" libelle="Exiger une délégation de pouvoir pour toute signature, même avant d'en avoir enregistré une" coche=toujours/>
            <Case id="gar-dpae" libelle="Refuser l'arrêté d'un mois sans déclaration d'embauche attestée pour une entrée" coche=dpae/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let corps = ReglageGarantiesDto { delegation_toujours_exigee: toujours.get_untracked(), arrete_exige_dpae: dpae.get_untracked() };
                ecriture.lancer(async move {
                    session::client().paie_compl_envoyer::<_, ()>("/rh/garanties/reglage", &corps).await?;
                    Ok("Règles enregistrées.".to_string())
                });
            })>"Enregistrer les règles"</Bouton>
            {move || match liste.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|d| {
                            let id = d.id;
                            view! {
                                <li class="rhe-ligne">
                                    <span>{format!("{} : {} du {} au {} ({}){}", d.delegataire, d.objet, jour(d.du), jour(d.au), d.piece_ref, if d.revoquee { ", révoquée" } else { "" })}</span>
                                    {(!d.revoquee).then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_compl_geste::<()>(&format!("/rh/garanties/delegations/{id}/revocation")).await?;
                                                Ok("Délégation révoquée.".to_string())
                                            });
                                        })>"Révoquer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement des délégations…"/> }.into_any(),
            }}
            <details>
                <summary>"Enregistrer une délégation"</summary>
                {move || comptes.get().and_then(Result::ok).map(|c| {
                    let mut options = vec![(String::new(), "Choisir une personne".to_string())];
                    options.extend(c.into_iter().map(|p| (p.id.to_string(), p.libelle)));
                    view! { <Selection id="del-qui" libelle="Délégataire" valeur=qui options=options/> }
                })}
                <Selection id="del-objet" libelle="Pour" valeur=objet options=vec![
                    ("tous".to_string(), "Contrats et ruptures".to_string()),
                    ("contrats".to_string(), "Contrats".to_string()),
                    ("ruptures".to_string(), "Ruptures".to_string()),
                ]/>
                <ChampTexte id="del-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="del-au" libelle="Au" valeur=au genre="date"/>
                <ChampTexte id="del-piece" libelle="Référence de la pièce" valeur=piece/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (q, d, a, p, o) = (qui.get_untracked(), du.get_untracked(), au.get_untracked(), piece.get_untracked(), objet.get_untracked());
                    ecriture.lancer(async move {
                        let corps = EnregistrerDelegationBody {
                            delegataire_user_id: q.parse().map_err(|_| ent_web_api::ApiError::Invalide("Choisissez une personne.".into()))?,
                            objet: o,
                            du: date_saisie(&d, "Début")?,
                            au: date_saisie(&a, "Fin")?,
                            piece_ref: p,
                        };
                        session::client().paie_compl_envoyer::<_, Uuid>("/rh/garanties/delegations", &corps).await?;
                        Ok("Délégation enregistrée.".to_string())
                    });
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn Cles() -> impl IntoView {
    let (version, ecriture) = outils();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<CleSecuriteDto>>("/rh/garanties/cles")
                .await
        }
    });
    let (qui, numero, le) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Clés de sécurité remises"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            view! {
                                <li class="rhe-ligne">
                                    <span>{format!("{} : clé {}, remise le {}{}", c.matricule, c.numero, jour(c.remise_le), c.rendue_le.map(|d| format!(", rendue le {}", jour(d))).unwrap_or_default())}</span>
                                    {c.rendue_le.is_none().then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_compl_geste::<()>(&format!("/rh/garanties/cles/{id}/retour")).await?;
                                                Ok("Clé rendue.".to_string())
                                            });
                                        })>"Rendue"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement des clés…"/> }.into_any(),
            }}
            <details>
                <summary>"Remettre une clé"</summary>
                <ChoixSalarie id="cle-salarie" valeur=qui/>
                <ChampTexte id="cle-numero" libelle="Numéro de la clé" valeur=numero/>
                <ChampTexte id="cle-le" libelle="Remise le" valeur=le genre="date"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (q, n, d) = (qui.get_untracked(), numero.get_untracked(), le.get_untracked());
                    ecriture.lancer(async move {
                        let corps = RemettreCleBody { salarie_id: salarie_choisi(&q)?, numero: n, remise_le: date_saisie(&d, "Remise")? };
                        session::client().paie_compl_envoyer::<_, Uuid>("/rh/garanties/cles", &corps).await?;
                        Ok("Clé enregistrée.".to_string())
                    });
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn Protections(signer: bool) -> impl IntoView {
    let (version, ecriture) = outils();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<PeriodeProtegeeDto>>("/rh/garanties/protections")
                .await
        }
    });
    let (qui, du, fin, fin_prot) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let motif = RwSignal::new("maternite".to_string());
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Périodes de protection"</h2>
            <p>"Une rupture à l'initiative de l'employeur est refusée tant qu'aucun avis juridique n'est consigné."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|p| {
                            let avis = RwSignal::new(String::new());
                            let mdp = RwSignal::new(String::new());
                            let id = p.id;
                            view! {
                                <li class="rhe-ligne">
                                    <span>{format!("{} : {} du {} au {}", p.matricule, p.motif, jour(p.du), jour(p.fin_protection))}</span>
                                    {p.avis_juridique.clone().map(|a| view! { <span class="texte-attenue">{format!("Avis : {a}")}</span> })}
                                    {(signer && p.avis_juridique.is_none()).then_some(id).flatten().map(|id| view! {
                                        <details>
                                            <summary>"Consigner un avis juridique"</summary>
                                            <ChampTexte id=format!("avis-{id}") libelle="Auteur, date et conclusion de l'avis" valeur=avis/>
                                            <ChampTexte id=format!("avis-mdp-{id}") libelle="Votre mot de passe" valeur=mdp genre="password" autocomplete="current-password"/>
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let corps = AvisJuridiqueBody { avis: avis.get_untracked(), mot_de_passe: mdp.get_untracked() };
                                                mdp.set(String::new());
                                                ecriture.lancer(async move {
                                                    session::client().paie_compl_envoyer::<_, ()>(&format!("/rh/garanties/protections/{id}/avis"), &corps).await?;
                                                    Ok("Avis consigné.".to_string())
                                                });
                                            })>"Consigner"</Bouton>
                                        </details>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement des protections…"/> }.into_any(),
            }}
            <details>
                <summary>"Déclarer une période"</summary>
                <ChoixSalarie id="pro-salarie" valeur=qui/>
                <Selection id="pro-motif" libelle="Motif" valeur=motif options=vec![
                    ("maternite".to_string(), "Maternité".to_string()),
                    ("paternite".to_string(), "Paternité".to_string()),
                    ("at_mp".to_string(), "Accident du travail ou maladie professionnelle".to_string()),
                    ("mandat".to_string(), "Mandat de représentant".to_string()),
                    ("autre".to_string(), "Autre protection".to_string()),
                ]/>
                <ChampTexte id="pro-du" libelle="Début" valeur=du genre="date"/>
                <ChampTexte id="pro-fin" libelle="Fin du congé, de l'arrêt ou du mandat" valeur=fin genre="date"/>
                <ChampTexte id="pro-prot" libelle="Fin de la protection (vide : calculée)" valeur=fin_prot genre="date"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (q, m, d, f, p) = (qui.get_untracked(), motif.get_untracked(), du.get_untracked(), fin.get_untracked(), fin_prot.get_untracked());
                    ecriture.lancer(async move {
                        let corps = DeclarerPeriodeBody {
                            salarie_id: salarie_choisi(&q)?,
                            motif: m,
                            du: date_saisie(&d, "Début")?,
                            fin_fait: date_saisie(&f, "Fin")?,
                            fin_protection: if p.is_empty() { None } else { Some(date_saisie(&p, "Fin de la protection")?) },
                        };
                        session::client().paie_compl_envoyer::<_, Uuid>("/rh/garanties/protections", &corps).await?;
                        Ok("Période enregistrée.".to_string())
                    });
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn Cumuls(gerer: bool) -> impl IntoView {
    let (version, ecriture) = outils();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<CumulDto>>("/rh/garanties/cumuls")
                .await
        }
    });
    let (qui, du, au, piece) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Autorisations de cumul (agents publics)"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|c| view! {
                            <li class="rhe-ligne">{format!("{} : du {} au {} ({}){}", c.matricule, jour(c.du), jour(c.au), c.piece_ref, if c.a_renouveler { ", à renouveler" } else { "" })}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement des autorisations…"/> }.into_any(),
            }}
            {gerer.then(|| view! {
                <details>
                    <summary>"Enregistrer une autorisation"</summary>
                    <ChoixSalarie id="cum-salarie" valeur=qui/>
                    <ChampTexte id="cum-du" libelle="Du" valeur=du genre="date"/>
                    <ChampTexte id="cum-au" libelle="Au" valeur=au genre="date"/>
                    <ChampTexte id="cum-piece" libelle="Référence de l'autorisation" valeur=piece/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (q, d, a, p) = (qui.get_untracked(), du.get_untracked(), au.get_untracked(), piece.get_untracked());
                        ecriture.lancer(async move {
                            let corps = EnregistrerCumulBody { salarie_id: salarie_choisi(&q)?, du: date_saisie(&d, "Début")?, au: date_saisie(&a, "Fin")?, piece_ref: p };
                            session::client().paie_compl_envoyer::<_, Uuid>("/rh/garanties/cumuls", &corps).await?;
                            Ok("Autorisation enregistrée.".to_string())
                        });
                    })>"Enregistrer"</Bouton>
                </details>
            })}
        </section>
    }
}

#[component]
fn TempsPartiel() -> impl IntoView {
    let (version, ecriture) = outils();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<TptDto>>("/rh/garanties/tpt")
                .await
        }
    });
    let (qui, du, au, quotite) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new("50".to_string()),
    );
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Temps partiel thérapeutique"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|t| {
                            let id = t.id;
                            view! {
                                <li class="rhe-ligne">
                                    <span>{format!("{} : {} % du {} au {}", t.matricule, t.quotite_pm / 10_000, jour(t.du), jour(t.au))}</span>
                                    {t.reprise_signalee_le.map(|d| view! { <span class="texte-attenue">{format!("Reprise signalée le {}", jour(d))}</span> })}
                                    {t.reprise_a_signaler.then(|| view! { <strong>"Reprise à signaler"</strong> })}
                                    {t.reprise_signalee_le.is_none().then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_compl_geste::<()>(&format!("/rh/garanties/tpt/{id}/reprise")).await?;
                                                Ok("Reprise signalée.".to_string())
                                            });
                                        })>"Reprise signalée"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            }}
            <details>
                <summary>"Déclarer"</summary>
                <ChoixSalarie id="tpt-salarie" valeur=qui/>
                <ChampTexte id="tpt-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="tpt-au" libelle="Au" valeur=au genre="date"/>
                <ChampTexte id="tpt-q" libelle="Quotité travaillée en %" valeur=quotite inputmode="numeric"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (q, d, a, t) = (qui.get_untracked(), du.get_untracked(), au.get_untracked(), quotite.get_untracked());
                    ecriture.lancer(async move {
                        let pct: i32 = t.trim().parse().map_err(|_| ent_web_api::ApiError::Invalide("Quotité : un nombre entier.".into()))?;
                        let corps = DeclarerTptBody { salarie_id: salarie_choisi(&q)?, du: date_saisie(&d, "Début")?, au: date_saisie(&a, "Fin")?, quotite_pm: pct.saturating_mul(10_000) };
                        session::client().paie_compl_envoyer::<_, Uuid>("/rh/garanties/tpt", &corps).await?;
                        Ok("Temps partiel enregistré.".to_string())
                    });
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn IbansPartages() -> impl IntoView {
    let (_, ecriture) = outils();
    let resultat = RwSignal::new(None::<Vec<IbanPartageDto>>);
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"IBAN partagés"</h2>
            <p>"Cherche les salariés dont l'IBAN est aussi celui d'un fournisseur ou d'un autre salarié."</p>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    resultat.set(Some(session::client().paie_compl_geste("/rh/garanties/ibans-partages").await?));
                    Ok("Contrôle effectué.".to_string())
                });
            })>"Lancer le contrôle"</Bouton>
            {move || resultat.get().map(|l| if l.is_empty() {
                view! { <p>"Aucun IBAN partagé."</p> }.into_any()
            } else {
                view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|i| view! {
                            <li class="rhe-ligne">{format!("{} : même IBAN qu'un {}", i.matricule, if i.avec == "salarie" { "autre salarié" } else { "fournisseur" })}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            })}
        </section>
    }
}

#[component]
fn Revue() -> impl IntoView {
    let (version, ecriture) = outils();
    // Par défaut : le dernier trimestre terminé.
    let auj = aujourdhui();
    let (annee_def, trim_def) = match (auj.month() - 1) / 3 {
        0 => (auj.year() - 1, 4),
        t => (auj.year(), t),
    };
    let annee = RwSignal::new(annee_def.to_string());
    let trimestre = RwSignal::new(trim_def.to_string());
    let commentaire = RwSignal::new(String::new());
    let vue = LocalResource::new(move || {
        let _ = version.get();
        let (a, t) = (annee.get(), trimestre.get());
        async move {
            session::client()
                .paie_compl_lire::<RevueConsultationsDto>(&format!(
                    "/rh/garanties/revue?annee={}&trimestre={}",
                    a.parse::<i32>().unwrap_or(annee_def),
                    t.parse::<i32>().unwrap_or(1)
                ))
                .await
        }
    });
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Revue des consultations de rémunérations"</h2>
            <ChampTexte id="rev-annee" libelle="Année" valeur=annee inputmode="numeric"/>
            <Selection id="rev-trim" libelle="Trimestre" valeur=trimestre options=trimestres()/>
            <RetourEcriture ecriture=ecriture/>
            {move || match vue.get() {
                Some(Ok(v)) => view! {
                    <p>{format!("{} consultation(s)", v.total)}</p>
                    <ul class="rhe-liste">
                        {v.lignes.into_iter().map(|l| view! { <li class="rhe-ligne">{format!("{} : {} × {}", l.acteur, l.nombre, l.action)}</li> }).collect_view()}
                    </ul>
                    {v.attestee_le.map(|d| view! { <p>{format!("Revue attestée le {}", d.format("%d/%m/%Y"))}</p> })}
                    {v.attestee_le.is_none().then(|| view! {
                        <ChampTexte id="rev-com" libelle="Observation (facultative)" valeur=commentaire/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let (a, t, c) = (v.annee, v.trimestre, commentaire.get_untracked());
                            ecriture.lancer(async move {
                                let corps = AttesterRevueBody { annee: a, trimestre: t, commentaire: (!c.is_empty()).then_some(c) };
                                session::client().paie_compl_envoyer::<_, ()>("/rh/garanties/revue", &corps).await?;
                                Ok("Revue attestée.".to_string())
                            });
                        })>"Attester la revue"</Bouton>
                    })}
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement de la revue…"/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Attestations(signer: bool, recevoir: bool) -> impl IntoView {
    let (version, ecriture) = outils();
    let auj = aujourdhui();
    let (annee_def, trim_def) = match (auj.month() - 1) / 3 {
        0 => (auj.year() - 1, 4),
        t => (auj.year(), t),
    };
    let annee = RwSignal::new(annee_def.to_string());
    let trimestre = RwSignal::new(trim_def.to_string());
    let commentaire = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<Vec<AttestationSstDto>>("/rh/garanties/attestations-sst")
                .await
        }
    });
    view! {
        <section class="rhe-section">
            <h2 class="vs-section-titre">"Attestation santé et sécurité au travail"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{format!("Trimestre {} de {}", a.trimestre, a.annee)}</strong>
                                    <span>{format!("Document unique du {} ; {} accident(s), {} non déclaré(s) ; {} visite(s) en retard", a.duerp_date.map(jour).unwrap_or_else(|| "—".into()), a.accidents, a.accidents_non_declares, a.visites_en_retard)}</span>
                                    {a.commentaire.clone().map(|c| view! { <span class="texte-attenue">{c}</span> })}
                                    {a.recue_le.map(|d| view! { <span>{format!("Reçue le {}", d.format("%d/%m/%Y"))}</span> })}
                                    {(recevoir && a.recue_le.is_none()).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_compl_geste::<()>(&format!("/rh/garanties/attestations-sst/{id}/reception")).await?;
                                                Ok("Réception enregistrée.".to_string())
                                            });
                                        })>"Accuser réception"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement des attestations…"/> }.into_any(),
            }}
            {signer.then(|| view! {
                <details>
                    <summary>"Attester un trimestre"</summary>
                    <ChampTexte id="sst-annee" libelle="Année" valeur=annee inputmode="numeric"/>
                    <Selection id="sst-trim" libelle="Trimestre" valeur=trimestre options=trimestres()/>
                    <ChampTexte id="sst-com" libelle="Observations (facultatif)" valeur=commentaire/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (a, t, c) = (annee.get_untracked(), trimestre.get_untracked(), commentaire.get_untracked());
                        ecriture.lancer(async move {
                            let corps = SignerAttestationBody {
                                annee: a.parse().map_err(|_| ent_web_api::ApiError::Invalide("Année invalide.".into()))?,
                                trimestre: t.parse().map_err(|_| ent_web_api::ApiError::Invalide("Trimestre invalide.".into()))?,
                                commentaire: (!c.is_empty()).then_some(c),
                            };
                            session::client().paie_compl_envoyer::<_, Uuid>("/rh/garanties/attestations-sst", &corps).await?;
                            Ok("Attestation signée.".to_string())
                        });
                    })>"Signer l'attestation"</Bouton>
                </details>
            })}
        </section>
    }
}
