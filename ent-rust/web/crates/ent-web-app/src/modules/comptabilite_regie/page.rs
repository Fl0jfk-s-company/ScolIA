//! Écran de la régie d'avances : régies et soldes, saisie des dépenses et photo du justificatif, décisions du comptable.

use ent_types::comptabilite_regie::{DepenseRegieDto, FichierRegieBody, RegieDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use super::photo::{lire_photo, ouvrir_adresse, Lecture, Photo};
use crate::modules::comptabilite_achats::ActionMotif;
use crate::modules::orientation::choix::ChoixPersonnel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn fichier_de(p: &Photo) -> FichierRegieBody {
    FichierRegieBody {
        nom: p.nom.clone(),
        mime_type: p.mime.clone(),
        contenu_base64: ent_web_api::base64_encoder(&p.octets),
    }
}

#[component]
pub fn PageRegie() -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisie = RwSignal::new(None::<Uuid>);
    let regies = LocalResource::new(|| async { session::client().cg_regies().await });
    let depenses = LocalResource::new(move || {
        let r = choisie.get();
        async move { session::client().cg_depenses_regie(r, None).await }
    });
    let mouvements = LocalResource::new(move || {
        let r = choisie.get();
        async move {
            match r {
                Some(id) => session::client().cg_regie_mouvements(id).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        regies.refetch();
        depenses.refetch();
        mouvements.refetch();
    }));
    view! {
        <Title text="Régie d'avances"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Régie d'avances".to_string()
            sous_titre="Petites dépenses en espèces : un plafond par dépense, et le justificatif à photographier dans le délai de la régie (48 h par défaut). Passé ce délai, plus aucune dépense ne peut être saisie tant qu'un justificatif manque.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="rg-regies">
            <h2 id="rg-regies" class="vs-section-titre">"Régies"</h2>
            {move || match regies.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des régies…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regies.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune régie" message="Une régie est créée par la comptabilité, avec un régisseur désigné."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            let phrase = phrase_regie(&r);
                            let alertes = alertes_regie(&r);
                            view! {
                                <li class="voy-ligne">
                                    <span>{phrase}</span>
                                    {alertes.into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> }).collect_view()}
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || (choisie.get().is_some()).then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(None))>"Voir toutes les régies"</Bouton>
            })}
        </section>
        {move || moteur.get().a("regie.gerer").then(|| view! { <CreerRegie ecriture=ecriture/> })}
        {move || match (choisie.get(), regies.get()) {
            (Some(id), Some(Ok(l))) => l.into_iter().find(|r| r.id == id).map(|r| view! {
                <DetailRegie regie=r mouvements=mouvements ecriture=ecriture/>
            }),
            _ => None,
        }}
        <section aria-labelledby="rg-depenses">
            <h2 id="rg-depenses" class="vs-section-titre">"Dépenses"</h2>
            {move || match depenses.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des dépenses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| depenses.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune dépense" message="Les dépenses saisies par le régisseur apparaissent ici."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| view! { <LigneDepense depense=d ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CreerRegie(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let regisseur = RwSignal::new(None::<(Uuid, String)>);
    let plafond_avance = RwSignal::new(String::new());
    let plafond_depense = RwSignal::new(String::new());
    let delai = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="rg-creer">
            <h2 id="rg-creer" class="vs-section-titre">"Créer une régie"</h2>
            <ChampTexte id="rg-code" libelle="Code de la régie (ex. VS)" valeur=code/>
            <ChampTexte id="rg-libelle" libelle="Libellé" valeur=libelle/>
            <ChoixPersonnel id="rg-regisseur".to_string() choisi=regisseur/>
            <ChampTexte id="rg-pa" libelle="Plafond d'avance (€)" valeur=plafond_avance inputmode="decimal"/>
            <ChampTexte id="rg-pd" libelle="Plafond par dépense (€, 150 € si vide)" valeur=plafond_depense inputmode="decimal"/>
            <ChampTexte id="rg-delai" libelle="Délai du justificatif (heures, 48 si vide)" valeur=delai inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let r = regisseur.get_untracked().map(|(i, _)| i);
                match composer_regie(&code.get_untracked(), &libelle.get_untracked(), r, &plafond_avance.get_untracked(), &plafond_depense.get_untracked(), &delai.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().cg_creer_regie(&b).await?;
                            Ok(format!("Régie {} créée : il reste à consentir l'avance.", r.code))
                        })
                    }
                }
            })>"Créer la régie"</Bouton>
        </section>
    }
}

#[component]
fn DetailRegie(
    regie: RegieDto,
    mouvements: LocalResource<
        Result<Vec<ent_types::comptabilite_regie::MouvementRegieDto>, ent_web_api::ApiError>,
    >,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = regie.id;
    let active = regie.etat == "active";
    let avance_faite = regie.avance_consentie;
    let montant = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let mouvement = move |nature: &'static str, ok: &'static str| {
        move |_| match montant_mouvement(&montant.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(c) => {
                erreur.set(None);
                let r =
                    Some(reference.get_untracked().trim().to_string()).filter(|r| !r.is_empty());
                montant.set(String::new());
                ecriture.lancer(async move {
                    session::client()
                        .cg_regie_mouvement(id, nature, c, r)
                        .await?;
                    Ok(ok.to_string())
                });
            }
        }
    };
    let (lib_titre, reg_code) = (regie.libelle.clone(), regie.code.clone());
    view! {
        <section aria-labelledby="rg-detail">
            <h2 id="rg-detail" class="vs-section-titre">{format!("Régie {reg_code} — {lib_titre}")}</h2>
            <ul>
                <li>{format!("Solde comptable (compte 543) : {}", crate::modules::finances::modele::euros(regie.solde_comptable_centimes))}</li>
                <li>{format!("Dépenses en attente : {}", crate::modules::finances::modele::euros(regie.en_attente_centimes))}</li>
                <li>{format!("Espèces attendues en caisse : {}", crate::modules::finances::modele::euros(regie.especes_attendues_centimes))}</li>
                <li>{format!("Dépense possible maintenant : {}", crate::modules::finances::modele::euros(regie.disponible_depense_centimes))}</li>
            </ul>
            {move || (moteur.get().a("regie.gerer") && active).then(|| view! {
                <div>
                    <ChampTexte id="rg-mt" libelle="Montant (€)" valeur=montant inputmode="decimal"/>
                    <ChampTexte id="rg-ref" libelle="Référence du virement ou du bordereau (facultatif)" valeur=reference/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <div class="voy-ligne">
                        {(!avance_faite).then(|| view! {
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(mouvement("avance", "Avance consentie."))>"Consentir l'avance"</Bouton>
                        })}
                        {avance_faite.then(|| view! {
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(mouvement("reconstitution", "Avance reconstituée."))>"Reconstituer l'avance"</Bouton>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(mouvement("restitution", "Restitution à la banque enregistrée."))>"Restituer à la banque"</Bouton>
                        })}
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let n = session::client().cg_relancer_regies().await?.nb_relancees;
                                Ok(format!("{n} régisseur(s) relancé(s)."))
                            })
                        })>"Relancer les justificatifs en retard"</Bouton>
                    </div>
                    <ActionMotif id="rg-clore" libelle_bouton="Clôturer la régie" libelle_motif="Motif de la clôture (l'avance restante est restituée)" ecriture=ecriture
                        action=Callback::new(move |m: String| {
                            ecriture.lancer(async move {
                                session::client().cg_clore_regie(id, m).await?;
                                Ok("Régie clôturée.".to_string())
                            })
                        })/>
                </div>
            })}
            {move || moteur.get().a("regie.depenser").then(|| (active && avance_faite).then(|| view! { <SaisirDepense regie_id=id ecriture=ecriture/> }))}
            {move || (moteur.get().a("regie.gerer") && active).then(|| view! { <ModifierRegie id=id ecriture=ecriture/> })}
            <h3>"Mouvements d'avance"</h3>
            {move || match mouvements.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des mouvements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mouvements.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun mouvement."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.iter().map(|m| view! { <li class="voy-ligne">{phrase_mouvement(m)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ModifierRegie(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let regisseur = RwSignal::new(None::<(Uuid, String)>);
    let plafond_avance = RwSignal::new(String::new());
    let plafond_depense = RwSignal::new(String::new());
    let delai = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Modifier la régie"</summary>
            <p class="texte-attenue">"Seuls les champs remplis sont changés."</p>
            <ChampTexte id="rg-mod-libelle" libelle="Libellé" valeur=libelle/>
            <ChoixPersonnel id="rg-mod-regisseur".to_string() choisi=regisseur/>
            <ChampTexte id="rg-mod-pa" libelle="Plafond d'avance (€)" valeur=plafond_avance inputmode="decimal"/>
            <ChampTexte id="rg-mod-pd" libelle="Plafond par dépense (€)" valeur=plafond_depense inputmode="decimal"/>
            <ChampTexte id="rg-mod-delai" libelle="Délai du justificatif (heures)" valeur=delai inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let r = regisseur.get_untracked().map(|(i, _)| i);
                match composer_modification(&libelle.get_untracked(), r, &plafond_avance.get_untracked(), &plafond_depense.get_untracked(), &delai.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().cg_modifier_regie(id, &b).await?;
                            Ok(format!("Régie {} modifiée.", r.code))
                        })
                    }
                }
            })>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn SaisirDepense(regie_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(
        chrono::Utc::now()
            .date_naive()
            .format("%Y-%m-%d")
            .to_string(),
    );
    let montant = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let commercant = RwSignal::new(String::new());
    let photo = RwSignal::new(None::<Photo>);
    let erreur = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_photo(&input).await {
                Lecture::Aucun => photo.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    photo.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    input.set_value("");
                    photo.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_depense(
            &date.get_untracked(),
            &montant.get_untracked(),
            &libelle.get_untracked(),
            &commercant.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(mut b) => {
                erreur.set(None);
                b.fichier = photo.get_untracked().as_ref().map(fichier_de);
                let sans_photo = b.fichier.is_none();
                montant.set(String::new());
                libelle.set(String::new());
                commercant.set(String::new());
                photo.set(None);
                if let Some(i) = champ.get_untracked() {
                    i.set_value("");
                }
                ecriture.lancer(async move {
                    let d = session::client()
                        .cg_saisir_depense_regie(regie_id, &b)
                        .await?;
                    Ok(if sans_photo {
                        format!(
                            "Dépense {} saisie : photographiez le justificatif avant le {}.",
                            d.numero,
                            d.echeance_justificatif.format("%d/%m/%Y %H:%M")
                        )
                    } else {
                        format!("Dépense {} saisie avec son justificatif.", d.numero)
                    })
                });
            }
        }
    };
    view! {
        <section aria-labelledby="rg-saisie">
            <h3 id="rg-saisie">"Saisir une dépense"</h3>
            <form on:submit=envoyer novalidate=true>
                <ChampTexte id="rg-d-date" libelle="Date de la dépense" valeur=date genre="date"/>
                <ChampTexte id="rg-d-montant" libelle="Montant (€)" valeur=montant inputmode="decimal"/>
                <ChampTexte id="rg-d-objet" libelle="Objet de la dépense" valeur=libelle/>
                <ChampTexte id="rg-d-commercant" libelle="Commerçant (facultatif)" valeur=commercant/>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="rg-d-photo">"Photo du justificatif (facultative maintenant, obligatoire sous le délai de la régie)"</label>
                    <input id="rg-d-photo" class="ui-champ__controle" type="file" accept="image/*,application/pdf" capture="environment" node_ref=champ on:change=choisir/>
                </div>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer la dépense"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn LigneDepense(depense: DepenseRegieDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = depense.id;
    let etat = depense.etat.clone();
    let phrase = phrase_depense(&depense);
    let libelle = libelle_etat_depense(&etat);
    let ton = ton_depense(&depense);
    let a_justificatif = depense.a_justificatif;
    let peut_photographier = matches!(etat.as_str(), "a_justifier" | "a_valider" | "refusee");
    let peut_annuler_regisseur = matches!(etat.as_str(), "a_justifier" | "a_valider");
    let actions = actions_depense_gestion(&etat);
    let compte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let photo = RwSignal::new(None::<Photo>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_photo(&input).await {
                Lecture::Aucun => photo.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    photo.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    input.set_value("");
                    photo.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    view! {
        <li class="voy-ligne">
            <span>{phrase}</span>
            <Badge libelle=libelle ton=ton/>
            {a_justificatif.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    spawn_local(async move {
                        match session::client().cg_lien_justificatif_regie(id).await {
                            Ok(l) => {
                                if let Err(m) = ouvrir_adresse(&session::client().adresse_signee(&l.url)) {
                                    erreur.set(Some(m));
                                }
                            }
                            Err(e) => erreur.set(Some(e.to_string())),
                        }
                    });
                })>"Voir le justificatif"</Bouton>
            })}
            {move || (moteur.get().a("regie.depenser") && peut_photographier).then(|| view! {
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for=format!("rg-j-{id}")>{if a_justificatif { "Remplacer la photo du justificatif" } else { "Photographier le justificatif" }}</label>
                    <input id=format!("rg-j-{id}") class="ui-champ__controle" type="file" accept="image/*,application/pdf" capture="environment" node_ref=champ on:change=choisir/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some(p) = photo.get_untracked() else {
                            erreur.set(Some("Choisissez d'abord la photo.".into()));
                            return;
                        };
                        erreur.set(None);
                        photo.set(None);
                        if let Some(i) = champ.get_untracked() {
                            i.set_value("");
                        }
                        ecriture.lancer(async move {
                            session::client().cg_deposer_justificatif_regie(id, fichier_de(&p)).await?;
                            Ok("Justificatif déposé : la dépense attend la validation du comptable.".to_string())
                        });
                    })>"Déposer le justificatif"</Bouton>
                </div>
            })}
            {move || (moteur.get().a("regie.depenser") && !moteur.get().a("regie.gerer") && peut_annuler_regisseur).then(|| view! {
                <ActionMotif id=format!("rg-ann-r-{id}") libelle_bouton="Annuler la dépense" libelle_motif="Motif de l'annulation" ecriture=ecriture
                    action=Callback::new(move |m: String| {
                        ecriture.lancer(async move {
                            session::client().cg_decision_depense_regie(id, "annuler", m).await?;
                            Ok("Dépense annulée.".to_string())
                        })
                    })/>
            })}
            {move || moteur.get().a("regie.gerer").then(|| actions.iter().map(|a| {
                let a: &'static str = a;
                let lib = libelle_action_depense(a);
                if a == "valider" {
                    view! {
                        <details>
                            <summary>{lib}</summary>
                            <ChampTexte id=format!("rg-compte-{id}") libelle="Compte de charge (classe 6, ex. 606400)" valeur=compte/>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                match composer_compte_charge(&compte.get_untracked()) {
                                    Err(m) => erreur.set(Some(m)),
                                    Ok(c) => {
                                        erreur.set(None);
                                        ecriture.lancer(async move {
                                            session::client().cg_valider_depense_regie(id, c).await?;
                                            Ok("Dépense validée et comptabilisée.".to_string())
                                        })
                                    }
                                }
                            })>{lib}</Bouton>
                        </details>
                    }.into_any()
                } else {
                    view! {
                        <ActionMotif id=format!("rg-{a}-{id}") libelle_bouton=lib libelle_motif="Motif" ecriture=ecriture
                            action=Callback::new(move |m: String| {
                                ecriture.lancer(async move {
                                    session::client().cg_decision_depense_regie(id, a, m).await?;
                                    Ok("Décision enregistrée.".to_string())
                                })
                            })/>
                    }.into_any()
                }
            }).collect_view())}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </li>
    }
}
