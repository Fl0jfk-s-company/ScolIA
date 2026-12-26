//! Section **Effacement** de la fiche d'une demande (socle 27, palier G12). Une personne prépare, une autre valide ; rien
//! ne disparaît avant la validation, et le serveur relit les gels au dernier moment.

use ent_web_api::rgpd_effacement_types::{
    AnnulerEffacementReq, EffacementLigneDto, EffacementPropositionDto, PreparerEffacementReq,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::motif_recevable;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Libellé et ton d'une ligne d'effacement.
pub fn etat_ligne(etat: &str, valide: bool) -> (&'static str, TonEtat) {
    match etat {
        "a_executer" if valide => ("Validé, en cours", TonEtat::Info),
        "a_executer" => ("En attente de validation", TonEtat::Avertissement),
        "execute" => ("Effacé", TonEtat::Ok),
        "refuse" => ("Refusé", TonEtat::Mal),
        "echec" => ("À reprendre", TonEtat::Mal),
        "annule" => ("Annulé", TonEtat::Neutre),
        _ => ("État inconnu", TonEtat::Neutre),
    }
}

/// Qui a préparé, qui a validé, et pourquoi la ligne n'a pas abouti.
pub fn detail_ligne(l: &EffacementLigneDto) -> String {
    let mut parties = Vec::new();
    if let Some(p) = &l.prepare_par {
        parties.push(format!("préparé par {p}"));
    }
    if let Some(p) = &l.valide_par {
        parties.push(format!("validé par {p}"));
    }
    if let Some(d) = l.execute_le {
        parties.push(format!("effacé le {}", d.format("%d/%m/%Y")));
    }
    if let Some(r) = &l.raison {
        parties.push(r.clone());
    }
    parties.join(" · ")
}

#[component]
pub fn SectionEffacement(demande: Uuid, ouverte: bool) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rgpd_effacement(demande).await }
    });
    let confirmer = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let valider = Callback::new(move |_| {
        ecriture.lancer(async move {
            let v = session::client().rgpd_effacement_valider(demande).await?;
            let restants = v
                .lignes
                .iter()
                .filter(|l| l.etat == "refuse" || l.etat == "echec")
                .count();
            Ok(if restants == 0 {
                "Effacement terminé.".to_string()
            } else {
                "Effacement traité : certaines données n'ont pas pu être effacées, voyez le détail."
                    .to_string()
            })
        });
    });
    let annuler = move || {
        let motif = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rgpd_effacement_annuler(demande, &AnnulerEffacementReq { motif })
                .await?;
            Ok("Préparation annulée : rien n'a été effacé.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="rgpd-effacement-titre">
            <h2 id="rgpd-effacement-titre">"Effacement"</h2>
            <p>
                "Une personne prépare la liste, une autre la valide. Rien n'est effacé avant cette validation, \
                 et rien ne l'est tant qu'un gel protège le dossier."
            </p>
            <RetourEcriture ecriture=ecriture/>
            <Confirmation ouvert=confirmer id="rgpd-effacement-confirmer" titre="Effacer définitivement ?"
                message="Les données préparées seront effacées tout de suite. Personne ne pourra les retrouver."
                libelle_confirmer="Effacer définitivement" danger=true on_confirmer=valider/>
            {move || match vue.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'effacement…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_) | ApiError::Interdit(_))) => {
                    view! { <p class="texte-attenue">"Aucun effacement pour cette demande."</p> }.into_any()
                }
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/>
                }.into_any(),
                Some(Ok(v)) => {
                    let peut_preparer = ouverte && v.blocage.is_none()
                        && moteur.get().peut_traiter_demandes_droits();
                    let peut_valider = v.peut_valider;
                    let peut_annuler = v.peut_annuler;
                    let attente = v.lignes.iter().any(|l| l.etat == "a_executer" && l.valide_le.is_none());
                    view! {
                        {v.blocage.clone().map(|b| view! {
                            <Alerte niveau=Niveau::Info titre=b/>
                        })}
                        {(peut_preparer && !v.propositions.is_empty()).then(|| view! {
                            <Preparation demande=demande propositions=v.propositions.clone() ecriture=ecriture/>
                        })}
                        {(!v.lignes.is_empty()).then(|| view! {
                            <ul class="ui-liste">
                                {v.lignes.iter().map(|l| {
                                    let (libelle, ton) = etat_ligne(&l.etat, l.valide_le.is_some());
                                    view! {
                                        <li class="ui-liste__element">
                                            <div class="ui-liste__principal">
                                                <span class="ui-liste__titre">{l.libelle.clone()}</span>
                                                <span class="ui-liste__detail">{detail_ligne(l)}</span>
                                            </div>
                                            <Badge libelle=libelle ton=ton/>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        })}
                        {(attente && !peut_valider).then(|| view! {
                            <p class="texte-attenue">
                                "La validation revient à une autre personne, habilitée à arbitrer les demandes de droits."
                            </p>
                        })}
                        {peut_valider.then(|| view! {
                            <Bouton variante=Variante::Danger
                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| confirmer.set(true))>
                                "Valider et effacer"
                            </Bouton>
                        })}
                        {peut_annuler.then(|| view! {
                            <div class="rgpd-carte">
                                <h3>"Renoncer à cet effacement"</h3>
                                <ChampTexte id="rgpd-effacement-motif" libelle="Motif" valeur=motif requis=true/>
                                <div class="rgpd-carte__actions">
                                    <Bouton variante=Variante::Secondaire
                                        desactive=Signal::derive(move || {
                                            ecriture.en_cours.get() || !motif_recevable(&motif.get())
                                        })
                                        on_click=Callback::new(move |_| annuler())>
                                        "Annuler la préparation"
                                    </Bouton>
                                </div>
                            </div>
                        })}
                        {(!v.conserve.is_empty()).then(|| view! {
                            <details>
                                <summary>"Ce qui se conserve malgré la demande"</summary>
                                <ul>{v.conserve.iter().map(|c| view! { <li>{c.clone()}</li> }).collect_view()}</ul>
                            </details>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Preparation(
    demande: Uuid,
    propositions: Vec<EffacementPropositionDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let choisis = RwSignal::new(Vec::<String>::new());
    let preparer = move || {
        let codes = choisis.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rgpd_effacement_preparer(demande, &PreparerEffacementReq { codes })
                .await?;
            Ok("Liste préparée : une autre personne doit maintenant la valider.".to_string())
        });
    };
    view! {
        <div class="rgpd-carte">
            <h3>"Préparer l'effacement"</h3>
            <fieldset class="rgpd-choix">
                <legend>"Données à effacer"</legend>
                {propositions.into_iter().map(|p| {
                    let id = format!("rgpd-effacer-{}", p.code);
                    let pour_label = id.clone();
                    let (code, code_lu) = (p.code.clone(), p.code.clone());
                    let vide = p.nombre == 0;
                    view! {
                        <label class="ui-case" for=pour_label>
                            <input type="checkbox" id=id disabled=vide
                                prop:checked=move || choisis.with(|c| c.contains(&code_lu))
                                on:change=move |ev| {
                                    let coche = event_target_checked(&ev);
                                    choisis.update(|c| {
                                        c.retain(|x| x != &code);
                                        if coche {
                                            c.push(code.clone());
                                        }
                                    });
                                }/>
                            <span>
                                {format!("{} ({}) : {}", p.libelle, if vide { "rien à effacer".to_string() } else { p.nombre.to_string() }, p.effet)}
                            </span>
                        </label>
                    }
                }).collect_view()}
            </fieldset>
            <div class="rgpd-carte__actions">
                <Bouton variante=Variante::Primaire
                    desactive=Signal::derive(move || ecriture.en_cours.get() || choisis.with(Vec::is_empty))
                    on_click=Callback::new(move |_| preparer())>
                    "Préparer la liste"
                </Bouton>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_ligne_preparee_ne_se_dit_jamais_effacee() {
        assert_eq!(
            etat_ligne("a_executer", false).0,
            "En attente de validation"
        );
        assert_eq!(etat_ligne("nouvel_etat", false).0, "État inconnu");
        let l = EffacementLigneDto {
            etat: "a_executer".into(),
            prepare_par: Some("Mme Roy".into()),
            ..Default::default()
        };
        assert_eq!(detail_ligne(&l), "préparé par Mme Roy");
    }
}
